//! Pure-Rust WSOLA (Waveform Similarity Overlap-Add) pitch-preserving time-stretch
//! and pitch shifting, wired to clip speed / speed ramps and pitch parameters.

use crate::AudioBuffer;

/// Resample a single channel linearly/cubically by `ratio` (`output_len = round(in.len() / ratio)`).
/// `ratio > 1.0` speeds up (shorter output, higher pitch); `ratio < 1.0` slows down.
#[must_use]
pub fn resample_channel_linear(input: &[f32], speed_ratio: f64) -> Vec<f32> {
    if input.is_empty() {
        return Vec::new();
    }
    let ratio = speed_ratio.clamp(0.1, 8.0);
    let out_len = ((input.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    let max_idx = input.len() - 1;
    for i in 0..out_len {
        let pos = (i as f64) * ratio;
        let idx = (pos.floor() as usize).min(max_idx);
        let frac = (pos - idx as f64) as f32;
        let s0 = input[idx];
        let s1 = input[(idx + 1).min(max_idx)];
        out.push(s0 + (s1 - s0) * frac);
    }
    out
}

/// Resample an `AudioBuffer` without pitch preservation (varispeed).
#[must_use]
pub fn varispeed(buf: &AudioBuffer, speed: f64) -> AudioBuffer {
    if (speed - 1.0).abs() < 1e-4 {
        return buf.clone();
    }
    let channels = buf
        .channels
        .iter()
        .map(|ch| resample_channel_linear(ch, speed))
        .collect();
    AudioBuffer {
        sample_rate: buf.sample_rate,
        layout: buf.layout,
        channels,
    }
}

/// WSOLA pitch-preserving time-stretch:
/// `speed_rate > 1.0` produces a shorter buffer (faster playback) at the SAME pitch;
/// `speed_rate < 1.0` produces a longer buffer (slower playback) at the SAME pitch.
#[must_use]
pub fn time_stretch_wsola(buf: &AudioBuffer, speed_rate: f64) -> AudioBuffer {
    let rate = speed_rate.clamp(0.1, 8.0);
    if (rate - 1.0).abs() < 1e-4 || buf.num_samples() < 64 {
        return buf.clone();
    }
    let in_len = buf.num_samples();
    let out_len = ((in_len as f64) / rate).round().max(1.0) as usize;

    // ~24 ms Hann window at 48 kHz -> 1024 samples, 50% overlap (hop = 512).
    let win_len: usize =
        ((f64::from(buf.sample_rate) * 0.022).round() as usize).clamp(128, 2048) & !1;
    let syn_hop = win_len / 2;
    let search_radius = syn_hop / 2;

    let mut hann = vec![0.0f32; win_len];
    for (i, w) in hann.iter_mut().enumerate() {
        let phase = 2.0 * std::f64::consts::PI * (i as f64) / (win_len as f64);
        *w = (0.5 * (1.0 - phase.cos())) as f32;
    }

    // Use mono guide track for coherent multi-channel WSOLA splice offsets so stereo phase is preserved.
    let guide = buf.to_mono();
    let num_frames = out_len.div_ceil(syn_hop) + 2;
    let mut analysis_offsets = Vec::with_capacity(num_frames);
    analysis_offsets.push(0usize);

    for frame_idx in 1..num_frames {
        let nominal = ((frame_idx * syn_hop) as f64 * rate).round() as usize;
        let prev_natural = analysis_offsets[frame_idx - 1].saturating_add(syn_hop);
        if nominal + win_len >= in_len || prev_natural + syn_hop >= in_len {
            analysis_offsets.push(nominal.min(in_len.saturating_sub(1)));
            continue;
        }
        let search_lo = nominal.saturating_sub(search_radius);
        let search_hi = (nominal + search_radius).min(in_len.saturating_sub(win_len));
        let mut best_pos = nominal.min(search_hi);
        let mut best_corr = f64::NEG_INFINITY;

        // Cross-correlate the overlap half against natural continuation of previous grain.
        let step = (syn_hop / 32).max(1);
        for cand in (search_lo..=search_hi).step_by(2) {
            let mut dot = 0.0f64;
            let mut norm_a = 0.0f64;
            let mut norm_b = 0.0f64;
            let mut k = 0usize;
            while k < syn_hop {
                let a = f64::from(guide[prev_natural + k]);
                let b = f64::from(guide[cand + k]);
                dot += a * b;
                norm_a += a * a;
                norm_b += b * b;
                k += step;
            }
            let denom = (norm_a * norm_b).sqrt().max(1e-12);
            let score = dot / denom;
            if score > best_corr {
                best_corr = score;
                best_pos = cand;
            }
        }
        analysis_offsets.push(best_pos);
    }

    let mut out_channels = vec![vec![0.0f32; out_len]; buf.num_channels()];
    let mut weight_sum = vec![0.0f32; out_len];

    for (frame_idx, &src_start) in analysis_offsets.iter().enumerate() {
        let dst_start = frame_idx * syn_hop;
        if dst_start >= out_len {
            break;
        }
        let copy_n = win_len.min(out_len - dst_start);
        for i in 0..copy_n {
            let w = hann[i];
            weight_sum[dst_start + i] += w;
            let src_idx = src_start + i;
            if src_idx < in_len {
                for (dst_ch, src_ch) in out_channels.iter_mut().zip(buf.channels.iter()) {
                    dst_ch[dst_start + i] += src_ch[src_idx] * w;
                }
            }
        }
    }

    for i in 0..out_len {
        let w = weight_sum[i];
        if w > 1e-5 {
            let inv = 1.0 / w;
            for ch in &mut out_channels {
                ch[i] *= inv;
            }
        }
    }

    AudioBuffer {
        sample_rate: buf.sample_rate,
        layout: buf.layout,
        channels: out_channels,
    }
}

/// Pitch shift by `semitones` while preserving original duration:
/// WSOLA time-stretches by `1 / pitch_factor`, then resamples by `pitch_factor`.
#[must_use]
pub fn pitch_shift_semitones(buf: &AudioBuffer, semitones: f64) -> AudioBuffer {
    if semitones.abs() < 1e-4 || buf.num_samples() < 64 {
        return buf.clone();
    }
    let pitch_factor = 2.0f64.powf(semitones.clamp(-24.0, 24.0) / 12.0);
    let target_len = buf.num_samples();
    let stretched = time_stretch_wsola(buf, 1.0 / pitch_factor);
    let mut shifted = varispeed(&stretched, pitch_factor);
    // Ensure exact original sample length
    for ch in &mut shifted.channels {
        ch.resize(target_len, 0.0);
    }
    shifted
}
