//! Detailed media import inspection covering VFR, rotation metadata, HDR signaling,
//! 10-bit/high-bit-depth pixel formats, alpha channels, and interlaced scan orders.

use crate::MediaError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::process::Command as ProcessCommand;

/// Detailed video/audio stream metadata extracted during import probing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetailedMediaProbe {
    pub codec_name: String,
    pub width: u32,
    pub height: u32,
    /// Display dimensions after applying container rotation metadata (90°/270° swap W/H).
    pub display_width: u32,
    pub display_height: u32,
    pub avg_fps: f64,
    pub nominal_fps: f64,
    pub is_vfr: bool,
    pub rotation_deg: i32,
    pub pixel_format: String,
    pub bit_depth: u8,
    pub has_alpha: bool,
    pub is_hdr: bool,
    pub color_primaries: Option<String>,
    pub color_transfer: Option<String>,
    pub color_space: Option<String>,
    pub field_order: String,
    pub is_interlaced: bool,
    pub duration_secs: f64,
    pub has_audio: bool,
    pub audio_codec: Option<String>,
    pub audio_sample_rate: Option<u32>,
    pub audio_channels: Option<u32>,
}

/// Probes a media file via `ffprobe -print_format json` and classifies VFR, rotation, HDR,
/// 10-bit depth, alpha channel, and interlaced scan order.
pub fn probe_media_detailed(path: &Path) -> Result<DetailedMediaProbe, MediaError> {
    let out = ProcessCommand::new("ffprobe")
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_streams",
            "-show_format",
        ])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(MediaError::Ffmpeg(format!(
            "ffprobe failed with status {}: {}",
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    let json_str = String::from_utf8_lossy(&out.stdout);
    parse_ffprobe_json(&json_str)
}

/// Pure-Rust parser for `ffprobe -show_streams -show_format -print_format json` output.
pub fn parse_ffprobe_json(json_str: &str) -> Result<DetailedMediaProbe, MediaError> {
    let root: Value = serde_json::from_str(json_str)
        .map_err(|e| MediaError::Ffmpeg(format!("Invalid ffprobe JSON: {e}")))?;
    let streams = root
        .get("streams")
        .and_then(Value::as_array)
        .ok_or(MediaError::NoVideoStream)?;

    let video = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some("video"))
        .ok_or(MediaError::NoVideoStream)?;
    let audio = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some("audio"));

    let width = video.get("width").and_then(Value::as_u64).unwrap_or(0) as u32;
    let height = video.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
    let codec_name = video
        .get("codec_name")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();

    let avg_fps = parse_rational(
        video
            .get("avg_frame_rate")
            .and_then(Value::as_str)
            .unwrap_or("30/1"),
    )
    .unwrap_or(30.0);
    let nominal_fps = parse_rational(
        video
            .get("r_frame_rate")
            .and_then(Value::as_str)
            .unwrap_or("30/1"),
    )
    .unwrap_or(avg_fps);
    let is_vfr = avg_fps > 0.0 && nominal_fps > 0.0 && ((avg_fps - nominal_fps).abs() / nominal_fps) > 0.02;

    let rotation_deg = extract_rotation_degrees(video);
    let (display_width, display_height) = if rotation_deg == 90 || rotation_deg == 270 {
        (height, width)
    } else {
        (width, height)
    };

    let pixel_format = video
        .get("pix_fmt")
        .and_then(Value::as_str)
        .unwrap_or("yuv420p")
        .to_string();
    let bit_depth = infer_bit_depth(
        &pixel_format,
        video
            .get("bits_per_raw_sample")
            .and_then(|v| v.as_str().and_then(|s| s.parse::<u8>().ok()).or_else(|| v.as_u64().map(|n| n as u8))),
    );
    let has_alpha = pixel_format_has_alpha(&pixel_format);

    let color_primaries = video
        .get("color_primaries")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let color_transfer = video
        .get("color_transfer")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let color_space = video
        .get("color_space")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let is_hdr = matches!(
        color_transfer.as_deref(),
        Some("smpte2084" | "arib-std-b67" | "smpte428")
    ) || matches!(color_primaries.as_deref(), Some("bt2020"));

    let field_order = video
        .get("field_order")
        .and_then(Value::as_str)
        .unwrap_or("progressive")
        .to_string();
    let is_interlaced = matches!(
        field_order.to_ascii_lowercase().as_str(),
        "tt" | "bb" | "tb" | "bt"
    );

    let duration_secs = video
        .get("duration")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok())
        .or_else(|| {
            root.get("format")
                .and_then(|f| f.get("duration"))
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<f64>().ok())
        })
        .unwrap_or(0.0);

    let (has_audio, audio_codec, audio_sample_rate, audio_channels) = if let Some(a) = audio {
        (
            true,
            a.get("codec_name")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            a.get("sample_rate")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<u32>().ok()),
            a.get("channels").and_then(Value::as_u64).map(|n| n as u32),
        )
    } else {
        (false, None, None, None)
    };

    Ok(DetailedMediaProbe {
        codec_name,
        width,
        height,
        display_width,
        display_height,
        avg_fps,
        nominal_fps,
        is_vfr,
        rotation_deg,
        pixel_format,
        bit_depth,
        has_alpha,
        is_hdr,
        color_primaries,
        color_transfer,
        color_space,
        field_order,
        is_interlaced,
        duration_secs,
        has_audio,
        audio_codec,
        audio_sample_rate,
        audio_channels,
    })
}

/// Builds deterministic FFmpeg import normalization filter chain for VFR -> CFR, deinterlacing,
/// rotation correction, and HDR/10-bit/alpha handling.
#[must_use]
pub fn build_import_normalization_filters(
    probe: &DetailedMediaProbe,
    target_fps: Option<u32>,
    preserve_alpha: bool,
) -> Vec<String> {
    let mut filters = Vec::new();
    if probe.is_interlaced {
        // Bob/frame deinterlace via LGPL bwdif filter
        filters.push("bwdif=mode=0:parity=-1:deint=all".to_string());
    }
    match probe.rotation_deg {
        90 => filters.push("transpose=1".to_string()),
        180 => filters.push("hflip,vflip".to_string()),
        270 => filters.push("transpose=2".to_string()),
        _ => {}
    }
    if probe.is_vfr {
        let fps = target_fps.unwrap_or_else(|| probe.avg_fps.round().clamp(1.0, 240.0) as u32);
        filters.push(format!("fps={fps}"));
    }
    if probe.is_hdr {
        filters.push("zscale=t=linear:npl=100,format=gbrpf32le,tonemap=hable,zscale=t=bt709:m=bt709:r=tv".to_string());
    }
    if preserve_alpha && probe.has_alpha {
        filters.push("format=rgba".to_string());
    } else {
        filters.push("format=rgba".to_string());
    }
    filters
}

fn parse_rational(raw: &str) -> Option<f64> {
    if let Some((n, d)) = raw.split_once('/') {
        let num = n.trim().parse::<f64>().ok()?;
        let den = d.trim().parse::<f64>().ok()?;
        if den > 0.0 && num >= 0.0 {
            Some(num / den)
        } else {
            None
        }
    } else {
        raw.trim().parse::<f64>().ok()
    }
}

fn extract_rotation_degrees(video: &Value) -> i32 {
    if let Some(rot_tag) = video
        .get("tags")
        .and_then(|t| t.get("rotate"))
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<i32>().ok())
    {
        return rot_tag.rem_euclid(360);
    }
    if let Some(side_list) = video.get("side_data_list").and_then(Value::as_array) {
        for item in side_list {
            if let Some(rot) = item.get("rotation").and_then(Value::as_i64) {
                return ((-rot) as i32).rem_euclid(360);
            }
        }
    }
    0
}

fn infer_bit_depth(pix_fmt: &str, bits_per_raw: Option<u8>) -> u8 {
    if let Some(b) = bits_per_raw {
        if b >= 8 {
            return b;
        }
    }
    let lower = pix_fmt.to_ascii_lowercase();
    if lower.contains("16") || lower.contains("f32") {
        16
    } else if lower.contains("12") {
        12
    } else if lower.contains("10") || lower.contains("p010") {
        10
    } else {
        8
    }
}

fn pixel_format_has_alpha(pix_fmt: &str) -> bool {
    let lower = pix_fmt.to_ascii_lowercase();
    lower.contains("rgba")
        || lower.contains("bgra")
        || lower.contains("argb")
        || lower.contains("abgr")
        || lower.contains("yuva")
        || lower.contains("gbrap")
        || lower.contains("ya8")
        || lower.contains("ya16")
}
