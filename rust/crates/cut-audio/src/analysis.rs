//! Real pure-Rust audio analysis & metering:
//! - ITU-R BS.1770-4 / EBU R128 loudness (integrated, short-term, momentary LUFS) & true peak (dBTP)
//! - Silence detection (dBFS threshold + minimum duration)
//! - Spectral-flux onset & beat/BPM detection (`rustfft`)
//! - Welch-averaged FFT spectrum analyzer (`rustfft`)
//! - Waveform peak/RMS bucket extraction

use crate::dsp::{catmull_rom, BiquadFilter};
use crate::{linear_to_db, AudioBuffer};
use cut_core::AudioChannelLayout;
use rustfft::{num_complex::Complex, FftPlanner};
use serde::{Deserialize, Serialize};

/// EBU R128 / ITU-R BS.1770-4 loudness & peak metering report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoudnessReport {
    pub integrated_lufs: f64,
    pub momentary_max_lufs: f64,
    pub short_term_max_lufs: f64,
    pub momentary_lufs: Vec<f64>,
    pub short_term_lufs: Vec<f64>,
    pub true_peak_dbtp: f64,
    pub sample_peak_dbfs: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SilenceInterval {
    pub start_sec: f64,
    pub end_sec: f64,
    pub start_frame: u64,
    pub end_frame: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeatAnalysis {
    pub bpm: f64,
    pub beats_sec: Vec<f64>,
    pub beat_frames: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpectrumBin {
    pub freq_hz: f64,
    pub magnitude_db: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaveformBucket {
    pub min: f32,
    pub max: f32,
    pub peak: f32,
    pub rms: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaveformData {
    pub sample_rate: u32,
    pub duration_secs: f64,
    pub buckets: Vec<WaveformBucket>,
}

/// Construct ITU-R BS.1770-4 K-weighting Stage 1 (pre-filter high shelf) and Stage 2 (RLB high-pass).
fn k_weighting_filters(sample_rate: u32) -> (BiquadFilter, BiquadFilter) {
    if sample_rate == 48_000 {
        // Exact ITU-R BS.1770-4 Table 1 & Table 2 coefficients for 48 kHz.
        let stage1 = BiquadFilter::from_coeffs(
            1.535_124_859_586_97,
            -2.691_696_189_406_38,
            1.198_392_810_852_85,
            1.0,
            -1.690_659_293_182_41,
            0.732_480_774_215_85,
        );
        let stage2 = BiquadFilter::from_coeffs(
            1.0,
            -2.0,
            1.0,
            1.0,
            -1.990_047_454_833_98,
            0.990_072_250_366_21,
        );
        return (stage1, stage2);
    }

    // General sample-rate bilinear transform matching ITU-R BS.1770-4 analog specification.
    let fs = f64::from(sample_rate.max(8_000));
    // Stage 1: high shelf (+3.999843853973347 dB, f0 = 1681.974450955533 Hz, Q = 0.7071752369554196)
    let db = 3.999_843_853_973_347;
    let f0 = 1_681.974_450_955_533;
    let q = 0.707_175_236_955_419_6;
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let vh = 10.0f64.powf(db / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let b0 = (vh + vb * k / q + k * k) / a0;
    let b1 = 2.0 * (k * k - vh) / a0;
    let b2 = (vh - vb * k / q + k * k) / a0;
    let a1 = 2.0 * (k * k - 1.0) / a0;
    let a2 = (1.0 - k / q + k * k) / a0;
    let stage1 = BiquadFilter::from_coeffs(b0, b1, b2, 1.0, a1, a2);

    // Stage 2: RLB high-pass (f0 = 38.13547087602444 Hz, Q = 0.5003270373238773)
    let f0_hp = 38.135_470_876_024_44;
    let q_hp = 0.500_327_037_323_877_3;
    let k_hp = (std::f64::consts::PI * f0_hp / fs).tan();
    let a0_hp = 1.0 + k_hp / q_hp + k_hp * k_hp;
    let a1_hp = 2.0 * (k_hp * k_hp - 1.0) / a0_hp;
    let a2_hp = (1.0 - k_hp / q_hp + k_hp * k_hp) / a0_hp;
    let stage2 = BiquadFilter::from_coeffs(1.0, -2.0, 1.0, 1.0, a1_hp, a2_hp);
    (stage1, stage2)
}

fn channel_weight(layout: AudioChannelLayout, ch_idx: usize) -> f64 {
    match layout {
        AudioChannelLayout::Stereo => 1.0,
        AudioChannelLayout::Surround51 => match ch_idx {
            0..=2 => 1.0,  // FL, FR, FC
            3 => 0.0,      // LFE excluded from BS.1770 loudness sum
            4 | 5 => 1.41, // BL/Ls, BR/Rs (+1.5 dB)
            _ => 0.0,
        },
    }
}

/// Measure 4x oversampled inter-sample true peak in dBTP.
#[must_use]
pub fn measure_true_peak_dbtp(buf: &AudioBuffer) -> f64 {
    let n = buf.num_samples();
    if n == 0 || buf.channels.is_empty() {
        return -140.0;
    }
    let mut max_peak = 0.0f64;
    for ch in &buf.channels {
        for i in 0..n {
            let s0 = f64::from(ch[i.saturating_sub(1)]);
            let s1 = f64::from(ch[i]);
            let s2 = f64::from(ch[(i + 1).min(n - 1)]);
            let s3 = f64::from(ch[(i + 2).min(n - 1)]);
            max_peak = max_peak.max(s1.abs());
            for step in 1..4 {
                let t = f64::from(step) * 0.25;
                let y = catmull_rom(s0, s1, s2, s3, t);
                max_peak = max_peak.max(y.abs());
            }
        }
    }
    linear_to_db(max_peak)
}

/// Compute ITU-R BS.1770-4 / EBU R128 loudness metrics and true peak.
#[must_use]
pub fn measure_loudness(buf: &AudioBuffer) -> LoudnessReport {
    let n = buf.num_samples();
    let sample_peak_dbfs = linear_to_db(f64::from(buf.peak_linear()));
    let true_peak_dbtp = measure_true_peak_dbtp(buf);
    if n == 0 || buf.channels.is_empty() || buf.sample_rate == 0 {
        return LoudnessReport {
            integrated_lufs: -140.0,
            momentary_max_lufs: -140.0,
            short_term_max_lufs: -140.0,
            momentary_lufs: Vec::new(),
            short_term_lufs: Vec::new(),
            true_peak_dbtp,
            sample_peak_dbfs,
        };
    }

    // Apply K-weighting per channel and accumulate weighted squared signal.
    let mut weighted_sq = vec![0.0f64; n];
    for (ch_idx, ch) in buf.channels.iter().enumerate() {
        let g = channel_weight(buf.layout, ch_idx);
        if g <= 0.0 {
            continue;
        }
        let (mut s1, mut s2) = k_weighting_filters(buf.sample_rate);
        for (i, &sample) in ch.iter().enumerate() {
            let y1 = s1.process(f64::from(sample));
            let y2 = s2.process(y1);
            weighted_sq[i] += g * y2 * y2;
        }
    }

    // Prefix sum for O(1) sliding window energy queries.
    let mut prefix = Vec::with_capacity(n + 1);
    prefix.push(0.0f64);
    let mut acc = 0.0f64;
    for &w in &weighted_sq {
        acc += w;
        prefix.push(acc);
    }

    let sr = buf.sample_rate as usize;
    let mom_win = ((sr * 400) / 1000).max(1);
    let hop = ((sr * 100) / 1000).max(1);
    let st_win = (sr * 3).max(1);

    let power_to_lufs = |mean_power: f64| -> f64 {
        if mean_power <= 1e-14 {
            -140.0
        } else {
            -0.691 + 10.0 * mean_power.log10()
        }
    };

    // Momentary blocks (400 ms window, 100 ms hop)
    let mut momentary_powers = Vec::new();
    let mut momentary_lufs = Vec::new();
    if n < mom_win {
        let mean_p = prefix[n] / (n as f64);
        momentary_powers.push(mean_p);
        momentary_lufs.push(power_to_lufs(mean_p));
    } else {
        let mut start = 0usize;
        while start + mom_win <= n {
            let mean_p = (prefix[start + mom_win] - prefix[start]) / (mom_win as f64);
            momentary_powers.push(mean_p);
            momentary_lufs.push(power_to_lufs(mean_p));
            start += hop;
        }
    }

    // Short-term blocks (3 s window, 100 ms hop)
    let mut short_term_lufs = Vec::new();
    if n < st_win {
        let mean_p = prefix[n] / (n as f64);
        short_term_lufs.push(power_to_lufs(mean_p));
    } else {
        let mut start = 0usize;
        while start + st_win <= n {
            let mean_p = (prefix[start + st_win] - prefix[start]) / (st_win as f64);
            short_term_lufs.push(power_to_lufs(mean_p));
            start += hop;
        }
    }

    // BS.1770-4 dual gating:
    // 1. Absolute gate at -70.0 LKFS
    let abs_gated: Vec<f64> = momentary_powers
        .iter()
        .copied()
        .filter(|&p| power_to_lufs(p) > -70.0)
        .collect();

    let integrated_lufs = if abs_gated.is_empty() {
        -140.0
    } else {
        let abs_mean = abs_gated.iter().sum::<f64>() / (abs_gated.len() as f64);
        let rel_thresh = power_to_lufs(abs_mean) - 10.0;
        let rel_gated: Vec<f64> = abs_gated
            .into_iter()
            .filter(|&p| power_to_lufs(p) > rel_thresh)
            .collect();
        if rel_gated.is_empty() {
            power_to_lufs(abs_mean)
        } else {
            let final_mean = rel_gated.iter().sum::<f64>() / (rel_gated.len() as f64);
            power_to_lufs(final_mean)
        }
    };

    let momentary_max_lufs = momentary_lufs.iter().copied().fold(-140.0f64, f64::max);
    let short_term_max_lufs = short_term_lufs.iter().copied().fold(-140.0f64, f64::max);

    LoudnessReport {
        integrated_lufs,
        momentary_max_lufs,
        short_term_max_lufs,
        momentary_lufs,
        short_term_lufs,
        true_peak_dbtp,
        sample_peak_dbfs,
    }
}

/// Detect silent intervals where short-window RMS stays strictly below `threshold_db`
/// for at least `min_duration_ms`.
#[must_use]
pub fn detect_silences(
    buf: &AudioBuffer,
    threshold_db: f64,
    min_duration_ms: f64,
    fps: u32,
) -> Vec<SilenceInterval> {
    let n = buf.num_samples();
    if n == 0 || buf.sample_rate == 0 || buf.channels.is_empty() {
        return Vec::new();
    }
    let sr = f64::from(buf.sample_rate);
    let win = ((sr * 0.010).round() as usize).max(1); // 10 ms analysis window & hop
    let min_dur_sec = (min_duration_ms / 1000.0).max(0.0);
    let fps_f = f64::from(fps.max(1));

    let num_windows = n.div_ceil(win);
    let mut is_silent = Vec::with_capacity(num_windows);

    for w in 0..num_windows {
        let start = w * win;
        let end = (start + win).min(n);
        let len = (end - start).max(1);
        let mut sum_sq = 0.0f64;
        for ch in &buf.channels {
            for &s in &ch[start..end] {
                let v = f64::from(s);
                sum_sq += v * v;
            }
        }
        let rms = (sum_sq / ((len * buf.channels.len()) as f64)).sqrt();
        is_silent.push(linear_to_db(rms) < threshold_db);
    }

    let mut intervals = Vec::new();
    let mut run_start: Option<usize> = None;

    for (idx, &silent) in is_silent.iter().enumerate() {
        if silent {
            if run_start.is_none() {
                run_start = Some(idx);
            }
        } else if let Some(s_idx) = run_start.take() {
            let start_sample = s_idx * win;
            let end_sample = (idx * win).min(n);
            let start_sec = start_sample as f64 / sr;
            let end_sec = end_sample as f64 / sr;
            if end_sec - start_sec >= min_dur_sec {
                intervals.push(SilenceInterval {
                    start_sec,
                    end_sec,
                    start_frame: (start_sec * fps_f).round() as u64,
                    end_frame: (end_sec * fps_f).round() as u64,
                });
            }
        }
    }

    if let Some(s_idx) = run_start {
        let start_sample = s_idx * win;
        let end_sample = n;
        let start_sec = start_sample as f64 / sr;
        let end_sec = end_sample as f64 / sr;
        if end_sec - start_sec >= min_dur_sec {
            intervals.push(SilenceInterval {
                start_sec,
                end_sec,
                start_frame: (start_sec * fps_f).round() as u64,
                end_frame: (end_sec * fps_f).round() as u64,
            });
        }
    }

    intervals
}

/// Spectral-flux onset & tempo (BPM) beat detector using `rustfft`.
#[must_use]
pub fn detect_beats(buf: &AudioBuffer, fps: u32) -> BeatAnalysis {
    let mono = buf.to_mono();
    let n = mono.len();
    if n < 1024 || buf.sample_rate == 0 {
        return BeatAnalysis {
            bpm: 0.0,
            beats_sec: Vec::new(),
            beat_frames: Vec::new(),
        };
    }

    let sr = f64::from(buf.sample_rate);
    let fft_size = 1024usize;
    let hop = 512usize;
    let num_frames = (n - fft_size) / hop + 1;
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(fft_size);

    let hann: Vec<f32> = (0..fft_size)
        .map(|i| {
            let p = 2.0 * std::f64::consts::PI * (i as f64) / (fft_size as f64);
            (0.5 * (1.0 - p.cos())) as f32
        })
        .collect();

    let half_bins = fft_size / 2 + 1;
    let mut prev_mag = vec![0.0f64; half_bins];
    let mut flux = vec![0.0f64; num_frames];
    let mut scratch = vec![Complex::new(0.0f32, 0.0f32); fft_size];

    for (frame_idx, flux_slot) in flux.iter_mut().enumerate().take(num_frames) {
        let start = frame_idx * hop;
        for i in 0..fft_size {
            scratch[i] = Complex::new(mono[start + i] * hann[i], 0.0);
        }
        fft.process(&mut scratch);

        let mut f_val = 0.0f64;
        for (k, c) in scratch.iter().take(half_bins).enumerate() {
            let mag =
                (f64::from(c.re) * f64::from(c.re) + f64::from(c.im) * f64::from(c.im)).sqrt();
            let diff = mag - prev_mag[k];
            if diff > 0.0 {
                f_val += diff;
            }
            prev_mag[k] = mag;
        }
        *flux_slot = f_val;
    }

    // Peak-pick onset frames with adaptive local mean + global floor.
    let mean_flux = flux.iter().sum::<f64>() / (flux.len().max(1) as f64);
    let max_flux = flux.iter().copied().fold(0.0f64, f64::max);
    if max_flux <= 1e-6 {
        return BeatAnalysis {
            bpm: 0.0,
            beats_sec: Vec::new(),
            beat_frames: Vec::new(),
        };
    }

    let min_gap_frames = ((0.18 * sr) / (hop as f64)).round().max(1.0) as usize;
    let mut onset_frames = Vec::new();
    let mut last_onset: Option<usize> = None;

    for i in 0..num_frames {
        let lo = i.saturating_sub(8);
        let hi = (i + 9).min(num_frames);
        let local_mean = flux[lo..hi].iter().sum::<f64>() / ((hi - lo) as f64);
        let thresh = (local_mean * 1.5).max(mean_flux * 1.2).max(max_flux * 0.12);
        let is_local_max =
            (i == 0 || flux[i] >= flux[i - 1]) && (i + 1 == num_frames || flux[i] > flux[i + 1]);
        if is_local_max && flux[i] >= thresh {
            let ok_gap = last_onset.is_none_or(|prev| i >= prev + min_gap_frames);
            if ok_gap {
                onset_frames.push(i);
                last_onset = Some(i);
            }
        }
    }

    let frame_rate = sr / (hop as f64);
    let beats_sec: Vec<f64> = onset_frames
        .iter()
        .map(|&f| (f * hop) as f64 / sr)
        .collect();

    // Estimate BPM from inter-onset intervals (median) refined by novelty autocorrelation in [60, 200] BPM.
    let bpm = if beats_sec.len() >= 2 {
        let mut iois: Vec<f64> = beats_sec
            .windows(2)
            .map(|w| w[1] - w[0])
            .filter(|&dt| (0.25..=1.2).contains(&dt))
            .collect();
        if !iois.is_empty() {
            iois.sort_by(|a, b| a.total_cmp(b));
            let median_ioi = iois[iois.len() / 2];
            let mut candidate = 60.0 / median_ioi;
            while candidate < 60.0 {
                candidate *= 2.0;
            }
            while candidate > 200.0 {
                candidate *= 0.5;
            }
            candidate
        } else {
            estimate_bpm_autocorrelation(&flux, frame_rate)
        }
    } else {
        estimate_bpm_autocorrelation(&flux, frame_rate)
    };

    let fps_f = f64::from(fps.max(1));
    let beat_frames: Vec<u64> = beats_sec
        .iter()
        .map(|&t| (t * fps_f).round() as u64)
        .collect();

    BeatAnalysis {
        bpm,
        beats_sec,
        beat_frames,
    }
}

fn estimate_bpm_autocorrelation(flux: &[f64], frame_rate: f64) -> f64 {
    let min_lag = ((60.0 / 200.0) * frame_rate).round().max(1.0) as usize;
    let max_lag = frame_rate
        .round()
        .min((flux.len().saturating_sub(1)) as f64) as usize;
    if max_lag <= min_lag {
        return 0.0;
    }
    let mut best_lag = min_lag;
    let mut best_score = f64::NEG_INFINITY;
    for lag in min_lag..=max_lag {
        let mut sum = 0.0f64;
        let count = flux.len() - lag;
        for i in 0..count {
            sum += flux[i] * flux[i + lag];
        }
        let norm = sum / (count.max(1) as f64);
        if norm > best_score {
            best_score = norm;
            best_lag = lag;
        }
    }
    60.0 * frame_rate / (best_lag as f64)
}

/// Welch-averaged FFT magnitude spectrum (dBFS) across the buffer.
#[must_use]
pub fn compute_spectrum(buf: &AudioBuffer, fft_size: usize) -> Vec<SpectrumBin> {
    let fft_len = fft_size.next_power_of_two().clamp(256, 16_384);
    let mono = buf.to_mono();
    if mono.is_empty() || buf.sample_rate == 0 {
        return Vec::new();
    }

    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(fft_len);
    let hann: Vec<f32> = (0..fft_len)
        .map(|i| {
            let p = 2.0 * std::f64::consts::PI * (i as f64) / (fft_len as f64);
            (0.5 * (1.0 - p.cos())) as f32
        })
        .collect();
    let coherent_gain: f64 = hann.iter().map(|&w| f64::from(w)).sum::<f64>() * 0.5;

    let half_bins = fft_len / 2 + 1;
    let mut mag_acc = vec![0.0f64; half_bins];
    let hop = fft_len / 2;
    let mut frames = 0usize;
    let mut scratch = vec![Complex::new(0.0f32, 0.0f32); fft_len];

    let mut start = 0usize;
    loop {
        for i in 0..fft_len {
            let s = mono.get(start + i).copied().unwrap_or(0.0);
            scratch[i] = Complex::new(s * hann[i], 0.0);
        }
        fft.process(&mut scratch);
        for (k, c) in scratch.iter().take(half_bins).enumerate() {
            let mag = (f64::from(c.re) * f64::from(c.re) + f64::from(c.im) * f64::from(c.im))
                .sqrt()
                / coherent_gain.max(1e-9);
            mag_acc[k] += mag;
        }
        frames += 1;
        if start + fft_len >= mono.len() {
            break;
        }
        start += hop;
    }

    let sr = f64::from(buf.sample_rate);
    let denom = frames.max(1) as f64;
    mag_acc
        .into_iter()
        .enumerate()
        .map(|(k, sum)| {
            let freq_hz = (k as f64) * sr / (fft_len as f64);
            let mag = sum / denom;
            SpectrumBin {
                freq_hz,
                magnitude_db: linear_to_db(mag),
            }
        })
        .collect()
}

/// Query magnitude in dBFS at the FFT bin nearest `target_freq_hz`.
#[must_use]
pub fn spectrum_magnitude_at(bins: &[SpectrumBin], target_freq_hz: f64) -> f64 {
    bins.iter()
        .min_by(|a, b| {
            (a.freq_hz - target_freq_hz)
                .abs()
                .total_cmp(&(b.freq_hz - target_freq_hz).abs())
        })
        .map_or(-140.0, |b| b.magnitude_db)
}

/// Extract normalized waveform peak/min/max/rms buckets across the audio buffer.
#[must_use]
pub fn extract_waveform(buf: &AudioBuffer, num_buckets: usize) -> WaveformData {
    let mono = buf.to_mono();
    let n = mono.len();
    let count = num_buckets.clamp(1, 16_384);
    let mut buckets = Vec::with_capacity(count);
    if n == 0 {
        for _ in 0..count {
            buckets.push(WaveformBucket {
                min: 0.0,
                max: 0.0,
                peak: 0.0,
                rms: 0.0,
            });
        }
    } else {
        for b in 0..count {
            let start = (b * n) / count;
            let end = (((b + 1) * n) / count).max(start + 1).min(n);
            let mut min_v = 1.0f32;
            let mut max_v = -1.0f32;
            let mut peak_v = 0.0f32;
            let mut sum_sq = 0.0f64;
            for &s in &mono[start..end] {
                min_v = min_v.min(s);
                max_v = max_v.max(s);
                peak_v = peak_v.max(s.abs());
                sum_sq += f64::from(s) * f64::from(s);
            }
            let rms = (sum_sq / ((end - start).max(1) as f64)).sqrt() as f32;
            buckets.push(WaveformBucket {
                min: min_v,
                max: max_v,
                peak: peak_v.clamp(0.0, 1.0),
                rms: rms.clamp(0.0, 1.0),
            });
        }
    }
    WaveformData {
        sample_rate: buf.sample_rate,
        duration_secs: buf.duration_secs(),
        buckets,
    }
}
