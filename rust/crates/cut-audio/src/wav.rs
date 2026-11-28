//! Pure-Rust RIFF/WAVE reader & writer supporting 16-bit PCM, 24-bit PCM, and 32-bit IEEE float.

use crate::{normalize_channel_planes, AudioBuffer, AudioError};
use cut_core::AudioExportFormat;
use std::path::Path;

/// Encode an `AudioBuffer` into WAV bytes (`Wav16`, `Wav24`, or `Wav32f`).
pub fn write_wav_bytes(
    buf: &AudioBuffer,
    format: AudioExportFormat,
) -> Result<Vec<u8>, AudioError> {
    let (audio_format, bits_per_sample): (u16, u16) = match format {
        AudioExportFormat::Wav16 => (1, 16),
        AudioExportFormat::Wav24 => (1, 24),
        AudioExportFormat::Wav32f => (3, 32),
        other => {
            return Err(AudioError::UnsupportedFormat(format!(
                "pure-Rust WAV writer does not support {other:?}"
            )));
        }
    };

    let num_channels = u16::try_from(buf.num_channels())
        .map_err(|_| AudioError::InvalidBuffer("too many audio channels".into()))?;
    let num_samples = buf.num_samples();
    let bytes_per_sample = usize::from(bits_per_sample / 8);
    let block_align = num_channels * (bits_per_sample / 8);
    let byte_rate = buf.sample_rate.saturating_mul(u32::from(block_align));
    let data_bytes_usize = num_samples
        .saturating_mul(usize::from(num_channels))
        .saturating_mul(bytes_per_sample);
    let data_size = u32::try_from(data_bytes_usize)
        .map_err(|_| AudioError::InvalidBuffer("WAV payload exceeds 4 GiB RIFF limit".into()))?;
    let riff_size = 36u32.saturating_add(data_size);

    let mut out = Vec::with_capacity(44 + data_bytes_usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&audio_format.to_le_bytes());
    out.extend_from_slice(&num_channels.to_le_bytes());
    out.extend_from_slice(&buf.sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_size.to_le_bytes());

    for i in 0..num_samples {
        for ch in &buf.channels {
            let s = ch[i].clamp(-1.0, 1.0);
            match format {
                AudioExportFormat::Wav16 => {
                    let q = (f64::from(s) * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
                    out.extend_from_slice(&q.to_le_bytes());
                }
                AudioExportFormat::Wav24 => {
                    let q = (f64::from(s) * 8_388_607.0)
                        .round()
                        .clamp(-8_388_608.0, 8_388_607.0) as i32;
                    let le = q.to_le_bytes();
                    out.extend_from_slice(&le[..3]);
                }
                AudioExportFormat::Wav32f => {
                    out.extend_from_slice(&ch[i].to_le_bytes());
                }
                _ => {}
            }
        }
    }

    Ok(out)
}

/// Write an `AudioBuffer` to disk as WAV (`Wav16`, `Wav24`, or `Wav32f`).
pub fn write_wav_file(
    path: &Path,
    buf: &AudioBuffer,
    format: AudioExportFormat,
) -> Result<(), AudioError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let bytes = write_wav_bytes(buf, format)?;
    std::fs::write(path, bytes)?;
    Ok(())
}

/// Parse a RIFF/WAVE byte slice into a planar f32 `AudioBuffer`.
pub fn read_wav_bytes(bytes: &[u8]) -> Result<AudioBuffer, AudioError> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(AudioError::Decode("invalid RIFF/WAVE header".into()));
    }

    let mut pos = 12usize;
    let mut audio_format: Option<u16> = None;
    let mut num_channels: Option<u16> = None;
    let mut sample_rate: Option<u32> = None;
    let mut bits_per_sample: Option<u16> = None;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(chunk_size).min(bytes.len());
        let payload = &bytes[payload_start..payload_end];

        if chunk_id == b"fmt " && payload.len() >= 16 {
            let fmt_tag = u16::from_le_bytes([payload[0], payload[1]]);
            let ch = u16::from_le_bytes([payload[2], payload[3]]);
            let sr = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
            let bps = u16::from_le_bytes([payload[14], payload[15]]);
            // Support WAVE_FORMAT_EXTENSIBLE (0xFFFE) subformat tag when present.
            let resolved_fmt = if fmt_tag == 0xFFFE && payload.len() >= 26 {
                u16::from_le_bytes([payload[24], payload[25]])
            } else {
                fmt_tag
            };
            audio_format = Some(resolved_fmt);
            num_channels = Some(ch);
            sample_rate = Some(sr);
            bits_per_sample = Some(bps);
        } else if chunk_id == b"data" {
            data_slice = Some(payload);
        }

        pos = payload_start.saturating_add(chunk_size);
        if chunk_size % 2 == 1 {
            pos = pos.saturating_add(1);
        }
    }

    let fmt = audio_format.ok_or_else(|| AudioError::Decode("WAV missing fmt chunk".into()))?;
    let ch = usize::from(
        num_channels.ok_or_else(|| AudioError::Decode("WAV missing channel count".into()))?,
    );
    let sr = sample_rate.ok_or_else(|| AudioError::Decode("WAV missing sample rate".into()))?;
    let bps =
        bits_per_sample.ok_or_else(|| AudioError::Decode("WAV missing bits_per_sample".into()))?;
    let data = data_slice.ok_or_else(|| AudioError::Decode("WAV missing data chunk".into()))?;

    if ch == 0 || sr == 0 {
        return Err(AudioError::Decode("invalid WAV channel/sample rate".into()));
    }

    let bytes_per_sample = usize::from(bps / 8);
    if bytes_per_sample == 0 {
        return Err(AudioError::Decode("invalid WAV bits_per_sample".into()));
    }
    let frame_bytes = ch * bytes_per_sample;
    let num_frames = data.len() / frame_bytes;
    let mut planes = vec![vec![0.0f32; num_frames]; ch];

    for frame_idx in 0..num_frames {
        let base = frame_idx * frame_bytes;
        for (c, plane) in planes.iter_mut().enumerate() {
            let off = base + c * bytes_per_sample;
            let sample = match (fmt, bps) {
                (1, 16) => {
                    let v = i16::from_le_bytes([data[off], data[off + 1]]);
                    f32::from(v) / 32768.0
                }
                (1, 24) => {
                    let sign = if data[off + 2] & 0x80 != 0 {
                        0xFF
                    } else {
                        0x00
                    };
                    let v = i32::from_le_bytes([data[off], data[off + 1], data[off + 2], sign]);
                    (v as f64 / 8_388_608.0) as f32
                }
                (1, 32) => {
                    let v = i32::from_le_bytes([
                        data[off],
                        data[off + 1],
                        data[off + 2],
                        data[off + 3],
                    ]);
                    (v as f64 / 2_147_483_648.0) as f32
                }
                (3, 32) => {
                    f32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
                }
                _ => {
                    return Err(AudioError::UnsupportedFormat(format!(
                        "unsupported WAV format tag {fmt} with {bps} bits/sample"
                    )));
                }
            };
            plane[frame_idx] = sample;
        }
    }

    Ok(normalize_channel_planes(sr, planes))
}

/// Read a WAV file from disk into a planar f32 `AudioBuffer`.
pub fn read_wav_file(path: &Path) -> Result<AudioBuffer, AudioError> {
    let bytes = std::fs::read(path)?;
    read_wav_bytes(&bytes)
}
