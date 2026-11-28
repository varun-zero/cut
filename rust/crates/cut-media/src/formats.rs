//! Export codecs, presets, pixel formats, HDR metadata, chapters, frame ranges, and pure-Rust
//! image/animation writers (PNG, GIF, APNG, TIFF, OpenEXR).

use crate::MediaError;
use cut_core::{AudioExportFormat, Timeline};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Supported video, animation, image-sequence, and audio-only export codecs/formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoExportCodec {
    H264,
    H265,
    Av1,
    Vp9,
    ProRes422,
    ProRes4444,
    DnxHr,
    Gif,
    Apng,
    Webp,
    PngSequence,
    JpegSequence,
    TiffSequence,
    ExrSequence,
    AudioWav,
    AudioMp3,
    AudioAac,
    AudioFlac,
    AudioOpus,
}

impl VideoExportCodec {
    /// Parses a CLI/API codec name case-insensitively.
    pub fn parse(raw: &str) -> Result<Self, MediaError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "h264" | "avc" | "mp4" => Ok(Self::H264),
            "h265" | "hevc" => Ok(Self::H265),
            "av1" | "av01" => Ok(Self::Av1),
            "vp9" | "webm" => Ok(Self::Vp9),
            "prores" | "prores422" | "prores_422" | "prores-422" => Ok(Self::ProRes422),
            "prores4444" | "prores_4444" | "prores-4444" => Ok(Self::ProRes4444),
            "dnxhr" | "dnxhd" => Ok(Self::DnxHr),
            "gif" => Ok(Self::Gif),
            "apng" => Ok(Self::Apng),
            "webp" => Ok(Self::Webp),
            "png" | "png-seq" | "png_sequence" => Ok(Self::PngSequence),
            "jpeg" | "jpg" | "jpeg-seq" | "jpeg_sequence" => Ok(Self::JpegSequence),
            "tiff" | "tif" | "tiff-seq" | "tiff_sequence" => Ok(Self::TiffSequence),
            "exr" | "openexr" | "exr-seq" | "exr_sequence" => Ok(Self::ExrSequence),
            "wav" => Ok(Self::AudioWav),
            "mp3" => Ok(Self::AudioMp3),
            "aac" | "m4a" => Ok(Self::AudioAac),
            "flac" => Ok(Self::AudioFlac),
            "opus" => Ok(Self::AudioOpus),
            other => Err(MediaError::UnsupportedFormat(format!(
                "Unsupported codec '{other}'. Valid codecs: h264, h265, av1, vp9, prores422, prores4444, dnxhr, gif, apng, webp, png, jpeg, tiff, exr, wav, mp3, aac, flac, opus."
            ))),
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::H265 => "h265",
            Self::Av1 => "av1",
            Self::Vp9 => "vp9",
            Self::ProRes422 => "prores422",
            Self::ProRes4444 => "prores4444",
            Self::DnxHr => "dnxhr",
            Self::Gif => "gif",
            Self::Apng => "apng",
            Self::Webp => "webp",
            Self::PngSequence => "png",
            Self::JpegSequence => "jpeg",
            Self::TiffSequence => "tiff",
            Self::ExrSequence => "exr",
            Self::AudioWav => "wav",
            Self::AudioMp3 => "mp3",
            Self::AudioAac => "aac",
            Self::AudioFlac => "flac",
            Self::AudioOpus => "opus",
        }
    }

    #[must_use]
    pub fn supports_alpha(self) -> bool {
        matches!(
            self,
            Self::Vp9
                | Self::ProRes4444
                | Self::Gif
                | Self::Apng
                | Self::Webp
                | Self::PngSequence
                | Self::TiffSequence
                | Self::ExrSequence
        )
    }

    #[must_use]
    pub fn is_image_sequence(self) -> bool {
        matches!(
            self,
            Self::PngSequence | Self::JpegSequence | Self::TiffSequence | Self::ExrSequence
        )
    }

    #[must_use]
    pub fn is_audio_only(self) -> bool {
        matches!(
            self,
            Self::AudioWav
                | Self::AudioMp3
                | Self::AudioAac
                | Self::AudioFlac
                | Self::AudioOpus
        )
    }

    #[must_use]
    pub fn to_audio_export_format(self) -> Option<AudioExportFormat> {
        match self {
            Self::AudioWav => Some(AudioExportFormat::Wav24),
            Self::AudioMp3 => Some(AudioExportFormat::Mp3),
            Self::AudioAac => Some(AudioExportFormat::Aac),
            Self::AudioFlac => Some(AudioExportFormat::Flac),
            Self::AudioOpus => Some(AudioExportFormat::Opus),
            _ => None,
        }
    }

    /// Infers a sensible default codec from an output file extension.
    #[must_use]
    pub fn infer_from_path(path: &Path) -> Self {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("mp4")
            .to_ascii_lowercase()
            .as_str()
        {
            "webm" => Self::Vp9,
            "mov" => Self::ProRes422,
            "mxf" => Self::DnxHr,
            "gif" => Self::Gif,
            "apng" => Self::Apng,
            "webp" => Self::Webp,
            "png" => Self::PngSequence,
            "jpg" | "jpeg" => Self::JpegSequence,
            "tif" | "tiff" => Self::TiffSequence,
            "exr" => Self::ExrSequence,
            "wav" => Self::AudioWav,
            "mp3" => Self::AudioMp3,
            "aac" | "m4a" => Self::AudioAac,
            "flac" => Self::AudioFlac,
            "opus" => Self::AudioOpus,
            _ => Self::H264,
        }
    }
}

/// Still image format for `cut still` and image-sequence rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StillImageFormat {
    Png,
    Jpeg,
    Tiff,
    Exr,
    Webp,
}

impl StillImageFormat {
    pub fn parse(raw: &str) -> Result<Self, MediaError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "png" => Ok(Self::Png),
            "jpg" | "jpeg" => Ok(Self::Jpeg),
            "tif" | "tiff" => Ok(Self::Tiff),
            "exr" | "openexr" => Ok(Self::Exr),
            "webp" => Ok(Self::Webp),
            other => Err(MediaError::UnsupportedFormat(format!(
                "Unsupported image format '{other}'. Valid formats: png, jpeg, tiff, exr, webp."
            ))),
        }
    }

    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Tiff => "tiff",
            Self::Exr => "exr",
            Self::Webp => "webp",
        }
    }
}

/// Hardware acceleration preference for video encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HwAccelMode {
    #[default]
    None,
    Auto,
    VideoToolbox,
    Nvenc,
    Vaapi,
    Qsv,
    Amf,
}

impl HwAccelMode {
    pub fn parse(raw: &str) -> Result<Self, MediaError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "none" | "off" | "cpu" | "sw" => Ok(Self::None),
            "auto" => Ok(Self::Auto),
            "videotoolbox" | "vt" => Ok(Self::VideoToolbox),
            "nvenc" | "cuda" => Ok(Self::Nvenc),
            "vaapi" => Ok(Self::Vaapi),
            "qsv" => Ok(Self::Qsv),
            "amf" => Ok(Self::Amf),
            other => Err(MediaError::UnsupportedFormat(format!(
                "Unsupported hwaccel '{other}'. Valid values: none, auto, videotoolbox, nvenc, vaapi, qsv, amf."
            ))),
        }
    }
}

/// Platform/delivery preset configuring resolution, codec, bitrate, pixel format, and audio settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportPreset {
    Youtube,
    ShortsReelsTikTok,
    FourK,
    ProResMaster,
    WebAlpha,
}

impl ExportPreset {
    pub fn parse(raw: &str) -> Result<Self, MediaError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "youtube" | "yt" | "1080p" => Ok(Self::Youtube),
            "shorts" | "reels" | "tiktok" | "vertical" | "9:16" => Ok(Self::ShortsReelsTikTok),
            "4k" | "uhd" | "2160p" => Ok(Self::FourK),
            "prores" | "master" | "broadcast" => Ok(Self::ProResMaster),
            "web-alpha" | "alpha" | "vp9-alpha" => Ok(Self::WebAlpha),
            other => Err(MediaError::UnsupportedFormat(format!(
                "Unsupported preset '{other}'. Valid presets: youtube, shorts, reels, tiktok, 4k, prores, web-alpha."
            ))),
        }
    }

    #[must_use]
    pub fn target_dimensions(self) -> Option<(u32, u32)> {
        match self {
            Self::Youtube => Some((1920, 1080)),
            Self::ShortsReelsTikTok => Some((1080, 1920)),
            Self::FourK => Some((3840, 2160)),
            Self::ProResMaster => None,
            Self::WebAlpha => None,
        }
    }

    #[must_use]
    pub fn default_codec(self) -> VideoExportCodec {
        match self {
            Self::Youtube | Self::ShortsReelsTikTok => VideoExportCodec::H264,
            Self::FourK => VideoExportCodec::H265,
            Self::ProResMaster => VideoExportCodec::ProRes422,
            Self::WebAlpha => VideoExportCodec::Vp9,
        }
    }

    #[must_use]
    pub fn default_bitrate(self) -> &'static str {
        match self {
            Self::Youtube => "12M",
            Self::ShortsReelsTikTok => "10M",
            Self::FourK => "35M",
            Self::ProResMaster => "120M",
            Self::WebAlpha => "8M",
        }
    }

    #[must_use]
    pub fn default_pixel_format(self) -> &'static str {
        match self {
            Self::Youtube | Self::ShortsReelsTikTok => "yuv420p",
            Self::FourK => "yuv420p10le",
            Self::ProResMaster => "yuv422p10le",
            Self::WebAlpha => "yuva420p",
        }
    }
}

/// HDR10 / HLG container signaling metadata (`--hdr-metadata`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HdrMetadataSpec {
    /// Transfer characteristic: `smpte2084` (PQ) or `arib-std-b67` (HLG).
    pub transfer: String,
    /// Color primaries (typically `bt2020`).
    pub primaries: String,
    /// Color matrix coefficients (typically `bt2020nc`).
    pub colorspace: String,
    /// Maximum Content Light Level (nits).
    pub max_cll: u32,
    /// Maximum Frame-Average Light Level (nits).
    pub max_fall: u32,
}

impl HdrMetadataSpec {
    /// Parses strings such as `"pq"`, `"hlg"`, `"hdr10"`, or `"pq:bt2020:1000:400"`.
    pub fn parse(raw: &str) -> Result<Self, MediaError> {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower == "hdr10" || lower == "pq" {
            return Ok(Self {
                transfer: "smpte2084".into(),
                primaries: "bt2020".into(),
                colorspace: "bt2020nc".into(),
                max_cll: 1000,
                max_fall: 400,
            });
        }
        if lower == "hlg" {
            return Ok(Self {
                transfer: "arib-std-b67".into(),
                primaries: "bt2020".into(),
                colorspace: "bt2020nc".into(),
                max_cll: 1000,
                max_fall: 400,
            });
        }
        let parts: Vec<&str> = lower.split(':').collect();
        let transfer = match parts.first().copied().unwrap_or("") {
            "pq" | "smpte2084" | "hdr10" => "smpte2084",
            "hlg" | "arib-std-b67" => "arib-std-b67",
            other => {
                return Err(MediaError::UnsupportedFormat(format!(
                    "Invalid HDR transfer '{other}'. Expected 'pq', 'hlg', or 'pq:bt2020:1000:400'."
                )));
            }
        };
        let primaries = parts.get(1).copied().unwrap_or("bt2020");
        let max_cll = parts
            .get(2)
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1000);
        let max_fall = parts
            .get(3)
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(400);
        Ok(Self {
            transfer: transfer.into(),
            primaries: primaries.into(),
            colorspace: "bt2020nc".into(),
            max_cll,
            max_fall,
        })
    }

    #[must_use]
    pub fn ffmpeg_args(&self) -> Vec<String> {
        vec![
            "-color_primaries".into(),
            self.primaries.clone(),
            "-color_trc".into(),
            self.transfer.clone(),
            "-colorspace".into(),
            self.colorspace.clone(),
            "-metadata".into(),
            format!("hdr_max_cll={}", self.max_cll),
            "-metadata".into(),
            format!("hdr_max_fall={}", self.max_fall),
        ]
    }
}

/// Inclusive frame range specification parsed from `--frames` (`"0-59"`, `"10..20"`, `"5"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameRangeSpec {
    pub start_frame: u64,
    pub end_frame: u64,
}

impl FrameRangeSpec {
    pub fn parse(raw: &str) -> Result<Self, MediaError> {
        let s = raw.trim();
        if let Some((a, b)) = s.split_once("..=").or_else(|| s.split_once('-')) {
            let start = a.trim().parse::<u64>().map_err(|_| {
                MediaError::UnsupportedFormat(format!("Invalid frame range start in '{raw}'."))
            })?;
            let end = b.trim().parse::<u64>().map_err(|_| {
                MediaError::UnsupportedFormat(format!("Invalid frame range end in '{raw}'."))
            })?;
            if end < start {
                return Err(MediaError::UnsupportedFormat(format!(
                    "Frame range end ({end}) is smaller than start ({start})."
                )));
            }
            return Ok(Self {
                start_frame: start,
                end_frame: end,
            });
        }
        if let Some((a, b)) = s.split_once("..") {
            let start = a.trim().parse::<u64>().map_err(|_| {
                MediaError::UnsupportedFormat(format!("Invalid frame range start in '{raw}'."))
            })?;
            let end_excl = b.trim().parse::<u64>().map_err(|_| {
                MediaError::UnsupportedFormat(format!("Invalid frame range end in '{raw}'."))
            })?;
            if end_excl <= start {
                return Err(MediaError::UnsupportedFormat(format!(
                    "Exclusive frame range '{raw}' is empty."
                )));
            }
            return Ok(Self {
                start_frame: start,
                end_frame: end_excl - 1,
            });
        }
        let single = s.parse::<u64>().map_err(|_| {
            MediaError::UnsupportedFormat(format!(
                "Invalid frame range '{raw}'. Expected N, A-B, or A..B."
            ))
        })?;
        Ok(Self {
            start_frame: single,
            end_frame: single,
        })
    }

    /// Returns the deterministic ordered frame indices for this range with `every_nth_frame` stride.
    #[must_use]
    pub fn frames_with_stride(self, every_nth_frame: u64) -> Vec<u64> {
        let step = every_nth_frame.max(1);
        let mut out = Vec::new();
        let mut f = self.start_frame;
        while f <= self.end_frame {
            out.push(f);
            match f.checked_add(step) {
                Some(next) => f = next,
                None => break,
            }
        }
        out
    }
}

/// Chapter marker exported into container metadata when `--chapters-from-markers` is set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterMarker {
    pub title: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// Extracts sorted, non-overlapping container chapters from timeline markers.
#[must_use]
pub fn chapters_from_timeline_markers(
    timeline: &Timeline,
    total_frames: u64,
) -> Vec<ChapterMarker> {
    let fps = f64::from(timeline.fps.max(1));
    let total_ms = ((total_frames as f64) * 1000.0 / fps).round() as u64;
    let mut markers = timeline.markers.clone();
    markers.sort_by_key(|m| m.start_frame);

    let mut chapters = Vec::with_capacity(markers.len());
    for (idx, m) in markers.iter().enumerate() {
        let start_ms = ((m.start_frame as f64) * 1000.0 / fps).round() as u64;
        let next_start_ms = markers
            .get(idx + 1)
            .map(|n| ((n.start_frame as f64) * 1000.0 / fps).round() as u64)
            .unwrap_or(total_ms);
        let explicit_end_ms =
            (((m.start_frame + m.duration_frames.max(1)) as f64) * 1000.0 / fps).round() as u64;
        let end_ms = if m.duration_frames > 1 {
            explicit_end_ms.min(next_start_ms.max(start_ms + 1))
        } else {
            next_start_ms.max(start_ms + 1)
        };
        chapters.push(ChapterMarker {
            title: m.label.clone(),
            start_ms,
            end_ms,
        });
    }
    chapters
}

/// Serializes chapters into FFmpeg `ffmetadata` format.
#[must_use]
pub fn format_ffmetadata_chapters(chapters: &[ChapterMarker]) -> String {
    let mut out = String::from(";FFMETADATA1\n");
    for ch in chapters {
        let escaped = ch
            .title
            .replace('\\', "\\\\")
            .replace('=', "\\=")
            .replace(';', "\\;")
            .replace('#', "\\#")
            .replace('\n', " ");
        out.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\ntitle={escaped}\n",
            ch.start_ms, ch.end_ms
        ));
    }
    out
}

/// Parses a human-readable bitrate string (`"8M"`, `"2500k"`, `"5000000"`) into bits/sec.
pub fn parse_bitrate_bps(raw: &str) -> Result<u64, MediaError> {
    let s = raw.trim().to_ascii_lowercase();
    if let Some(num) = s.strip_suffix('m') {
        let val = num.parse::<f64>().map_err(|_| {
            MediaError::UnsupportedFormat(format!("Invalid bitrate '{raw}'."))
        })?;
        Ok((val * 1_000_000.0).round().max(1000.0) as u64)
    } else if let Some(num) = s.strip_suffix('k') {
        let val = num.parse::<f64>().map_err(|_| {
            MediaError::UnsupportedFormat(format!("Invalid bitrate '{raw}'."))
        })?;
        Ok((val * 1_000.0).round().max(1000.0) as u64)
    } else {
        s.parse::<u64>()
            .map_err(|_| MediaError::UnsupportedFormat(format!("Invalid bitrate '{raw}'.")))
    }
}

// ---------------------------------------------------------------------------
// Pure-Rust Image & Animation Encoders (zero temp files, deterministic bytes)
// ---------------------------------------------------------------------------

/// Encodes straight RGBA8 pixels to deterministic PNG bytes.
pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, MediaError> {
    let expected = (width as usize) * (height as usize) * 4;
    if rgba.len() != expected {
        return Err(MediaError::InvalidFrameBuffer {
            expected,
            actual: rgba.len(),
        });
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| MediaError::Ffmpeg(format!("PNG header encode failed: {e}")))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| MediaError::Ffmpeg(format!("PNG data encode failed: {e}")))?;
    }
    Ok(out)
}

/// Encodes an uncompressed baseline RGBA8 TIFF image in pure safe Rust.
pub fn encode_tiff_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, MediaError> {
    let expected = (width as usize) * (height as usize) * 4;
    if rgba.len() != expected {
        return Err(MediaError::InvalidFrameBuffer {
            expected,
            actual: rgba.len(),
        });
    }
    let pixel_offset = 8u32;
    let pixel_len = u32::try_from(rgba.len()).map_err(|_| {
        MediaError::UnsupportedFormat("TIFF frame exceeds 4 GiB classic TIFF limit.".into())
    })?;
    let bps_offset = pixel_offset + pixel_len;
    let ifd_offset = bps_offset + 8;

    let mut out = Vec::with_capacity(ifd_offset as usize + 160);
    // Little-endian TIFF header ("II", 42, IFD offset)
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&ifd_offset.to_le_bytes());
    // Pixel data
    out.extend_from_slice(rgba);
    // BitsPerSample array: [8, 8, 8, 8]
    for _ in 0..4 {
        out.extend_from_slice(&8u16.to_le_bytes());
    }

    let entries: [(u16, u16, u32, u32); 10] = [
        (256, 4, 1, width),         // ImageWidth (LONG)
        (257, 4, 1, height),        // ImageLength (LONG)
        (258, 3, 4, bps_offset),    // BitsPerSample (4x SHORT)
        (259, 3, 1, 1),             // Compression = None
        (262, 3, 1, 2),             // PhotometricInterpretation = RGB
        (273, 4, 1, pixel_offset),  // StripOffsets
        (277, 3, 1, 4),             // SamplesPerPixel = 4 (RGBA)
        (278, 4, 1, height),        // RowsPerStrip
        (279, 4, 1, pixel_len),     // StripByteCounts
        (338, 3, 1, 2),             // ExtraSamples = Unassociated Alpha
    ];

    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (tag, typ, count, val) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&typ.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&val.to_le_bytes());
    }
    // Next IFD offset = 0
    out.extend_from_slice(&0u32.to_le_bytes());
    Ok(out)
}

/// Encodes a standard uncompressed 32-bit float linear RGBA OpenEXR 2.0 scanline image in pure safe Rust.
pub fn encode_exr_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, MediaError> {
    let expected = (width as usize) * (height as usize) * 4;
    if rgba.len() != expected {
        return Err(MediaError::InvalidFrameBuffer {
            expected,
            actual: rgba.len(),
        });
    }
    let w = width as i32;
    let h = height as i32;
    let mut out = Vec::new();
    // OpenEXR magic number + version 2 (single-part scanline)
    out.extend_from_slice(&0x0131_2f76u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());

    // Attribute helper
    let write_attr = |buf: &mut Vec<u8>, name: &str, typ: &str, payload: &[u8]| {
        buf.extend_from_slice(name.as_bytes());
        buf.push(0);
        buf.extend_from_slice(typ.as_bytes());
        buf.push(0);
        buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(payload);
    };

    // channels (alphabetical order A, B, G, R as required by OpenEXR spec; pixel_type=2 => FLOAT)
    let mut chlist = Vec::new();
    for ch_name in ["A", "B", "G", "R"] {
        chlist.extend_from_slice(ch_name.as_bytes());
        chlist.push(0);
        chlist.extend_from_slice(&2i32.to_le_bytes()); // FLOAT
        chlist.push(0); // pLinear
        chlist.extend_from_slice(&[0, 0, 0]); // reserved
        chlist.extend_from_slice(&1i32.to_le_bytes()); // xSampling
        chlist.extend_from_slice(&1i32.to_le_bytes()); // ySampling
    }
    chlist.push(0);
    write_attr(&mut out, "channels", "chlist", &chlist);
    write_attr(&mut out, "compression", "compression", &[0u8]); // NO_COMPRESSION

    let mut box2i = Vec::with_capacity(16);
    box2i.extend_from_slice(&0i32.to_le_bytes());
    box2i.extend_from_slice(&0i32.to_le_bytes());
    box2i.extend_from_slice(&(w - 1).to_le_bytes());
    box2i.extend_from_slice(&(h - 1).to_le_bytes());
    write_attr(&mut out, "dataWindow", "box2i", &box2i);
    write_attr(&mut out, "displayWindow", "box2i", &box2i);
    write_attr(&mut out, "lineOrder", "lineOrder", &[0u8]); // INCREASING_Y
    write_attr(&mut out, "pixelAspectRatio", "float", &1.0f32.to_le_bytes());
    let mut swc = Vec::with_capacity(8);
    swc.extend_from_slice(&0.0f32.to_le_bytes());
    swc.extend_from_slice(&0.0f32.to_le_bytes());
    write_attr(&mut out, "screenWindowCenter", "v2f", &swc);
    write_attr(&mut out, "screenWindowWidth", "float", &1.0f32.to_le_bytes());
    out.push(0); // end of header

    let row_channel_bytes = (width as usize) * 4;
    let scanline_payload_bytes = row_channel_bytes * 4;
    let scanline_block_bytes = 8 + scanline_payload_bytes;
    let offset_table_start = out.len();
    let data_start = offset_table_start + (height as usize) * 8;

    for y in 0..(height as usize) {
        let off = (data_start + y * scanline_block_bytes) as u64;
        out.extend_from_slice(&off.to_le_bytes());
    }

    let srgb_to_linear = |u: u8| -> f32 {
        let s = f32::from(u) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };

    for y in 0..(height as usize) {
        out.extend_from_slice(&(y as i32).to_le_bytes());
        out.extend_from_slice(&(scanline_payload_bytes as i32).to_le_bytes());
        let row_start = y * (width as usize) * 4;
        // Channel A (linear alpha)
        for x in 0..(width as usize) {
            let a = f32::from(rgba[row_start + x * 4 + 3]) / 255.0;
            out.extend_from_slice(&a.to_le_bytes());
        }
        // Channel B
        for x in 0..(width as usize) {
            let b = srgb_to_linear(rgba[row_start + x * 4 + 2]);
            out.extend_from_slice(&b.to_le_bytes());
        }
        // Channel G
        for x in 0..(width as usize) {
            let g = srgb_to_linear(rgba[row_start + x * 4 + 1]);
            out.extend_from_slice(&g.to_le_bytes());
        }
        // Channel R
        for x in 0..(width as usize) {
            let r = srgb_to_linear(rgba[row_start + x * 4]);
            out.extend_from_slice(&r.to_le_bytes());
        }
    }

    Ok(out)
}

/// Encodes a deterministic animated GIF from RGBA8 frames in pure safe Rust (`gif` crate).
pub fn encode_gif_animation(
    width: u16,
    height: u16,
    fps: u32,
    frames: &[Vec<u8>],
) -> Result<Vec<u8>, MediaError> {
    if frames.is_empty() {
        return Err(MediaError::EmptyTimeline);
    }
    let delay_cs = ((100.0 / f64::from(fps.max(1))).round() as u16).max(1);
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, width, height, &[])
            .map_err(|e| MediaError::Ffmpeg(format!("GIF encoder init failed: {e}")))?;
        encoder
            .set_repeat(gif::Repeat::Infinite)
            .map_err(|e| MediaError::Ffmpeg(format!("GIF repeat failed: {e}")))?;
        for rgba in frames {
            let mut copy = rgba.clone();
            let mut frame = gif::Frame::from_rgba_speed(width, height, &mut copy, 10);
            frame.delay = delay_cs;
            encoder
                .write_frame(&frame)
                .map_err(|e| MediaError::Ffmpeg(format!("GIF frame encode failed: {e}")))?;
        }
    }
    Ok(out)
}

/// Encodes a deterministic animated PNG (APNG) from RGBA8 frames in pure safe Rust (`png` crate).
pub fn encode_apng_animation(
    width: u32,
    height: u32,
    fps: u32,
    frames: &[Vec<u8>],
) -> Result<Vec<u8>, MediaError> {
    if frames.is_empty() {
        return Err(MediaError::EmptyTimeline);
    }
    let num_frames = u32::try_from(frames.len()).unwrap_or(u32::MAX);
    let delay_den = u16::try_from(fps.clamp(1, 65535)).unwrap_or(30);
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .set_animated(num_frames, 0)
            .map_err(|e| MediaError::Ffmpeg(format!("APNG setup failed: {e}")))?;
        encoder
            .set_frame_delay(1, delay_den)
            .map_err(|e| MediaError::Ffmpeg(format!("APNG delay failed: {e}")))?;
        let mut writer = encoder
            .write_header()
            .map_err(|e| MediaError::Ffmpeg(format!("APNG header failed: {e}")))?;
        for rgba in frames {
            writer
                .write_image_data(rgba)
                .map_err(|e| MediaError::Ffmpeg(format!("APNG frame write failed: {e}")))?;
        }
    }
    Ok(out)
}

/// Scales an RGBA8 buffer deterministically using bilinear resampling when `scale != 1.0`.
#[must_use]
pub fn scale_rgba_bilinear(
    src_w: u32,
    src_h: u32,
    rgba: &[u8],
    dst_w: u32,
    dst_h: u32,
) -> Vec<u8> {
    if src_w == dst_w && src_h == dst_h {
        return rgba.to_vec();
    }
    let sw = src_w.max(1) as usize;
    let sh = src_h.max(1) as usize;
    let dw = dst_w.max(1) as usize;
    let dh = dst_h.max(1) as usize;
    let mut out = vec![0u8; dw * dh * 4];
    let rx = sw as f64 / dw as f64;
    let ry = sh as f64 / dh as f64;
    for y in 0..dh {
        let fy = ((y as f64 + 0.5) * ry - 0.5).clamp(0.0, (sh - 1) as f64);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = fy - y0 as f64;
        for x in 0..dw {
            let fx = ((x as f64 + 0.5) * rx - 0.5).clamp(0.0, (sw - 1) as f64);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let wx = fx - x0 as f64;

            let i00 = (y0 * sw + x0) * 4;
            let i10 = (y0 * sw + x1) * 4;
            let i01 = (y1 * sw + x0) * 4;
            let i11 = (y1 * sw + x1) * 4;
            let dst = (y * dw + x) * 4;
            for c in 0..4 {
                let top = f64::from(rgba[i00 + c]) * (1.0 - wx) + f64::from(rgba[i10 + c]) * wx;
                let bot = f64::from(rgba[i01 + c]) * (1.0 - wx) + f64::from(rgba[i11 + c]) * wx;
                out[dst + c] = (top * (1.0 - wy) + bot * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}
