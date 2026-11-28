//! Deterministic pure-Rust audio DSP effects chain:
//! - Multi-band Parametric EQ (RBJ Audio EQ Cookbook biquads)
//! - Compressor (feed-forward RMS/peak envelope follower)
//! - Brickwall True-Peak Limiter (4x oversampled lookahead)
//! - Noise Gate
//! - De-Esser (split-band sibilance dynamic attenuator)
//! - Stereo Schroeder/Freeverb Reverb
//! - Feedback Stereo Delay with low-pass tone damping
//! - Noise Reduction (`nnnoiseless` pure-Rust RNNoise at 48 kHz)
//! - Sidechain Ducking

use crate::{db_to_linear, linear_to_db, stretch, AudioBuffer};
use cut_core::{AudioDspEffect, AudioDspKind, EqBand, EqBandKind, SidechainLink};
use nnnoiseless::DenoiseState;
use std::collections::BTreeMap;

/// Direct Form II Transposed biquad filter (deterministic f64 internal state).
#[derive(Debug, Clone, Copy)]
pub struct BiquadFilter {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl BiquadFilter {
    #[must_use]
    pub fn from_coeffs(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        let inv = if a0.abs() > 1e-12 { 1.0 / a0 } else { 1.0 };
        Self {
            b0: b0 * inv,
            b1: b1 * inv,
            b2: b2 * inv,
            a1: a1 * inv,
            a2: a2 * inv,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// Construct RBJ Audio EQ Cookbook biquad for a given band specification.
    #[must_use]
    pub fn from_eq_band(band: &EqBand, sample_rate: u32) -> Self {
        let sr = f64::from(sample_rate.max(1));
        let f0 = band.freq_hz.clamp(20.0, sr * 0.45);
        let q = band.q.clamp(0.1, 24.0);
        let gain_db = band.gain_db.clamp(-36.0, 36.0);
        let w0 = 2.0 * std::f64::consts::PI * f0 / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);
        let a = 10.0f64.powf(gain_db / 40.0);

        match band.kind {
            EqBandKind::Peak => {
                let b0 = 1.0 + alpha * a;
                let b1 = -2.0 * cos_w0;
                let b2 = 1.0 - alpha * a;
                let a0 = 1.0 + alpha / a;
                let a1 = -2.0 * cos_w0;
                let a2 = 1.0 - alpha / a;
                Self::from_coeffs(b0, b1, b2, a0, a1, a2)
            }
            EqBandKind::LowShelf => {
                let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
                let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
                let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
                let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
                let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
                let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
                let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;
                Self::from_coeffs(b0, b1, b2, a0, a1, a2)
            }
            EqBandKind::HighShelf => {
                let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
                let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
                let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
                let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
                let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
                let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
                let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;
                Self::from_coeffs(b0, b1, b2, a0, a1, a2)
            }
            EqBandKind::LowPass => {
                let b0 = (1.0 - cos_w0) * 0.5;
                let b1 = 1.0 - cos_w0;
                let b2 = (1.0 - cos_w0) * 0.5;
                let a0 = 1.0 + alpha;
                let a1 = -2.0 * cos_w0;
                let a2 = 1.0 - alpha;
                Self::from_coeffs(b0, b1, b2, a0, a1, a2)
            }
            EqBandKind::HighPass => {
                let b0 = (1.0 + cos_w0) * 0.5;
                let b1 = -(1.0 + cos_w0);
                let b2 = (1.0 + cos_w0) * 0.5;
                let a0 = 1.0 + alpha;
                let a1 = -2.0 * cos_w0;
                let a2 = 1.0 - alpha;
                Self::from_coeffs(b0, b1, b2, a0, a1, a2)
            }
        }
    }

    /// Band-pass filter (constant 0 dB peak gain) for de-esser sibilance detection.
    #[must_use]
    pub fn band_pass(freq_hz: f64, q: f64, sample_rate: u32) -> Self {
        let sr = f64::from(sample_rate.max(1));
        let f0 = freq_hz.clamp(20.0, sr * 0.45);
        let w0 = 2.0 * std::f64::consts::PI * f0 / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q.clamp(0.1, 24.0));
        Self::from_coeffs(alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos_w0, 1.0 - alpha)
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

fn param(params: &BTreeMap<String, f64>, key: &str, default: f64) -> f64 {
    params.get(key).copied().unwrap_or(default)
}

fn blend_wet(dry: &AudioBuffer, wet: &mut AudioBuffer, mix: f64) {
    let m = mix.clamp(0.0, 1.0) as f32;
    if (m - 1.0).abs() < 1e-6 {
        return;
    }
    let inv = 1.0 - m;
    for (w_ch, d_ch) in wet.channels.iter_mut().zip(dry.channels.iter()) {
        for (w, &d) in w_ch.iter_mut().zip(d_ch.iter()) {
            *w = d * inv + *w * m;
        }
    }
}

/// Apply an entire deterministic audio DSP chain in order.
pub fn apply_dsp_chain(buf: &mut AudioBuffer, chain: &[AudioDspEffect]) {
    for fx in chain {
        if !fx.enabled || fx.mix <= 1e-6 {
            continue;
        }
        let dry = if fx.mix < 0.999_999 {
            Some(buf.clone())
        } else {
            None
        };
        match fx.kind {
            AudioDspKind::ParametricEq => {
                apply_parametric_eq(buf, &fx.eq_bands);
            }
            AudioDspKind::Compressor => {
                apply_compressor(
                    buf,
                    param(&fx.params, "threshold_db", -18.0),
                    param(&fx.params, "ratio", 4.0),
                    param(&fx.params, "attack_ms", 10.0),
                    param(&fx.params, "release_ms", 100.0),
                    param(&fx.params, "makeup_db", 0.0),
                );
            }
            AudioDspKind::Limiter => {
                apply_limiter(
                    buf,
                    param(&fx.params, "ceiling_db", -1.0),
                    param(&fx.params, "release_ms", 50.0),
                );
            }
            AudioDspKind::NoiseGate => {
                apply_noise_gate(
                    buf,
                    param(&fx.params, "threshold_db", -40.0),
                    param(&fx.params, "ratio", 10.0),
                    param(&fx.params, "attack_ms", 5.0),
                    param(&fx.params, "release_ms", 80.0),
                    param(&fx.params, "hold_ms", 20.0),
                );
            }
            AudioDspKind::DeEsser => {
                apply_de_esser(
                    buf,
                    param(&fx.params, "freq_hz", 6500.0),
                    param(&fx.params, "q", 2.0),
                    param(&fx.params, "threshold_db", -24.0),
                    param(&fx.params, "ratio", 4.0),
                );
            }
            AudioDspKind::Reverb => {
                apply_reverb(
                    buf,
                    param(&fx.params, "room_size", 0.6),
                    param(&fx.params, "damping", 0.4),
                    param(&fx.params, "wet", 0.3),
                    param(&fx.params, "dry", 0.8),
                    param(&fx.params, "pre_delay_ms", 10.0),
                );
            }
            AudioDspKind::Delay => {
                apply_delay(
                    buf,
                    param(&fx.params, "delay_ms", 250.0),
                    param(&fx.params, "feedback", 0.35),
                    param(&fx.params, "mix", 0.3),
                    param(&fx.params, "high_cut_hz", 6000.0),
                );
            }
            AudioDspKind::PitchShift => {
                let semitones = param(&fx.params, "semitones", 0.0);
                if semitones.abs() > 1e-4 {
                    *buf = stretch::pitch_shift_semitones(buf, semitones);
                }
            }
            AudioDspKind::TimeStretch => {
                let rate = param(&fx.params, "rate", 1.0);
                if (rate - 1.0).abs() > 1e-4 {
                    *buf = stretch::time_stretch_wsola(buf, rate);
                }
            }
            AudioDspKind::NoiseReduction => {
                let strength = param(&fx.params, "strength", 1.0);
                apply_noise_reduction(buf, strength);
            }
        }
        if let Some(ref d) = dry {
            if d.num_samples() == buf.num_samples() {
                blend_wet(d, buf, fx.mix);
            }
        }
    }
}

/// Multi-band cascaded biquad parametric EQ.
pub fn apply_parametric_eq(buf: &mut AudioBuffer, bands: &[EqBand]) {
    if bands.is_empty() {
        return;
    }
    let sr = buf.sample_rate;
    for ch in &mut buf.channels {
        for band in bands {
            if !band.enabled {
                continue;
            }
            let mut filter = BiquadFilter::from_eq_band(band, sr);
            for sample in ch.iter_mut() {
                *sample = filter.process(f64::from(*sample)) as f32;
            }
        }
    }
}

/// Linked-channel feed-forward dynamic range compressor.
pub fn apply_compressor(
    buf: &mut AudioBuffer,
    threshold_db: f64,
    ratio: f64,
    attack_ms: f64,
    release_ms: f64,
    makeup_db: f64,
) {
    let n = buf.num_samples();
    if n == 0 || buf.channels.is_empty() {
        return;
    }
    let sr = f64::from(buf.sample_rate.max(1));
    let ratio = ratio.max(1.0);
    let attack_coeff = (-1.0 / (attack_ms.max(0.1) * 0.001 * sr)).exp();
    let release_coeff = (-1.0 / (release_ms.max(1.0) * 0.001 * sr)).exp();
    let makeup = db_to_linear(makeup_db);
    let mut env = 0.0f64;

    for i in 0..n {
        // Peak-linked stereo/surround detector
        let mut detector = 0.0f64;
        for ch in &buf.channels {
            detector = detector.max(f64::from(ch[i]).abs());
        }
        let coeff = if detector > env {
            attack_coeff
        } else {
            release_coeff
        };
        env = coeff * env + (1.0 - coeff) * detector;

        let level_db = linear_to_db(env);
        let gain_reduction_db = if level_db > threshold_db {
            (level_db - threshold_db) * (1.0 - 1.0 / ratio)
        } else {
            0.0
        };
        let gain = (db_to_linear(-gain_reduction_db) * makeup) as f32;
        for ch in &mut buf.channels {
            ch[i] *= gain;
        }
    }
}

/// 4x oversampled true-peak lookahead brickwall limiter.
/// Guarantees output sample and 4x inter-sample true peak stay strictly <= ceiling_db.
pub fn apply_limiter(buf: &mut AudioBuffer, ceiling_db: f64, release_ms: f64) {
    let n = buf.num_samples();
    if n == 0 || buf.channels.is_empty() {
        return;
    }
    let sr = f64::from(buf.sample_rate.max(1));
    // Give a tiny 0.02 dB safety margin so inter-sample cubic reconstruction never exceeds ceiling_db.
    let ceiling = db_to_linear(ceiling_db - 0.02);
    let release_coeff = (-1.0 / (release_ms.max(5.0) * 0.001 * sr)).exp();
    let lookahead = ((sr * 0.005).round() as usize).clamp(1, 256);

    // Precompute per-sample 4x Catmull-Rom true peak across all channels.
    let mut peaks = vec![0.0f64; n];
    for ch in &buf.channels {
        for i in 0..n {
            let s0 = f64::from(ch[i.saturating_sub(1)]);
            let s1 = f64::from(ch[i]);
            let s2 = f64::from(ch[(i + 1).min(n - 1)]);
            let s3 = f64::from(ch[(i + 2).min(n - 1)]);
            let mut local_peak = s1.abs();
            for step in 1..4 {
                let t = f64::from(step) * 0.25;
                let y = catmull_rom(s0, s1, s2, s3, t);
                local_peak = local_peak.max(y.abs());
            }
            peaks[i] = peaks[i].max(local_peak);
        }
    }

    // Sliding window max over [i, min(n, i + lookahead)) for lookahead envelope.
    let mut gain = 1.0f64;
    for i in 0..n {
        let end = (i + lookahead).min(n);
        let mut window_peak = 0.0f64;
        for &p in &peaks[i..end] {
            window_peak = window_peak.max(p);
        }
        let target_gain = if window_peak > ceiling {
            ceiling / window_peak
        } else {
            1.0
        };
        if target_gain < gain {
            // Instantaneous brickwall attack
            gain = target_gain;
        } else {
            gain = release_coeff * gain + (1.0 - release_coeff) * target_gain;
        }
        let g = gain as f32;
        let hard_cap = ceiling as f32;
        for ch in &mut buf.channels {
            ch[i] = (ch[i] * g).clamp(-hard_cap, hard_cap);
        }
    }
}

#[inline]
pub(crate) fn catmull_rom(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

/// Noise gate with hold timer and smooth attack/release.
pub fn apply_noise_gate(
    buf: &mut AudioBuffer,
    threshold_db: f64,
    ratio: f64,
    attack_ms: f64,
    release_ms: f64,
    hold_ms: f64,
) {
    let n = buf.num_samples();
    if n == 0 || buf.channels.is_empty() {
        return;
    }
    let sr = f64::from(buf.sample_rate.max(1));
    let attack_coeff = (-1.0 / (attack_ms.max(0.1) * 0.001 * sr)).exp();
    let release_coeff = (-1.0 / (release_ms.max(1.0) * 0.001 * sr)).exp();
    let hold_samples = (hold_ms.max(0.0) * 0.001 * sr).round() as usize;
    let ratio = ratio.max(1.0);

    let mut env = 0.0f64;
    let mut gain = 1.0f64;
    let mut hold_remaining = 0usize;

    for i in 0..n {
        let mut detector = 0.0f64;
        for ch in &buf.channels {
            detector = detector.max(f64::from(ch[i]).abs());
        }
        env = 0.99 * env + 0.01 * detector;
        let level_db = linear_to_db(env.max(detector));
        let target_gain = if level_db >= threshold_db {
            hold_remaining = hold_samples;
            1.0
        } else if hold_remaining > 0 {
            hold_remaining -= 1;
            1.0
        } else {
            let below_db = threshold_db - level_db;
            db_to_linear(-below_db * (ratio - 1.0))
        };
        let coeff = if target_gain > gain {
            attack_coeff
        } else {
            release_coeff
        };
        gain = coeff * gain + (1.0 - coeff) * target_gain;
        let g = gain as f32;
        for ch in &mut buf.channels {
            ch[i] *= g;
        }
    }
}

/// Split-band de-esser: attenuates sibilant bandpass energy above threshold.
pub fn apply_de_esser(buf: &mut AudioBuffer, freq_hz: f64, q: f64, threshold_db: f64, ratio: f64) {
    let n = buf.num_samples();
    if n == 0 {
        return;
    }
    let sr = buf.sample_rate;
    let sr_f = f64::from(sr.max(1));
    let attack_coeff = (-1.0 / (0.002 * sr_f)).exp();
    let release_coeff = (-1.0 / (0.040 * sr_f)).exp();
    let ratio = ratio.max(1.0);

    for ch in &mut buf.channels {
        let mut bp = BiquadFilter::band_pass(freq_hz, q, sr);
        let mut env = 0.0f64;
        for sample in ch.iter_mut() {
            let x = f64::from(*sample);
            let sib = bp.process(x);
            let det = sib.abs();
            let c = if det > env {
                attack_coeff
            } else {
                release_coeff
            };
            env = c * env + (1.0 - c) * det;
            let level_db = linear_to_db(env);
            if level_db > threshold_db {
                let red_db = (level_db - threshold_db) * (1.0 - 1.0 / ratio);
                let g = db_to_linear(-red_db);
                // Subtract only the attenuated excess sibilant band
                *sample = (x - sib * (1.0 - g)) as f32;
            }
        }
    }
}

/// Deterministic Schroeder/Freeverb algorithmic reverb.
pub fn apply_reverb(
    buf: &mut AudioBuffer,
    room_size: f64,
    damping: f64,
    wet: f64,
    dry: f64,
    pre_delay_ms: f64,
) {
    let n = buf.num_samples();
    if n == 0 || buf.channels.is_empty() {
        return;
    }
    let sr = f64::from(buf.sample_rate.max(1));
    let scale = sr / 44_100.0;
    let feedback = (0.28 + room_size.clamp(0.0, 1.0) * 0.68).clamp(0.1, 0.96);
    let damp1 = damping.clamp(0.0, 0.95) * 0.4;
    let damp2 = 1.0 - damp1;
    let wet = wet.clamp(0.0, 1.0);
    let dry = dry.clamp(0.0, 1.0);
    let pre_delay_samples = ((pre_delay_ms.clamp(0.0, 200.0) * 0.001 * sr).round() as usize).max(1);

    let base_combs: [usize; 4] = [1116, 1188, 1277, 1356];
    let base_allpasses: [usize; 2] = [556, 441];

    for (ch_idx, ch) in buf.channels.iter_mut().enumerate() {
        let spread = (ch_idx % 2) * 23;
        let mut pre_buf = vec![0.0f64; pre_delay_samples];
        let mut pre_pos = 0usize;

        let mut combs: Vec<(Vec<f64>, usize, f64)> = base_combs
            .iter()
            .map(|&len| {
                let sz = (((len + spread) as f64) * scale).round().max(16.0) as usize;
                (vec![0.0f64; sz], 0usize, 0.0f64)
            })
            .collect();
        let mut allpasses: Vec<(Vec<f64>, usize)> = base_allpasses
            .iter()
            .map(|&len| {
                let sz = (((len + spread) as f64) * scale).round().max(16.0) as usize;
                (vec![0.0f64; sz], 0usize)
            })
            .collect();

        for sample in ch.iter_mut() {
            let input = f64::from(*sample);
            let delayed_in = pre_buf[pre_pos];
            pre_buf[pre_pos] = input;
            pre_pos = (pre_pos + 1) % pre_delay_samples;

            let mut acc = 0.0f64;
            for (cbuf, cpos, filter_store) in &mut combs {
                let out = cbuf[*cpos];
                *filter_store = out * damp2 + *filter_store * damp1;
                cbuf[*cpos] = delayed_in + *filter_store * feedback;
                *cpos = (*cpos + 1) % cbuf.len();
                acc += out;
            }
            acc *= 0.25;

            for (abuf, apos) in &mut allpasses {
                let buf_out = abuf[*apos];
                let out = -acc + buf_out;
                abuf[*apos] = acc + buf_out * 0.5;
                *apos = (*apos + 1) % abuf.len();
                acc = out;
            }

            *sample = (input * dry + acc * wet) as f32;
        }
    }
}

/// Deterministic feedback delay with one-pole high-cut tone filter in feedback loop.
pub fn apply_delay(
    buf: &mut AudioBuffer,
    delay_ms: f64,
    feedback: f64,
    mix: f64,
    high_cut_hz: f64,
) {
    let n = buf.num_samples();
    if n == 0 || buf.channels.is_empty() {
        return;
    }
    let sr = f64::from(buf.sample_rate.max(1));
    let delay_samples = ((delay_ms.clamp(1.0, 2000.0) * 0.001 * sr).round() as usize).max(1);
    let fb = feedback.clamp(0.0, 0.95);
    let m = mix.clamp(0.0, 1.0);
    let fc = high_cut_hz.clamp(200.0, sr * 0.45);
    let lp_alpha = (2.0 * std::f64::consts::PI * fc / sr).clamp(0.01, 1.0);

    for ch in &mut buf.channels {
        let mut ring = vec![0.0f64; delay_samples];
        let mut pos = 0usize;
        let mut lp_state = 0.0f64;
        for sample in ch.iter_mut() {
            let dry = f64::from(*sample);
            let delayed = ring[pos];
            lp_state += lp_alpha * (delayed - lp_state);
            ring[pos] = dry + lp_state * fb;
            pos = (pos + 1) % delay_samples;
            *sample = (dry * (1.0 - m) + delayed * m) as f32;
        }
    }
}

/// Pure-Rust RNNoise noise reduction via `nnnoiseless` (480-sample 48 kHz frames).
pub fn apply_noise_reduction(buf: &mut AudioBuffer, strength: f64) {
    let n = buf.num_samples();
    if n == 0 {
        return;
    }
    let mix = strength.clamp(0.0, 1.0) as f32;
    let inv_mix = 1.0 - mix;
    let frame_size = DenoiseState::FRAME_SIZE; // 480 samples at 48 kHz

    for ch in &mut buf.channels {
        let mut state = DenoiseState::new();
        let mut in_frame = [0.0f32; DenoiseState::FRAME_SIZE];
        let mut out_frame = [0.0f32; DenoiseState::FRAME_SIZE];
        let mut offset = 0usize;
        while offset < n {
            let chunk = (n - offset).min(frame_size);
            in_frame.fill(0.0);
            for i in 0..chunk {
                // nnnoiseless expects 16-bit PCM amplitude range [-32768, 32767].
                in_frame[i] = ch[offset + i] * 32767.0;
            }
            let _vad = state.process_frame(&mut out_frame, &in_frame);
            for i in 0..chunk {
                let denoised = (out_frame[i] / 32767.0).clamp(-1.0, 1.0);
                ch[offset + i] = ch[offset + i] * inv_mix + denoised * mix;
            }
            offset += frame_size;
        }
    }
}

/// Sidechain ducking: attenuates `target` whenever `trigger` exceeds `link.threshold_db`.
pub fn apply_sidechain_ducking(
    target: &mut AudioBuffer,
    trigger: &AudioBuffer,
    link: &SidechainLink,
) {
    if !link.enabled {
        return;
    }
    let n = target.num_samples().min(trigger.num_samples());
    if n == 0 || target.channels.is_empty() || trigger.channels.is_empty() {
        return;
    }
    let sr = f64::from(target.sample_rate.max(1));
    let attack_coeff = (-1.0 / (link.attack_ms.max(0.1) * 0.001 * sr)).exp();
    let release_coeff = (-1.0 / (link.release_ms.max(1.0) * 0.001 * sr)).exp();
    let ratio = link.ratio.max(1.0);
    let mut env = 0.0f64;

    for i in 0..n {
        let mut trig = 0.0f64;
        for ch in &trigger.channels {
            trig = trig.max(f64::from(ch[i]).abs());
        }
        let coeff = if trig > env {
            attack_coeff
        } else {
            release_coeff
        };
        env = coeff * env + (1.0 - coeff) * trig;
        let trig_db = linear_to_db(env);
        let reduction_db = if trig_db > link.threshold_db {
            (trig_db - link.threshold_db) * (1.0 - 1.0 / ratio)
        } else {
            0.0
        };
        let gain = db_to_linear(-reduction_db) as f32;
        for ch in &mut target.channels {
            ch[i] *= gain;
        }
    }
}
