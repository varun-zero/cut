use crate::*;
use cut_audio::AudioBuffer;
use cut_core::{
    AudioChannelLayout, CaptionCue, Command, CommandBus, MaskVertex, TextClipData, Timeline,
    Transform3D, Vec3,
};
use cut_media::sha256_hex;
use cut_render::FrameBuffer;
use std::f32::consts::PI;
use std::fs;
use tempfile::tempdir;

fn make_frame_with_box(
    width: u32,
    height: u32,
    bg: [u8; 4],
    box_x: i32,
    box_y: i32,
    box_size: i32,
    fg: [u8; 4],
) -> FrameBuffer {
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let inside = x >= box_x && x < box_x + box_size && y >= box_y && y < box_y + box_size;
            let color = if inside { fg } else { bg };
            let idx = ((y as u32 * width + x as u32) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&color);
        }
    }
    FrameBuffer {
        width,
        height,
        rgba,
    }
}

#[test]
fn m9_model_cache_catalog_and_sha256_verification() {
    let dir = tempdir().unwrap();
    let src_file = dir.path().join("custom_model.onnx");
    let payload = b"cut-onnx-model-test-weights-v1";
    fs::write(&src_file, payload).unwrap();
    let expected_hash = sha256_hex(payload);

    let custom_spec = ModelSpec {
        id: "test-whisper".to_string(),
        kind: AiModelKind::WhisperBase,
        filename: "test-whisper.onnx".to_string(),
        expected_sha256: expected_hash.clone(),
        approx_size_mb: 1,
        license: "MIT".to_string(),
        runtime_format: "onnx".to_string(),
    };
    let cache = ModelCache::with_catalog(dir.path().join("cache"), vec![custom_spec]);

    let initial = cache.verify_model("test-whisper").unwrap();
    assert!(!initial.installed);
    assert!(!initial.verified);

    let err = cache
        .register_local_file("test-whisper", &src_file, Some("0000badhash"))
        .unwrap_err();
    assert!(matches!(err, AiError::ChecksumMismatch { .. }));

    let installed = cache
        .register_local_file("test-whisper", &src_file, None)
        .unwrap();
    assert!(installed.installed);
    assert!(installed.verified);
    assert_eq!(
        installed.actual_sha256.as_deref(),
        Some(expected_hash.as_str())
    );

    let builtin = ModelCache::new(dir.path().join("builtin"));
    assert_eq!(builtin.list_models().unwrap().len(), 7);
}

#[test]
fn m9_transcription_diarization_filler_detection_and_ripple_delete() {
    let sr = 48_000u32;
    let fps = 30u32;
    let samples_per_frame = (sr / fps) as usize;
    let total_frames = 90usize;
    let mut mono = vec![0.0f32; total_frames * samples_per_frame];

    // Three speech bursts: low-pitch Speaker 1 (200 Hz), filler burst (200 Hz), high-pitch Speaker 2 (1200 Hz)
    let bursts = [
        (5usize, 20usize, 200.0f32),
        (30usize, 45usize, 210.0f32),
        (55usize, 75usize, 1400.0f32),
    ];
    for &(sf, ef, freq) in &bursts {
        for (s, sample) in mono
            .iter_mut()
            .enumerate()
            .take(ef * samples_per_frame)
            .skip(sf * samples_per_frame)
        {
            *sample = (2.0 * PI * freq * (s as f32) / sr as f32).sin() * 0.4;
        }
    }
    let buf = AudioBuffer::from_channels(sr, AudioChannelLayout::Stereo, vec![mono.clone(), mono])
        .unwrap();

    let opts = TranscribeOptions {
        hint_words: Some(vec![
            "Hello".to_string(),
            "um".to_string(),
            "world".to_string(),
        ]),
        max_speakers: 2,
        ..TranscribeOptions::default()
    };
    let result = transcribe_audio_buffer(&buf, fps, &opts);
    assert_eq!(result.words.len(), 3);
    assert_eq!(result.speaker_count, 2);
    assert_eq!(result.filler_word_ids, vec!["w_2".to_string()]);
    assert!(!result.caption_cues.is_empty());

    let del_cmd = build_delete_filler_words_command("clip_1", &result.words, true).unwrap();
    let mut bus = CommandBus::new(Timeline::new("tr_test", fps, 1920, 1080));
    bus.execute(
        &Command::RegisterAsset {
            id: "a1".into(),
            path: "/tmp/a1.mp4".into(),
            duration_frames: 120,
            width: 1920,
            height: 1080,
            fps,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::AddClip {
            track_id: "track_v1".into(),
            asset_id: "a1".into(),
            name: None,
            start_frame: 0,
            duration_frames: 90,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetClipTranscript {
            clip_id: "clip_1".into(),
            language: result.language,
            words: result.words,
        },
        false,
    )
    .unwrap();
    bus.execute(&del_cmd, false).unwrap();
    let remaining = &bus.timeline.transcripts.get("clip_1").unwrap().words;
    assert_eq!(remaining.len(), 2);
    assert!(!remaining.iter().any(|w| w.is_filler));
}

#[test]
fn m9_point_planar_tracking_and_tracked_mask_commands() {
    let mut frames = Vec::new();
    for f in 0..5i32 {
        frames.push(make_frame_with_box(
            64,
            64,
            [20, 20, 20, 255],
            16 + f * 3,
            20 + f * 2,
            12,
            [240, 240, 240, 255],
        ));
    }

    let track = track_point_sequence(
        &frames,
        "clip_1",
        "mt_box",
        &PointTrackConfig {
            label: "Bright Box".to_string(),
            init_x_norm: 22.0 / 63.0,
            init_y_norm: 26.0 / 63.0,
            patch_radius: 4,
            search_radius: 6,
        },
    )
    .unwrap();
    assert_eq!(track.samples.len(), 5);
    assert!(track.samples[4].x > track.samples[0].x + 0.12);
    assert!(track.samples[4].y > track.samples[0].y + 0.08);

    let planar = track_planar_box_sequence(
        &frames,
        "clip_1",
        "mt_planar",
        &PlanarTrackConfig {
            label: "Planar".to_string(),
            center_x_norm: 22.0 / 63.0,
            center_y_norm: 26.0 / 63.0,
            half_w_norm: 0.08,
            half_h_norm: 0.08,
            patch_radius: 3,
            search_radius: 6,
        },
    )
    .unwrap();
    assert_eq!(planar.samples.len(), 5);
    assert!(planar.samples[4].x > planar.samples[0].x);

    let mask_cmds = build_tracked_mask_commands(
        "clip_1",
        "m1",
        &[
            MaskVertex::corner(0.2, 0.2),
            MaskVertex::corner(0.5, 0.2),
            MaskVertex::corner(0.5, 0.5),
        ],
        true,
        &track,
    );
    assert_eq!(mask_cmds.len(), 5);
}

#[test]
fn m9_video_stabilization_auto_reframe_scene_cuts_matte_upscale_and_optical_flow() {
    // 1. Video stabilization reduces jitter variance
    let jitter_offsets = [0i32, 3, -3, 2, -2, 0];
    let shaky: Vec<FrameBuffer> = jitter_offsets
        .iter()
        .map(|&dx| {
            make_frame_with_box(
                64,
                64,
                [15, 25, 35, 255],
                24 + dx,
                24,
                14,
                [230, 180, 90, 255],
            )
        })
        .collect();
    let stab = stabilize_frame_sequence(&shaky, 2, 5).unwrap();
    assert_eq!(stab.frames.len(), shaky.len());
    assert!(stab.crop_scale >= 1.0);
    let raw_var: f64 = stab.raw_trajectory_x.iter().map(|v| v * v).sum();
    let smooth_var: f64 = stab.smooth_trajectory_x.iter().map(|v| v * v).sum();
    assert!(smooth_var < raw_var);

    // 2. Subject-aware auto-reframe tracks a bright subject moving from left to right
    let reframe_frames = vec![
        make_frame_with_box(64, 36, [10, 10, 10, 255], 6, 12, 10, [255, 255, 255, 255]),
        make_frame_with_box(64, 36, [10, 10, 10, 255], 46, 12, 10, [255, 255, 255, 255]),
    ];
    let (focals, cmds) =
        compute_auto_reframe_commands(&reframe_frames, "clip_1", 1080, 1920).unwrap();
    assert!(focals[0].x_norm < 0.35);
    assert!(focals[1].x_norm > 0.65);
    assert!(cmds.len() >= 6);

    // 3. Content-based scene cut detection finds exact cut at frame 2
    let scene_frames = vec![
        make_frame_with_box(32, 32, [20, 40, 180, 255], 4, 4, 8, [30, 60, 200, 255]),
        make_frame_with_box(32, 32, [22, 42, 182, 255], 5, 4, 8, [30, 60, 200, 255]),
        make_frame_with_box(32, 32, [230, 180, 30, 255], 12, 12, 10, [250, 220, 40, 255]),
        make_frame_with_box(32, 32, [228, 178, 32, 255], 13, 12, 10, [250, 220, 40, 255]),
    ];
    let cuts = detect_content_scene_cuts(&scene_frames, 0.35).unwrap();
    assert_eq!(cuts.len(), 1);
    assert_eq!(cuts[0].frame, 2);

    // 4. AI Matte isolates central bright subject from dark background
    let subject_frame =
        make_frame_with_box(32, 32, [10, 15, 20, 255], 10, 10, 12, [240, 200, 180, 255]);
    let matte = compute_ai_matte(&subject_frame, &AiMatteConfig::default()).unwrap();
    assert!(matte.alpha[0] < 20);
    assert!(matte.alpha[16 * 32 + 16] > 200);
    assert!(matte.foreground_ratio > 0.05 && matte.foreground_ratio < 0.6);

    // 5. Lanczos 2x upscaling
    let up = upscale_rgba(&subject_frame, 2, 0.3).unwrap();
    assert_eq!((up.width, up.height), (64, 64));

    // 6. Optical-flow speed ramp expands 2 frames -> 5 interpolated frames
    let flow_a = make_frame_with_box(32, 32, [10, 10, 10, 255], 6, 10, 8, [250, 250, 250, 255]);
    let flow_b = make_frame_with_box(32, 32, [10, 10, 10, 255], 14, 10, 8, [250, 250, 250, 255]);
    let ramped = render_optical_flow_speed_ramp(&[flow_a, flow_b], 5, 4, 8).unwrap();
    assert_eq!(ramped.len(), 5);
    let mid_focal = detect_focal_point(&ramped[2], 2).unwrap();
    assert!(mid_focal.x_norm > 0.25 && mid_focal.x_norm < 0.65);
}

#[test]
fn m9_stem_separation_voice_isolation_providers_and_visual_lints() {
    // 1. 4-stem separation & voice isolation
    let sr = 48_000u32;
    let n = 8192usize;
    let mut left = vec![0.0f32; n];
    let mut right = vec![0.0f32; n];
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let bass = (2.0 * PI * 80.0 * t).sin() * 0.4;
        let voice = (2.0 * PI * 1000.0 * t).sin() * 0.4;
        let hiss = (2.0 * PI * 10_000.0 * t).sin() * 0.3;
        left[i] = bass + voice + hiss;
        right[i] = bass + voice - hiss;
    }
    let mix =
        AudioBuffer::from_channels(sr, AudioChannelLayout::Stereo, vec![left, right]).unwrap();
    let stems = separate_stems(&mix).unwrap();
    assert_eq!(stems.vocals.channels[0].len(), n);
    assert_eq!(stems.drums.channels[0].len(), n);
    assert_eq!(stems.bass.channels[0].len(), n);
    assert_eq!(stems.other.channels[0].len(), n);

    let isolated = isolate_voice(&mix, 0.95).unwrap();
    assert_eq!(isolated.channels[0].len(), n);
    let mix_energy: f32 = mix.channels[0].iter().map(|s| s * s).sum();
    let iso_energy: f32 = isolated.channels[0].iter().map(|s| s * s).sum();
    // Out-of-band 80 Hz rumble and 10 kHz hiss are attenuated while 1 kHz voice stays strong.
    assert!(iso_energy < mix_energy * 0.75);
    assert!(iso_energy > mix_energy * 0.15);

    // 2. Pluggable providers
    let provider = DeterministicLocalProvider;
    let img = provider
        .generate_image(&ImageGenRequest {
            prompt: "sunset mountain".into(),
            width: 32,
            height: 18,
            seed: 42,
        })
        .unwrap();
    assert_eq!(img.rgba.len(), 32 * 18 * 4);
    let vid = provider
        .generate_video(&VideoGenRequest {
            prompt: "ocean waves".into(),
            width: 16,
            height: 16,
            num_frames: 3,
            seed: 7,
        })
        .unwrap();
    assert_eq!(vid.len(), 3);
    let tts = provider
        .synthesize_speech(&TtsRequest {
            text: "Hello CUT".into(),
            voice: "neutral".into(),
            sample_rate: 48_000,
        })
        .unwrap();
    assert!(!tts.channels[0].is_empty());
    let music = provider
        .generate_music(&MusicGenRequest {
            prompt: "ambient pad".into(),
            duration_secs: 0.25,
            sample_rate: 48_000,
            seed: 1,
        })
        .unwrap();
    assert_eq!(music.channels[0].len(), 12_000);
    let translated = provider
        .translate_captions(&CaptionTranslateRequest {
            cues: vec![CaptionCue {
                id: "c1".into(),
                start_frame: 0,
                end_frame: 30,
                text: "Hello".into(),
                speaker: None,
            }],
            target_language: "es".into(),
        })
        .unwrap();
    assert_eq!(translated[0].text, "[es] Hello");

    // 3. Visual lints catch black frames, jump cuts, caption overflow, and safe-area violation
    let mut bus = CommandBus::new(Timeline::new("lint_test", 30, 1920, 1080));
    bus.execute(
        &Command::RegisterAsset {
            id: "a1".into(),
            path: "/tmp/a1.mp4".into(),
            duration_frames: 200,
            width: 1920,
            height: 1080,
            fps: 30,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::AddClip {
            track_id: "track_v1".into(),
            asset_id: "a1".into(),
            name: None,
            start_frame: 0,
            duration_frames: 30,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::AddClip {
            track_id: "track_v1".into(),
            asset_id: "a1".into(),
            name: None,
            start_frame: 30,
            duration_frames: 30,
        },
        false,
    )
    .unwrap();
    // Make clip_2 jump in source_in_frame so it creates a same-asset jump cut
    bus.execute(
        &Command::TrimClip {
            clip_id: "clip_2".into(),
            start_frame: None,
            duration_frames: None,
            source_in_frame: Some(80),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::AddText {
            track_id: "track_v1".into(),
            name: Some("OffEdge".into()),
            start_frame: 70,
            duration_frames: 20,
            text: TextClipData::default(),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetClipParams {
            clip_id: "clip_3".into(),
            reversed: None,
            freeze_frame: None,
            transform: Some(Transform3D {
                position: Vec3 {
                    x: 920.0,
                    y: 0.0,
                    z: 0.0,
                },
                ..Transform3D::default()
            }),
            frame_blending: None,
            blend_mode: None,
            motion_blur: None,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetCaptionCues {
            track_id: None,
            cues: vec![CaptionCue {
                id: "cap_long".into(),
                start_frame: 0,
                end_frame: 30,
                text: "This caption line is deliberately way too long to fit inside broadcast safe width limits".into(),
                speaker: None,
            }],
        },
        false,
    )
    .unwrap();

    let black = FrameBuffer {
        width: 16,
        height: 16,
        rgba: [0, 0, 0, 255].repeat(256),
    };
    let report = lint_timeline_visuals(&bus.timeline, &[(0, black)], &VisualLintConfig::default());
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.kind == VisualLintKind::BlackFrame));
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.kind == VisualLintKind::JumpCut));
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.kind == VisualLintKind::CaptionOverflow));
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.kind == VisualLintKind::SafeAreaViolation));
}
