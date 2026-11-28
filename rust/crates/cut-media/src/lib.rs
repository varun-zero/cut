#![forbid(unsafe_code)]

pub mod batch;
pub mod cache;
pub mod formats;
pub mod interchange;
pub mod media_mgmt;
pub mod probe;
pub mod streaming;
pub mod subtitles;

#[cfg(test)]
mod m6_tests;
#[cfg(test)]
mod m9_tests;

pub use batch::{
    load_batch_rows, merge_template_props, parse_csv_rows, parse_json_rows, run_batch_render_queue,
    BatchRenderReport, BatchRenderSpec, BatchRowProgress, BatchRowResult,
};
pub use cache::{
    compute_chunk_cache_key, compute_frame_cache_key, sha256_bytes, sha256_hex, RenderCache,
    RenderCacheStats,
};
pub use formats::{
    chapters_from_timeline_markers, encode_apng_animation, encode_exr_rgba, encode_gif_animation,
    encode_png_rgba, encode_tiff_rgba, format_ffmetadata_chapters, parse_bitrate_bps,
    scale_rgba_bilinear, ChapterMarker, ExportPreset, FrameRangeSpec, HdrMetadataSpec, HwAccelMode,
    StillImageFormat, VideoExportCodec,
};
pub use interchange::{
    export_edl, export_fcpxml, export_otio, frames_to_smpte, import_edl, import_fcpxml,
    import_otio, smpte_to_frames, timeline_to_import_commands, InterchangeFormat,
};
pub use media_mgmt::{
    build_proxy_ffmpeg_args, collect_project_media, generate_proxy_for_asset, relink_missing_media,
    scan_missing_assets, CollectReport, CollectedAssetEntry, MissingAssetReport, ProxyBuildReport,
    ProxyProfile, RelinkMatch, RelinkMatchKind,
};
pub use probe::{
    build_import_normalization_filters, parse_ffprobe_json, probe_media_detailed,
    DetailedMediaProbe,
};
pub use streaming::{
    build_streaming_ffmpeg_args, candidate_video_encoders, encode_still_rgba,
    parse_audio_mux_codec, stream_encode_frames, StreamEncodeConfig, StreamEncodeReport,
    StreamProgress,
};
pub use subtitles::{
    build_soft_subtitle_mux_args, caption_cues_to_subtitles, cues_to_caption_cues, parse_subtitles,
    serialize_subtitles, SubtitleCue, SubtitleFormat,
};

use cut_audio::analysis::measure_loudness;
use cut_audio::decode::resample_to_rate;
use cut_audio::dsp::apply_limiter;
use cut_audio::wav::write_wav_file;
use cut_audio::{pcm_hash, AudioBuffer, INTERNAL_SAMPLE_RATE};
use cut_core::{AudioExportFormat, AudioExportSpec, Timeline, TransitionKind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;

static MEDIA_TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("No video clips present on timeline to export.")]
    EmptyTimeline,
    #[error("Failed to invoke encoder: {0}")]
    Io(#[from] std::io::Error),
    #[error("Encoder exited with status {0}: {1}")]
    EncodeFailed(i32, String),
    #[error("No video stream found in media file.")]
    NoVideoStream,
    #[error("No LGPL-compatible video encoder available in linked libavcodec.")]
    NoCompatibleEncoder,
    #[error("Requested frame {frame} is out of bounds (total frames: {total}).")]
    FrameOutOfRange { frame: u64, total: u64 },
    #[error("Invalid frame dimensions or RGBA byte count: expected {expected}, got {actual}.")]
    InvalidFrameBuffer { expected: usize, actual: usize },
    #[error("FFmpeg native error: {0}")]
    Ffmpeg(String),
    #[error("Audio engine error: {0}")]
    Audio(#[from] cut_audio::AudioError),
    #[error("Unsupported format or parameter: {0}")]
    UnsupportedFormat(String),
    #[error("Render operation was cancelled.")]
    Cancelled,
    #[error("Interchange format error: {0}")]
    Interchange(String),
    #[error("Batch render error: {0}")]
    Batch(String),
}

/// Entry in a probed media file's keyframe index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyframeEntry {
    pub frame_index: u64,
    pub pts: i64,
}

/// Metadata and keyframe index extracted by probing a video container.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaProbe {
    pub path: PathBuf,
    pub codec_name: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frame_count: u64,
    pub time_base_num: i32,
    pub time_base_den: i32,
    pub keyframes: Vec<KeyframeEntry>,
    pub frame_pts: Vec<i64>,
}

/// Decoded RGBA8 video frame returned by `VideoDecoder`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFrame {
    pub frame_index: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Telemetry for the bounded LRU decoded-frame cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameCacheStats {
    pub max_frames: usize,
    pub cached_frames: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

/// Summary returned by `export_mp4_native` and `export_mp4_with_audio_native`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodeReport {
    pub codec_name: String,
    pub encoder_used: String,
    pub used_fallback: bool,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames_encoded: u64,
}

/// Audio codec selection for A/V container muxing (MP4/MOV/MKV).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioMuxCodec {
    /// Built-in FFmpeg LGPL AAC encoder (compatible with MP4, MOV, MKV).
    Aac,
    /// BSD-3-Clause `libopus` encoder (recommended for MKV/WebM and supported in modern MP4).
    Opus,
}

/// Parameters for deterministic A/V export (`export_mp4_with_audio_native`).
#[derive(Debug, Clone)]
pub struct AvExportSpec<'a> {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub total_frames: u64,
    pub audio_codec: AudioMuxCodec,
    pub audio_bitrate_kbps: u32,
    pub output_path: &'a Path,
}

/// Summary returned by `export_audio_file`.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioExportReport {
    pub format: AudioExportFormat,
    pub codec_name: String,
    pub sample_rate: u32,
    pub channels: usize,
    pub duration_secs: f64,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    pub pcm_hash: String,
}

/// Summary returned by `export_mp4_with_audio_native`.
#[derive(Debug, Clone, PartialEq)]
pub struct AvEncodeReport {
    pub video: EncodeReport,
    pub audio_codec: String,
    pub audio_sample_rate: u32,
    pub audio_channels: usize,
    pub audio_integrated_lufs: f64,
    pub audio_true_peak_dbtp: f64,
    pub audio_pcm_hash: String,
}

/// Bounded LRU cache for decoded video frames.
pub struct BoundedFrameCache {
    max_frames: usize,
    clock: u64,
    hits: u64,
    misses: u64,
    evictions: u64,
    entries: HashMap<u64, (u64, DecodedFrame)>,
}

impl BoundedFrameCache {
    pub fn new(max_frames: usize) -> Self {
        Self {
            max_frames: max_frames.max(1),
            clock: 0,
            hits: 0,
            misses: 0,
            evictions: 0,
            entries: HashMap::new(),
        }
    }

    pub fn get(&mut self, frame_index: u64) -> Option<DecodedFrame> {
        if let Some((last_used, frame)) = self.entries.get_mut(&frame_index) {
            self.clock = self.clock.saturating_add(1);
            *last_used = self.clock;
            self.hits = self.hits.saturating_add(1);
            Some(frame.clone())
        } else {
            self.misses = self.misses.saturating_add(1);
            None
        }
    }

    pub fn insert(&mut self, frame: DecodedFrame) {
        let key = frame.frame_index;
        if !self.entries.contains_key(&key) && self.entries.len() >= self.max_frames {
            if let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, (ts, _))| *ts)
                .map(|(k, _)| *k)
            {
                self.entries.remove(&oldest_key);
                self.evictions = self.evictions.saturating_add(1);
            }
        }
        self.clock = self.clock.saturating_add(1);
        self.entries.insert(key, (self.clock, frame));
    }

    pub fn stats(&self) -> FrameCacheStats {
        FrameCacheStats {
            max_frames: self.max_frames,
            cached_frames: self.entries.len(),
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
        }
    }
}

#[cfg(feature = "ffmpeg-native")]
mod native {
    use super::*;
    use ffmpeg_next as ffmpeg;
    use openh264::encoder::{
        BitRate, Encoder as OpenH264Encoder, EncoderConfig as OpenH264Config, FrameRate,
    };
    use openh264::formats::YUVSlices;
    use openh264::OpenH264API;
    use std::io::Write as _;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::OnceLock;

    static FFMPEG_INIT: OnceLock<Result<(), String>> = OnceLock::new();
    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn ensure_init() -> Result<(), MediaError> {
        let res = FFMPEG_INIT.get_or_init(|| ffmpeg::init().map_err(|e| e.to_string()));
        match res {
            Ok(()) => Ok(()),
            Err(msg) => Err(MediaError::Ffmpeg(msg.clone())),
        }
    }

    /// Probes a video file via dynamically linked `libavformat`/`libavcodec` and builds a keyframe index.
    pub fn probe_media(path: &Path) -> Result<MediaProbe, MediaError> {
        ensure_init()?;
        let mut ictx =
            ffmpeg::format::input(path).map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
        let stream = ictx
            .streams()
            .best(ffmpeg::media::Type::Video)
            .ok_or(MediaError::NoVideoStream)?;
        let stream_index = stream.index();
        let time_base = stream.time_base();
        let avg_fr = stream.avg_frame_rate();
        let fps = if avg_fr.denominator() > 0 && avg_fr.numerator() > 0 {
            f64::from(avg_fr.numerator()) / f64::from(avg_fr.denominator())
        } else {
            30.0
        };

        let codec_ctx = ffmpeg::codec::context::Context::from_parameters(stream.parameters())
            .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
        let decoder = codec_ctx
            .decoder()
            .video()
            .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
        let width = decoder.width();
        let height = decoder.height();
        let codec_name = decoder
            .codec()
            .map(|c| c.name().to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let mut keyframes = Vec::new();
        let mut frame_pts = Vec::new();
        let mut frame_index: u64 = 0;

        for (s, packet) in ictx.packets() {
            if s.index() != stream_index {
                continue;
            }
            let pts = packet
                .pts()
                .or_else(|| packet.dts())
                .unwrap_or(frame_index as i64);
            if packet.is_key() {
                keyframes.push(KeyframeEntry { frame_index, pts });
            }
            frame_pts.push(pts);
            frame_index += 1;
        }

        Ok(MediaProbe {
            path: path.to_path_buf(),
            codec_name,
            width,
            height,
            fps,
            frame_count: frame_index,
            time_base_num: time_base.numerator(),
            time_base_den: time_base.denominator(),
            keyframes,
            frame_pts,
        })
    }

    /// Frame-accurate video decoder backed by a probed keyframe index and bounded LRU frame cache.
    pub struct VideoDecoder {
        probe: MediaProbe,
        cache: BoundedFrameCache,
    }

    impl VideoDecoder {
        pub fn open(path: &Path, max_cached_frames: usize) -> Result<Self, MediaError> {
            let probe = probe_media(path)?;
            Ok(Self {
                probe,
                cache: BoundedFrameCache::new(max_cached_frames),
            })
        }

        pub fn probe(&self) -> &MediaProbe {
            &self.probe
        }

        pub fn cache_stats(&self) -> FrameCacheStats {
            self.cache.stats()
        }

        pub fn decode_frame(&mut self, target_frame: u64) -> Result<DecodedFrame, MediaError> {
            if let Some(hit) = self.cache.get(target_frame) {
                return Ok(hit);
            }
            if target_frame >= self.probe.frame_count {
                return Err(MediaError::FrameOutOfRange {
                    frame: target_frame,
                    total: self.probe.frame_count,
                });
            }

            ensure_init()?;
            let mut ictx = ffmpeg::format::input(&self.probe.path)
                .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
            let stream = ictx
                .streams()
                .best(ffmpeg::media::Type::Video)
                .ok_or(MediaError::NoVideoStream)?;
            let stream_index = stream.index();
            let tb = stream.time_base();

            let codec_ctx = ffmpeg::codec::context::Context::from_parameters(stream.parameters())
                .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
            let mut decoder = codec_ctx
                .decoder()
                .video()
                .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;

            let width = decoder.width();
            let height = decoder.height();
            let mut scaler = ffmpeg::software::scaling::Context::get(
                decoder.format(),
                width,
                height,
                ffmpeg::format::Pixel::RGBA,
                width,
                height,
                ffmpeg::software::scaling::Flags::BILINEAR,
            )
            .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;

            let target_pts = self.probe.frame_pts[target_frame as usize];
            if let Some(kf) = self
                .probe
                .keyframes
                .iter()
                .rfind(|k| k.frame_index <= target_frame)
            {
                if kf.frame_index > 0 && tb.denominator() > 0 {
                    let seek_us = (i128::from(kf.pts) * i128::from(tb.numerator()) * 1_000_000
                        / i128::from(tb.denominator())) as i64;
                    let _ = ictx.seek(seek_us, ..seek_us.saturating_add(1));
                }
            }

            let mut decoded = ffmpeg::frame::Video::empty();
            let mut rgba_frame = ffmpeg::frame::Video::empty();
            let mut fallback_idx: u64 = 0;

            let extract_rgba = |src: &ffmpeg::frame::Video,
                                scaler: &mut ffmpeg::software::scaling::Context,
                                dst: &mut ffmpeg::frame::Video|
             -> Result<Vec<u8>, MediaError> {
                scaler
                    .run(src, dst)
                    .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
                let stride = dst.stride(0);
                let row_bytes = (width * 4) as usize;
                let data = dst.data(0);
                let mut out = Vec::with_capacity(row_bytes * height as usize);
                for y in 0..height as usize {
                    let start = y * stride;
                    out.extend_from_slice(&data[start..start + row_bytes]);
                }
                Ok(out)
            };

            for (s, packet) in ictx.packets() {
                if s.index() != stream_index {
                    continue;
                }
                decoder
                    .send_packet(&packet)
                    .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
                while decoder.receive_frame(&mut decoded).is_ok() {
                    let pts_match = decoded.pts().is_some_and(|p| p >= target_pts);
                    let idx_match = decoded.pts().is_none() && fallback_idx == target_frame;
                    if pts_match || idx_match {
                        let rgba = extract_rgba(&decoded, &mut scaler, &mut rgba_frame)?;
                        let frame = DecodedFrame {
                            frame_index: target_frame,
                            width,
                            height,
                            rgba,
                        };
                        self.cache.insert(frame.clone());
                        return Ok(frame);
                    }
                    fallback_idx += 1;
                }
            }

            decoder
                .send_eof()
                .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
            while decoder.receive_frame(&mut decoded).is_ok() {
                let pts_match = decoded.pts().is_some_and(|p| p >= target_pts);
                let idx_match = decoded.pts().is_none() && fallback_idx == target_frame;
                if pts_match || idx_match {
                    let rgba = extract_rgba(&decoded, &mut scaler, &mut rgba_frame)?;
                    let frame = DecodedFrame {
                        frame_index: target_frame,
                        width,
                        height,
                        rgba,
                    };
                    self.cache.insert(frame.clone());
                    return Ok(frame);
                }
                fallback_idx += 1;
            }

            Err(MediaError::FrameOutOfRange {
                frame: target_frame,
                total: self.probe.frame_count,
            })
        }
    }

    /// Encodes RGBA8 frames into an H.264 MP4 container using LGPL/BSD-2-Clause encoders:
    /// 1. `libopenh264` in linked `libavcodec` (if present)
    /// 2. Built-in Cisco BSD-2-Clause `openh264` encoder remuxed cleanly into MP4 via `libavformat`
    /// 3. Last-resort LGPL `mpeg4` fallback with a warning if H.264 initialization fails.
    ///
    /// Sets explicit per-packet `duration = 1` in `1/fps` before rescaling to `stream_tb` so
    /// container duration matches `total_frames / fps` exactly (e.g. 80f @ 30fps == 2.667s).
    pub fn export_mp4_native(
        width: u32,
        height: u32,
        fps: u32,
        total_frames: u64,
        output_path: &Path,
        render_rgba: &mut dyn FnMut(u64) -> Vec<u8>,
    ) -> Result<EncodeReport, MediaError> {
        if total_frames == 0 {
            return Err(MediaError::EmptyTimeline);
        }
        ensure_init()?;

        let fps = fps.max(1);

        // 1. Prefer libopenh264 inside linked libavcodec when available.
        if let Some(codec) = ffmpeg::encoder::find_by_name("libopenh264") {
            let target = LibavEncodeTarget {
                codec,
                codec_name: "h264",
                encoder_used: "libopenh264",
                used_fallback: false,
                width,
                height,
                fps,
                total_frames,
            };
            if let Ok(report) = encode_via_libavcodec_target(&target, output_path, render_rgba) {
                return Ok(report);
            }
        }

        // 2. Default H.264 path: built-in Cisco BSD-2-Clause OpenH264 encoder + libavformat MP4 muxer.
        match encode_via_openh264_mp4(width, height, fps, total_frames, output_path, render_rgba) {
            Ok(report) => return Ok(report),
            Err(err) => {
                eprintln!(
                    "WARNING: H.264 openh264 encoder failed ({err}); falling back to last-resort LGPL mpeg4 encoder."
                );
            }
        }

        // 3. Last-resort LGPL fallback: mpeg4 (never GPL libx264/libx265).
        let codec = ffmpeg::encoder::find_by_name("mpeg4")
            .or_else(|| ffmpeg::encoder::find(ffmpeg::codec::Id::MPEG4))
            .ok_or(MediaError::NoCompatibleEncoder)?;
        let fallback_target = LibavEncodeTarget {
            codec,
            codec_name: "mpeg4",
            encoder_used: "mpeg4 (last-resort fallback)",
            used_fallback: true,
            width,
            height,
            fps,
            total_frames,
        };
        encode_via_libavcodec_target(&fallback_target, output_path, render_rgba)
    }

    fn encode_via_openh264_mp4(
        width: u32,
        height: u32,
        fps: u32,
        total_frames: u64,
        output_path: &Path,
        render_rgba: &mut dyn FnMut(u64) -> Vec<u8>,
    ) -> Result<EncodeReport, MediaError> {
        let bitrate = if width >= 1920 {
            6_000_000
        } else if width >= 1280 {
            3_500_000
        } else {
            1_500_000
        };
        let cfg = OpenH264Config::new()
            .bitrate(BitRate::from_bps(bitrate))
            .max_frame_rate(FrameRate::from_hz(fps as f32))
            .skip_frames(false)
            .debug(false);
        let mut encoder = OpenH264Encoder::with_api_config(OpenH264API::from_source(), cfg)
            .map_err(|e| MediaError::Ffmpeg(format!("openh264 init: {e}")))?;

        let mut scaler = ffmpeg::software::scaling::Context::get(
            ffmpeg::format::Pixel::RGBA,
            width,
            height,
            ffmpeg::format::Pixel::YUV420P,
            width,
            height,
            ffmpeg::software::scaling::Flags::BILINEAR,
        )
        .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;

        let expected_len = (width * height * 4) as usize;
        let row_bytes = (width * 4) as usize;
        let mut rgba_frame = ffmpeg::frame::Video::new(ffmpeg::format::Pixel::RGBA, width, height);
        let mut yuv_frame =
            ffmpeg::frame::Video::new(ffmpeg::format::Pixel::YUV420P, width, height);

        let unique_id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_h264 = std::env::temp_dir().join(format!(
            "cut_openh264_{}_{}.h264",
            std::process::id(),
            unique_id
        ));

        let write_result = (|| -> Result<(), MediaError> {
            let mut file = std::fs::File::create(&tmp_h264)?;
            for frame_idx in 0..total_frames {
                let rgba = render_rgba(frame_idx);
                if rgba.len() != expected_len {
                    return Err(MediaError::InvalidFrameBuffer {
                        expected: expected_len,
                        actual: rgba.len(),
                    });
                }

                let stride = rgba_frame.stride(0);
                let dst_data = rgba_frame.data_mut(0);
                for y in 0..height as usize {
                    let src_start = y * row_bytes;
                    let dst_start = y * stride;
                    dst_data[dst_start..dst_start + row_bytes]
                        .copy_from_slice(&rgba[src_start..src_start + row_bytes]);
                }

                scaler
                    .run(&rgba_frame, &mut yuv_frame)
                    .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;

                if frame_idx % 12 == 0 {
                    encoder.force_intra_frame();
                }

                let y_plane = yuv_frame.data(0);
                let u_plane = yuv_frame.data(1);
                let v_plane = yuv_frame.data(2);
                let yuv = YUVSlices::new(
                    (y_plane, u_plane, v_plane),
                    (width as usize, height as usize),
                    (
                        yuv_frame.stride(0),
                        yuv_frame.stride(1),
                        yuv_frame.stride(2),
                    ),
                );
                let bitstream = encoder
                    .encode(&yuv)
                    .map_err(|e| MediaError::Ffmpeg(format!("openh264 encode: {e}")))?;
                file.write_all(&bitstream.to_vec())?;
            }
            file.flush()?;

            // Remux Annex-B H.264 bitstream into ISO BMFF MP4 via dynamically linked libavformat,
            // stamping explicit pts/dts and per-frame duration = 1 in 1/fps time_base.
            remux_h264_annexb_to_mp4(&tmp_h264, output_path, fps, total_frames)
        })();

        let _ = std::fs::remove_file(&tmp_h264);
        write_result?;

        Ok(EncodeReport {
            codec_name: "h264".to_string(),
            encoder_used: "openh264 (BSD-2-Clause)".to_string(),
            used_fallback: false,
            width,
            height,
            fps,
            frames_encoded: total_frames,
        })
    }

    fn remux_h264_annexb_to_mp4(
        h264_path: &Path,
        output_path: &Path,
        fps: u32,
        total_frames: u64,
    ) -> Result<(), MediaError> {
        let mut ictx =
            ffmpeg::format::input(h264_path).map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
        let in_stream = ictx
            .streams()
            .best(ffmpeg::media::Type::Video)
            .ok_or(MediaError::NoVideoStream)?;
        let in_index = in_stream.index();
        let in_params = in_stream.parameters();

        let mut octx =
            ffmpeg::format::output(output_path).map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
        let encoder_tb = ffmpeg::Rational(1, fps as i32);

        let out_index = {
            let mut out_stream = octx
                .add_stream(ffmpeg::encoder::find(ffmpeg::codec::Id::H264))
                .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
            out_stream.set_parameters(in_params);
            out_stream.set_time_base(encoder_tb);
            out_stream.set_avg_frame_rate(ffmpeg::Rational(fps as i32, 1));
            out_stream.set_rate(ffmpeg::Rational(fps as i32, 1));
            out_stream.index()
        };

        octx.write_header()
            .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
        let stream_tb = octx.stream(out_index).unwrap().time_base();

        let mut frame_idx: i64 = 0;
        for (stream, mut packet) in ictx.packets() {
            if stream.index() != in_index {
                continue;
            }
            // Stamp deterministic PTS, DTS, and exact per-frame duration = 1 tick in 1/fps
            // BEFORE rescaling to MP4 stream_tb so total duration == total_frames / fps.
            packet.set_stream(out_index);
            packet.set_pts(Some(frame_idx));
            packet.set_dts(Some(frame_idx));
            packet.set_duration(1);
            packet.rescale_ts(encoder_tb, stream_tb);
            packet
                .write_interleaved(&mut octx)
                .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
            frame_idx += 1;
        }

        octx.write_trailer()
            .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;

        if frame_idx as u64 != total_frames {
            return Err(MediaError::Ffmpeg(format!(
                "Expected {total_frames} H.264 access units, muxed {frame_idx}"
            )));
        }

        Ok(())
    }

    struct LibavEncodeTarget<'a> {
        codec: ffmpeg::Codec,
        codec_name: &'a str,
        encoder_used: &'a str,
        used_fallback: bool,
        width: u32,
        height: u32,
        fps: u32,
        total_frames: u64,
    }

    fn encode_via_libavcodec_target(
        target: &LibavEncodeTarget<'_>,
        output_path: &Path,
        render_rgba: &mut dyn FnMut(u64) -> Vec<u8>,
    ) -> Result<EncodeReport, MediaError> {
        let mut octx =
            ffmpeg::format::output(output_path).map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
        let global_header = octx
            .format()
            .flags()
            .contains(ffmpeg::format::Flags::GLOBAL_HEADER);

        let encoder_tb = ffmpeg::Rational(1, target.fps as i32);
        let mut encoder_ctx = ffmpeg::codec::context::Context::new_with_codec(target.codec)
            .encoder()
            .video()
            .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
        encoder_ctx.set_width(target.width);
        encoder_ctx.set_height(target.height);
        encoder_ctx.set_format(ffmpeg::format::Pixel::YUV420P);
        encoder_ctx.set_time_base(encoder_tb);
        encoder_ctx.set_frame_rate(Some(ffmpeg::Rational(target.fps as i32, 1)));
        encoder_ctx.set_gop(12);
        encoder_ctx.set_max_b_frames(0);
        encoder_ctx.set_bit_rate(2_500_000);
        if global_header {
            encoder_ctx.set_flags(ffmpeg::codec::Flags::GLOBAL_HEADER);
        }

        let mut encoder = encoder_ctx
            .open_as(target.codec)
            .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;

        let stream_index = {
            let mut stream = octx
                .add_stream(target.codec)
                .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
            stream.set_time_base(encoder_tb);
            stream.set_avg_frame_rate(ffmpeg::Rational(target.fps as i32, 1));
            stream.set_parameters(&encoder);
            stream.index()
        };

        octx.write_header()
            .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
        let stream_tb = octx.stream(stream_index).unwrap().time_base();

        let mut scaler = ffmpeg::software::scaling::Context::get(
            ffmpeg::format::Pixel::RGBA,
            target.width,
            target.height,
            ffmpeg::format::Pixel::YUV420P,
            target.width,
            target.height,
            ffmpeg::software::scaling::Flags::BILINEAR,
        )
        .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;

        let expected_len = (target.width * target.height * 4) as usize;
        let row_bytes = (target.width * 4) as usize;
        let mut rgba_frame =
            ffmpeg::frame::Video::new(ffmpeg::format::Pixel::RGBA, target.width, target.height);
        let mut yuv_frame =
            ffmpeg::frame::Video::new(ffmpeg::format::Pixel::YUV420P, target.width, target.height);
        let mut packet = ffmpeg::Packet::empty();

        for frame_idx in 0..target.total_frames {
            let rgba = render_rgba(frame_idx);
            if rgba.len() != expected_len {
                return Err(MediaError::InvalidFrameBuffer {
                    expected: expected_len,
                    actual: rgba.len(),
                });
            }

            let stride = rgba_frame.stride(0);
            let dst_data = rgba_frame.data_mut(0);
            for y in 0..target.height as usize {
                let src_start = y * row_bytes;
                let dst_start = y * stride;
                dst_data[dst_start..dst_start + row_bytes]
                    .copy_from_slice(&rgba[src_start..src_start + row_bytes]);
            }

            scaler
                .run(&rgba_frame, &mut yuv_frame)
                .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
            yuv_frame.set_pts(Some(frame_idx as i64));

            encoder
                .send_frame(&yuv_frame)
                .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;

            while encoder.receive_packet(&mut packet).is_ok() {
                packet.set_stream(stream_index);
                packet.set_duration(1);
                packet.rescale_ts(encoder_tb, stream_tb);
                packet
                    .write_interleaved(&mut octx)
                    .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
            }
        }

        encoder
            .send_eof()
            .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
        while encoder.receive_packet(&mut packet).is_ok() {
            packet.set_stream(stream_index);
            packet.set_duration(1);
            packet.rescale_ts(encoder_tb, stream_tb);
            packet
                .write_interleaved(&mut octx)
                .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;
        }

        octx.write_trailer()
            .map_err(|e| MediaError::Ffmpeg(e.to_string()))?;

        Ok(EncodeReport {
            codec_name: target.codec_name.to_string(),
            encoder_used: target.encoder_used.to_string(),
            used_fallback: target.used_fallback,
            width: target.width,
            height: target.height,
            fps: target.fps,
            frames_encoded: target.total_frames,
        })
    }
}

#[cfg(feature = "ffmpeg-native")]
pub use native::{export_mp4_native, probe_media, VideoDecoder};

/// Builds deterministic FFmpeg CLI arguments for headless concat/trim/fade MP4 export fallback.
pub fn build_ffmpeg_args(
    timeline: &Timeline,
    output_path: &Path,
) -> Result<Vec<String>, MediaError> {
    let mut clips: Vec<_> = timeline
        .clips
        .iter()
        .filter(|c| c.track_id == "track_v1")
        .collect();
    clips.sort_by_key(|c| c.start_frame);

    if clips.is_empty() {
        return Err(MediaError::EmptyTimeline);
    }

    let fps = timeline.fps.max(1) as f64;
    let mut args: Vec<String> = vec!["-y".into()];
    let mut filter_parts: Vec<String> = Vec::new();
    let mut concat_inputs = String::new();

    for (idx, clip) in clips.iter().enumerate() {
        let asset = timeline.assets.iter().find(|a| a.id == clip.asset_id);
        let dur_sec = clip.duration_frames as f64 / fps;
        let start_sec = clip.source_in_frame as f64 / fps;

        if let Some(a) = asset {
            args.extend(["-i".into(), a.path.clone()]);
        } else {
            args.extend([
                "-f".into(),
                "lavfi".into(),
                "-i".into(),
                format!(
                    "color=c=0x181818:s={}x{}:r={}:d={:.3}",
                    timeline.width, timeline.height, timeline.fps, dur_sec
                ),
            ]);
        }

        let mut chain = format!(
            "[{idx}:v]trim=start={start_sec:.3}:duration={dur_sec:.3},setpts=PTS-STARTPTS,scale={}:{},format=yuv420p",
            timeline.width, timeline.height
        );
        if clip.transition_in.kind == TransitionKind::Fade && clip.transition_in.duration_frames > 0
        {
            let fade_d = clip.transition_in.duration_frames as f64 / fps;
            chain.push_str(&format!(",fade=t=in:st=0:d={fade_d:.3}"));
        }
        if clip.transition_out.kind == TransitionKind::Fade
            && clip.transition_out.duration_frames > 0
        {
            let fade_d = clip.transition_out.duration_frames as f64 / fps;
            let fade_st = (dur_sec - fade_d).max(0.0);
            chain.push_str(&format!(",fade=t=out:st={fade_st:.3}:d={fade_d:.3}"));
        }
        chain.push_str(&format!("[v{idx}]"));
        filter_parts.push(chain);
        concat_inputs.push_str(&format!("[v{idx}]"));
    }

    let filter_complex = format!(
        "{};{concat_inputs}concat=n={}:v=1:a=0[vout]",
        filter_parts.join(";"),
        clips.len()
    );

    args.extend([
        "-filter_complex".into(),
        filter_complex,
        "-map".into(),
        "[vout]".into(),
        "-c:v".into(),
        "mpeg4".into(),
        "-q:v".into(),
        "4".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-movflags".into(),
        "+faststart".into(),
        output_path.to_string_lossy().into_owned(),
    ]);

    Ok(args)
}

/// Builds a deterministic headless concat/trim/fade filter_complex and exports an MP4 via CLI fallback.
pub fn export_mp4_headless(timeline: &Timeline, output_path: &Path) -> Result<(), MediaError> {
    let args = build_ffmpeg_args(timeline, output_path)?;
    let out = ProcessCommand::new("ffmpeg").args(&args).output()?;
    if !out.status.success() {
        return Err(MediaError::EncodeFailed(
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    Ok(())
}

/// Export an `AudioBuffer` to a standalone audio file:
/// - `Wav16`, `Wav24`, `Wav32f`: pure-Rust WAV writer (`cut-audio::wav`).
/// - `Flac`, `Aac`, `Opus`, `Mp3`: lossless float WAV handoff to dynamically linked LGPL/BSD FFmpeg encoders
///   (`flac`, `aac`, `libopus`, `libmp3lame` — zero GPL encoders).
///
/// Honors `spec.sample_rate`, `spec.channel_layout`, and optional EBU R128 `spec.target_lufs`
/// loudness normalization with `-1.0 dBTP` true-peak safety limiting.
pub fn export_audio_file(
    buf: &AudioBuffer,
    spec: &AudioExportSpec,
) -> Result<AudioExportReport, MediaError> {
    let mut prepared = buf.to_layout(spec.channel_layout);
    let target_rate = if spec.format == AudioExportFormat::Opus {
        // Opus standardizes on 48 kHz (also supports 8/12/16/24 kHz).
        match spec.sample_rate {
            8_000 | 12_000 | 16_000 | 24_000 | 48_000 => spec.sample_rate,
            _ => INTERNAL_SAMPLE_RATE,
        }
    } else {
        spec.sample_rate.max(8_000)
    };
    if prepared.sample_rate != target_rate {
        prepared = resample_to_rate(&prepared, target_rate)?;
    }

    if let Some(target_lufs) = spec.target_lufs {
        let initial = measure_loudness(&prepared);
        if initial.integrated_lufs > -100.0 {
            let gain_db = (target_lufs - initial.integrated_lufs).clamp(-48.0, 48.0);
            prepared.apply_gain_db(gain_db);
            apply_limiter(&mut prepared, -1.0, 50.0);
        }
    }

    let loudness = measure_loudness(&prepared);
    let hash = format!("0x{:016x}", pcm_hash(&prepared));
    let out_path = Path::new(&spec.output_path);
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }

    let bitrate = format!("{}k", spec.bitrate_kbps.unwrap_or(192).clamp(32, 512));
    let codec_name = match spec.format {
        AudioExportFormat::Wav16 => {
            write_wav_file(out_path, &prepared, AudioExportFormat::Wav16)?;
            "pcm_s16le"
        }
        AudioExportFormat::Wav24 => {
            write_wav_file(out_path, &prepared, AudioExportFormat::Wav24)?;
            "pcm_s24le"
        }
        AudioExportFormat::Wav32f => {
            write_wav_file(out_path, &prepared, AudioExportFormat::Wav32f)?;
            "pcm_f32le"
        }
        AudioExportFormat::Flac
        | AudioExportFormat::Aac
        | AudioExportFormat::Opus
        | AudioExportFormat::Mp3 => {
            let seq = MEDIA_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp_wav = std::env::temp_dir().join(format!(
                "cut_audio_export_{}_{}.wav",
                std::process::id(),
                seq
            ));
            write_wav_file(&tmp_wav, &prepared, AudioExportFormat::Wav32f)?;
            let (codec_label, codec_args): (&str, Vec<String>) = match spec.format {
                AudioExportFormat::Flac => ("flac", vec!["-c:a".into(), "flac".into()]),
                AudioExportFormat::Aac => (
                    "aac",
                    vec!["-c:a".into(), "aac".into(), "-b:a".into(), bitrate.clone()],
                ),
                AudioExportFormat::Opus => (
                    "opus",
                    vec![
                        "-c:a".into(),
                        "libopus".into(),
                        "-b:a".into(),
                        bitrate.clone(),
                    ],
                ),
                AudioExportFormat::Mp3 => (
                    "mp3",
                    vec![
                        "-c:a".into(),
                        "libmp3lame".into(),
                        "-b:a".into(),
                        bitrate.clone(),
                    ],
                ),
                _ => unreachable!(),
            };
            let output = ProcessCommand::new("ffmpeg")
                .args(["-nostdin", "-y", "-loglevel", "error", "-i"])
                .arg(&tmp_wav)
                .args(&codec_args)
                .arg(out_path)
                .output();
            let _ = std::fs::remove_file(&tmp_wav);
            let output = output?;
            if !output.status.success() {
                return Err(MediaError::EncodeFailed(
                    output.status.code().unwrap_or(-1),
                    String::from_utf8_lossy(&output.stderr).into_owned(),
                ));
            }
            codec_label
        }
    };

    Ok(AudioExportReport {
        format: spec.format,
        codec_name: codec_name.to_string(),
        sample_rate: prepared.sample_rate,
        channels: prepared.num_channels(),
        duration_secs: prepared.duration_secs(),
        integrated_lufs: loudness.integrated_lufs,
        true_peak_dbtp: loudness.true_peak_dbtp,
        pcm_hash: hash,
    })
}

/// Encodes H.264 video (BSD-2-Clause OpenH264 / `libopenh264` via `export_mp4_native`) and muxes
/// a deterministic 48 kHz AAC or Opus audio stream into MP4, MOV, or MKV with exact A/V duration.
#[cfg(feature = "ffmpeg-native")]
pub fn export_mp4_with_audio_native(
    spec: &AvExportSpec<'_>,
    audio: &AudioBuffer,
    render_rgba: &mut dyn FnMut(u64) -> Vec<u8>,
) -> Result<AvEncodeReport, MediaError> {
    if spec.total_frames == 0 {
        return Err(MediaError::EmptyTimeline);
    }
    let fps = spec.fps.max(1);
    let seq = MEDIA_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_video =
        std::env::temp_dir().join(format!("cut_av_video_{}_{}.mp4", std::process::id(), seq));
    let tmp_audio =
        std::env::temp_dir().join(format!("cut_av_audio_{}_{}.wav", std::process::id(), seq));

    let res = (|| -> Result<AvEncodeReport, MediaError> {
        let video_report = export_mp4_native(
            spec.width,
            spec.height,
            fps,
            spec.total_frames,
            &tmp_video,
            render_rgba,
        )?;

        // Resample audio to 48 kHz and match exact video duration in samples.
        let mut prepared = if audio.sample_rate != INTERNAL_SAMPLE_RATE {
            resample_to_rate(audio, INTERNAL_SAMPLE_RATE)?
        } else {
            audio.clone()
        };
        let target_samples = ((spec.total_frames as f64) * f64::from(INTERNAL_SAMPLE_RATE)
            / f64::from(fps))
        .round()
        .max(1.0) as usize;
        for ch in &mut prepared.channels {
            ch.resize(target_samples, 0.0);
        }

        let loudness = measure_loudness(&prepared);
        let hash = format!("0x{:016x}", pcm_hash(&prepared));
        write_wav_file(&tmp_audio, &prepared, AudioExportFormat::Wav32f)?;

        if let Some(parent) = spec.output_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }

        let ext = spec
            .output_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("mp4")
            .to_ascii_lowercase();
        let bitrate = format!("{}k", spec.audio_bitrate_kbps.clamp(64, 512));
        let (codec_label, encoder_name) = match spec.audio_codec {
            AudioMuxCodec::Aac => ("aac", "aac"),
            AudioMuxCodec::Opus => ("opus", "libopus"),
        };

        let mut cmd = ProcessCommand::new("ffmpeg");
        cmd.args(["-nostdin", "-y", "-loglevel", "error", "-i"])
            .arg(&tmp_video)
            .arg("-i")
            .arg(&tmp_audio)
            .args([
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c:v",
                "copy",
                "-c:a",
                encoder_name,
                "-ar",
                "48000",
                "-b:a",
                &bitrate,
            ]);
        if ext == "mp4" || ext == "mov" || ext == "m4v" {
            cmd.args(["-movflags", "+faststart"]);
        }
        cmd.arg(spec.output_path);

        let out = cmd.output()?;
        if !out.status.success() {
            return Err(MediaError::EncodeFailed(
                out.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&out.stderr).into_owned(),
            ));
        }

        Ok(AvEncodeReport {
            video: video_report,
            audio_codec: codec_label.to_string(),
            audio_sample_rate: INTERNAL_SAMPLE_RATE,
            audio_channels: prepared.num_channels(),
            audio_integrated_lufs: loudness.integrated_lufs,
            audio_true_peak_dbtp: loudness.true_peak_dbtp,
            audio_pcm_hash: hash,
        })
    })();

    let _ = std::fs::remove_file(&tmp_video);
    let _ = std::fs::remove_file(&tmp_audio);
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use cut_core::{Command, CommandBus};

    #[test]
    fn empty_timeline_returns_error() {
        let tl = Timeline::new("empty", 30, 320, 180);
        let err = build_ffmpeg_args(&tl, Path::new("/tmp/out.mp4")).unwrap_err();
        assert!(matches!(err, MediaError::EmptyTimeline));
    }

    #[test]
    fn filter_chain_applies_fade_in_out() {
        let mut bus = CommandBus::new(Timeline::new("fade_test", 30, 320, 180));
        bus.execute_batch(
            &[
                Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "a".into(),
                    name: None,
                    start_frame: 0,
                    duration_frames: 30,
                },
                Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "b".into(),
                    name: None,
                    start_frame: 30,
                    duration_frames: 30,
                },
                Command::SetTransition {
                    clip_id: "clip_1".into(),
                    edge: "in".into(),
                    kind: TransitionKind::Fade,
                    duration_frames: 10,
                },
                Command::SetTransition {
                    clip_id: "clip_2".into(),
                    edge: "out".into(),
                    kind: TransitionKind::Fade,
                    duration_frames: 10,
                },
            ],
            false,
        )
        .unwrap();

        let args = build_ffmpeg_args(&bus.timeline, Path::new("/tmp/fade.mp4")).unwrap();
        let fc_idx = args.iter().position(|a| a == "-filter_complex").unwrap();
        let fc = &args[fc_idx + 1];
        assert!(fc.contains("fade=t=in"));
        assert!(fc.contains("fade=t=out"));
        assert!(fc.contains("concat=n=2:v=1:a=0[vout]"));
    }

    #[test]
    fn bounded_frame_cache_evicts_lru() {
        let mut cache = BoundedFrameCache::new(2);
        let make = |idx: u64| DecodedFrame {
            frame_index: idx,
            width: 4,
            height: 4,
            rgba: vec![idx as u8; 64],
        };
        cache.insert(make(0));
        cache.insert(make(1));
        assert!(cache.get(0).is_some());
        cache.insert(make(2));
        assert!(cache.get(1).is_none());
        assert!(cache.get(0).is_some());
        assert!(cache.get(2).is_some());
        let stats = cache.stats();
        assert_eq!(stats.cached_frames, 2);
        assert_eq!(stats.evictions, 1);
        assert_eq!(stats.hits, 3);
        assert_eq!(stats.misses, 1);
    }

    #[cfg(feature = "ffmpeg-native")]
    #[test]
    fn native_ffmpeg_h264_export_exact_duration_and_keyframe_index() {
        let width = 160u32;
        let height = 90u32;
        let fps = 30u32;
        let total_frames = 80u64;
        let out_path =
            std::env::temp_dir().join(format!("cut_m2c_h264_dur_{}.mp4", std::process::id()));

        let report = export_mp4_native(width, height, fps, total_frames, &out_path, &mut |f| {
            let r = ((f * 3).min(240)) as u8;
            let g = (240u64.saturating_sub(f * 3)) as u8;
            let b = (((f * 7) % 200) + 30) as u8;
            let mut rgba = vec![0u8; (width * height * 4) as usize];
            for px in rgba.as_chunks_mut::<4>().0 {
                px[0] = r;
                px[1] = g;
                px[2] = b;
                px[3] = 255;
            }
            rgba
        })
        .expect("native H.264 MP4 encode should succeed");

        assert_eq!(report.codec_name, "h264");
        assert!(!report.used_fallback);
        assert_eq!(report.frames_encoded, total_frames);

        // Verify keyframe index (GOP=12 -> keyframes at 0, 12, 24, 36, 48, 60, 72).
        let probe = probe_media(&out_path).expect("probe_media should succeed");
        assert_eq!(probe.codec_name, "h264");
        assert_eq!(probe.frame_count, total_frames);
        let kf_indices: Vec<u64> = probe.keyframes.iter().map(|k| k.frame_index).collect();
        assert_eq!(kf_indices, vec![0, 12, 24, 36, 48, 60, 72]);

        // Verify ffprobe sees exact duration 2.667s (80 / 30 = 2.666667s) and codec_name=h264.
        let ffprobe = ProcessCommand::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=codec_name,nb_frames:format=duration",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(&out_path)
            .output()
            .expect("invoke ffprobe");
        assert!(ffprobe.status.success());
        let stdout = String::from_utf8_lossy(&ffprobe.stdout);
        assert!(
            stdout.contains("codec_name=h264"),
            "Expected h264 in ffprobe:\n{stdout}"
        );
        assert!(
            stdout.contains("nb_frames=80"),
            "Expected nb_frames=80 in ffprobe:\n{stdout}"
        );
        let dur_line = stdout
            .lines()
            .find(|l| l.starts_with("duration="))
            .expect("duration line in ffprobe");
        let dur_sec: f64 = dur_line
            .trim_start_matches("duration=")
            .parse()
            .expect("parse duration");
        assert!(
            (dur_sec - (80.0 / 30.0)).abs() < 0.002,
            "Duration mismatch: got {dur_sec:.6}s, expected {:.6}s",
            80.0 / 30.0
        );

        let _ = std::fs::remove_file(&out_path);
    }

    #[cfg(feature = "ffmpeg-native")]
    #[test]
    fn video_decoder_matches_ffmpeg_cli_reference_frames() {
        let width = 160u32;
        let height = 90u32;
        let fps = 30u32;
        let total_frames = 36u64;
        let out_path = std::env::temp_dir().join(format!(
            "cut_m2c_decode_accuracy_{}.mp4",
            std::process::id()
        ));

        export_mp4_native(width, height, fps, total_frames, &out_path, &mut |f| {
            let mut rgba = vec![0u8; (width * height * 4) as usize];
            let bar_x = ((f * 4) % u64::from(width.saturating_sub(24))) as u32;
            let bg_r = (30 + (f * 5).min(190)) as u8;
            let bg_g = (220u64.saturating_sub(f * 5)) as u8;
            let bg_b = (60 + ((f * 11) % 140)) as u8;
            for y in 0..height {
                for x in 0..width {
                    let idx = ((y * width + x) * 4) as usize;
                    if x >= bar_x && x < bar_x + 24 {
                        rgba[idx] = 245;
                        rgba[idx + 1] = 235;
                        rgba[idx + 2] = 40;
                    } else {
                        rgba[idx] = bg_r;
                        rgba[idx + 1] = bg_g;
                        rgba[idx + 2] = bg_b;
                    }
                    rgba[idx + 3] = 255;
                }
            }
            rgba
        })
        .expect("encode accuracy test clip");

        let mut decoder = VideoDecoder::open(&out_path, 2).expect("open VideoDecoder");
        let kf_indices: Vec<u64> = decoder
            .probe()
            .keyframes
            .iter()
            .map(|k| k.frame_index)
            .collect();
        assert_eq!(kf_indices, vec![0, 12, 24]);

        // Test keyframe (0, 12), keyframe+1 (1, 13), mid-GOP (18), and last frame (35).
        let test_frames = [0u64, 1, 12, 13, 18, 35];
        let expected_bytes = (width * height * 4) as usize;

        for &n in &test_frames {
            let actual = decoder.decode_frame(n).expect("VideoDecoder::decode_frame");
            assert_eq!((actual.width, actual.height), (width, height));
            assert_eq!(actual.rgba.len(), expected_bytes);

            let ref_out = ProcessCommand::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(&out_path)
                .args([
                    "-vf",
                    &format!("select=eq(n\\,{n})"),
                    "-vsync",
                    "0",
                    "-vframes",
                    "1",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgba",
                    "-",
                ])
                .output()
                .expect("run ffmpeg CLI reference decode");
            assert!(
                ref_out.status.success(),
                "ffmpeg CLI decode failed for frame {n}: {}",
                String::from_utf8_lossy(&ref_out.stderr)
            );
            assert_eq!(ref_out.stdout.len(), expected_bytes);

            let mut max_diff: u8 = 0;
            let mut sum_diff: u64 = 0;
            for (&a, &b) in actual.rgba.iter().zip(ref_out.stdout.iter()) {
                let d = a.abs_diff(b);
                if d > max_diff {
                    max_diff = d;
                }
                sum_diff += u64::from(d);
            }
            let mean_diff = sum_diff as f64 / expected_bytes as f64;
            assert!(
                max_diff <= 4 && mean_diff <= 1.0,
                "Frame {n} mismatch vs ffmpeg CLI reference: max_diff={max_diff}, mean_diff={mean_diff:.4}"
            );
        }

        // Verify out-of-range error and cache LRU eviction.
        assert!(matches!(
            decoder.decode_frame(999).unwrap_err(),
            MediaError::FrameOutOfRange { .. }
        ));
        assert!(decoder.cache_stats().evictions >= 1);

        let _ = std::fs::remove_file(&out_path);
    }

    #[test]
    fn audio_only_export_wav_flac_aac_opus_mp3_and_loudness_norm() {
        let sr = INTERNAL_SAMPLE_RATE;
        // Generate -23 LUFS reference 1 kHz stereo sine (1.5 s)
        let amp = 10.0f64.powf(-23.0 / 20.0) as f32;
        let buf = AudioBuffer::sine(
            1000.0,
            sr,
            cut_core::AudioChannelLayout::Stereo,
            (sr as f64 * 1.5) as usize,
            amp,
        );
        let pid = std::process::id();

        let cases = [
            (AudioExportFormat::Wav16, "wav", "pcm_s16le", Some(-14.0)),
            (AudioExportFormat::Wav24, "wav", "pcm_s24le", None),
            (AudioExportFormat::Wav32f, "wav", "pcm_f32le", None),
            (AudioExportFormat::Flac, "flac", "flac", None),
            (AudioExportFormat::Aac, "m4a", "aac", None),
            (AudioExportFormat::Opus, "opus", "opus", None),
            (AudioExportFormat::Mp3, "mp3", "mp3", None),
        ];

        for (idx, (fmt, ext, expected_codec, target_lufs)) in cases.iter().enumerate() {
            let path = std::env::temp_dir().join(format!("cut_m4_aexp_{pid}_{idx}.{ext}"));
            let spec = AudioExportSpec {
                id: format!("aexp_{idx}"),
                output_path: path.to_string_lossy().into_owned(),
                format: *fmt,
                sample_rate: INTERNAL_SAMPLE_RATE,
                channel_layout: cut_core::AudioChannelLayout::Stereo,
                bitrate_kbps: Some(192),
                target_lufs: *target_lufs,
            };
            let rep = export_audio_file(&buf, &spec)
                .unwrap_or_else(|e| panic!("export_audio_file({fmt:?}) failed: {e}"));
            assert_eq!(rep.codec_name, *expected_codec);
            assert_eq!(rep.sample_rate, INTERNAL_SAMPLE_RATE);
            assert!(path.exists(), "exported audio file missing for {fmt:?}");
            if let Some(target) = target_lufs {
                assert!(
                    (rep.integrated_lufs - target).abs() <= 0.3,
                    "Normalized {fmt:?} expected {target} LUFS ±0.3, got {:.2}",
                    rep.integrated_lufs
                );
            }
            // Verify symphonia decodes the exported file back cleanly
            let decoded = cut_audio::decode::AudioDecoder::decode_file_to_48k(&path)
                .unwrap_or_else(|e| panic!("symphonia decode of exported {fmt:?} failed: {e}"));
            assert!(
                (decoded.duration_secs() - 1.5).abs() < 0.1,
                "{fmt:?} roundtrip duration {:.3}s",
                decoded.duration_secs()
            );
            let _ = std::fs::remove_file(&path);
        }
    }

    #[cfg(feature = "ffmpeg-native")]
    #[test]
    fn native_av_export_muxes_h264_and_aac_with_exact_duration() {
        let width = 160u32;
        let height = 90u32;
        let fps = 30u32;
        let total_frames = 60u64; // exactly 2.000 s
        let pid = std::process::id();

        let audio = AudioBuffer::sine(
            440.0,
            INTERNAL_SAMPLE_RATE,
            cut_core::AudioChannelLayout::Stereo,
            (INTERNAL_SAMPLE_RATE * 2) as usize,
            0.25,
        );

        for (ext, codec, expected_a_codec) in [
            ("mp4", AudioMuxCodec::Aac, "aac"),
            ("mkv", AudioMuxCodec::Opus, "opus"),
        ] {
            let out_path = std::env::temp_dir().join(format!("cut_m4_av_{pid}.{ext}"));
            let spec = AvExportSpec {
                width,
                height,
                fps,
                total_frames,
                audio_codec: codec,
                audio_bitrate_kbps: 192,
                output_path: &out_path,
            };
            let report = export_mp4_with_audio_native(&spec, &audio, &mut |f| {
                let mut rgba = vec![0u8; (width * height * 4) as usize];
                let r = ((f * 4) % 255) as u8;
                for px in rgba.as_chunks_mut::<4>().0 {
                    px[0] = r;
                    px[1] = 120;
                    px[2] = 200;
                    px[3] = 255;
                }
                rgba
            })
            .unwrap_or_else(|e| panic!("AV export .{ext} failed: {e}"));

            assert_eq!(report.video.codec_name, "h264");
            assert_eq!(report.audio_codec, expected_a_codec);
            assert_eq!(report.audio_sample_rate, 48_000);

            let ffprobe = ProcessCommand::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "stream=codec_type,codec_name,sample_rate,channels,duration:format=duration",
                    "-of",
                    "default=noprint_wrappers=1",
                ])
                .arg(&out_path)
                .output()
                .expect("run ffprobe");
            assert!(ffprobe.status.success());
            let stdout = String::from_utf8_lossy(&ffprobe.stdout);
            assert!(
                stdout.contains("codec_type=video") && stdout.contains("codec_name=h264"),
                ".{ext} missing h264 video stream:\n{stdout}"
            );
            assert!(
                stdout.contains("codec_type=audio")
                    && stdout.contains(&format!("codec_name={expected_a_codec}"))
                    && stdout.contains("sample_rate=48000"),
                ".{ext} missing 48kHz {expected_a_codec} audio stream:\n{stdout}"
            );
            let fmt_dur: f64 = stdout
                .lines()
                .rev()
                .find(|l| l.starts_with("duration="))
                .expect("format duration")
                .trim_start_matches("duration=")
                .parse()
                .expect("parse duration");
            assert!(
                (fmt_dur - 2.0).abs() < 0.05,
                ".{ext} duration expected ~2.0s, got {fmt_dur:.4}s\n{stdout}"
            );
            let _ = std::fs::remove_file(&out_path);
        }
    }
}
