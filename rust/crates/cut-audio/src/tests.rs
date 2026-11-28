use crate::analysis::{
    compute_spectrum, detect_beats, detect_silences, extract_waveform, measure_loudness,
    measure_true_peak_dbtp, spectrum_magnitude_at,
};
use crate::decode::{AudioDecoder, BoundedAudioCache};
use crate::dsp::{
    apply_compressor, apply_de_esser, apply_delay, apply_limiter, apply_noise_gate,
    apply_noise_reduction, apply_parametric_eq, apply_reverb, apply_sidechain_ducking,
};
use crate::io::{record_voiceover_to_timeline, AudioPlaybackSink, MockAudioDevice};
use crate::mixer::{mix_timeline, scrub_timeline, MemoryAudioSource};
use crate::stretch::{pitch_shift_semitones, time_stretch_wsola};
use crate::wav::{read_wav_bytes, write_wav_bytes, write_wav_file};
use crate::{db_to_linear, linear_to_db, AudioBuffer, INTERNAL_SAMPLE_RATE};
use cut_core::{
    AudioChannelLayout, AudioCrossfadeCurve, AudioDspKind, AudioDspTargetKind, AudioExportFormat,
    Command, CommandBus, EqBand, EqBandKind, InterpolationMode, SidechainLink, Timeline, TrackKind,
    TransitionAlignment,
};
use std::collections::BTreeMap;

fn rms_range(buf: &AudioBuffer, start_sec: f64, end_sec: f64) -> f64 {
    let sr = f64::from(buf.sample_rate);
    let s0 = (start_sec * sr).round() as usize;
    let s1 = ((end_sec * sr).round() as usize).min(buf.num_samples());
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for ch in &buf.channels {
        for &v in &ch[s0..s1] {
            let x = f64::from(v);
            sum += x * x;
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        (sum / count as f64).sqrt()
    }
}

#[test]
fn eq_cuts_and_boosts_target_band_verified_via_fft() {
    let n = INTERNAL_SAMPLE_RATE as usize; // 1.0 s
    let mut sig = AudioBuffer::silent(INTERNAL_SAMPLE_RATE, AudioChannelLayout::Stereo, n);
    let sr = f64::from(INTERNAL_SAMPLE_RATE);
    for i in 0..n {
        let t = (i as f64) / sr;
        let v = (0.2 * (2.0 * std::f64::consts::PI * 200.0 * t).sin()
            + 0.2 * (2.0 * std::f64::consts::PI * 1000.0 * t).sin()
            + 0.2 * (2.0 * std::f64::consts::PI * 5000.0 * t).sin()) as f32;
        sig.channels[0][i] = v;
        sig.channels[1][i] = v;
    }

    let before_spec = compute_spectrum(&sig, 4096);
    let b_200 = spectrum_magnitude_at(&before_spec, 200.0);
    let b_1000 = spectrum_magnitude_at(&before_spec, 1000.0);
    let b_5000 = spectrum_magnitude_at(&before_spec, 5000.0);

    apply_parametric_eq(
        &mut sig,
        &[
            EqBand {
                kind: EqBandKind::Peak,
                freq_hz: 1000.0,
                gain_db: 6.0,
                q: 2.0,
                enabled: true,
            },
            EqBand {
                kind: EqBandKind::Peak,
                freq_hz: 5000.0,
                gain_db: -12.0,
                q: 2.0,
                enabled: true,
            },
        ],
    );

    let after_spec = compute_spectrum(&sig, 4096);
    let a_200 = spectrum_magnitude_at(&after_spec, 200.0);
    let a_1000 = spectrum_magnitude_at(&after_spec, 1000.0);
    let a_5000 = spectrum_magnitude_at(&after_spec, 5000.0);

    let delta_200 = a_200 - b_200;
    let delta_1000 = a_1000 - b_1000;
    let delta_5000 = a_5000 - b_5000;

    assert!(
        delta_200.abs() < 1.0,
        "200 Hz should stay near unity, got delta {delta_200:.2} dB"
    );
    assert!(
        (delta_1000 - 6.0).abs() < 1.0,
        "1000 Hz should boost by +6 dB (±1 dB), got delta {delta_1000:.2} dB"
    );
    assert!(
        (delta_5000 - (-12.0)).abs() < 1.0,
        "5000 Hz should cut by -12 dB (±1 dB), got delta {delta_5000:.2} dB"
    );
}

#[test]
fn compressor_reduces_gain_at_configured_ratio_and_limiter_caps_strictly_below_ceiling() {
    let n = INTERNAL_SAMPLE_RATE as usize;
    let in_db = -4.0;
    let amp = db_to_linear(in_db) as f32;
    let mut comp_buf = AudioBuffer::sine(
        1000.0,
        INTERNAL_SAMPLE_RATE,
        AudioChannelLayout::Stereo,
        n,
        amp,
    );

    let threshold_db = -16.0;
    let ratio = 4.0;
    apply_compressor(&mut comp_buf, threshold_db, ratio, 1.0, 50.0, 0.0);

    // Measure peak in settled second half [0.5s, 1.0s]
    let settled = comp_buf.slice(n / 2, n / 2);
    let out_peak_db = linear_to_db(f64::from(settled.peak_linear()));
    let expected_db = threshold_db + (in_db - threshold_db) / ratio; // -13.0 dBFS
    assert!(
        (out_peak_db - expected_db).abs() < 1.5,
        "Compressor output peak {out_peak_db:.2} dBFS should match configured ratio target ~{expected_db:.2} dBFS"
    );
    assert!(
        out_peak_db < in_db - 6.0,
        "Compressor must significantly attenuate above threshold"
    );

    // Brickwall / true-peak limiter strictly below ceiling (-1.0 dBTP)
    let mut hot = AudioBuffer::sine(
        997.0,
        INTERNAL_SAMPLE_RATE,
        AudioChannelLayout::Stereo,
        n / 2,
        1.8, // +5.1 dBFS over full scale
    );
    let ceiling_db = -1.0;
    apply_limiter(&mut hot, ceiling_db, 40.0);
    let sample_peak_db = linear_to_db(f64::from(hot.peak_linear()));
    let true_peak_dbtp = measure_true_peak_dbtp(&hot);
    assert!(
        sample_peak_db < ceiling_db,
        "Limiter sample peak {sample_peak_db:.3} dBFS must stay strictly below {ceiling_db} dB"
    );
    assert!(
        true_peak_dbtp < ceiling_db,
        "Limiter true peak {true_peak_dbtp:.3} dBTP must stay strictly below {ceiling_db} dB"
    );
}

#[test]
fn sidechain_ducking_attenuates_target_only_while_trigger_is_active() {
    let sr = INTERNAL_SAMPLE_RATE;
    let n = (sr * 2) as usize; // 2.0 seconds
    let mut target = AudioBuffer::sine(440.0, sr, AudioChannelLayout::Stereo, n, 0.5);
    let mut trigger = AudioBuffer::silent(sr, AudioChannelLayout::Stereo, n);

    // Activate trigger during [0.5s, 1.2s]
    let trig_start = (0.5 * f64::from(sr)) as usize;
    let trig_end = (1.2 * f64::from(sr)) as usize;
    for i in trig_start..trig_end {
        let phase = 2.0 * std::f64::consts::PI * 1000.0 * (i as f64) / f64::from(sr);
        let v = (phase.sin() as f32) * 0.7;
        trigger.channels[0][i] = v;
        trigger.channels[1][i] = v;
    }

    let base_rms = rms_range(&target, 0.1, 0.4);
    let link = SidechainLink {
        id: "sc_test".into(),
        trigger_track_id: "track_a1".into(),
        target_track_id: "track_a2".into(),
        threshold_db: -24.0,
        ratio: 8.0,
        attack_ms: 5.0,
        release_ms: 35.0,
        enabled: true,
    };
    apply_sidechain_ducking(&mut target, &trigger, &link);

    let pre_rms = rms_range(&target, 0.1, 0.4);
    let ducked_rms = rms_range(&target, 0.65, 1.1);
    let post_rms = rms_range(&target, 1.55, 1.9);

    let pre_diff_db = (linear_to_db(pre_rms) - linear_to_db(base_rms)).abs();
    let duck_drop_db = linear_to_db(base_rms) - linear_to_db(ducked_rms);
    let post_diff_db = (linear_to_db(post_rms) - linear_to_db(base_rms)).abs();

    assert!(
        pre_diff_db < 0.2,
        "Target before trigger must remain unducked (diff {pre_diff_db:.2} dB)"
    );
    assert!(
        duck_drop_db > 10.0,
        "Target during active trigger must duck substantially (dropped {duck_drop_db:.2} dB)"
    );
    assert!(
        post_diff_db < 0.5,
        "Target after trigger release must recover (diff {post_diff_db:.2} dB)"
    );
}

#[test]
fn ebu_r128_lufs_matches_reference_minus_14_and_minus_23_and_normalize_hits_target() {
    let sr = INTERNAL_SAMPLE_RATE;
    let n = (sr * 3) as usize; // 3 seconds

    // EBU Tech 3341 / ITU-R BS.1770-4 stereo 1 kHz reference sine:
    // K-weighting adds +0.691 dB at 1 kHz, canceling the -0.691 offset, so peak amplitude
    // A = 10^(target_lufs / 20) produces exact target_lufs integrated loudness.
    let amp_m14 = 10.0f64.powf(-14.0 / 20.0) as f32;
    let sine_m14 = AudioBuffer::sine(1000.0, sr, AudioChannelLayout::Stereo, n, amp_m14);
    let rep_m14 = measure_loudness(&sine_m14);
    assert!(
        (rep_m14.integrated_lufs - (-14.0)).abs() <= 0.2,
        "Expected -14.0 LUFS ±0.2, got {:.3} LUFS",
        rep_m14.integrated_lufs
    );

    let amp_m23 = 10.0f64.powf(-23.0 / 20.0) as f32;
    let sine_m23 = AudioBuffer::sine(1000.0, sr, AudioChannelLayout::Stereo, n, amp_m23);
    let rep_m23 = measure_loudness(&sine_m23);
    assert!(
        (rep_m23.integrated_lufs - (-23.0)).abs() <= 0.2,
        "Expected -23.0 LUFS ±0.2, got {:.3} LUFS",
        rep_m23.integrated_lufs
    );

    // Normalize -23 LUFS buffer up to -14 LUFS and verify it lands within ±0.2 LU.
    let mut normalized = sine_m23;
    let gain_needed = -14.0 - rep_m23.integrated_lufs;
    normalized.apply_gain_db(gain_needed);
    let rep_norm = measure_loudness(&normalized);
    assert!(
        (rep_norm.integrated_lufs - (-14.0)).abs() <= 0.2,
        "Normalized audio expected -14.0 LUFS ±0.2, got {:.3} LUFS",
        rep_norm.integrated_lufs
    );
}

#[test]
fn beat_detector_recovers_120_bpm_on_synthetic_click_track() {
    let sr = INTERNAL_SAMPLE_RATE;
    let duration_sec = 6.0;
    let n = (duration_sec * f64::from(sr)) as usize;
    let mut clicks = AudioBuffer::silent(sr, AudioChannelLayout::Stereo, n);

    // Place crisp broadband clicks every 0.500 s (120.0 BPM).
    let click_len = (0.020 * f64::from(sr)) as usize;
    for beat_idx in 0..12 {
        let start = ((beat_idx as f64) * 0.5 * f64::from(sr)).round() as usize;
        for k in 0..click_len {
            let idx = start + k;
            if idx >= n {
                break;
            }
            let env = (-6.0 * (k as f64) / (click_len as f64)).exp();
            let t = (k as f64) / f64::from(sr);
            let tone = (2.0 * std::f64::consts::PI * 1500.0 * t).sin()
                + 0.5 * (2.0 * std::f64::consts::PI * 3200.0 * t).sin();
            let s = (tone * env * 0.6) as f32;
            clicks.channels[0][idx] = s;
            clicks.channels[1][idx] = s;
        }
    }

    let analysis = detect_beats(&clicks, 30);
    assert!(
        (analysis.bpm - 120.0).abs() <= 1.0,
        "Expected 120.0 BPM (±1 BPM), got {:.3} BPM (beats: {:?})",
        analysis.bpm,
        analysis.beats_sec
    );
    assert!(
        analysis.beats_sec.len() >= 10,
        "Expected >= 10 detected beats, got {}",
        analysis.beats_sec.len()
    );
}

#[test]
fn silence_detector_finds_exact_silent_ranges_within_20ms() {
    let sr = INTERNAL_SAMPLE_RATE;
    let n = (sr * 4) as usize; // 4.0 s
    let mut buf = AudioBuffer::silent(sr, AudioChannelLayout::Stereo, n);

    let fill_tone = |b: &mut AudioBuffer, t0: f64, t1: f64| {
        let i0 = (t0 * f64::from(sr)).round() as usize;
        let i1 = ((t1 * f64::from(sr)).round() as usize).min(b.num_samples());
        for i in i0..i1 {
            let phase = 2.0 * std::f64::consts::PI * 440.0 * (i as f64) / f64::from(sr);
            let s = (phase.sin() as f32) * 0.4;
            b.channels[0][i] = s;
            b.channels[1][i] = s;
        }
    };

    // Active [0.0, 1.0), Silent [1.0, 2.0), Active [2.0, 2.8), Silent [2.8, 3.5), Active [3.5, 4.0)
    fill_tone(&mut buf, 0.0, 1.0);
    fill_tone(&mut buf, 2.0, 2.8);
    fill_tone(&mut buf, 3.5, 4.0);

    let silences = detect_silences(&buf, -40.0, 200.0, 30);
    assert_eq!(
        silences.len(),
        2,
        "Expected 2 silent intervals: {silences:?}"
    );
    assert!(
        (silences[0].start_sec - 1.0).abs() <= 0.020 && (silences[0].end_sec - 2.0).abs() <= 0.020,
        "First silence mismatch: {:?}",
        silences[0]
    );
    assert!(
        (silences[1].start_sec - 2.8).abs() <= 0.020 && (silences[1].end_sec - 3.5).abs() <= 0.020,
        "Second silence mismatch: {:?}",
        silences[1]
    );
}

#[test]
fn noise_reduction_attenuates_stationary_noise_floor_relative_to_clean_tone() {
    let sr = INTERNAL_SAMPLE_RATE;
    let n = (sr * 2) as usize; // 2.0 s
    let mut buf = AudioBuffer::silent(sr, AudioChannelLayout::Stereo, n);

    // Deterministic LCG stationary broadband noise across entire 2.0 s + clean 300 Hz voice-band harmonic tone in [0.6, 1.4].
    let mut state: u64 = 0x1234_5678_9abc_def0;
    for i in 0..n {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let u = (((state >> 33) as f64) / (f64::from(u32::MAX) * 0.5)) - 1.0;
        let noise = (u * 0.05) as f32;
        let t = (i as f64) / f64::from(sr);
        let voice_tone = if (0.6..1.4).contains(&t) {
            (0.25 * (2.0 * std::f64::consts::PI * 220.0 * t).sin()
                + 0.15 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()
                + 0.10 * (2.0 * std::f64::consts::PI * 660.0 * t).sin()) as f32
        } else {
            0.0
        };
        buf.channels[0][i] = noise + voice_tone;
        buf.channels[1][i] = noise + voice_tone;
    }

    let before_noise_rms = rms_range(&buf, 0.15, 0.50);
    let before_tone_rms = rms_range(&buf, 0.75, 1.25);
    let before_snr_db = linear_to_db(before_tone_rms) - linear_to_db(before_noise_rms);

    apply_noise_reduction(&mut buf, 1.0);

    let after_noise_rms = rms_range(&buf, 0.15, 0.50);
    let after_tone_rms = rms_range(&buf, 0.75, 1.25);
    let after_snr_db = linear_to_db(after_tone_rms) - linear_to_db(after_noise_rms);
    let noise_drop_db = linear_to_db(before_noise_rms) - linear_to_db(after_noise_rms);

    assert!(
        noise_drop_db > 6.0,
        "RNNoise should attenuate stationary noise floor by > 6 dB, dropped {noise_drop_db:.2} dB"
    );
    assert!(
        after_snr_db > before_snr_db + 4.0,
        "SNR should improve after noise reduction (before={before_snr_db:.2} dB, after={after_snr_db:.2} dB)"
    );
}

#[test]
fn dsp_gate_deesser_reverb_delay_and_pitch_preserving_time_stretch() {
    let sr = INTERNAL_SAMPLE_RATE;

    // 1. Noise gate suppresses quiet section and passes loud section
    let mut gate_buf = AudioBuffer::silent(sr, AudioChannelLayout::Stereo, sr as usize);
    for i in 0..gate_buf.num_samples() {
        let phase = 2.0 * std::f64::consts::PI * 440.0 * (i as f64) / f64::from(sr);
        let amp = if i < (sr / 2) as usize { 0.002 } else { 0.5 };
        let s = (phase.sin() * amp) as f32;
        gate_buf.channels[0][i] = s;
        gate_buf.channels[1][i] = s;
    }
    let quiet_before = rms_range(&gate_buf, 0.1, 0.4);
    apply_noise_gate(&mut gate_buf, -30.0, 10.0, 2.0, 20.0, 5.0);
    let quiet_after = rms_range(&gate_buf, 0.2, 0.45);
    let loud_after = rms_range(&gate_buf, 0.6, 0.9);
    assert!(quiet_after < quiet_before * 0.25);
    assert!(loud_after > 0.25);

    // 2. De-esser attenuates 6500 Hz sibilance while keeping 300 Hz intact
    let mut sib_buf = AudioBuffer::sine(
        6500.0,
        sr,
        AudioChannelLayout::Stereo,
        (sr / 2) as usize,
        0.5,
    );
    let sib_before = rms_range(&sib_buf, 0.1, 0.45);
    apply_de_esser(&mut sib_buf, 6500.0, 2.0, -24.0, 6.0);
    let sib_after = rms_range(&sib_buf, 0.1, 0.45);
    assert!(
        sib_after < sib_before * 0.6,
        "De-esser should attenuate 6.5 kHz sibilance (before={sib_before:.4}, after={sib_after:.4})"
    );

    // 3. Reverb & Delay generate deterministic tail energy after an impulse
    let mut rev_buf = AudioBuffer::silent(sr, AudioChannelLayout::Stereo, sr as usize);
    rev_buf.channels[0][100] = 0.9;
    rev_buf.channels[1][100] = 0.9;
    apply_reverb(&mut rev_buf, 0.7, 0.3, 0.5, 0.5, 5.0);
    assert!(rms_range(&rev_buf, 0.1, 0.5) > 0.001);

    let mut del_buf = AudioBuffer::silent(sr, AudioChannelLayout::Stereo, sr as usize);
    del_buf.channels[0][100] = 0.9;
    del_buf.channels[1][100] = 0.9;
    apply_delay(&mut del_buf, 100.0, 0.5, 0.5, 6000.0);
    assert!(rms_range(&del_buf, 0.09, 0.25) > 0.001);

    // 4. Pitch-preserving WSOLA time-stretch keeps 440 Hz pitch at 1.5x speed
    let tone = AudioBuffer::sine(440.0, sr, AudioChannelLayout::Stereo, sr as usize, 0.5);
    let stretched = time_stretch_wsola(&tone, 1.5);
    assert!(
        (stretched.duration_secs() - (1.0 / 1.5)).abs() < 0.02,
        "Expected ~0.667s after 1.5x time-stretch, got {:.3}s",
        stretched.duration_secs()
    );
    let spec_st = compute_spectrum(&stretched, 4096);
    let peak_freq_st = spec_st
        .iter()
        .max_by(|a, b| a.magnitude_db.total_cmp(&b.magnitude_db))
        .unwrap()
        .freq_hz;
    assert!(
        (peak_freq_st - 440.0).abs() < 25.0,
        "WSOLA time-stretch should preserve ~440 Hz pitch, got {peak_freq_st:.1} Hz"
    );

    // 5. Pitch shift +12 semitones doubles pitch to ~880 Hz while keeping 1.0s duration
    let shifted = pitch_shift_semitones(&tone, 12.0);
    assert_eq!(shifted.num_samples(), tone.num_samples());
    let spec_ps = compute_spectrum(&shifted, 4096);
    let peak_freq_ps = spec_ps
        .iter()
        .max_by(|a, b| a.magnitude_db.total_cmp(&b.magnitude_db))
        .unwrap()
        .freq_hz;
    assert!(
        (peak_freq_ps - 880.0).abs() < 30.0,
        "Pitch shift +12 st should yield ~880 Hz, got {peak_freq_ps:.1} Hz"
    );
}

#[test]
fn multitrack_mixer_determinism_buses_51_crossfades_scrubbing_and_voiceover() {
    let sr = INTERNAL_SAMPLE_RATE;
    let mut bus = CommandBus::new(Timeline::new("mix_det", 30, 1920, 1080));
    bus.execute_batch(
        &[
            Command::AddTrack {
                id: Some("track_a2".into()),
                name: "Music".into(),
                kind: TrackKind::Audio,
            },
            Command::AddClip {
                track_id: "track_a1".into(),
                asset_id: "voice".into(),
                name: Some("Voice".into()),
                start_frame: 15,
                duration_frames: 45,
            },
            Command::AddClip {
                track_id: "track_a2".into(),
                asset_id: "music".into(),
                name: Some("Music".into()),
                start_frame: 0,
                duration_frames: 90,
            },
            Command::CreateAudioBus {
                bus_id: Some("bus_sub".into()),
                name: "Submix".into(),
                gain_db: Some(-1.5),
                pan: Some(0.0),
                channel_layout: Some(AudioChannelLayout::Surround51),
                output_bus_id: None,
            },
            Command::RouteTrackToBus {
                track_id: "track_a2".into(),
                bus_id: Some("bus_sub".into()),
            },
            Command::AddAudioDsp {
                target_kind: AudioDspTargetKind::Bus,
                target_id: Some("bus_sub".into()),
                effect_id: Some("eq_sub".into()),
                kind: AudioDspKind::ParametricEq,
                params: BTreeMap::new(),
                eq_bands: vec![EqBand {
                    kind: EqBandKind::LowShelf,
                    freq_hz: 150.0,
                    gain_db: 2.0,
                    q: 0.707,
                    enabled: true,
                }],
                mix: Some(1.0),
                enabled: Some(true),
            },
            Command::AddSidechainLink {
                link_id: Some("sc_duck".into()),
                trigger_track_id: "track_a1".into(),
                target_track_id: "track_a2".into(),
                threshold_db: -24.0,
                ratio: 4.0,
                attack_ms: 8.0,
                release_ms: 100.0,
            },
            Command::SetAudioCrossfade {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                curve: AudioCrossfadeCurve::ConstantPower,
                duration_frames: 6,
                alignment: Some(TransitionAlignment::Start),
            },
            Command::SetAudioCrossfade {
                clip_id: "clip_2".into(),
                edge: "out".into(),
                curve: AudioCrossfadeCurve::ConstantGain,
                duration_frames: 10,
                alignment: Some(TransitionAlignment::End),
            },
            Command::SetKeyframe {
                clip_id: "clip_2".into(),
                param: "audio.pan".into(),
                frame: 0,
                value: -0.5,
                interpolation: Some(InterpolationMode::Linear),
            },
            Command::SetKeyframe {
                clip_id: "clip_2".into(),
                param: "audio.pan".into(),
                frame: 90,
                value: 0.5,
                interpolation: Some(InterpolationMode::Linear),
            },
            Command::AddAudioDsp {
                target_kind: AudioDspTargetKind::Master,
                target_id: None,
                effect_id: Some("m_lim".into()),
                kind: AudioDspKind::Limiter,
                params: [("ceiling_db".to_string(), -1.0)].into_iter().collect(),
                eq_bands: Vec::new(),
                mix: Some(1.0),
                enabled: Some(true),
            },
        ],
        false,
    )
    .unwrap();

    let mut src = MemoryAudioSource::new();
    src.insert(
        "voice",
        AudioBuffer::sine(
            300.0,
            sr,
            AudioChannelLayout::Stereo,
            (sr * 3) as usize,
            0.5,
        ),
    );
    src.insert(
        "music",
        AudioBuffer::sine(
            550.0,
            sr,
            AudioChannelLayout::Stereo,
            (sr * 4) as usize,
            0.4,
        ),
    );

    let mix_a = mix_timeline(&bus.timeline, &mut src).unwrap();
    let mix_b = mix_timeline(&bus.timeline, &mut src).unwrap();
    assert_eq!(
        mix_a.pcm_hash(),
        mix_b.pcm_hash(),
        "Repeated multitrack audio mixes must be byte-identical"
    );
    assert_eq!(mix_a.num_samples(), (sr * 3) as usize);
    assert!(measure_true_peak_dbtp(&mix_a) < -0.95);

    // Waveform extraction & audio scrubbing
    let wf = extract_waveform(&mix_a, 64);
    assert_eq!(wf.buckets.len(), 64);
    assert!(wf.buckets.iter().any(|b| b.peak > 0.05));
    let scrub = scrub_timeline(&bus.timeline, 30, 40.0, &mut src).unwrap();
    assert_eq!(
        scrub.num_samples(),
        ((0.040 * f64::from(sr)).round()) as usize
    );
    assert!(scrub.rms_linear() > 0.01);

    // Headless playback transport & voiceover capture via MockAudioDevice
    let vo_fixture = AudioBuffer::sine(
        420.0,
        sr,
        AudioChannelLayout::Stereo,
        (sr * 2) as usize,
        0.35,
    );
    let mut mock_dev = MockAudioDevice::new("HeadlessMock", vo_fixture);
    mock_dev.start().unwrap();
    assert!(mock_dev.is_playing());
    let pushed = mock_dev.push_samples(&scrub).unwrap();
    assert_eq!(pushed, scrub.num_samples());
    assert_eq!(mock_dev.total_played_samples(), scrub.num_samples());
    mock_dev.stop().unwrap();
    assert!(!mock_dev.is_playing());

    let vo_path = std::env::temp_dir().join(format!("cut_m4_vo_test_{}.wav", std::process::id()));
    let (captured, _summary) = record_voiceover_to_timeline(
        &mut mock_dev,
        &mut bus,
        crate::io::VoiceoverRecordRequest {
            track_id: "track_a1",
            asset_id: Some("vo_asset_1".into()),
            output_wav_path: &vo_path,
            name: Some("VO Take 1".into()),
            start_frame: 65,
            duration_frames: 25,
        },
    )
    .unwrap();
    assert!(vo_path.exists());
    assert!(bus.timeline.assets.iter().any(|a| a.id == "vo_asset_1"));
    assert!(bus
        .timeline
        .clips
        .iter()
        .any(|c| c.asset_id == "vo_asset_1"));
    let decoded_vo = AudioDecoder::decode_file_to_48k(&vo_path).unwrap();
    assert_eq!(decoded_vo.sample_rate, INTERNAL_SAMPLE_RATE);
    assert_eq!(decoded_vo.num_samples(), captured.num_samples());
    let _ = std::fs::remove_file(&vo_path);
}

#[test]
fn wav_16_24_32f_roundtrip_resampling_seek_and_bounded_cache() {
    // Generate 44.1 kHz 1 kHz stereo sine and round-trip through WAV 16, 24, 32f -> Symphonia + Rubato 48 kHz
    let sr_in = 44_100u32;
    let n_in = sr_in as usize; // 1.0 s
    let orig = AudioBuffer::sine(1000.0, sr_in, AudioChannelLayout::Stereo, n_in, 0.6);

    for fmt in [
        AudioExportFormat::Wav16,
        AudioExportFormat::Wav24,
        AudioExportFormat::Wav32f,
    ] {
        let bytes = write_wav_bytes(&orig, fmt).unwrap();
        let parsed = read_wav_bytes(&bytes).unwrap();
        assert_eq!(parsed.sample_rate, sr_in);
        assert_eq!(parsed.num_samples(), n_in);
        let max_err = orig.channels[0]
            .iter()
            .zip(parsed.channels[0].iter())
            .map(|(&a, &b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_err < 2e-4, "WAV {fmt:?} roundtrip error {max_err}");
    }

    let p1 = std::env::temp_dir().join(format!("cut_m4_44k_1_{}.wav", std::process::id()));
    let p2 = std::env::temp_dir().join(format!("cut_m4_44k_2_{}.wav", std::process::id()));
    write_wav_file(&p1, &orig, AudioExportFormat::Wav24).unwrap();
    write_wav_file(&p2, &orig, AudioExportFormat::Wav16).unwrap();

    let resampled = AudioDecoder::decode_file_to_48k(&p1).unwrap();
    assert_eq!(resampled.sample_rate, INTERNAL_SAMPLE_RATE);
    assert!(
        (resampled.duration_secs() - 1.0).abs() < 0.02,
        "Resampled 44.1k -> 48k duration expected ~1.0s, got {:.4}s",
        resampled.duration_secs()
    );
    let spec = compute_spectrum(&resampled, 4096);
    let peak_f = spec
        .iter()
        .max_by(|a, b| a.magnitude_db.total_cmp(&b.magnitude_db))
        .unwrap()
        .freq_hz;
    assert!(
        (peak_f - 1000.0).abs() < 15.0,
        "Resampled 1 kHz tone peak frequency drifted to {peak_f:.1} Hz"
    );

    // Frame-accurate audio seeking (15 frames @ 30 fps = 0.5 s = 24,000 samples)
    let range = AudioDecoder::decode_for_frames(&p1, 10, 15, 30).unwrap();
    assert_eq!(range.sample_rate, INTERNAL_SAMPLE_RATE);
    assert_eq!(range.num_samples(), 24_000);

    // Bounded decoded-audio cache hits & LRU evictions
    let mut cache = BoundedAudioCache::new(450_000); // ~1 buffer fits, 2nd forces eviction
    let _ = cache.get_or_decode(&p1).unwrap();
    let _ = cache.get_or_decode(&p1).unwrap();
    let _ = cache.get_or_decode(&p2).unwrap();
    let stats = cache.stats();
    assert_eq!(stats.hits, 1);
    assert_eq!(stats.misses, 2);
    assert!(stats.evictions >= 1);

    let _ = std::fs::remove_file(&p1);
    let _ = std::fs::remove_file(&p2);
}

#[test]
fn symphonia_decodes_wav_mp3_flac_aac_ogg_and_opus_to_48k() {
    let sr = 44_100u32;
    let orig = AudioBuffer::sine(1000.0, sr, AudioChannelLayout::Stereo, sr as usize, 0.5);
    let pid = std::process::id();
    let wav_src = std::env::temp_dir().join(format!("cut_m4_src_{pid}.wav"));
    write_wav_file(&wav_src, &orig, AudioExportFormat::Wav16).unwrap();

    // Deterministic committed fixtures: 1 s, 1000 Hz stereo tone at 44.1 kHz.
    // No external ffmpeg binary is needed, so this test is platform-independent.
    let mut sources: Vec<(String, Vec<u8>)> = Vec::new();
    sources.push(("wav".to_string(), std::fs::read(&wav_src).unwrap()));
    for (ext, bytes) in [
        (
            "mp3",
            include_bytes!("../tests/fixtures/tone_1k_44k1_stereo_1s.mp3").as_slice(),
        ),
        (
            "flac",
            include_bytes!("../tests/fixtures/tone_1k_44k1_stereo_1s.flac").as_slice(),
        ),
        (
            "m4a",
            include_bytes!("../tests/fixtures/tone_1k_44k1_stereo_1s.m4a").as_slice(),
        ),
        (
            "ogg",
            include_bytes!("../tests/fixtures/tone_1k_44k1_stereo_1s.ogg").as_slice(),
        ),
        (
            "opus",
            include_bytes!("../tests/fixtures/tone_1k_44k1_stereo_1s.opus").as_slice(),
        ),
    ] {
        sources.push((ext.to_string(), bytes.to_vec()));
    }

    for (ext, bytes) in &sources {
        let out_path = std::env::temp_dir().join(format!("cut_m4_fmt_{pid}.{ext}"));
        std::fs::write(&out_path, bytes).unwrap();

        let decoded = AudioDecoder::decode_file_to_48k(&out_path)
            .unwrap_or_else(|e| panic!("symphonia failed to decode .{ext}: {e}"));
        assert_eq!(decoded.sample_rate, INTERNAL_SAMPLE_RATE);
        assert!(
            (decoded.duration_secs() - 1.0).abs() < 0.08,
            ".{ext} decoded duration expected ~1.0s, got {:.3}s",
            decoded.duration_secs()
        );
        let spec = compute_spectrum(&decoded, 4096);
        let peak_f = spec
            .iter()
            .max_by(|a, b| a.magnitude_db.total_cmp(&b.magnitude_db))
            .unwrap()
            .freq_hz;
        assert!(
            (peak_f - 1000.0).abs() < 25.0,
            ".{ext} decoded peak freq expected ~1000 Hz, got {peak_f:.1} Hz"
        );
        let _ = std::fs::remove_file(&out_path);
    }
    let _ = std::fs::remove_file(&wav_src);
}
