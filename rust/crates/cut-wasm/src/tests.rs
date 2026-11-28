use crate::{
    cut_player_web_component_spec, parse_mp4_top_level_boxes, render_timeline_frame_rgba,
    MuxerError, WasmPlayerCommand, WasmPlayerEvent, WasmPlayerSession, WebCodecsAudioCodec,
    WebCodecsAudioConfig, WebCodecsEncodedChunk, WebCodecsMp4Muxer, WebCodecsMuxConfig,
    WebCodecsVideoCodec, WebCodecsVideoConfig, WebGpuLayerUniform, WEBGPU_COMPOSITOR_WGSL,
};
use cut_core::{Command, Timeline};
use serde_json::json;

#[test]
fn wasm_engine_commands_undo_redo_and_deterministic_frame_render() {
    let tl = Timeline::new("WASM Demo", 30, 64, 48);
    let mut session = WasmPlayerSession::new(tl);

    let reg_cmd = Command::RegisterAsset {
        id: "a1".to_string(),
        path: "procedural://a".to_string(),
        duration_frames: 120,
        width: 64,
        height: 48,
        fps: 30,
    };
    session
        .execute_core_command_json(&serde_json::to_string(&reg_cmd).unwrap())
        .unwrap();

    let track_cmd = Command::AddTrack {
        id: Some("v1".to_string()),
        name: "Video 1".to_string(),
        kind: cut_core::TrackKind::Video,
    };
    session
        .execute_core_command_json(&serde_json::to_string(&track_cmd).unwrap())
        .unwrap();

    let add_cmd = Command::AddClip {
        track_id: "v1".to_string(),
        asset_id: "a1".to_string(),
        name: Some("Clip 1".to_string()),
        start_frame: 0,
        duration_frames: 60,
    };
    let add_json = serde_json::to_string(&add_cmd).unwrap();
    session.execute_core_command_json(&add_json).unwrap();
    assert_eq!(session.timeline().clips.len(), 1);

    let frame_a = session.render_frame_at(10, 64, 48);
    let frame_b = session.render_frame_at(10, 64, 48);
    assert_eq!(frame_a.rgba.len(), 64 * 48 * 4);
    assert_eq!(frame_a.hash, frame_b.hash);
    assert_eq!(frame_a.webgpu_layers.len(), 1);

    // Undo removes the clip and alters the rendered frame hash; redo restores exact hash.
    assert!(session.undo());
    assert!(session.timeline().clips.is_empty());
    let empty_frame = session.render_frame_at(10, 64, 48);
    assert_ne!(empty_frame.hash, frame_a.hash);

    assert!(session.redo());
    let restored_frame = session.render_frame_at(10, 64, 48);
    assert_eq!(restored_frame.hash, frame_a.hash);
}

#[test]
fn wasm_player_web_component_protocol_playback_seek_loop_and_events() {
    let tl = Timeline::new("Player Demo", 24, 64, 48);
    let mut session = WasmPlayerSession::new(tl);
    session.set_duration_override(12);

    let snap_play = session.execute(WasmPlayerCommand::Play).unwrap();
    assert!(snap_play.is_playing);
    assert!(matches!(
        snap_play.events.as_slice(),
        [WasmPlayerEvent::Play { frame: 0 }]
    ));

    session
        .execute(WasmPlayerCommand::SetRange {
            in_frame: 2,
            out_frame: 6,
        })
        .unwrap();
    session
        .execute(WasmPlayerCommand::SetLoop { looping: true })
        .unwrap();
    session
        .execute(WasmPlayerCommand::SetRate { rate: 2.0 })
        .unwrap();
    session
        .execute(WasmPlayerCommand::SetVolume { volume: 0.75 })
        .unwrap();
    session
        .execute(WasmPlayerCommand::SetMuted { muted: true })
        .unwrap();
    session
        .execute(WasmPlayerCommand::SetProps {
            props: json!({ "accent": "#FF5A1F" }),
        })
        .unwrap();

    // Advance by 0.25s at 24fps * 2.0 rate = 12 frames -> wraps deterministically inside [2, 6]
    let stepped = session
        .execute(WasmPlayerCommand::Step { dt_secs: 0.25 })
        .unwrap();
    assert!(stepped.is_playing);
    assert!((2..=6).contains(&stepped.current_frame));
    assert_eq!(stepped.input_props["accent"], json!("#FF5A1F"));
    assert!(stepped.frame_hash.starts_with("0x"));

    // JSON wire protocol round-trip
    let raw = session.handle_json(r#"{"type":"seek","frame":4}"#).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed["current_frame"], json!(4));

    // Custom Element spec matches `<cut-player>` contract
    let spec = cut_player_web_component_spec();
    assert_eq!(spec["tag"], json!("cut-player"));
    assert!(spec["methods"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m == "exportMp4"));
}

#[test]
fn wasm_webcodecs_fmp4_muxer_h264_vp9_and_aac_box_structure_and_determinism() {
    let cfg_h264 = WebCodecsMuxConfig {
        video: WebCodecsVideoConfig {
            codec: WebCodecsVideoCodec::H264,
            width: 320,
            height: 180,
            fps: 30,
            decoder_config: vec![1, 0x42, 0xC0, 0x1E, 0xFF, 0xE0, 0x00],
        },
        audio: Some(WebCodecsAudioConfig {
            codec: WebCodecsAudioCodec::Aac,
            sample_rate: 48_000,
            channels: 2,
            decoder_config: Vec::new(),
        }),
    };

    let mut mux_a = WebCodecsMp4Muxer::new(cfg_h264.clone()).unwrap();
    let mut mux_b = WebCodecsMp4Muxer::new(cfg_h264).unwrap();
    for m in [&mut mux_a, &mut mux_b] {
        m.push_chunk(WebCodecsEncodedChunk {
            is_video: true,
            is_keyframe: true,
            timestamp_us: 0,
            duration_us: 33_333,
            data: vec![0x00, 0x00, 0x00, 0x04, 0x65, 0x88, 0x84, 0x21],
        })
        .unwrap();
        m.push_chunk(WebCodecsEncodedChunk {
            is_video: true,
            is_keyframe: false,
            timestamp_us: 33_333,
            duration_us: 33_333,
            data: vec![0x00, 0x00, 0x00, 0x03, 0x41, 0x9A, 0x01],
        })
        .unwrap();
        m.push_chunk(WebCodecsEncodedChunk {
            is_video: false,
            is_keyframe: true,
            timestamp_us: 0,
            duration_us: 21_333,
            data: vec![0xDE, 0x04, 0x00, 0x26, 0x11, 0x22],
        })
        .unwrap();
    }

    let mp4_a = mux_a.finalize().unwrap();
    let mp4_b = mux_b.finalize().unwrap();
    assert_eq!(
        mp4_a, mp4_b,
        "WebCodecs fMP4 output must be byte-deterministic"
    );

    let boxes = parse_mp4_top_level_boxes(&mp4_a).unwrap();
    let names: Vec<&str> = boxes.iter().map(|b| b.fourcc.as_str()).collect();
    assert_eq!(names, vec!["ftyp", "moov", "moof", "mdat", "moof", "mdat"]);

    // VP9 video-only stream + error checks
    let mut vp9_mux = WebCodecsMp4Muxer::new(WebCodecsMuxConfig {
        video: WebCodecsVideoConfig {
            codec: WebCodecsVideoCodec::Vp9,
            width: 128,
            height: 72,
            fps: 24,
            decoder_config: Vec::new(),
        },
        audio: None,
    })
    .unwrap();
    assert_eq!(vp9_mux.finalize(), Err(MuxerError::EmptyStream));
    assert_eq!(
        vp9_mux.push_chunk(WebCodecsEncodedChunk {
            is_video: false,
            is_keyframe: true,
            timestamp_us: 0,
            duration_us: 20_000,
            data: vec![1, 2, 3],
        }),
        Err(MuxerError::AudioNotConfigured)
    );
    vp9_mux
        .push_chunk(WebCodecsEncodedChunk {
            is_video: true,
            is_keyframe: true,
            timestamp_us: 0,
            duration_us: 41_666,
            data: vec![0x82, 0x49, 0x83, 0x42, 0x00],
        })
        .unwrap();
    let vp9_boxes = parse_mp4_top_level_boxes(&vp9_mux.finalize().unwrap()).unwrap();
    let vp9_names: Vec<&str> = vp9_boxes.iter().map(|b| b.fourcc.as_str()).collect();
    assert_eq!(vp9_names, vec!["ftyp", "moov", "moof", "mdat"]);
}

#[test]
fn wasm_webgpu_wgsl_shader_and_uniform_layout_contract() {
    assert!(WEBGPU_COMPOSITOR_WGSL.contains("@vertex"));
    assert!(WEBGPU_COMPOSITOR_WGSL.contains("@fragment"));
    assert!(WEBGPU_COMPOSITOR_WGSL.contains("struct LayerUniform"));
    assert!(WEBGPU_COMPOSITOR_WGSL.contains("srgb_to_linear_ch"));

    let u = WebGpuLayerUniform {
        canvas_width: 1920.0,
        canvas_height: 1080.0,
        rect_x: 100.0,
        rect_y: 50.0,
        rect_w: 640.0,
        rect_h: 360.0,
        opacity: 0.85,
        blend_mode: 2,
        color_rgba: [1.0, 0.35, 0.12, 1.0],
        accent_rgba: [0.08, 0.08, 0.08, 1.0],
    };
    let bytes = u.to_wgsl_bytes();
    assert_eq!(bytes.len(), 64);
    assert_eq!(f32::from_le_bytes(bytes[0..4].try_into().unwrap()), 1920.0);
    assert_eq!(u32::from_le_bytes(bytes[28..32].try_into().unwrap()), 2);

    let tl = Timeline::new("WGSL Test", 30, 32, 32);
    let rendered = render_timeline_frame_rgba(&tl, 0, 32, 32);
    assert_eq!(rendered.rgba.len(), 32 * 32 * 4);
}
