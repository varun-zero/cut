//! Deterministic parallel streaming render pipeline with zero temporary files.
//!
//! Parallel worker threads evaluate/render RGBA8 frames out-of-order across bounded chunks
//! while an ordered consumer feeds either pure-Rust encoders (PNG/TIFF/EXR sequences, GIF,
//! APNG, WAV) or FFmpeg `pipe:0` (rawvideo RGBA for video-only, or single-pass EBML Matroska
//! with uncompressed BGRA + PCM16 audio + chapters for A/V).

use crate::cache::{compute_chunk_cache_key, compute_frame_cache_key, sha256_hex, RenderCache};
use crate::formats::{
    encode_apng_animation, encode_exr_rgba, encode_gif_animation, encode_png_rgba,
    encode_tiff_rgba, parse_bitrate_bps, scale_rgba_bilinear, ChapterMarker, ExportPreset,
    FrameRangeSpec, HdrMetadataSpec, HwAccelMode, StillImageFormat, VideoExportCodec,
};
use crate::{AudioMuxCodec, MediaError};
use cut_audio::decode::resample_to_rate;
use cut_audio::wav::write_wav_file;
use cut_audio::{AudioBuffer, INTERNAL_SAMPLE_RATE};
use cut_core::{AudioChannelLayout, AudioExportFormat};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// Full configuration for deterministic parallel streaming render and encoding.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamEncodeConfig {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub total_frames: u64,
    pub frame_range: Option<FrameRangeSpec>,
    pub every_nth_frame: u64,
    pub scale: f64,
    pub codec: VideoExportCodec,
    pub pixel_format: Option<String>,
    pub crf: Option<u8>,
    pub bitrate: Option<String>,
    pub two_pass: bool,
    pub concurrency: usize,
    pub transparent: bool,
    pub hwaccel: HwAccelMode,
    pub preset: Option<ExportPreset>,
    pub hdr_metadata: Option<HdrMetadataSpec>,
    pub chapters: Vec<ChapterMarker>,
    pub audio_codec: String,
    pub audio_bitrate_kbps: u32,
    pub muted: bool,
    /// Stable content fingerprint for the scene/composition/props so cache keys are content-addressed.
    pub scene_fingerprint: String,
}

impl StreamEncodeConfig {
    /// Creates a sensible default streaming encode configuration.
    #[must_use]
    pub fn new(
        width: u32,
        height: u32,
        fps: u32,
        total_frames: u64,
        codec: VideoExportCodec,
    ) -> Self {
        Self {
            width,
            height,
            fps: fps.max(1),
            total_frames,
            frame_range: None,
            every_nth_frame: 1,
            scale: 1.0,
            codec,
            pixel_format: None,
            crf: None,
            bitrate: None,
            two_pass: false,
            concurrency: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4),
            transparent: false,
            hwaccel: HwAccelMode::None,
            preset: None,
            hdr_metadata: None,
            chapters: Vec::new(),
            audio_codec: "aac".to_string(),
            audio_bitrate_kbps: 192,
            muted: false,
            scene_fingerprint: "default".to_string(),
        }
    }

    /// Applies a platform delivery preset (`youtube`, `shorts`, `4k`, `prores`, `web-alpha`).
    pub fn apply_preset(&mut self, preset: ExportPreset) {
        self.preset = Some(preset);
        if let Some((w, h)) = preset.target_dimensions() {
            self.width = w;
            self.height = h;
        }
        self.codec = preset.default_codec();
        if self.bitrate.is_none() {
            self.bitrate = Some(preset.default_bitrate().to_string());
        }
        if self.pixel_format.is_none() {
            self.pixel_format = Some(preset.default_pixel_format().to_string());
        }
        if preset == ExportPreset::WebAlpha {
            self.transparent = true;
        }
    }

    /// Computes final output dimensions after applying `scale`, rounded to even dimensions when
    /// required by YUV subsampled video codecs.
    #[must_use]
    pub fn output_dimensions(&self) -> (u32, u32) {
        let s = if self.scale.is_finite() && self.scale > 0.0 {
            self.scale.clamp(0.05, 8.0)
        } else {
            1.0
        };
        let mut w = ((f64::from(self.width.max(2)) * s).round() as u32).max(2);
        let mut h = ((f64::from(self.height.max(2)) * s).round() as u32).max(2);
        if !self.codec.is_image_sequence()
            && !matches!(self.codec, VideoExportCodec::Gif | VideoExportCodec::Apng)
        {
            w = (w / 2).max(1) * 2;
            h = (h / 2).max(1) * 2;
        }
        (w, h)
    }

    /// Resolves the ordered list of frame indices to render.
    pub fn resolved_frames(&self) -> Result<Vec<u64>, MediaError> {
        if self.total_frames == 0 {
            return Err(MediaError::EmptyTimeline);
        }
        let range = self.frame_range.unwrap_or(FrameRangeSpec {
            start_frame: 0,
            end_frame: self.total_frames - 1,
        });
        if range.end_frame >= self.total_frames {
            return Err(MediaError::FrameOutOfRange {
                frame: range.end_frame,
                total: self.total_frames,
            });
        }
        let frames = range.frames_with_stride(self.every_nth_frame.max(1));
        if frames.is_empty() {
            return Err(MediaError::EmptyTimeline);
        }
        Ok(frames)
    }

    /// Resolves the pixel format string to pass to FFmpeg for this codec/transparency setting.
    #[must_use]
    pub fn resolved_pixel_format(&self) -> String {
        if let Some(ref pf) = self.pixel_format {
            return pf.clone();
        }
        match self.codec {
            VideoExportCodec::Vp9 if self.transparent => "yuva420p".into(),
            VideoExportCodec::ProRes4444 => "yuva444p10le".into(),
            VideoExportCodec::ProRes422 => "yuv422p10le".into(),
            VideoExportCodec::DnxHr => "yuv422p".into(),
            VideoExportCodec::H265 | VideoExportCodec::Av1 if self.hdr_metadata.is_some() => {
                "yuv420p10le".into()
            }
            VideoExportCodec::Webp if self.transparent => "yuva420p".into(),
            _ => "yuv420p".into(),
        }
    }
}

/// Real-time render progress snapshot reported to CLI, SDK, and HTTP SSE/WebSocket clients.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StreamProgress {
    pub completed_frames: u64,
    pub total_frames: u64,
    pub current_frame: u64,
    pub progress_ratio: f64,
}

/// Summary report returned after a streaming render finishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamEncodeReport {
    pub output_paths: Vec<PathBuf>,
    pub frames_rendered: u64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub codec: String,
    pub encoder_used: String,
    pub frame_hashes: Vec<String>,
    pub chunk_hash: String,
    pub output_sha256: String,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub duration_ms: u64,
}

/// Returns candidate LGPL/BSD FFmpeg video encoder names (never GPL `libx264` or `libx265`).
#[must_use]
pub fn candidate_video_encoders(codec: VideoExportCodec, hwaccel: HwAccelMode) -> Vec<&'static str> {
    let mut list = Vec::new();
    match (codec, hwaccel) {
        (VideoExportCodec::H264, HwAccelMode::VideoToolbox) => list.push("h264_videotoolbox"),
        (VideoExportCodec::H264, HwAccelMode::Nvenc) => list.push("h264_nvenc"),
        (VideoExportCodec::H264, HwAccelMode::Vaapi) => list.push("h264_vaapi"),
        (VideoExportCodec::H264, HwAccelMode::Qsv) => list.push("h264_qsv"),
        (VideoExportCodec::H264, HwAccelMode::Amf) => list.push("h264_amf"),
        (VideoExportCodec::H265, HwAccelMode::VideoToolbox) => list.push("hevc_videotoolbox"),
        (VideoExportCodec::H265, HwAccelMode::Nvenc) => list.push("hevc_nvenc"),
        (VideoExportCodec::H265, HwAccelMode::Vaapi) => list.push("hevc_vaapi"),
        (VideoExportCodec::H265, HwAccelMode::Qsv) => list.push("hevc_qsv"),
        (VideoExportCodec::H265, HwAccelMode::Amf) => list.push("hevc_amf"),
        (VideoExportCodec::Av1, HwAccelMode::Nvenc) => list.push("av1_nvenc"),
        (VideoExportCodec::Av1, HwAccelMode::Qsv) => list.push("av1_qsv"),
        (VideoExportCodec::Av1, HwAccelMode::Vaapi) => list.push("av1_vaapi"),
        _ => {}
    }
    match codec {
        VideoExportCodec::H264 => {
            list.push("libopenh264");
            list.push("mpeg4");
        }
        VideoExportCodec::H265 => {
            list.push("libkvazaar");
            list.push("mpeg4");
        }
        VideoExportCodec::Av1 => {
            list.push("libsvtav1");
            list.push("libaom-av1");
        }
        VideoExportCodec::Vp9 => {
            list.push("libvpx-vp9");
        }
        VideoExportCodec::ProRes422 | VideoExportCodec::ProRes4444 => {
            list.push("prores_ks");
        }
        VideoExportCodec::DnxHr => {
            list.push("dnxhd");
        }
        VideoExportCodec::Webp => {
            list.push("libwebp_anim");
            list.push("libwebp");
        }
        _ => {}
    }
    list
}

/// Builds deterministic FFmpeg CLI arguments for zero-temp-file `pipe:0` streaming encoding.
///
/// - When `use_mkv_av_pipe` is `false`, reads raw RGBA frames from `pipe:0` (`-f rawvideo`).
/// - When `use_mkv_av_pipe` is `true`, reads a single-pass uncompressed Matroska stream carrying
///   BGRA video + PCM16 audio + optional chapters from `pipe:0` (`-f matroska`).
pub fn build_streaming_ffmpeg_args(
    config: &StreamEncodeConfig,
    encoder_name: &str,
    output_path: &Path,
    use_mkv_av_pipe: bool,
    pass: Option<(u8, &Path)>,
) -> Result<Vec<String>, MediaError> {
    let (out_w, out_h) = config.output_dimensions();
    let eff_fps = (config.fps.max(1) / (config.every_nth_frame.max(1) as u32)).max(1);
    let mut args: Vec<String> = vec![
        "-nostdin".into(),
        "-y".into(),
        "-loglevel".into(),
        "error".into(),
    ];

    if use_mkv_av_pipe {
        args.extend(["-f".into(), "matroska".into(), "-i".into(), "pipe:0".into()]);
    } else {
        args.extend([
            "-f".into(),
            "rawvideo".into(),
            "-pix_fmt".into(),
            "rgba".into(),
            "-s".into(),
            format!("{out_w}x{out_h}"),
            "-r".into(),
            eff_fps.to_string(),
            "-i".into(),
            "pipe:0".into(),
        ]);
    }

    args.extend(["-c:v".into(), encoder_name.to_string()]);

    match config.codec {
        VideoExportCodec::ProRes422 => {
            args.extend(["-profile:v".into(), "2".into()]);
        }
        VideoExportCodec::ProRes4444 => {
            args.extend(["-profile:v".into(), "4".into()]);
        }
        VideoExportCodec::DnxHr => {
            args.extend(["-profile:v".into(), "dnxhr_hq".into()]);
        }
        VideoExportCodec::Vp9 => {
            if config.bitrate.is_none() {
                let crf = config.crf.unwrap_or(30);
                args.extend([
                    "-b:v".into(),
                    "0".into(),
                    "-crf".into(),
                    crf.to_string(),
                ]);
            }
            if config.transparent {
                args.extend(["-auto-alt-ref".into(), "0".into()]);
            }
        }
        VideoExportCodec::Av1 => {
            if let Some(crf) = config.crf {
                args.extend(["-crf".into(), crf.to_string()]);
            }
        }
        VideoExportCodec::Webp => {
            args.extend(["-loop".into(), "0".into()]);
        }
        _ => {}
    }

    if let Some(ref br) = config.bitrate {
        let bps = parse_bitrate_bps(br)?;
        args.extend(["-b:v".into(), bps.to_string()]);
    } else if let Some(crf) = config.crf {
        if !matches!(config.codec, VideoExportCodec::Vp9 | VideoExportCodec::Av1)
            && encoder_name != "libopenh264"
            && encoder_name != "mpeg4"
        {
            args.extend(["-crf".into(), crf.to_string()]);
        } else if encoder_name == "mpeg4" {
            let q = ((u32::from(crf) * 31) / 51).clamp(2, 31);
            args.extend(["-q:v".into(), q.to_string()]);
        }
    } else if encoder_name == "mpeg4" {
        args.extend(["-q:v".into(), "4".into()]);
    }

    let pix_fmt = config.resolved_pixel_format();
    args.extend(["-pix_fmt".into(), pix_fmt]);

    if let Some(ref hdr) = config.hdr_metadata {
        args.extend(hdr.ffmpeg_args());
    }

    if let Some((pass_num, pass_log)) = pass {
        args.extend([
            "-pass".into(),
            pass_num.to_string(),
            "-passlogfile".into(),
            pass_log.to_string_lossy().into_owned(),
        ]);
        if pass_num == 1 {
            args.extend(["-an".into(), "-f".into(), "null".into(), "-".into()]);
            return Ok(args);
        }
    }

    if use_mkv_av_pipe && !config.muted {
        let audio_enc = match config.audio_codec.to_ascii_lowercase().as_str() {
            "opus" => "libopus",
            "flac" => "flac",
            "mp3" => "libmp3lame",
            _ => "aac",
        };
        let ab = format!("{}k", config.audio_bitrate_kbps.clamp(64, 512));
        args.extend([
            "-c:a".into(),
            audio_enc.into(),
            "-ar".into(),
            "48000".into(),
            "-b:a".into(),
            ab,
        ]);
    } else {
        args.push("-an".into());
    }

    if matches!(
        config.codec,
        VideoExportCodec::H264 | VideoExportCodec::H265 | VideoExportCodec::Av1
    ) {
        let ext = output_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("mp4")
            .to_ascii_lowercase();
        if ext == "mp4" || ext == "mov" || ext == "m4v" {
            args.extend(["-movflags".into(), "+faststart".into()]);
        }
    }

    args.push(output_path.to_string_lossy().into_owned());
    Ok(args)
}

/// Encodes a single RGBA8 still frame into `PNG`, `TIFF`, `EXR`, `JPEG`, or `WebP`.
///
/// `PNG`, `TIFF`, and `EXR` are written in pure Rust with zero external dependencies.
/// `JPEG` and `WebP` stream directly into `ffmpeg -f rawvideo -i pipe:0` with zero temp files.
pub fn encode_still_rgba(
    format: StillImageFormat,
    width: u32,
    height: u32,
    rgba: &[u8],
    output_path: &Path,
) -> Result<String, MediaError> {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    match format {
        StillImageFormat::Png => {
            let bytes = encode_png_rgba(width, height, rgba)?;
            let digest = sha256_hex(&bytes);
            std::fs::write(output_path, bytes)?;
            Ok(digest)
        }
        StillImageFormat::Tiff => {
            let bytes = encode_tiff_rgba(width, height, rgba)?;
            let digest = sha256_hex(&bytes);
            std::fs::write(output_path, bytes)?;
            Ok(digest)
        }
        StillImageFormat::Exr => {
            let bytes = encode_exr_rgba(width, height, rgba)?;
            let digest = sha256_hex(&bytes);
            std::fs::write(output_path, bytes)?;
            Ok(digest)
        }
        StillImageFormat::Jpeg | StillImageFormat::Webp => {
            let expected = (width as usize) * (height as usize) * 4;
            if rgba.len() != expected {
                return Err(MediaError::InvalidFrameBuffer {
                    expected,
                    actual: rgba.len(),
                });
            }
            let mut cmd = ProcessCommand::new("ffmpeg");
            cmd.args([
                "-nostdin",
                "-y",
                "-loglevel",
                "error",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s",
                &format!("{width}x{height}"),
                "-i",
                "pipe:0",
                "-frames:v",
                "1",
            ]);
            if format == StillImageFormat::Jpeg {
                cmd.args(["-q:v", "2"]);
            }
            cmd.arg(output_path)
                .stdin(Stdio::piped())
                .stderr(Stdio::piped());

            let mut child = cmd.spawn()?;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(rgba)?;
            }
            let out = child.wait_with_output()?;
            if !out.status.success() {
                return Err(MediaError::EncodeFailed(
                    out.status.code().unwrap_or(-1),
                    String::from_utf8_lossy(&out.stderr).into_owned(),
                ));
            }
            let bytes = std::fs::read(output_path)?;
            Ok(sha256_hex(&bytes))
        }
    }
}

/// Runs the deterministic parallel streaming frame pipeline with zero temporary files.
///
/// - Frames are evaluated in parallel across up to `config.concurrency` threads using `std::thread::scope`.
/// - Every frame is checked against `cache` (if provided) by content-addressed SHA-256 key before rendering.
/// - Frames are delivered strictly in ascending frame order to the selected encoder.
/// - Cancellation is polled before every worker task and consumer write via `cancel`.
pub fn stream_encode_frames<F, P>(
    config: &StreamEncodeConfig,
    output_path: &Path,
    audio: Option<&AudioBuffer>,
    cache: Option<&RenderCache>,
    cancel: Option<&Arc<AtomicBool>>,
    render_frame: F,
    mut on_progress: P,
) -> Result<StreamEncodeReport, MediaError>
where
    F: Fn(u64) -> Result<Vec<u8>, MediaError> + Send + Sync,
    P: FnMut(StreamProgress),
{
    let started = Instant::now();
    if let Some(flag) = cancel {
        if flag.load(Ordering::Relaxed) {
            return Err(MediaError::Cancelled);
        }
    }

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    // Audio-only fast path (zero temp files: WAV written directly, MP3/AAC/FLAC/Opus piped via f32le).
    if config.codec.is_audio_only() {
        return encode_audio_only_streaming(config, output_path, audio, started);
    }

    let frame_indices = config.resolved_frames()?;
    let (out_w, out_h) = config.output_dimensions();
    let expected_src = (config.width.max(2) as usize) * (config.height.max(2) as usize) * 4;
    let expected_out = (out_w as usize) * (out_h as usize) * 4;
    let scale_bits = config.scale.to_bits();
    let concurrency = config.concurrency.max(1);
    let chunk_size = (concurrency * 2).max(4);

    let cache_hits = AtomicU64::new(0);
    let cache_misses = AtomicU64::new(0);
    let mut frame_hashes = Vec::with_capacity(frame_indices.len());
    let total_to_render = frame_indices.len() as u64;
    let mut completed: u64 = 0;

    // Helper closure to evaluate a chunk of frame indices in parallel in deterministic order.
    let render_chunk = |chunk: &[u64]| -> Result<Vec<(u64, Vec<u8>, String)>, MediaError> {
        let mut results: Vec<Option<Result<(u64, Vec<u8>, String), MediaError>>> =
            (0..chunk.len()).map(|_| None).collect();

        std::thread::scope(|scope| {
            let chunk_per_worker = chunk.len().div_ceil(concurrency).max(1);
            let mut rest = results.as_mut_slice();
            let mut offset = 0usize;

            while !rest.is_empty() {
                let take = chunk_per_worker.min(rest.len());
                let (slot_slice, tail) = rest.split_at_mut(take);
                rest = tail;
                let idx_slice = &chunk[offset..offset + take];
                offset += take;

                let render_ref = &render_frame;
                let hits_ref = &cache_hits;
                let misses_ref = &cache_misses;
                let fp = config.scene_fingerprint.as_str();
                let src_w = config.width.max(2);
                let src_h = config.height.max(2);

                scope.spawn(move || {
                    for (slot, &frame_idx) in slot_slice.iter_mut().zip(idx_slice.iter()) {
                        if let Some(flag) = cancel {
                            if flag.load(Ordering::Relaxed) {
                                *slot = Some(Err(MediaError::Cancelled));
                                return;
                            }
                        }
                        let cache_key =
                            compute_frame_cache_key(fp, frame_idx, out_w, out_h, scale_bits);
                        if let Some(rc) = cache {
                            if let Some(cached) = rc.get(&cache_key) {
                                if cached.len() == expected_out {
                                    hits_ref.fetch_add(1, Ordering::Relaxed);
                                    let h = sha256_hex(&cached);
                                    *slot = Some(Ok((frame_idx, cached, h)));
                                    continue;
                                }
                            }
                        }
                        misses_ref.fetch_add(1, Ordering::Relaxed);
                        match render_ref(frame_idx) {
                            Ok(raw) => {
                                let final_rgba = if raw.len() == expected_out {
                                    raw
                                } else if raw.len() == expected_src {
                                    scale_rgba_bilinear(src_w, src_h, &raw, out_w, out_h)
                                } else {
                                    *slot = Some(Err(MediaError::InvalidFrameBuffer {
                                        expected: expected_src,
                                        actual: raw.len(),
                                    }));
                                    return;
                                };
                                let h = sha256_hex(&final_rgba);
                                if let Some(rc) = cache {
                                    rc.insert(cache_key, final_rgba.clone());
                                }
                                *slot = Some(Ok((frame_idx, final_rgba, h)));
                            }
                            Err(err) => {
                                *slot = Some(Err(err));
                                return;
                            }
                        }
                    }
                });
            }
        });

        let mut ordered = Vec::with_capacity(chunk.len());
        for slot in results {
            let item = slot.ok_or(MediaError::Cancelled)??;
            ordered.push(item);
        }
        Ok(ordered)
    };

    // Pure-Rust image sequences (PNG / TIFF / EXR) — zero temp files, zero FFmpeg.
    if matches!(
        config.codec,
        VideoExportCodec::PngSequence
            | VideoExportCodec::TiffSequence
            | VideoExportCodec::ExrSequence
    ) {
        let fmt = match config.codec {
            VideoExportCodec::PngSequence => StillImageFormat::Png,
            VideoExportCodec::TiffSequence => StillImageFormat::Tiff,
            VideoExportCodec::ExrSequence => StillImageFormat::Exr,
            _ => unreachable!(),
        };
        let mut output_paths = Vec::with_capacity(frame_indices.len());
        let mut digest_material = Vec::new();
        for chunk in frame_indices.chunks(chunk_size) {
            let rendered = render_chunk(chunk)?;
            for (frame_idx, rgba, fhash) in rendered {
                if let Some(flag) = cancel {
                    if flag.load(Ordering::Relaxed) {
                        return Err(MediaError::Cancelled);
                    }
                }
                let frame_path = sequence_frame_path(output_path, frame_idx, fmt.extension());
                let file_sha = encode_still_rgba(fmt, out_w, out_h, &rgba, &frame_path)?;
                digest_material.extend_from_slice(file_sha.as_bytes());
                output_paths.push(frame_path);
                frame_hashes.push(fhash);
                completed += 1;
                on_progress(StreamProgress {
                    completed_frames: completed,
                    total_frames: total_to_render,
                    current_frame: frame_idx,
                    progress_ratio: completed as f64 / total_to_render as f64,
                });
            }
        }
        let chunk_hash = compute_chunk_cache_key(&frame_hashes, config.codec.as_str());
        return Ok(StreamEncodeReport {
            output_paths,
            frames_rendered: completed,
            width: out_w,
            height: out_h,
            fps: config.fps,
            codec: config.codec.as_str().into(),
            encoder_used: format!("pure_rust_{}", fmt.extension()),
            frame_hashes,
            chunk_hash,
            output_sha256: sha256_hex(&digest_material),
            cache_hits: cache_hits.load(Ordering::Relaxed),
            cache_misses: cache_misses.load(Ordering::Relaxed),
            duration_ms: started.elapsed().as_millis() as u64,
        });
    }

    // JPEG image sequence via zero-temp-file `encode_still_rgba` per frame.
    if config.codec == VideoExportCodec::JpegSequence {
        let mut output_paths = Vec::with_capacity(frame_indices.len());
        let mut digest_material = Vec::new();
        for chunk in frame_indices.chunks(chunk_size) {
            let rendered = render_chunk(chunk)?;
            for (frame_idx, rgba, fhash) in rendered {
                if let Some(flag) = cancel {
                    if flag.load(Ordering::Relaxed) {
                        return Err(MediaError::Cancelled);
                    }
                }
                let frame_path = sequence_frame_path(output_path, frame_idx, "jpg");
                let file_sha =
                    encode_still_rgba(StillImageFormat::Jpeg, out_w, out_h, &rgba, &frame_path)?;
                digest_material.extend_from_slice(file_sha.as_bytes());
                output_paths.push(frame_path);
                frame_hashes.push(fhash);
                completed += 1;
                on_progress(StreamProgress {
                    completed_frames: completed,
                    total_frames: total_to_render,
                    current_frame: frame_idx,
                    progress_ratio: completed as f64 / total_to_render as f64,
                });
            }
        }
        let chunk_hash = compute_chunk_cache_key(&frame_hashes, "jpeg");
        return Ok(StreamEncodeReport {
            output_paths,
            frames_rendered: completed,
            width: out_w,
            height: out_h,
            fps: config.fps,
            codec: "jpeg".into(),
            encoder_used: "ffmpeg_mjpeg_pipe".into(),
            frame_hashes,
            chunk_hash,
            output_sha256: sha256_hex(&digest_material),
            cache_hits: cache_hits.load(Ordering::Relaxed),
            cache_misses: cache_misses.load(Ordering::Relaxed),
            duration_ms: started.elapsed().as_millis() as u64,
        });
    }

    // Pure-Rust animated GIF / APNG — zero temp files, zero FFmpeg.
    if matches!(config.codec, VideoExportCodec::Gif | VideoExportCodec::Apng) {
        let mut all_frames = Vec::with_capacity(frame_indices.len());
        for chunk in frame_indices.chunks(chunk_size) {
            let rendered = render_chunk(chunk)?;
            for (frame_idx, rgba, fhash) in rendered {
                if let Some(flag) = cancel {
                    if flag.load(Ordering::Relaxed) {
                        return Err(MediaError::Cancelled);
                    }
                }
                all_frames.push(rgba);
                frame_hashes.push(fhash);
                completed += 1;
                on_progress(StreamProgress {
                    completed_frames: completed,
                    total_frames: total_to_render,
                    current_frame: frame_idx,
                    progress_ratio: completed as f64 / total_to_render as f64,
                });
            }
        }
        let eff_fps = (config.fps.max(1) / (config.every_nth_frame.max(1) as u32)).max(1);
        let bytes = if config.codec == VideoExportCodec::Gif {
            let w16 = u16::try_from(out_w).map_err(|_| {
                MediaError::UnsupportedFormat("GIF width exceeds 65535 pixels.".into())
            })?;
            let h16 = u16::try_from(out_h).map_err(|_| {
                MediaError::UnsupportedFormat("GIF height exceeds 65535 pixels.".into())
            })?;
            encode_gif_animation(w16, h16, eff_fps, &all_frames)?
        } else {
            encode_apng_animation(out_w, out_h, eff_fps, &all_frames)?
        };
        let output_sha256 = sha256_hex(&bytes);
        std::fs::write(output_path, bytes)?;
        let chunk_hash = compute_chunk_cache_key(&frame_hashes, config.codec.as_str());
        return Ok(StreamEncodeReport {
            output_paths: vec![output_path.to_path_buf()],
            frames_rendered: completed,
            width: out_w,
            height: out_h,
            fps: eff_fps,
            codec: config.codec.as_str().into(),
            encoder_used: format!("pure_rust_{}", config.codec.as_str()),
            frame_hashes,
            chunk_hash,
            output_sha256,
            cache_hits: cache_hits.load(Ordering::Relaxed),
            cache_misses: cache_misses.load(Ordering::Relaxed),
            duration_ms: started.elapsed().as_millis() as u64,
        });
    }

    // Video container streaming via FFmpeg `pipe:0` (zero temp files).
    // Prepare deterministic 48 kHz audio buffer if audio is attached and not muted.
    let prepared_audio = if let Some(buf) = audio {
        if !config.muted {
            Some(prepare_streaming_audio(
                buf,
                frame_indices.len() as u64,
                config.fps,
            )?)
        } else {
            None
        }
    } else {
        None
    };

    let use_mkv_pipe = prepared_audio.is_some() || !config.chapters.is_empty();
    let candidates = candidate_video_encoders(config.codec, config.hwaccel);
    if candidates.is_empty() {
        return Err(MediaError::NoCompatibleEncoder);
    }

    // Pre-render frames into ordered chunks on the fly for single-pass; if fallback or two-pass
    // is needed, reuse rendered frames from memory/cache without re-evaluating.
    let mut rendered_cache_for_replay: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut last_err = MediaError::NoCompatibleEncoder;

    for (cand_idx, encoder_name) in candidates.iter().enumerate() {
        let attempt_res = if cand_idx == 0 && !config.two_pass {
            let run_args =
                build_streaming_ffmpeg_args(config, encoder_name, output_path, use_mkv_pipe, None)?;
            let pass_spec = FfmpegPassSpec {
                args: &run_args,
                width: out_w,
                height: out_h,
                fps: config.fps,
                use_mkv_pipe,
                audio: prepared_audio.as_ref(),
                chapters: &config.chapters,
            };
            stream_single_ffmpeg_pass(&pass_spec, |sink| {
                for chunk in frame_indices.chunks(chunk_size) {
                    let rendered = render_chunk(chunk)?;
                    for (frame_idx, rgba, fhash) in rendered {
                        if let Some(flag) = cancel {
                            if flag.load(Ordering::Relaxed) {
                                return Err(MediaError::Cancelled);
                            }
                        }
                        sink(completed, &rgba)?;
                        if candidates.len() > 1 {
                            rendered_cache_for_replay.push((frame_idx, rgba));
                        }
                        frame_hashes.push(fhash);
                        completed += 1;
                        on_progress(StreamProgress {
                            completed_frames: completed,
                            total_frames: total_to_render,
                            current_frame: frame_idx,
                            progress_ratio: completed as f64 / total_to_render as f64,
                        });
                    }
                }
                Ok(())
            })
        } else {
            // Ensure frames are available in memory for two-pass or fallback encoder retry.
            if rendered_cache_for_replay.is_empty() {
                for chunk in frame_indices.chunks(chunk_size) {
                    let rendered = render_chunk(chunk)?;
                    for (frame_idx, rgba, fhash) in rendered {
                        if let Some(flag) = cancel {
                            if flag.load(Ordering::Relaxed) {
                                return Err(MediaError::Cancelled);
                            }
                        }
                        rendered_cache_for_replay.push((frame_idx, rgba));
                        frame_hashes.push(fhash);
                        completed += 1;
                        on_progress(StreamProgress {
                            completed_frames: completed,
                            total_frames: total_to_render,
                            current_frame: frame_idx,
                            progress_ratio: completed as f64 / total_to_render as f64,
                        });
                    }
                }
            }

            if config.two_pass {
                let pass_log = std::env::temp_dir().join(format!(
                    "cut_2pass_{}_{}",
                    std::process::id(),
                    started.elapsed().as_nanos()
                ));
                let args1 = build_streaming_ffmpeg_args(
                    config,
                    encoder_name,
                    output_path,
                    use_mkv_pipe,
                    Some((1, &pass_log)),
                )?;
                let spec1 = FfmpegPassSpec {
                    args: &args1,
                    width: out_w,
                    height: out_h,
                    fps: config.fps,
                    use_mkv_pipe,
                    audio: prepared_audio.as_ref(),
                    chapters: &config.chapters,
                };
                let p1 = stream_single_ffmpeg_pass(&spec1, |sink| {
                    for (idx, (_, rgba)) in rendered_cache_for_replay.iter().enumerate() {
                        sink(idx as u64, rgba)?;
                    }
                    Ok(())
                });
                let p2 = match p1 {
                    Ok(()) => {
                        let args2 = build_streaming_ffmpeg_args(
                            config,
                            encoder_name,
                            output_path,
                            use_mkv_pipe,
                            Some((2, &pass_log)),
                        )?;
                        let spec2 = FfmpegPassSpec {
                            args: &args2,
                            width: out_w,
                            height: out_h,
                            fps: config.fps,
                            use_mkv_pipe,
                            audio: prepared_audio.as_ref(),
                            chapters: &config.chapters,
                        };
                        stream_single_ffmpeg_pass(&spec2, |sink| {
                            for (idx, (_, rgba)) in rendered_cache_for_replay.iter().enumerate() {
                                sink(idx as u64, rgba)?;
                            }
                            Ok(())
                        })
                    }
                    Err(e) => Err(e),
                };
                // Clean up pass log files if FFmpeg created them.
                let _ = std::fs::remove_file(format!("{}-0.log", pass_log.display()));
                let _ = std::fs::remove_file(format!("{}-0.log.mbtree", pass_log.display()));
                p2
            } else {
                let args = build_streaming_ffmpeg_args(
                    config,
                    encoder_name,
                    output_path,
                    use_mkv_pipe,
                    None,
                )?;
                let pass_spec = FfmpegPassSpec {
                    args: &args,
                    width: out_w,
                    height: out_h,
                    fps: config.fps,
                    use_mkv_pipe,
                    audio: prepared_audio.as_ref(),
                    chapters: &config.chapters,
                };
                stream_single_ffmpeg_pass(&pass_spec, |sink| {
                    for (idx, (_, rgba)) in rendered_cache_for_replay.iter().enumerate() {
                        sink(idx as u64, rgba)?;
                    }
                    Ok(())
                })
            }
        };

        match attempt_res {
            Ok(()) => {
                let out_bytes = std::fs::read(output_path)?;
                let output_sha256 = sha256_hex(&out_bytes);
                let chunk_hash = compute_chunk_cache_key(&frame_hashes, config.codec.as_str());
                return Ok(StreamEncodeReport {
                    output_paths: vec![output_path.to_path_buf()],
                    frames_rendered: completed,
                    width: out_w,
                    height: out_h,
                    fps: config.fps,
                    codec: config.codec.as_str().into(),
                    encoder_used: (*encoder_name).to_string(),
                    frame_hashes,
                    chunk_hash,
                    output_sha256,
                    cache_hits: cache_hits.load(Ordering::Relaxed),
                    cache_misses: cache_misses.load(Ordering::Relaxed),
                    duration_ms: started.elapsed().as_millis() as u64,
                });
            }
            Err(MediaError::Cancelled) => return Err(MediaError::Cancelled),
            Err(err) => {
                last_err = err;
            }
        }
    }

    Err(last_err)
}

fn sequence_frame_path(base: &Path, frame_idx: u64, ext: &str) -> PathBuf {
    if base.is_dir() || base.extension().is_none() {
        let _ = std::fs::create_dir_all(base);
        base.join(format!("frame_{frame_idx:06}.{ext}"))
    } else {
        let parent = base.parent().unwrap_or_else(|| Path::new("."));
        let stem = base
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("frame");
        parent.join(format!("{stem}_{frame_idx:06}.{ext}"))
    }
}

fn prepare_streaming_audio(
    audio: &AudioBuffer,
    total_frames: u64,
    fps: u32,
) -> Result<AudioBuffer, MediaError> {
    let mut prepared = if audio.sample_rate != INTERNAL_SAMPLE_RATE {
        resample_to_rate(audio, INTERNAL_SAMPLE_RATE)?
    } else {
        audio.clone()
    };
    let target_samples = ((total_frames as f64) * f64::from(INTERNAL_SAMPLE_RATE)
        / f64::from(fps.max(1)))
    .round()
    .max(1.0) as usize;
    for ch in &mut prepared.channels {
        ch.resize(target_samples, 0.0);
    }
    Ok(prepared)
}

fn encode_audio_only_streaming(
    config: &StreamEncodeConfig,
    output_path: &Path,
    audio: Option<&AudioBuffer>,
    started: Instant,
) -> Result<StreamEncodeReport, MediaError> {
    let owned_silence;
    let buf = if let Some(b) = audio {
        b
    } else {
        let samples = ((config.total_frames.max(1) as f64) * f64::from(INTERNAL_SAMPLE_RATE)
            / f64::from(config.fps.max(1)))
        .round() as usize;
        owned_silence = AudioBuffer::silent(
            INTERNAL_SAMPLE_RATE,
            AudioChannelLayout::Stereo,
            samples.max(1),
        );
        &owned_silence
    };

    if config.codec == VideoExportCodec::AudioWav {
        write_wav_file(output_path, buf, AudioExportFormat::Wav24)?;
        let bytes = std::fs::read(output_path)?;
        return Ok(StreamEncodeReport {
            output_paths: vec![output_path.to_path_buf()],
            frames_rendered: config.total_frames,
            width: 0,
            height: 0,
            fps: config.fps,
            codec: "wav".into(),
            encoder_used: "pure_rust_pcm_s24le".into(),
            frame_hashes: Vec::new(),
            chunk_hash: sha256_hex(&bytes),
            output_sha256: sha256_hex(&bytes),
            cache_hits: 0,
            cache_misses: 0,
            duration_ms: started.elapsed().as_millis() as u64,
        });
    }

    // Stream raw interleaved f32le PCM directly into FFmpeg `pipe:0` (zero temp files).
    let channels = buf.num_channels().max(1);
    let sr = buf.sample_rate.max(8_000);
    let bitrate = format!("{}k", config.audio_bitrate_kbps.clamp(64, 512));
    let (enc_name, extra_args): (&str, Vec<String>) = match config.codec {
        VideoExportCodec::AudioMp3 => (
            "libmp3lame",
            vec!["-c:a".into(), "libmp3lame".into(), "-b:a".into(), bitrate],
        ),
        VideoExportCodec::AudioAac => (
            "aac",
            vec!["-c:a".into(), "aac".into(), "-b:a".into(), bitrate],
        ),
        VideoExportCodec::AudioFlac => ("flac", vec!["-c:a".into(), "flac".into()]),
        VideoExportCodec::AudioOpus => (
            "libopus",
            vec!["-c:a".into(), "libopus".into(), "-b:a".into(), bitrate],
        ),
        _ => unreachable!(),
    };

    let mut cmd = ProcessCommand::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-y",
        "-loglevel",
        "error",
        "-f",
        "f32le",
        "-ar",
        &sr.to_string(),
        "-ac",
        &channels.to_string(),
        "-i",
        "pipe:0",
    ])
    .args(&extra_args)
    .arg(output_path)
    .stdin(Stdio::piped())
    .stderr(Stdio::piped());

    let mut child = cmd.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let num_samples = buf.num_samples();
        let mut interleaved = Vec::with_capacity(num_samples * channels * 4);
        for i in 0..num_samples {
            for ch in 0..channels {
                let sample = buf.channels[ch].get(i).copied().unwrap_or(0.0);
                interleaved.extend_from_slice(&sample.to_le_bytes());
            }
        }
        stdin.write_all(&interleaved)?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(MediaError::EncodeFailed(
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    let bytes = std::fs::read(output_path)?;
    let sha = sha256_hex(&bytes);
    Ok(StreamEncodeReport {
        output_paths: vec![output_path.to_path_buf()],
        frames_rendered: config.total_frames,
        width: 0,
        height: 0,
        fps: config.fps,
        codec: config.codec.as_str().into(),
        encoder_used: enc_name.into(),
        frame_hashes: Vec::new(),
        chunk_hash: sha.clone(),
        output_sha256: sha,
        cache_hits: 0,
        cache_misses: 0,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

struct FfmpegPassSpec<'a> {
    args: &'a [String],
    width: u32,
    height: u32,
    fps: u32,
    use_mkv_pipe: bool,
    audio: Option<&'a AudioBuffer>,
    chapters: &'a [ChapterMarker],
}

fn stream_single_ffmpeg_pass<F>(spec: &FfmpegPassSpec<'_>, feed_frames: F) -> Result<(), MediaError>
where
    F: FnOnce(&mut dyn FnMut(u64, &[u8]) -> Result<(), MediaError>) -> Result<(), MediaError>,
{
    let mut child = ProcessCommand::new("ffmpeg")
        .args(spec.args)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut stdin = child.stdin.take().ok_or_else(|| {
        MediaError::Ffmpeg("Failed to open stdin pipe for streaming FFmpeg process.".into())
    })?;

    let write_res = if spec.use_mkv_pipe {
        let audio_meta = spec.audio.map(|a| (a.sample_rate, a.num_channels() as u64));
        write_mkv_stream_header(
            &mut stdin,
            spec.width,
            spec.height,
            spec.fps,
            audio_meta,
            spec.chapters,
        )?;
        let mut audio_cursor: usize = 0;
        let samples_per_frame = spec
            .audio
            .map(|a| f64::from(a.sample_rate) / f64::from(spec.fps.max(1)))
            .unwrap_or(0.0);

        let mut sink = |frame_seq: u64, rgba: &[u8]| -> Result<(), MediaError> {
            let ts_ms =
                ((frame_seq as f64) * 1000.0 / f64::from(spec.fps.max(1))).round() as u64;
            let mut bgra = Vec::with_capacity(rgba.len());
            for px in rgba.chunks_exact(4) {
                bgra.push(px[2]);
                bgra.push(px[1]);
                bgra.push(px[0]);
                bgra.push(px[3]);
            }
            let audio_pcm = if let Some(buf) = spec.audio {
                let target_end = (((frame_seq + 1) as f64) * samples_per_frame)
                    .round()
                    .min(buf.num_samples() as f64) as usize;
                let slice_end = target_end.max(audio_cursor);
                let channels = buf.num_channels().max(1);
                let mut pcm = Vec::with_capacity((slice_end - audio_cursor) * channels * 2);
                for s in audio_cursor..slice_end {
                    for ch in 0..channels {
                        let sample = buf.channels[ch]
                            .get(s)
                            .copied()
                            .unwrap_or(0.0)
                            .clamp(-1.0, 1.0);
                        let i16_val = (sample * 32767.0).round() as i16;
                        pcm.extend_from_slice(&i16_val.to_le_bytes());
                    }
                }
                audio_cursor = slice_end;
                Some(pcm)
            } else {
                None
            };
            write_mkv_cluster(&mut stdin, ts_ms, &bgra, audio_pcm.as_deref())
        };
        feed_frames(&mut sink)
    } else {
        let mut sink = |_frame_seq: u64, rgba: &[u8]| -> Result<(), MediaError> {
            stdin.write_all(rgba)?;
            Ok(())
        };
        feed_frames(&mut sink)
    };

    drop(stdin);
    let output = child.wait_with_output()?;
    write_res?;
    if !output.status.success() {
        return Err(MediaError::EncodeFailed(
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Minimal Pure-Rust Streaming Matroska (EBML) Muxer for Zero-Temp-File A/V
// ---------------------------------------------------------------------------

fn ebml_vint_size(val: u64) -> Vec<u8> {
    if val < (1 << 7) - 1 {
        vec![(val as u8) | 0x80]
    } else if val < (1 << 14) - 1 {
        let v = (val as u16) | 0x4000;
        v.to_be_bytes().to_vec()
    } else if val < (1 << 21) - 1 {
        let v = (val as u32) | 0x0020_0000;
        v.to_be_bytes()[1..].to_vec()
    } else if val < (1 << 28) - 1 {
        let v = (val as u32) | 0x1000_0000;
        v.to_be_bytes().to_vec()
    } else {
        let v = val | 0x0100_0000_0000_0000;
        v.to_be_bytes().to_vec()
    }
}

fn ebml_element(id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(id.len() + 8 + payload.len());
    out.extend_from_slice(id);
    out.extend_from_slice(&ebml_vint_size(payload.len() as u64));
    out.extend_from_slice(payload);
    out
}

fn ebml_uint(id: &[u8], val: u64) -> Vec<u8> {
    let bytes = val.to_be_bytes();
    let first_nz = bytes.iter().position(|&b| b != 0).unwrap_or(7);
    ebml_element(id, &bytes[first_nz..])
}

fn ebml_f64(id: &[u8], val: f64) -> Vec<u8> {
    ebml_element(id, &val.to_be_bytes())
}

fn write_mkv_stream_header<W: Write>(
    w: &mut W,
    width: u32,
    height: u32,
    fps: u32,
    audio_meta: Option<(u32, u64)>,
    chapters: &[ChapterMarker],
) -> Result<(), MediaError> {
    // EBML Header
    let mut ebml_body = Vec::new();
    ebml_body.extend(ebml_uint(&[0x42, 0x86], 1)); // EBMLVersion
    ebml_body.extend(ebml_uint(&[0x42, 0xF7], 1)); // EBMLReadVersion
    ebml_body.extend(ebml_uint(&[0x42, 0xF2], 4)); // EBMLMaxIDLength
    ebml_body.extend(ebml_uint(&[0x42, 0xF3], 8)); // EBMLMaxSizeLength
    ebml_body.extend(ebml_element(&[0x42, 0x82], b"matroska")); // DocType
    ebml_body.extend(ebml_uint(&[0x42, 0x87], 4)); // DocTypeVersion
    ebml_body.extend(ebml_uint(&[0x42, 0x85], 2)); // DocTypeReadVersion
    w.write_all(&ebml_element(&[0x1A, 0x45, 0xDF, 0xA3], &ebml_body))?;

    // Segment with unknown streaming size (0x01FFFFFFFFFFFFFF)
    w.write_all(&[0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF])?;

    // Info: TimestampScale = 1_000_000 ns (1 ms)
    let mut info = Vec::new();
    info.extend(ebml_uint(&[0x2A, 0xD7, 0xB1], 1_000_000));
    info.extend(ebml_element(&[0x4D, 0x80], b"cut-media"));
    w.write_all(&ebml_element(&[0x15, 0x49, 0xA9, 0x66], &info))?;

    // Tracks
    let mut tracks = Vec::new();

    // Track 1: Uncompressed top-down 32-bit BGRA via V_MS/VFW/FOURCC BITMAPINFOHEADER
    let mut bih = Vec::with_capacity(40);
    bih.extend_from_slice(&40u32.to_le_bytes()); // biSize
    bih.extend_from_slice(&(width as i32).to_le_bytes()); // biWidth
    bih.extend_from_slice(&(-(height as i32)).to_le_bytes()); // negative biHeight = top-down
    bih.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    bih.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    bih.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    bih.extend_from_slice(&(width * height * 4).to_le_bytes()); // biSizeImage
    bih.extend_from_slice(&0i32.to_le_bytes());
    bih.extend_from_slice(&0i32.to_le_bytes());
    bih.extend_from_slice(&0u32.to_le_bytes());
    bih.extend_from_slice(&0u32.to_le_bytes());

    let mut video_el = Vec::new();
    video_el.extend(ebml_uint(&[0xB0], u64::from(width)));
    video_el.extend(ebml_uint(&[0xBA], u64::from(height)));

    let frame_dur_ns = 1_000_000_000u64 / u64::from(fps.max(1));
    let mut v_track = Vec::new();
    v_track.extend(ebml_uint(&[0xD7], 1)); // TrackNumber
    v_track.extend(ebml_uint(&[0x73, 0xC5], 1)); // TrackUID
    v_track.extend(ebml_uint(&[0x83], 1)); // TrackType = video
    v_track.extend(ebml_uint(&[0x23, 0xE3, 0x83], frame_dur_ns)); // DefaultDuration
    v_track.extend(ebml_element(&[0x86], b"V_MS/VFW/FOURCC"));
    v_track.extend(ebml_element(&[0x63, 0xA2], &bih));
    v_track.extend(ebml_element(&[0xE0], &video_el));
    tracks.extend(ebml_element(&[0xAE], &v_track));

    // Track 2: Uncompressed 16-bit LE PCM audio
    if let Some((sr, ch)) = audio_meta {
        let mut audio_el = Vec::new();
        audio_el.extend(ebml_f64(&[0xB5], f64::from(sr)));
        audio_el.extend(ebml_uint(&[0x9F], ch));
        audio_el.extend(ebml_uint(&[0x62, 0x64], 16));

        let mut a_track = Vec::new();
        a_track.extend(ebml_uint(&[0xD7], 2)); // TrackNumber
        a_track.extend(ebml_uint(&[0x73, 0xC5], 2)); // TrackUID
        a_track.extend(ebml_uint(&[0x83], 2)); // TrackType = audio
        a_track.extend(ebml_element(&[0x86], b"A_PCM/INT/LIT"));
        a_track.extend(ebml_element(&[0xE1], &audio_el));
        tracks.extend(ebml_element(&[0xAE], &a_track));
    }

    w.write_all(&ebml_element(&[0x16, 0x54, 0xAE, 0x6B], &tracks))?;

    // Optional native Matroska Chapters (zero temp files)
    if !chapters.is_empty() {
        let mut edition = Vec::new();
        for (idx, ch) in chapters.iter().enumerate() {
            let mut atom = Vec::new();
            atom.extend(ebml_uint(&[0x73, 0xC4], (idx as u64) + 1)); // ChapterUID
            atom.extend(ebml_uint(&[0x91], ch.start_ms.saturating_mul(1_000_000))); // ChapterTimeStart (ns)
            atom.extend(ebml_uint(&[0x92], ch.end_ms.saturating_mul(1_000_000))); // ChapterTimeEnd (ns)
            let mut disp = Vec::new();
            disp.extend(ebml_element(&[0x85], ch.title.as_bytes())); // ChapString
            atom.extend(ebml_element(&[0x80], &disp)); // ChapterDisplay
            edition.extend(ebml_element(&[0xB6], &atom)); // ChapterAtom
        }
        let chapters_el = ebml_element(&[0x45, 0xB9], &edition); // EditionEntry
        w.write_all(&ebml_element(&[0x10, 0x43, 0xA7, 0x70], &chapters_el))?;
    }

    Ok(())
}

fn write_mkv_cluster<W: Write>(
    w: &mut W,
    timestamp_ms: u64,
    bgra: &[u8],
    audio_pcm: Option<&[u8]>,
) -> Result<(), MediaError> {
    let mut cluster_body = Vec::with_capacity(bgra.len() + audio_pcm.map_or(0, <[u8]>::len) + 64);
    cluster_body.extend(ebml_uint(&[0xE7], timestamp_ms)); // Cluster Timestamp

    // SimpleBlock for Track 1 (video): track_vint=0x81, rel_ts=0i16, flags=0x80 (keyframe)
    let mut v_block = Vec::with_capacity(4 + bgra.len());
    v_block.push(0x81);
    v_block.extend_from_slice(&0i16.to_be_bytes());
    v_block.push(0x80);
    v_block.extend_from_slice(bgra);
    cluster_body.extend(ebml_element(&[0xA3], &v_block));

    if let Some(pcm) = audio_pcm {
        if !pcm.is_empty() {
            let mut a_block = Vec::with_capacity(4 + pcm.len());
            a_block.push(0x82); // Track 2
            a_block.extend_from_slice(&0i16.to_be_bytes());
            a_block.push(0x80);
            a_block.extend_from_slice(pcm);
            cluster_body.extend(ebml_element(&[0xA3], &a_block));
        }
    }

    w.write_all(&ebml_element(&[0x1F, 0x43, 0xB6, 0x75], &cluster_body))?;
    Ok(())
}

/// Converts a CLI audio codec string into `AudioMuxCodec`.
#[must_use]
pub fn parse_audio_mux_codec(raw: &str) -> AudioMuxCodec {
    if raw.trim().eq_ignore_ascii_case("opus") {
        AudioMuxCodec::Opus
    } else {
        AudioMuxCodec::Aac
    }
}
