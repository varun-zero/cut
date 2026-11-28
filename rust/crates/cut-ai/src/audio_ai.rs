use crate::AiError;
use cut_audio::AudioBuffer;
use rustfft::num_complex::Complex;
use rustfft::FftPlanner;
use std::f32::consts::PI;

const STFT_SIZE: usize = 1024;
const STFT_HOP: usize = 256;

/// Four separated audio stems produced by `separate_stems`.
#[derive(Debug, Clone)]
pub struct SeparatedStems {
    pub vocals: AudioBuffer,
    pub drums: AudioBuffer,
    pub bass: AudioBuffer,
    pub other: AudioBuffer,
}

fn hann_window(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / n as f32).cos()))
        .collect()
}

/// Performs deterministic 4-stem separation (vocals, drums, bass, other) via STFT time-frequency
/// masking (low-frequency bass mask, center-panned vocal formant mask, spectral-flux percussive mask,
/// and complementary harmonic/side residual).
pub fn separate_stems(input: &AudioBuffer) -> Result<SeparatedStems, AiError> {
    let num_samples = input.channels.first().map_or(0, Vec::len);
    let num_channels = input.channels.len();
    if num_samples == 0 || num_channels == 0 {
        return Err(AiError::InvalidInput(
            "Audio buffer cannot be empty for stem separation.".to_string(),
        ));
    }

    let sr = input.sample_rate.max(1) as f32;
    let bin_hz = sr / STFT_SIZE as f32;
    let win = hann_window(STFT_SIZE);

    let mut planner = FftPlanner::<f32>::new();
    let fft_fwd = planner.plan_fft_forward(STFT_SIZE);
    let fft_inv = planner.plan_fft_inverse(STFT_SIZE);

    let num_frames = num_samples.div_ceil(STFT_HOP) + 1;

    // Precompute per-channel STFT spectra.
    let mut spectra: Vec<Vec<Vec<Complex<f32>>>> =
        vec![vec![vec![Complex::new(0.0, 0.0); STFT_SIZE]; num_frames]; num_channels];
    for (ch_idx, ch) in input.channels.iter().enumerate() {
        for (frame_idx, frame_spec) in spectra[ch_idx].iter_mut().enumerate() {
            let offset = frame_idx * STFT_HOP;
            for (k, slot) in frame_spec.iter_mut().enumerate() {
                let sample = ch.get(offset + k).copied().unwrap_or(0.0);
                *slot = Complex::new(sample * win[k], 0.0);
            }
            fft_fwd.process(frame_spec);
        }
    }

    let mut out_vocals = vec![vec![0.0f32; num_samples]; num_channels];
    let mut out_drums = vec![vec![0.0f32; num_samples]; num_channels];
    let mut out_bass = vec![vec![0.0f32; num_samples]; num_channels];
    let mut out_other = vec![vec![0.0f32; num_samples]; num_channels];
    let mut norm_accum = vec![0.0f32; num_samples];

    let mut prev_mag = vec![0.0f32; STFT_SIZE];
    let mut buf_v = vec![Complex::new(0.0, 0.0); STFT_SIZE];
    let mut buf_d = vec![Complex::new(0.0, 0.0); STFT_SIZE];
    let mut buf_b = vec![Complex::new(0.0, 0.0); STFT_SIZE];
    let mut buf_o = vec![Complex::new(0.0, 0.0); STFT_SIZE];

    for frame_idx in 0..num_frames {
        let offset = frame_idx * STFT_HOP;
        for (k, &wk) in win.iter().enumerate() {
            if let Some(slot) = norm_accum.get_mut(offset + k) {
                *slot += wk * wk;
            }
        }

        // Compute spectral flux per bin across channel average for transient/drum mask.
        let mut cur_mag = vec![0.0f32; STFT_SIZE];
        for (k, mag_slot) in cur_mag.iter_mut().enumerate() {
            let mut m = 0.0f32;
            for ch_spec in &spectra {
                m += ch_spec[frame_idx][k].norm();
            }
            *mag_slot = m / num_channels as f32;
        }

        for ch_idx in 0..num_channels {
            let spec = &spectra[ch_idx][frame_idx];
            for k in 0..STFT_SIZE {
                let folded_bin = if k <= STFT_SIZE / 2 { k } else { STFT_SIZE - k };
                let freq = folded_bin as f32 * bin_hz;

                // Smooth frequency band priors.
                let bass_prior = smooth_step(240.0, 140.0, freq);
                let vocal_band =
                    smooth_step(180.0, 320.0, freq) * smooth_step(5200.0, 3800.0, freq);

                // Center-channel coherence boosts vocals for stereo mixes.
                let center_ratio = if num_channels >= 2 {
                    let l = spectra[0][frame_idx][k];
                    let r = spectra[1][frame_idx][k];
                    let mid = (l + r).norm();
                    let side = (l - r).norm();
                    mid / (mid + side + 1e-6)
                } else {
                    0.75
                };

                // Positive spectral flux boosts percussive/drum mask.
                let flux = (cur_mag[k] - prev_mag[k]).max(0.0);
                let drum_prior =
                    (flux / (cur_mag[k] + 1e-5)).clamp(0.0, 1.0) * smooth_step(60.0, 140.0, freq);

                let w_bass = bass_prior;
                let w_drum = drum_prior * (1.0 - 0.5 * bass_prior);
                let w_vocal = vocal_band * center_ratio * (1.0 - w_drum * 0.6);
                let w_other = (1.0 - w_bass) * (1.0 - 0.5 * center_ratio * vocal_band) * 0.65;

                let sum = (w_bass + w_drum + w_vocal + w_other).max(1e-6);
                let x = spec[k];
                buf_b[k] = x * (w_bass / sum);
                buf_d[k] = x * (w_drum / sum);
                buf_v[k] = x * (w_vocal / sum);
                buf_o[k] = x * (w_other / sum);
            }

            fft_inv.process(&mut buf_v);
            fft_inv.process(&mut buf_d);
            fft_inv.process(&mut buf_b);
            fft_inv.process(&mut buf_o);

            let inv_n = 1.0 / STFT_SIZE as f32;
            for k in 0..STFT_SIZE {
                let pos = offset + k;
                if pos < num_samples {
                    let w = win[k] * inv_n;
                    out_vocals[ch_idx][pos] += buf_v[k].re * w;
                    out_drums[ch_idx][pos] += buf_d[k].re * w;
                    out_bass[ch_idx][pos] += buf_b[k].re * w;
                    out_other[ch_idx][pos] += buf_o[k].re * w;
                }
            }
        }
        prev_mag = cur_mag;
    }

    for ch_idx in 0..num_channels {
        for (i, &na) in norm_accum.iter().enumerate() {
            let denom = na.max(1e-4);
            out_vocals[ch_idx][i] /= denom;
            out_drums[ch_idx][i] /= denom;
            out_bass[ch_idx][i] /= denom;
            out_other[ch_idx][i] /= denom;
        }
    }

    Ok(SeparatedStems {
        vocals: AudioBuffer {
            sample_rate: input.sample_rate,
            layout: input.layout,
            channels: out_vocals,
        },
        drums: AudioBuffer {
            sample_rate: input.sample_rate,
            layout: input.layout,
            channels: out_drums,
        },
        bass: AudioBuffer {
            sample_rate: input.sample_rate,
            layout: input.layout,
            channels: out_bass,
        },
        other: AudioBuffer {
            sample_rate: input.sample_rate,
            layout: input.layout,
            channels: out_other,
        },
    })
}

/// Isolates human speech (120 Hz–4.5 kHz) using STFT spectral suppression of sub-bass rumble
/// and high-frequency hiss/broadband noise (`strength` in `[0.0, 1.0]`).
pub fn isolate_voice(input: &AudioBuffer, strength: f32) -> Result<AudioBuffer, AiError> {
    let num_samples = input.channels.first().map_or(0, Vec::len);
    let num_channels = input.channels.len();
    if num_samples == 0 || num_channels == 0 {
        return Err(AiError::InvalidInput(
            "Audio buffer cannot be empty for voice isolation.".to_string(),
        ));
    }
    if !strength.is_finite() || !(0.0..=1.0).contains(&strength) {
        return Err(AiError::InvalidInput(format!(
            "Voice isolation strength {strength} must be in [0.0, 1.0]."
        )));
    }

    let sr = input.sample_rate.max(1) as f32;
    let bin_hz = sr / STFT_SIZE as f32;
    let win = hann_window(STFT_SIZE);
    let mut planner = FftPlanner::<f32>::new();
    let fft_fwd = planner.plan_fft_forward(STFT_SIZE);
    let fft_inv = planner.plan_fft_inverse(STFT_SIZE);

    let num_frames = num_samples.div_ceil(STFT_HOP) + 1;
    let mut out_channels = vec![vec![0.0f32; num_samples]; num_channels];
    let mut norm_accum = vec![0.0f32; num_samples];
    let mut spec = vec![Complex::new(0.0, 0.0); STFT_SIZE];

    for frame_idx in 0..num_frames {
        let offset = frame_idx * STFT_HOP;
        for (k, &wk) in win.iter().enumerate() {
            if let Some(slot) = norm_accum.get_mut(offset + k) {
                *slot += wk * wk;
            }
        }
    }

    for (ch_idx, ch) in input.channels.iter().enumerate() {
        for frame_idx in 0..num_frames {
            let offset = frame_idx * STFT_HOP;
            for (k, slot) in spec.iter_mut().enumerate() {
                let sample = ch.get(offset + k).copied().unwrap_or(0.0);
                *slot = Complex::new(sample * win[k], 0.0);
            }
            fft_fwd.process(&mut spec);

            for (k, bin) in spec.iter_mut().enumerate() {
                let folded = if k <= STFT_SIZE / 2 { k } else { STFT_SIZE - k };
                let freq = folded as f32 * bin_hz;
                let speech_pass =
                    smooth_step(95.0, 180.0, freq) * smooth_step(5200.0, 3800.0, freq);
                let gain = 1.0 - strength * (1.0 - speech_pass);
                *bin *= gain;
            }

            fft_inv.process(&mut spec);
            let inv_n = 1.0 / STFT_SIZE as f32;
            for (k, &wk) in win.iter().enumerate() {
                let pos = offset + k;
                if pos < num_samples {
                    out_channels[ch_idx][pos] += spec[k].re * wk * inv_n;
                }
            }
        }
        for (dst, &na) in out_channels[ch_idx].iter_mut().zip(norm_accum.iter()) {
            *dst /= na.max(1e-4);
        }
    }

    Ok(AudioBuffer {
        sample_rate: input.sample_rate,
        layout: input.layout,
        channels: out_channels,
    })
}

fn smooth_step(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
