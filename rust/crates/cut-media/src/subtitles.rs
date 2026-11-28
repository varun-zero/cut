use crate::MediaError;
use cut_core::CaptionCue;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Supported subtitle container/text formats for import and export.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleFormat {
    Srt,
    Vtt,
    Ass,
    Ssa,
    Lrc,
}

impl SubtitleFormat {
    pub fn from_extension(ext: &str) -> Result<Self, MediaError> {
        match ext
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "srt" => Ok(Self::Srt),
            "vtt" | "webvtt" => Ok(Self::Vtt),
            "ass" => Ok(Self::Ass),
            "ssa" => Ok(Self::Ssa),
            "lrc" => Ok(Self::Lrc),
            other => Err(MediaError::UnsupportedFormat(format!(
                "Unsupported subtitle format '{other}'. Expected srt, vtt, ass, ssa, or lrc."
            ))),
        }
    }

    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Self::Srt => "srt",
            Self::Vtt => "vtt",
            Self::Ass => "ass",
            Self::Ssa => "ssa",
            Self::Lrc => "lrc",
        }
    }
}

/// Format-agnostic timed subtitle cue with millisecond timestamps.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubtitleCue {
    pub index: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    #[serde(default)]
    pub speaker: Option<String>,
    #[serde(default)]
    pub style: Option<String>,
}

/// Parses SRT, WebVTT, ASS, SSA, or LRC text into structured subtitle cues.
pub fn parse_subtitles(
    content: &str,
    format: SubtitleFormat,
) -> Result<Vec<SubtitleCue>, MediaError> {
    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    match format {
        SubtitleFormat::Srt => parse_srt(&normalized),
        SubtitleFormat::Vtt => parse_vtt(&normalized),
        SubtitleFormat::Ass | SubtitleFormat::Ssa => parse_ass_ssa(&normalized),
        SubtitleFormat::Lrc => parse_lrc(&normalized),
    }
}

/// Serializes subtitle cues into valid SRT, WebVTT, ASS, SSA, or LRC text.
#[must_use]
pub fn serialize_subtitles(cues: &[SubtitleCue], format: SubtitleFormat) -> String {
    match format {
        SubtitleFormat::Srt => serialize_srt(cues),
        SubtitleFormat::Vtt => serialize_vtt(cues),
        SubtitleFormat::Ass => serialize_ass_ssa(cues, true),
        SubtitleFormat::Ssa => serialize_ass_ssa(cues, false),
        SubtitleFormat::Lrc => serialize_lrc(cues),
    }
}

/// Converts millisecond `SubtitleCue` entries into frame-accurate `cut_core::CaptionCue` entries.
#[must_use]
pub fn cues_to_caption_cues(cues: &[SubtitleCue], fps: u32) -> Vec<CaptionCue> {
    let fps_f = f64::from(fps.max(1));
    cues.iter()
        .enumerate()
        .map(|(i, c)| {
            let start_frame = ((c.start_ms as f64 / 1000.0) * fps_f).round() as u64;
            let raw_end = ((c.end_ms as f64 / 1000.0) * fps_f).round() as u64;
            let end_frame = raw_end.max(start_frame + 1);
            CaptionCue {
                id: format!("cap_{}", i + 1),
                start_frame,
                end_frame,
                text: c.text.clone(),
                speaker: c.speaker.clone(),
            }
        })
        .collect()
}

/// Converts timeline `CaptionCue` entries into millisecond `SubtitleCue` entries for export.
#[must_use]
pub fn caption_cues_to_subtitles(cues: &[CaptionCue], fps: u32) -> Vec<SubtitleCue> {
    let fps_f = f64::from(fps.max(1));
    cues.iter()
        .enumerate()
        .map(|(i, c)| {
            let start_ms = ((c.start_frame as f64 / fps_f) * 1000.0).round() as u64;
            let raw_end = ((c.end_frame as f64 / fps_f) * 1000.0).round() as u64;
            let end_ms = raw_end.max(start_ms + 10);
            SubtitleCue {
                index: i + 1,
                start_ms,
                end_ms,
                text: c.text.clone(),
                speaker: c.speaker.clone(),
                style: None,
            }
        })
        .collect()
}

/// Builds FFmpeg CLI arguments to mux a soft subtitle stream into an MP4, MOV, or MKV container.
pub fn build_soft_subtitle_mux_args(
    video_path: &Path,
    subtitle_path: &Path,
    output_path: &Path,
    language: &str,
) -> Result<Vec<String>, MediaError> {
    let out_ext = output_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let sub_ext = subtitle_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("srt")
        .to_ascii_lowercase();
    let sub_codec = match out_ext.as_str() {
        "mp4" | "mov" | "m4v" => "mov_text",
        "mkv" => {
            if sub_ext == "ass" || sub_ext == "ssa" {
                "ass"
            } else {
                "srt"
            }
        }
        "webm" => "webvtt",
        other => {
            return Err(MediaError::UnsupportedFormat(format!(
                "Soft subtitle muxing is unsupported for container '.{other}'."
            )))
        }
    };
    let lang = if language.trim().is_empty() {
        "eng"
    } else {
        language.trim()
    };
    Ok(vec![
        "-y".to_string(),
        "-i".to_string(),
        video_path.display().to_string(),
        "-i".to_string(),
        subtitle_path.display().to_string(),
        "-c:v".to_string(),
        "copy".to_string(),
        "-c:a".to_string(),
        "copy".to_string(),
        "-c:s".to_string(),
        sub_codec.to_string(),
        "-metadata:s:s:0".to_string(),
        format!("language={lang}"),
        output_path.display().to_string(),
    ])
}

fn parse_hms_ms(raw: &str) -> Result<u64, MediaError> {
    let cleaned = raw.trim().replace(',', ".");
    let parts: Vec<&str> = cleaned.split(':').collect();
    let (h, m, sec_part) = match parts.len() {
        3 => (parts[0], parts[1], parts[2]),
        2 => ("0", parts[0], parts[1]),
        _ => {
            return Err(MediaError::Interchange(format!(
                "Invalid subtitle timestamp '{raw}'."
            )))
        }
    };
    let hours: u64 = h
        .parse()
        .map_err(|_| MediaError::Interchange(format!("Invalid hours in '{raw}'.")))?;
    let mins: u64 = m
        .parse()
        .map_err(|_| MediaError::Interchange(format!("Invalid minutes in '{raw}'.")))?;
    let mut sec_split = sec_part.split('.');
    let secs: u64 = sec_split
        .next()
        .unwrap_or("0")
        .parse()
        .map_err(|_| MediaError::Interchange(format!("Invalid seconds in '{raw}'.")))?;
    let frac_str = sec_split.next().unwrap_or("0");
    let ms: u64 = match frac_str.len() {
        0 => 0,
        1 => frac_str.parse::<u64>().unwrap_or(0) * 100,
        2 => frac_str.parse::<u64>().unwrap_or(0) * 10,
        _ => frac_str[..3].parse::<u64>().unwrap_or(0),
    };
    Ok(((hours * 60 + mins) * 60 + secs) * 1000 + ms)
}

fn format_hms_ms(ms: u64, decimal_sep: char) -> String {
    let total_secs = ms / 1000;
    let rem_ms = ms % 1000;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    format!("{hours:02}:{mins:02}:{secs:02}{decimal_sep}{rem_ms:03}")
}

fn format_ass_time(ms: u64) -> String {
    let total_cs = ms / 10;
    let cs = total_cs % 100;
    let total_secs = total_cs / 100;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    format!("{hours}:{mins:02}:{secs:02}.{cs:02}")
}

fn parse_srt(input: &str) -> Result<Vec<SubtitleCue>, MediaError> {
    let mut cues = Vec::new();
    for block in input.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.trim().is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let time_line_idx = lines
            .iter()
            .position(|l| l.contains("-->"))
            .ok_or_else(|| {
                MediaError::Interchange(format!("SRT block missing '-->' timing line: {block}"))
            })?;
        let mut parts = lines[time_line_idx].split("-->");
        let start_str = parts.next().unwrap_or("").trim();
        let end_str = parts
            .next()
            .unwrap_or("")
            .split_whitespace()
            .next()
            .unwrap_or("");
        let start_ms = parse_hms_ms(start_str)?;
        let end_ms = parse_hms_ms(end_str)?;
        let text = lines[time_line_idx + 1..].join("\n").trim().to_string();
        if !text.is_empty() && end_ms > start_ms {
            cues.push(SubtitleCue {
                index: cues.len() + 1,
                start_ms,
                end_ms,
                text,
                speaker: None,
                style: None,
            });
        }
    }
    Ok(cues)
}

fn serialize_srt(cues: &[SubtitleCue]) -> String {
    let mut out = String::new();
    for (i, cue) in cues.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n",
            i + 1,
            format_hms_ms(cue.start_ms, ','),
            format_hms_ms(cue.end_ms, ','),
            cue.text
        ));
    }
    out
}

fn parse_vtt(input: &str) -> Result<Vec<SubtitleCue>, MediaError> {
    let trimmed = input.trim_start_matches('\u{feff}').trim();
    if !trimmed.starts_with("WEBVTT") {
        return Err(MediaError::Interchange(
            "WebVTT file must begin with 'WEBVTT' header.".to_string(),
        ));
    }
    let mut cues = Vec::new();
    for block in trimmed.split("\n\n").skip(1) {
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.trim().is_empty())
            .collect();
        if lines.is_empty() || lines[0].starts_with("NOTE") || lines[0].starts_with("STYLE") {
            continue;
        }
        let Some(time_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let mut parts = lines[time_idx].split("-->");
        let start_str = parts.next().unwrap_or("").trim();
        let end_str = parts
            .next()
            .unwrap_or("")
            .split_whitespace()
            .next()
            .unwrap_or("");
        let start_ms = parse_hms_ms(start_str)?;
        let end_ms = parse_hms_ms(end_str)?;
        let raw_text = lines[time_idx + 1..].join("\n").trim().to_string();
        let (speaker, text) = extract_vtt_voice_tag(&raw_text);
        if !text.is_empty() && end_ms > start_ms {
            cues.push(SubtitleCue {
                index: cues.len() + 1,
                start_ms,
                end_ms,
                text,
                speaker,
                style: None,
            });
        }
    }
    Ok(cues)
}

fn extract_vtt_voice_tag(raw: &str) -> (Option<String>, String) {
    if let Some(rest) = raw.strip_prefix("<v ") {
        if let Some(close) = rest.find('>') {
            let speaker = rest[..close].trim().to_string();
            let text = rest[close + 1..]
                .trim_end_matches("</v>")
                .trim()
                .to_string();
            return (Some(speaker), text);
        }
    }
    (None, raw.to_string())
}

fn serialize_vtt(cues: &[SubtitleCue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for (i, cue) in cues.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let body = if let Some(ref spk) = cue.speaker {
            format!("<v {spk}>{}</v>", cue.text)
        } else {
            cue.text.clone()
        };
        out.push_str(&format!(
            "{} --> {}\n{}\n",
            format_hms_ms(cue.start_ms, '.'),
            format_hms_ms(cue.end_ms, '.'),
            body
        ));
    }
    out
}

fn parse_ass_ssa(input: &str) -> Result<Vec<SubtitleCue>, MediaError> {
    let mut cues = Vec::new();
    let mut in_events = false;
    let mut format_cols: Vec<String> = Vec::new();

    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_events = trimmed.eq_ignore_ascii_case("[Events]");
            continue;
        }
        if !in_events {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Format:") {
            format_cols = rest
                .split(',')
                .map(|c| c.trim().to_ascii_lowercase())
                .collect();
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Dialogue:") {
            let col_count = format_cols.len().max(10);
            let fields: Vec<&str> = rest.splitn(col_count, ',').map(str::trim).collect();
            let idx_of = |name: &str, fallback: usize| {
                format_cols
                    .iter()
                    .position(|c| c == name)
                    .unwrap_or(fallback)
            };
            let start_i = idx_of("start", 1);
            let end_i = idx_of("end", 2);
            let style_i = idx_of("style", 3);
            let name_i = idx_of("name", 4);
            let text_i = idx_of("text", col_count.saturating_sub(1));
            if fields.len() <= text_i {
                continue;
            }
            let start_ms = parse_hms_ms(fields[start_i])?;
            let end_ms = parse_hms_ms(fields[end_i])?;
            let text = fields[text_i]
                .replace("\\N", "\n")
                .replace("\\n", "\n")
                .trim()
                .to_string();
            let speaker = if fields[name_i].is_empty() {
                None
            } else {
                Some(fields[name_i].to_string())
            };
            let style = if fields[style_i].is_empty() {
                None
            } else {
                Some(fields[style_i].to_string())
            };
            if !text.is_empty() && end_ms > start_ms {
                cues.push(SubtitleCue {
                    index: cues.len() + 1,
                    start_ms,
                    end_ms,
                    text,
                    speaker,
                    style,
                });
            }
        }
    }
    Ok(cues)
}

fn serialize_ass_ssa(cues: &[SubtitleCue], is_ass: bool) -> String {
    let mut out = String::new();
    out.push_str("[Script Info]\n");
    out.push_str("Title: CUT Subtitles\n");
    out.push_str(if is_ass {
        "ScriptType: v4.00+\n"
    } else {
        "ScriptType: v4.00\n"
    });
    out.push_str("PlayResX: 1920\nPlayResY: 1080\n\n");
    if is_ass {
        out.push_str("[V4+ Styles]\n");
        out.push_str("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");
        out.push_str("Style: Default,Noto Sans,48,&H00FFFFFF,&H000000FF,&H00000000,&H64000000,0,0,0,0,100,100,0,0,1,2,1,2,40,40,40,1\n\n");
    } else {
        out.push_str("[V4 Styles]\n");
        out.push_str("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding\n");
        out.push_str("Style: Default,Noto Sans,48,16777215,65535,0,0,0,0,1,2,1,2,40,40,40,0,1\n\n");
    }
    out.push_str("[Events]\n");
    out.push_str(if is_ass {
        "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    } else {
        "Format: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    });
    for cue in cues {
        let style = cue.style.as_deref().unwrap_or("Default");
        let name = cue.speaker.as_deref().unwrap_or("");
        let escaped = cue.text.replace('\n', "\\N");
        let prefix = if is_ass { "0" } else { "Marked=0" };
        out.push_str(&format!(
            "Dialogue: {prefix},{},{},{style},{name},0,0,0,,{escaped}\n",
            format_ass_time(cue.start_ms),
            format_ass_time(cue.end_ms)
        ));
    }
    out
}

fn parse_lrc(input: &str) -> Result<Vec<SubtitleCue>, MediaError> {
    let mut raw_entries: Vec<(u64, String)> = Vec::new();
    for line in input.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(close) = trimmed.find(']') else {
            continue;
        };
        let tag = &trimmed[1..close];
        let text = trimmed[close + 1..].trim();
        if text.is_empty() || !tag.contains(':') {
            continue;
        }
        if let Ok(start_ms) = parse_hms_ms(tag) {
            raw_entries.push((start_ms, text.to_string()));
        }
    }
    raw_entries.sort_by_key(|(ts, _)| *ts);
    let mut cues = Vec::with_capacity(raw_entries.len());
    for i in 0..raw_entries.len() {
        let (start_ms, ref text) = raw_entries[i];
        let end_ms = if i + 1 < raw_entries.len() && raw_entries[i + 1].0 > start_ms {
            raw_entries[i + 1].0
        } else {
            start_ms + 3000
        };
        cues.push(SubtitleCue {
            index: i + 1,
            start_ms,
            end_ms,
            text: text.clone(),
            speaker: None,
            style: None,
        });
    }
    Ok(cues)
}

fn serialize_lrc(cues: &[SubtitleCue]) -> String {
    let mut out = String::new();
    for cue in cues {
        let total_cs = cue.start_ms / 10;
        let cs = total_cs % 100;
        let total_secs = total_cs / 100;
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        let single_line = cue.text.replace('\n', " ");
        out.push_str(&format!("[{mins:02}:{secs:02}.{cs:02}]{single_line}\n"));
    }
    out
}
