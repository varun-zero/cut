//! Pure-Rust ISO BMFF / Fragmented MP4 (fMP4) muxer for browser WebCodecs `EncodedVideoChunk`
//! and `EncodedAudioChunk` streams.
//!
//! Produces deterministic, spec-compliant `ftyp` + `moov` (`mvhd`, `trak`, `mvex`) + fragmented
//! `moof` (`mfhd`, `traf`/`tfhd`/`tfdt`/`trun`) + `mdat` streams with zero FFmpeg dependencies,
//! enabling 100% client-side MP4 export directly from WebCodecs in WASM.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors raised during client-side WebCodecs MP4 muxing.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum MuxerError {
    #[error("Invalid video dimensions {width}x{height} (must be >= 2x2).")]
    InvalidDimensions { width: u32, height: u32 },
    #[error("Invalid timescale or frame rate ({0}).")]
    InvalidTimescale(u32),
    #[error("Audio chunk pushed without audio track configuration.")]
    AudioNotConfigured,
    #[error("Cannot finalize MP4 with zero encoded chunks.")]
    EmptyStream,
    #[error("Chunk payload cannot be empty.")]
    EmptyChunkPayload,
}

/// Video codecs supported by the client-side WebCodecs fMP4 muxer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebCodecsVideoCodec {
    H264,
    Vp9,
}

/// Audio codecs supported by the client-side WebCodecs fMP4 muxer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebCodecsAudioCodec {
    Aac,
    Opus,
}

/// Video track metadata passed from WebCodecs `VideoEncoderConfig`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebCodecsVideoConfig {
    pub codec: WebCodecsVideoCodec,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Optional codec-specific decoder configuration record (`avcC` for H.264, `vpcC` for VP9).
    #[serde(default)]
    pub decoder_config: Vec<u8>,
}

/// Optional audio track metadata passed from WebCodecs `AudioEncoderConfig`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebCodecsAudioConfig {
    pub codec: WebCodecsAudioCodec,
    pub sample_rate: u32,
    pub channels: u16,
    #[serde(default)]
    pub decoder_config: Vec<u8>,
}

/// Full configuration for [`WebCodecsMp4Muxer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebCodecsMuxConfig {
    pub video: WebCodecsVideoConfig,
    pub audio: Option<WebCodecsAudioConfig>,
}

/// A single encoded video or audio chunk emitted by browser WebCodecs encoders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebCodecsEncodedChunk {
    pub is_video: bool,
    pub is_keyframe: bool,
    /// Presentation timestamp in microseconds (matching WebCodecs `chunk.timestamp`).
    pub timestamp_us: u64,
    /// Sample duration in microseconds (matching WebCodecs `chunk.duration`).
    pub duration_us: u64,
    pub data: Vec<u8>,
}

/// Summary of a top-level ISO BMFF box parsed from a finalized MP4 byte buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mp4BoxSummary {
    pub fourcc: String,
    pub offset: usize,
    pub size: usize,
}

const VIDEO_TIMESCALE: u32 = 90_000;

/// Deterministic pure-Rust fragmented MP4 (fMP4) muxer for WebCodecs streams.
pub struct WebCodecsMp4Muxer {
    config: WebCodecsMuxConfig,
    video_chunks: Vec<WebCodecsEncodedChunk>,
    audio_chunks: Vec<WebCodecsEncodedChunk>,
}

impl WebCodecsMp4Muxer {
    pub fn new(config: WebCodecsMuxConfig) -> Result<Self, MuxerError> {
        if config.video.width < 2 || config.video.height < 2 {
            return Err(MuxerError::InvalidDimensions {
                width: config.video.width,
                height: config.video.height,
            });
        }
        if config.video.fps == 0 {
            return Err(MuxerError::InvalidTimescale(config.video.fps));
        }
        if let Some(ref audio) = config.audio {
            if audio.sample_rate == 0 || audio.channels == 0 {
                return Err(MuxerError::InvalidTimescale(audio.sample_rate));
            }
        }
        Ok(Self {
            config,
            video_chunks: Vec::new(),
            audio_chunks: Vec::new(),
        })
    }

    pub fn push_chunk(&mut self, chunk: WebCodecsEncodedChunk) -> Result<(), MuxerError> {
        if chunk.data.is_empty() {
            return Err(MuxerError::EmptyChunkPayload);
        }
        if chunk.is_video {
            self.video_chunks.push(chunk);
        } else {
            if self.config.audio.is_none() {
                return Err(MuxerError::AudioNotConfigured);
            }
            self.audio_chunks.push(chunk);
        }
        Ok(())
    }

    #[must_use]
    pub fn video_chunk_count(&self) -> usize {
        self.video_chunks.len()
    }

    #[must_use]
    pub fn audio_chunk_count(&self) -> usize {
        self.audio_chunks.len()
    }

    /// Finalizes the fragmented MP4 byte stream (`ftyp` + `moov` + `moof`/`mdat` pairs).
    pub fn finalize(&self) -> Result<Vec<u8>, MuxerError> {
        if self.video_chunks.is_empty() && self.audio_chunks.is_empty() {
            return Err(MuxerError::EmptyStream);
        }

        let mut out = Vec::new();
        // 1. `ftyp` box (`isom`, minor 512, compatible brands `isom`, `iso6`, `mp41`)
        let mut ftyp_body = Vec::new();
        ftyp_body.extend_from_slice(b"isom");
        ftyp_body.extend_from_slice(&512u32.to_be_bytes());
        ftyp_body.extend_from_slice(b"isom");
        ftyp_body.extend_from_slice(b"iso6");
        ftyp_body.extend_from_slice(b"mp41");
        write_box(&mut out, *b"ftyp", &ftyp_body);

        // 2. `moov` box (`mvhd` + video `trak` + optional audio `trak` + `mvex`)
        let moov = self.build_moov_box();
        out.extend_from_slice(&moov);

        // 3. Video fragment (`moof` + `mdat`)
        let mut seq_num: u32 = 1;
        if !self.video_chunks.is_empty() {
            let (moof, mdat) = build_fragment(
                seq_num,
                1,
                VIDEO_TIMESCALE,
                &self.video_chunks,
                VIDEO_TIMESCALE / self.config.video.fps.max(1),
            );
            out.extend_from_slice(&moof);
            out.extend_from_slice(&mdat);
            seq_num += 1;
        }

        // 4. Optional audio fragment (`moof` + `mdat`)
        if let Some(ref audio_cfg) = self.config.audio {
            if !self.audio_chunks.is_empty() {
                let default_dur = (audio_cfg.sample_rate / 50).max(1);
                let (moof, mdat) = build_fragment(
                    seq_num,
                    2,
                    audio_cfg.sample_rate,
                    &self.audio_chunks,
                    default_dur,
                );
                out.extend_from_slice(&moof);
                out.extend_from_slice(&mdat);
            }
        }

        Ok(out)
    }

    fn build_moov_box(&self) -> Vec<u8> {
        let mut body = Vec::new();

        // `mvhd` (version 0)
        let mut mvhd = Vec::new();
        mvhd.extend_from_slice(&0u32.to_be_bytes()); // version + flags
        mvhd.extend_from_slice(&0u32.to_be_bytes()); // creation_time
        mvhd.extend_from_slice(&0u32.to_be_bytes()); // modification_time
        mvhd.extend_from_slice(&VIDEO_TIMESCALE.to_be_bytes());
        mvhd.extend_from_slice(&0u32.to_be_bytes()); // duration (fragmented -> 0)
        mvhd.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // rate 1.0
        mvhd.extend_from_slice(&0x0100u16.to_be_bytes()); // volume 1.0
        mvhd.extend_from_slice(&[0u8; 10]); // reserved
                                            // unity matrix (9 x u32)
        for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
            mvhd.extend_from_slice(&v.to_be_bytes());
        }
        mvhd.extend_from_slice(&[0u8; 24]); // pre_defined
        let next_track_id: u32 = if self.config.audio.is_some() { 3 } else { 2 };
        mvhd.extend_from_slice(&next_track_id.to_be_bytes());
        write_box(&mut body, *b"mvhd", &mvhd);

        // Video `trak` (track_id = 1)
        body.extend_from_slice(&build_video_trak(&self.config.video));

        // Optional audio `trak` (track_id = 2)
        if let Some(ref audio_cfg) = self.config.audio {
            body.extend_from_slice(&build_audio_trak(audio_cfg));
        }

        // `mvex` with `trex` entries for fragmented playback
        let mut mvex = Vec::new();
        mvex.extend_from_slice(&build_trex(1));
        if self.config.audio.is_some() {
            mvex.extend_from_slice(&build_trex(2));
        }
        write_box(&mut body, *b"mvex", &mvex);

        let mut moov = Vec::new();
        write_box(&mut moov, *b"moov", &body);
        moov
    }
}

fn build_video_trak(video: &WebCodecsVideoConfig) -> Vec<u8> {
    let mut trak_body = Vec::new();

    // `tkhd` (version 0, flags = 3: enabled + in_movie)
    let mut tkhd = Vec::new();
    tkhd.extend_from_slice(&0x0000_0003u32.to_be_bytes());
    tkhd.extend_from_slice(&0u32.to_be_bytes()); // creation
    tkhd.extend_from_slice(&0u32.to_be_bytes()); // modification
    tkhd.extend_from_slice(&1u32.to_be_bytes()); // track_id = 1
    tkhd.extend_from_slice(&0u32.to_be_bytes()); // reserved
    tkhd.extend_from_slice(&0u32.to_be_bytes()); // duration
    tkhd.extend_from_slice(&[0u8; 8]); // reserved
    tkhd.extend_from_slice(&0u16.to_be_bytes()); // layer
    tkhd.extend_from_slice(&0u16.to_be_bytes()); // alternate_group
    tkhd.extend_from_slice(&0u16.to_be_bytes()); // volume (0 for video)
    tkhd.extend_from_slice(&0u16.to_be_bytes()); // reserved
    for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        tkhd.extend_from_slice(&v.to_be_bytes());
    }
    tkhd.extend_from_slice(&(video.width << 16).to_be_bytes());
    tkhd.extend_from_slice(&(video.height << 16).to_be_bytes());
    write_box(&mut trak_body, *b"tkhd", &tkhd);

    // `mdia`
    let mut mdia = Vec::new();
    let mut mdhd = Vec::new();
    mdhd.extend_from_slice(&0u32.to_be_bytes());
    mdhd.extend_from_slice(&0u32.to_be_bytes());
    mdhd.extend_from_slice(&0u32.to_be_bytes());
    mdhd.extend_from_slice(&VIDEO_TIMESCALE.to_be_bytes());
    mdhd.extend_from_slice(&0u32.to_be_bytes());
    mdhd.extend_from_slice(&0x55c4u16.to_be_bytes()); // 'und'
    mdhd.extend_from_slice(&0u16.to_be_bytes());
    write_box(&mut mdia, *b"mdhd", &mdhd);

    let mut hdlr = Vec::new();
    hdlr.extend_from_slice(&0u32.to_be_bytes());
    hdlr.extend_from_slice(&0u32.to_be_bytes());
    hdlr.extend_from_slice(b"vide");
    hdlr.extend_from_slice(&[0u8; 12]);
    hdlr.extend_from_slice(b"CUT WebCodecs Video\0");
    write_box(&mut mdia, *b"hdlr", &hdlr);

    // `minf`
    let mut minf = Vec::new();
    let mut vmhd = Vec::new();
    vmhd.extend_from_slice(&1u32.to_be_bytes()); // flags = 1
    vmhd.extend_from_slice(&[0u8; 8]);
    write_box(&mut minf, *b"vmhd", &vmhd);
    minf.extend_from_slice(&build_dinf());

    // `stbl`
    let mut stbl = Vec::new();
    let mut sample_entry = Vec::new();
    sample_entry.extend_from_slice(&[0u8; 6]); // reserved
    sample_entry.extend_from_slice(&1u16.to_be_bytes()); // data_ref_index
    sample_entry.extend_from_slice(&[0u8; 16]);
    sample_entry.extend_from_slice(&(video.width as u16).to_be_bytes());
    sample_entry.extend_from_slice(&(video.height as u16).to_be_bytes());
    sample_entry.extend_from_slice(&0x0048_0000u32.to_be_bytes()); // horizresolution 72dpi
    sample_entry.extend_from_slice(&0x0048_0000u32.to_be_bytes()); // vertresolution 72dpi
    sample_entry.extend_from_slice(&0u32.to_be_bytes());
    sample_entry.extend_from_slice(&1u16.to_be_bytes()); // frame_count
    sample_entry.extend_from_slice(&[0u8; 32]); // compressorname
    sample_entry.extend_from_slice(&0x0018u16.to_be_bytes()); // depth 24
    sample_entry.extend_from_slice(&0xFFFFu16.to_be_bytes()); // pre_defined = -1

    let (sample_fourcc, cfg_fourcc, default_cfg): ([u8; 4], [u8; 4], &[u8]) = match video.codec {
        WebCodecsVideoCodec::H264 => (*b"avc1", *b"avcC", &[1, 0x42, 0xC0, 0x1E, 0xFF, 0xE0, 0x00]),
        WebCodecsVideoCodec::Vp9 => (
            *b"vp09",
            *b"vpcC",
            &[1, 0, 0, 0, 0, 10, 0x80, 1, 1, 1, 0, 0],
        ),
    };
    let cfg_bytes = if video.decoder_config.is_empty() {
        default_cfg
    } else {
        video.decoder_config.as_slice()
    };
    write_box(&mut sample_entry, cfg_fourcc, cfg_bytes);

    let mut stsd_body = Vec::new();
    stsd_body.extend_from_slice(&0u32.to_be_bytes());
    stsd_body.extend_from_slice(&1u32.to_be_bytes()); // entry_count
    write_box(&mut stsd_body, sample_fourcc, &sample_entry);
    write_box(&mut stbl, *b"stsd", &stsd_body);
    append_empty_sample_tables(&mut stbl);
    write_box(&mut minf, *b"stbl", &stbl);
    write_box(&mut mdia, *b"minf", &minf);
    write_box(&mut trak_body, *b"mdia", &mdia);

    let mut trak = Vec::new();
    write_box(&mut trak, *b"trak", &trak_body);
    trak
}

fn build_audio_trak(audio: &WebCodecsAudioConfig) -> Vec<u8> {
    let mut trak_body = Vec::new();

    let mut tkhd = Vec::new();
    tkhd.extend_from_slice(&0x0000_0003u32.to_be_bytes());
    tkhd.extend_from_slice(&0u32.to_be_bytes());
    tkhd.extend_from_slice(&0u32.to_be_bytes());
    tkhd.extend_from_slice(&2u32.to_be_bytes()); // track_id = 2
    tkhd.extend_from_slice(&0u32.to_be_bytes());
    tkhd.extend_from_slice(&0u32.to_be_bytes());
    tkhd.extend_from_slice(&[0u8; 8]);
    tkhd.extend_from_slice(&0u16.to_be_bytes());
    tkhd.extend_from_slice(&0u16.to_be_bytes());
    tkhd.extend_from_slice(&0x0100u16.to_be_bytes()); // volume 1.0
    tkhd.extend_from_slice(&0u16.to_be_bytes());
    for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        tkhd.extend_from_slice(&v.to_be_bytes());
    }
    tkhd.extend_from_slice(&0u32.to_be_bytes());
    tkhd.extend_from_slice(&0u32.to_be_bytes());
    write_box(&mut trak_body, *b"tkhd", &tkhd);

    let mut mdia = Vec::new();
    let mut mdhd = Vec::new();
    mdhd.extend_from_slice(&0u32.to_be_bytes());
    mdhd.extend_from_slice(&0u32.to_be_bytes());
    mdhd.extend_from_slice(&0u32.to_be_bytes());
    mdhd.extend_from_slice(&audio.sample_rate.to_be_bytes());
    mdhd.extend_from_slice(&0u32.to_be_bytes());
    mdhd.extend_from_slice(&0x55c4u16.to_be_bytes());
    mdhd.extend_from_slice(&0u16.to_be_bytes());
    write_box(&mut mdia, *b"mdhd", &mdhd);

    let mut hdlr = Vec::new();
    hdlr.extend_from_slice(&0u32.to_be_bytes());
    hdlr.extend_from_slice(&0u32.to_be_bytes());
    hdlr.extend_from_slice(b"soun");
    hdlr.extend_from_slice(&[0u8; 12]);
    hdlr.extend_from_slice(b"CUT WebCodecs Audio\0");
    write_box(&mut mdia, *b"hdlr", &hdlr);

    let mut minf = Vec::new();
    let mut smhd = Vec::new();
    smhd.extend_from_slice(&0u32.to_be_bytes());
    smhd.extend_from_slice(&0u32.to_be_bytes());
    write_box(&mut minf, *b"smhd", &smhd);
    minf.extend_from_slice(&build_dinf());

    let mut stbl = Vec::new();
    let mut sample_entry = Vec::new();
    sample_entry.extend_from_slice(&[0u8; 6]);
    sample_entry.extend_from_slice(&1u16.to_be_bytes());
    sample_entry.extend_from_slice(&[0u8; 8]);
    sample_entry.extend_from_slice(&audio.channels.to_be_bytes());
    sample_entry.extend_from_slice(&16u16.to_be_bytes()); // sample_size
    sample_entry.extend_from_slice(&0u32.to_be_bytes());
    sample_entry.extend_from_slice(&(audio.sample_rate << 16).to_be_bytes());

    let (sample_fourcc, cfg_fourcc, default_cfg): ([u8; 4], [u8; 4], &[u8]) = match audio.codec {
        WebCodecsAudioCodec::Aac => (
            *b"mp4a",
            *b"esds",
            &[
                0, 0, 0, 0, 0x03, 0x19, 0x00, 0x02, 0x00, 0x04, 0x11, 0x40, 0x15,
            ],
        ),
        WebCodecsAudioCodec::Opus => (
            *b"Opus",
            *b"dOps",
            &[
                0,
                audio.channels as u8,
                0x01,
                0x38,
                0x00,
                0x00,
                0xBB,
                0x80,
                0,
                0,
                0,
            ],
        ),
    };
    let cfg_bytes = if audio.decoder_config.is_empty() {
        default_cfg
    } else {
        audio.decoder_config.as_slice()
    };
    write_box(&mut sample_entry, cfg_fourcc, cfg_bytes);

    let mut stsd_body = Vec::new();
    stsd_body.extend_from_slice(&0u32.to_be_bytes());
    stsd_body.extend_from_slice(&1u32.to_be_bytes());
    write_box(&mut stsd_body, sample_fourcc, &sample_entry);
    write_box(&mut stbl, *b"stsd", &stsd_body);
    append_empty_sample_tables(&mut stbl);
    write_box(&mut minf, *b"stbl", &stbl);
    write_box(&mut mdia, *b"minf", &minf);
    write_box(&mut trak_body, *b"mdia", &mdia);

    let mut trak = Vec::new();
    write_box(&mut trak, *b"trak", &trak_body);
    trak
}

fn build_dinf() -> Vec<u8> {
    let mut url = Vec::new();
    url.extend_from_slice(&1u32.to_be_bytes()); // self-contained flag
    let mut url_box = Vec::new();
    write_box(&mut url_box, *b"url ", &url);

    let mut dref = Vec::new();
    dref.extend_from_slice(&0u32.to_be_bytes());
    dref.extend_from_slice(&1u32.to_be_bytes());
    dref.extend_from_slice(&url_box);

    let mut dinf_body = Vec::new();
    write_box(&mut dinf_body, *b"dref", &dref);

    let mut dinf = Vec::new();
    write_box(&mut dinf, *b"dinf", &dinf_body);
    dinf
}

fn append_empty_sample_tables(stbl: &mut Vec<u8>) {
    for fourcc in [*b"stts", *b"stsc", *b"stsz", *b"stco"] {
        let mut body = Vec::new();
        body.extend_from_slice(&0u32.to_be_bytes()); // version + flags
        if fourcc == *b"stsz" {
            body.extend_from_slice(&0u32.to_be_bytes()); // sample_size
        }
        body.extend_from_slice(&0u32.to_be_bytes()); // entry_count = 0
        write_box(stbl, fourcc, &body);
    }
}

fn build_trex(track_id: u32) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&0u32.to_be_bytes()); // version + flags
    body.extend_from_slice(&track_id.to_be_bytes());
    body.extend_from_slice(&1u32.to_be_bytes()); // default_sample_description_index
    body.extend_from_slice(&0u32.to_be_bytes()); // default_sample_duration
    body.extend_from_slice(&0u32.to_be_bytes()); // default_sample_size
    body.extend_from_slice(&0u32.to_be_bytes()); // default_sample_flags
    let mut trex = Vec::new();
    write_box(&mut trex, *b"trex", &body);
    trex
}

fn build_fragment(
    sequence_number: u32,
    track_id: u32,
    timescale: u32,
    chunks: &[WebCodecsEncodedChunk],
    default_duration_ticks: u32,
) -> (Vec<u8>, Vec<u8>) {
    let mut mdat_payload = Vec::new();
    for ch in chunks {
        mdat_payload.extend_from_slice(&ch.data);
    }

    let first_ts_us = chunks.first().map(|c| c.timestamp_us).unwrap_or(0);
    let base_decode_time = (first_ts_us.saturating_mul(u64::from(timescale))) / 1_000_000;

    // Build `moof` with placeholder data_offset, then patch exact offset to `mdat` payload.
    let mut mfhd_body = Vec::new();
    mfhd_body.extend_from_slice(&0u32.to_be_bytes());
    mfhd_body.extend_from_slice(&sequence_number.to_be_bytes());
    let mut mfhd = Vec::new();
    write_box(&mut mfhd, *b"mfhd", &mfhd_body);

    let mut tfhd_body = Vec::new();
    tfhd_body.extend_from_slice(&0x0002_0000u32.to_be_bytes()); // default-base-is-moof
    tfhd_body.extend_from_slice(&track_id.to_be_bytes());
    let mut tfhd = Vec::new();
    write_box(&mut tfhd, *b"tfhd", &tfhd_body);

    let mut tfdt_body = Vec::new();
    tfdt_body.extend_from_slice(&0x0100_0000u32.to_be_bytes()); // version 1 (64-bit baseMediaDecodeTime)
    tfdt_body.extend_from_slice(&base_decode_time.to_be_bytes());
    let mut tfdt = Vec::new();
    write_box(&mut tfdt, *b"tfdt", &tfdt_body);

    // `trun` flags: data-offset-present (0x01) | sample-duration (0x100) | sample-size (0x200) | sample-flags (0x400)
    let trun_flags: u32 = 0x0000_0701;
    let mut trun_body = Vec::new();
    trun_body.extend_from_slice(&trun_flags.to_be_bytes());
    trun_body.extend_from_slice(&(chunks.len() as u32).to_be_bytes());
    let data_offset_pos_in_trun_body = trun_body.len();
    trun_body.extend_from_slice(&0i32.to_be_bytes()); // patched below
    for ch in chunks {
        let dur_ticks = if ch.duration_us > 0 {
            ((ch.duration_us.saturating_mul(u64::from(timescale))) / 1_000_000).max(1) as u32
        } else {
            default_duration_ticks.max(1)
        };
        let sample_flags: u32 = if ch.is_keyframe {
            0x0200_0000
        } else {
            0x0101_0000
        };
        trun_body.extend_from_slice(&dur_ticks.to_be_bytes());
        trun_body.extend_from_slice(&(ch.data.len() as u32).to_be_bytes());
        trun_body.extend_from_slice(&sample_flags.to_be_bytes());
    }

    let mut trun = Vec::new();
    write_box(&mut trun, *b"trun", &trun_body);

    let mut traf_body = Vec::new();
    traf_body.extend_from_slice(&tfhd);
    traf_body.extend_from_slice(&tfdt);
    let trun_start_in_traf_body = traf_body.len();
    traf_body.extend_from_slice(&trun);

    let mut traf = Vec::new();
    write_box(&mut traf, *b"traf", &traf_body);

    let mut moof_body = Vec::new();
    moof_body.extend_from_slice(&mfhd);
    let traf_start_in_moof_body = moof_body.len();
    moof_body.extend_from_slice(&traf);

    let mut moof = Vec::new();
    write_box(&mut moof, *b"moof", &moof_body);

    // Patch `trun.data_offset` = moof.len() + 8 (the `mdat` 8-byte box header).
    let data_offset = (moof.len() + 8) as i32;
    let patch_pos = 8
        + traf_start_in_moof_body
        + 8
        + trun_start_in_traf_body
        + 8
        + data_offset_pos_in_trun_body;
    moof[patch_pos..patch_pos + 4].copy_from_slice(&data_offset.to_be_bytes());

    let mut mdat = Vec::new();
    write_box(&mut mdat, *b"mdat", &mdat_payload);
    (moof, mdat)
}

fn write_box(dst: &mut Vec<u8>, fourcc: [u8; 4], body: &[u8]) {
    let size = (8 + body.len()) as u32;
    dst.extend_from_slice(&size.to_be_bytes());
    dst.extend_from_slice(&fourcc);
    dst.extend_from_slice(body);
}

/// Parses and validates all top-level ISO BMFF boxes in a finalized MP4 byte buffer.
pub fn parse_mp4_top_level_boxes(bytes: &[u8]) -> Result<Vec<Mp4BoxSummary>, String> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    while offset < bytes.len() {
        if offset + 8 > bytes.len() {
            return Err(format!(
                "Truncated ISO BMFF box header at byte offset {offset}."
            ));
        }
        let size = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        if size < 8 || offset + size > bytes.len() {
            return Err(format!(
                "Invalid ISO BMFF box size {size} at offset {offset} (total {}).",
                bytes.len()
            ));
        }
        let fourcc = String::from_utf8_lossy(&bytes[offset + 4..offset + 8]).to_string();
        out.push(Mp4BoxSummary {
            fourcc,
            offset,
            size,
        });
        offset += size;
    }
    Ok(out)
}
