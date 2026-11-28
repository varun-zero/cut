#![forbid(unsafe_code)]

//! Deterministic pure-Rust audio engine for CUT:
//! - Multi-format decoding (`symphonia` + `symphonia-opus`) & high-quality 48 kHz resampling (`rubato`)
//! - Multitrack mixer graph (clips, keyframes, crossfades, mute/solo, recursive buses, stereo & 5.1)
//! - Deterministic DSP chain (parametric EQ, compressor, true-peak limiter, noise gate, de-esser,
//!   reverb, delay, WSOLA pitch/time-stretch, RNNoise noise reduction, sidechain ducking)
//! - Real ITU-R BS.1770-4 / EBU R128 loudness & true-peak metering, silence detection,
//!   spectral-flux beat detection, FFT spectrum analyzer, and waveform peak extraction
//! - Testable playback/voiceover device traits with optional `cpal` (`live-audio` feature)

pub mod analysis;
pub mod decode;
pub mod dsp;
pub mod io;
pub mod mixer;
pub mod stretch;
pub mod wav;

#[cfg(test)]
mod tests;

use cut_core::AudioChannelLayout;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Internal audio processing sample rate (48 kHz planar f32).
pub const INTERNAL_SAMPLE_RATE: u32 = 48_000;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("audio decode error: {0}")]
    Decode(String),
    #[error("unsupported audio format: {0}")]
    UnsupportedFormat(String),
    #[error("audio resample error: {0}")]
    Resample(String),
    #[error("invalid audio buffer: {0}")]
    InvalidBuffer(String),
    #[error("audio device error: {0}")]
    Device(String),
    #[error("timeline error: {0}")]
    Core(String),
}

/// Planar 32-bit floating-point audio buffer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioBuffer {
    pub sample_rate: u32,
    pub layout: AudioChannelLayout,
    pub channels: Vec<Vec<f32>>,
}

impl AudioBuffer {
    /// Create a silent planar audio buffer for the requested layout and frame count.
    #[must_use]
    pub fn silent(sample_rate: u32, layout: AudioChannelLayout, num_samples: usize) -> Self {
        let ch_count = layout.channel_count();
        Self {
            sample_rate,
            layout,
            channels: vec![vec![0.0f32; num_samples]; ch_count],
        }
    }

    /// Construct a validated buffer from planar channel vectors.
    pub fn from_channels(
        sample_rate: u32,
        layout: AudioChannelLayout,
        channels: Vec<Vec<f32>>,
    ) -> Result<Self, AudioError> {
        if sample_rate == 0 {
            return Err(AudioError::InvalidBuffer(
                "sample_rate must be > 0".to_string(),
            ));
        }
        if channels.is_empty() {
            return Err(AudioError::InvalidBuffer(
                "channels cannot be empty".to_string(),
            ));
        }
        let len = channels[0].len();
        if channels.iter().any(|c| c.len() != len) {
            return Err(AudioError::InvalidBuffer(
                "all channels must have equal sample counts".to_string(),
            ));
        }
        if channels.len() != layout.channel_count() {
            return Err(AudioError::InvalidBuffer(format!(
                "layout {layout:?} expects {} channels, got {}",
                layout.channel_count(),
                channels.len()
            )));
        }
        Ok(Self {
            sample_rate,
            layout,
            channels,
        })
    }

    /// Generate a deterministic sine wave across all channels (LFE kept silent in 5.1).
    #[must_use]
    pub fn sine(
        freq_hz: f64,
        sample_rate: u32,
        layout: AudioChannelLayout,
        num_samples: usize,
        amplitude: f32,
    ) -> Self {
        let mut buf = Self::silent(sample_rate, layout, num_samples);
        let sr = f64::from(sample_rate.max(1));
        for (i, sample_idx) in (0..num_samples).enumerate() {
            let phase = 2.0 * std::f64::consts::PI * freq_hz * (sample_idx as f64) / sr;
            let val = (phase.sin() as f32) * amplitude;
            for (ch_idx, ch) in buf.channels.iter_mut().enumerate() {
                if layout == AudioChannelLayout::Surround51 && ch_idx == 3 {
                    // LFE channel stays 0 for full-band test tones.
                    ch[i] = 0.0;
                } else {
                    ch[i] = val;
                }
            }
        }
        buf
    }

    #[must_use]
    pub fn num_channels(&self) -> usize {
        self.channels.len()
    }

    #[must_use]
    pub fn num_samples(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    #[must_use]
    pub fn duration_secs(&self) -> f64 {
        if self.sample_rate == 0 {
            return 0.0;
        }
        self.num_samples() as f64 / f64::from(self.sample_rate)
    }

    #[must_use]
    pub fn peak_linear(&self) -> f32 {
        self.channels
            .iter()
            .flat_map(|c| c.iter())
            .fold(0.0f32, |acc, &s| acc.max(s.abs()))
    }

    #[must_use]
    pub fn rms_linear(&self) -> f64 {
        let mut sum = 0.0f64;
        let mut count = 0usize;
        for ch in &self.channels {
            for &s in ch {
                let v = f64::from(s);
                sum += v * v;
                count += 1;
            }
        }
        if count == 0 {
            0.0
        } else {
            (sum / count as f64).sqrt()
        }
    }

    pub fn apply_gain_db(&mut self, gain_db: f64) {
        let g = db_to_linear(gain_db) as f32;
        for ch in &mut self.channels {
            for s in ch.iter_mut() {
                *s *= g;
            }
        }
    }

    /// Deterministic FNV-1a 64-bit hash over canonical IEEE-754 sample bits.
    #[must_use]
    pub fn pcm_hash(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mix_bytes = |h: &mut u64, bytes: &[u8]| {
            for &b in bytes {
                *h ^= u64::from(b);
                *h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        mix_bytes(&mut hash, &self.sample_rate.to_le_bytes());
        mix_bytes(&mut hash, &(self.channels.len() as u64).to_le_bytes());
        mix_bytes(&mut hash, &(self.num_samples() as u64).to_le_bytes());
        for ch in &self.channels {
            for &s in ch {
                // Canonicalize -0.0 to +0.0 for deterministic hashing.
                let canonical = if s == 0.0 { 0.0f32 } else { s };
                mix_bytes(&mut hash, &canonical.to_le_bytes());
            }
        }
        hash
    }

    /// Extract a sub-range `[start, start + len)` zero-padded if past the end.
    #[must_use]
    pub fn slice(&self, start: usize, len: usize) -> Self {
        let mut out = Self::silent(self.sample_rate, self.layout, len);
        let avail = self.num_samples();
        if start >= avail || len == 0 {
            return out;
        }
        let copy_len = len.min(avail - start);
        for (dst_ch, src_ch) in out.channels.iter_mut().zip(self.channels.iter()) {
            dst_ch[..copy_len].copy_from_slice(&src_ch[start..start + copy_len]);
        }
        out
    }

    /// Convert between Stereo (FL, FR) and 5.1 (FL, FR, FC, LFE, BL, BR) using ITU-R BS.775-1 coefficients.
    #[must_use]
    pub fn to_layout(&self, target: AudioChannelLayout) -> Self {
        if self.layout == target {
            return self.clone();
        }
        let n = self.num_samples();
        let mut out = Self::silent(self.sample_rate, target, n);
        match (self.layout, target) {
            (AudioChannelLayout::Stereo, AudioChannelLayout::Surround51) => {
                // Standard stereo -> 5.1 mapping: L -> FL, R -> FR, 0.5*(L+R) attenuated to FC, quiet ambient to BL/BR.
                let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
                for i in 0..n {
                    let l = self.channels[0][i];
                    let r = self.channels[1][i];
                    out.channels[0][i] = l;
                    out.channels[1][i] = r;
                    out.channels[2][i] = 0.5 * (l + r) * inv_sqrt2;
                    out.channels[3][i] = 0.0;
                    out.channels[4][i] = l * 0.25;
                    out.channels[5][i] = r * 0.25;
                }
            }
            (AudioChannelLayout::Surround51, AudioChannelLayout::Stereo) => {
                // ITU-R BS.775-1 folddown: Lo = L + 0.7071*C + 0.7071*Ls, Ro = R + 0.7071*C + 0.7071*Rs.
                let k = std::f32::consts::FRAC_1_SQRT_2;
                for i in 0..n {
                    let fl = self.channels[0][i];
                    let fr = self.channels[1][i];
                    let fc = self.channels[2][i];
                    let bl = self.channels[4][i];
                    let br = self.channels[5][i];
                    out.channels[0][i] = fl + k * fc + k * bl;
                    out.channels[1][i] = fr + k * fc + k * br;
                }
            }
            _ => {}
        }
        out
    }

    /// Downmix any planar buffer to a mono `Vec<f32>` (excluding LFE in 5.1).
    #[must_use]
    pub fn to_mono(&self) -> Vec<f32> {
        let n = self.num_samples();
        let mut mono = vec![0.0f32; n];
        if self.channels.is_empty() || n == 0 {
            return mono;
        }
        let active_channels: Vec<usize> = (0..self.channels.len())
            .filter(|&c| !(self.layout == AudioChannelLayout::Surround51 && c == 3))
            .collect();
        let scale = 1.0 / (active_channels.len().max(1) as f32);
        for &c in &active_channels {
            for (dst, &src) in mono.iter_mut().zip(self.channels[c].iter()) {
                *dst += src * scale;
            }
        }
        mono
    }

    /// Interleave planar samples into `[ch0_s0, ch1_s0, ..., ch0_s1, ch1_s1, ...]`.
    #[must_use]
    pub fn to_interleaved_f32(&self) -> Vec<f32> {
        let n = self.num_samples();
        let ch = self.num_channels();
        let mut out = Vec::with_capacity(n * ch);
        for i in 0..n {
            for plane in &self.channels {
                out.push(plane[i]);
            }
        }
        out
    }
}

/// Convert decibels to linear amplitude gain.
#[must_use]
pub fn db_to_linear(db: f64) -> f64 {
    if db <= -140.0 {
        0.0
    } else {
        10.0f64.powf(db / 20.0)
    }
}

/// Convert linear amplitude to decibels (clamped at -140 dBFS for zero).
#[must_use]
pub fn linear_to_db(linear: f64) -> f64 {
    let v = linear.abs();
    if v <= 1e-7 {
        -140.0
    } else {
        20.0 * v.log10()
    }
}

/// Convert raw planar channel slices of arbitrary count into a stereo or 5.1 `AudioBuffer`.
#[must_use]
pub fn normalize_channel_planes(sample_rate: u32, raw_channels: Vec<Vec<f32>>) -> AudioBuffer {
    let n = raw_channels.first().map_or(0, Vec::len);
    match raw_channels.len() {
        0 => AudioBuffer::silent(sample_rate, AudioChannelLayout::Stereo, 0),
        1 => AudioBuffer {
            sample_rate,
            layout: AudioChannelLayout::Stereo,
            channels: vec![raw_channels[0].clone(), raw_channels[0].clone()],
        },
        2 => AudioBuffer {
            sample_rate,
            layout: AudioChannelLayout::Stereo,
            channels: raw_channels,
        },
        6 => AudioBuffer {
            sample_rate,
            layout: AudioChannelLayout::Surround51,
            channels: raw_channels,
        },
        ch_count => {
            // Downmix arbitrary channel counts cleanly into stereo.
            let mut l = vec![0.0f32; n];
            let mut r = vec![0.0f32; n];
            let scale = 1.0 / (ch_count as f32).sqrt();
            for (idx, ch) in raw_channels.iter().enumerate() {
                for i in 0..n {
                    if idx % 2 == 0 {
                        l[i] += ch[i] * scale;
                    } else {
                        r[i] += ch[i] * scale;
                    }
                }
            }
            AudioBuffer {
                sample_rate,
                layout: AudioChannelLayout::Stereo,
                channels: vec![l, r],
            }
        }
    }
}

/// Deterministic FNV-1a 64-bit hash of an `AudioBuffer`'s sample rate, layout, and PCM samples.
#[must_use]
pub fn pcm_hash(buf: &AudioBuffer) -> u64 {
    buf.pcm_hash()
}
