use crate::{
    CutPlayerWidget, EditorStarterWidget, PlayerConfig, PlayerController, PlayerError, PlayerEvent,
    PlayerWebCommand, PlayerWebComponentBridge,
};
use cut_comp::get_template;
use cut_core::Command;
use egui::{RawInput, Rect, Vec2};
use serde_json::json;

fn make_sample_controller() -> PlayerController {
    let tpl = get_template("lower-thirds").expect("lower-thirds built-in template");
    let cfg = PlayerConfig {
        max_preview_dim: 240,
        ..PlayerConfig::default()
    };
    PlayerController::from_virtual_files(
        &tpl.entry_path,
        &tpl.source_files,
        None,
        Some(&tpl.composition_id),
        cfg,
    )
    .expect("compile built-in lower-thirds template into PlayerController")
}

#[test]
fn player_controller_playback_loop_in_out_rate_volume_seek_events_and_deterministic_render() {
    let mut ctrl = make_sample_controller();

    // Validate in/out range clamping and error handling
    assert!(matches!(
        ctrl.set_in_out_range(20, 10),
        Err(PlayerError::InvalidRange {
            in_frame: 20,
            out_frame: 10
        })
    ));
    ctrl.set_in_out_range(5, 25).expect("valid in/out range");
    assert_eq!(ctrl.in_frame(), 5);
    assert_eq!(ctrl.out_frame(), 25);
    assert_eq!(ctrl.current_frame(), 5);

    // Rate validation
    assert!(matches!(
        ctrl.set_playback_rate(0.0),
        Err(PlayerError::InvalidRate(_))
    ));
    ctrl.set_playback_rate(2.0).expect("valid 2x rate");
    assert!((ctrl.playback_rate() - 2.0).abs() < 1e-6);

    // Volume & mute
    ctrl.set_volume(0.65);
    assert!((ctrl.volume() - 0.65).abs() < 1e-5);
    ctrl.set_muted(true);
    assert!(ctrl.is_muted());
    ctrl.set_muted(false);

    // Deterministic frame rendering at frame 10 (twice, identical hash)
    ctrl.seek(10);
    let h1 = ctrl.render_current_frame().expect("render f10").hash;
    ctrl.seek(12);
    let _ = ctrl.render_current_frame().expect("render f12");
    ctrl.seek(10);
    let h2 = ctrl.render_current_frame().expect("re-render f10").hash;
    assert_eq!(h1, h2, "player render must be bit-deterministic");

    // Props change invalidates cache and produces a different frame hash
    ctrl.set_input_props(json!({
        "speakerName": "Changed Speaker",
        "speakerTitle": "Guest",
        "accentColor": "#2EA3FF",
        "x": 40,
        "y": 40,
    }));
    let h3 = ctrl
        .render_current_frame()
        .expect("render with updated props")
        .hash;
    assert_ne!(h1, h3, "updating input props must change rendered output");

    // Looping playback steps smoothly across out_frame back to in_frame
    ctrl.set_looping(true);
    ctrl.seek(24);
    ctrl.play();
    let _ = ctrl.drain_events();
    let advanced = ctrl.step(0.1); // at 30fps * 2.0x = 6 frames -> wraps inside [5, 25]
    assert_ne!(advanced, 24, "stepping must advance the playhead");
    assert!(ctrl.is_playing());
    assert!(ctrl.current_frame() >= 5 && ctrl.current_frame() <= 25);

    // Non-looping playback stops and emits Ended at out_frame
    ctrl.set_looping(false);
    ctrl.seek(24);
    let _ = ctrl.drain_events();
    ctrl.step(0.2);
    assert!(!ctrl.is_playing());
    assert_eq!(ctrl.current_frame(), 25);
    let events = ctrl.drain_events();
    assert!(events
        .iter()
        .any(|e| matches!(e, PlayerEvent::Ended { frame: 25 })));
}

#[test]
fn player_widget_headless_egui_renders_controls_and_frame() {
    let ctrl = make_sample_controller();
    let mut widget = CutPlayerWidget::new(ctrl);
    let ctx = egui::Context::default();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(960.0, 540.0),
        )),
        ..Default::default()
    };

    let out = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            widget.show(ctx, ui);
        });
    });

    assert!(widget.last_error.is_none());
    assert!(!out.shapes.is_empty());
    let hash = widget.ensure_rendered().expect("widget frame hash");
    assert_ne!(hash, 0);
}

#[test]
fn editor_starter_headless_egui_dispatches_undoable_core_commands() {
    let mut starter = EditorStarterWidget::blank("Embedded Starter");

    starter
        .dispatch(&Command::RegisterAsset {
            id: "a1".into(),
            path: "/tmp/demo.mp4".into(),
            duration_frames: 180,
            width: 1920,
            height: 1080,
            fps: 30,
        })
        .expect("register asset");
    starter
        .dispatch(&Command::AddClip {
            track_id: "track_v1".into(),
            asset_id: "a1".into(),
            name: Some("Intro".into()),
            start_frame: 0,
            duration_frames: 90,
        })
        .expect("add clip");

    // Select clip and split at frame 45 via helper
    starter
        .timeline_view
        .selected_clip_ids
        .insert("clip_1".into());
    starter.timeline_view.playhead_frame = 45;
    starter.split_selected_at_playhead().expect("split clip");
    assert_eq!(starter.session.timeline_snapshot().clips.len(), 2);

    // Render full embedded starter editor headlessly
    let ctx = egui::Context::default();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1280.0, 720.0),
        )),
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            starter.show(ctx, ui);
        });
    });
    assert!(!out.shapes.is_empty());

    // Ripple delete then undo restores both halves cleanly
    starter
        .ripple_delete_selected()
        .expect("ripple delete selected");
    assert_eq!(starter.session.timeline_snapshot().clips.len(), 1);
    starter
        .session
        .undo_as(cut_core::EditActor::Human)
        .expect("undo ripple delete");
    assert_eq!(starter.session.timeline_snapshot().clips.len(), 2);
}

#[test]
fn player_web_bridge_json_commands_snapshot_and_custom_element_spec() {
    let ctrl = make_sample_controller();
    let mut bridge = PlayerWebComponentBridge::new(ctrl);

    let spec = PlayerWebComponentBridge::web_component_spec();
    assert_eq!(spec["tag"], json!("cut-player"));
    assert!(spec["attributes"].as_array().unwrap().len() >= 8);
    assert!(spec["methods"].as_array().unwrap().len() >= 8);
    assert!(spec["events"].as_array().unwrap().len() >= 8);

    let snap_seek = bridge
        .execute(PlayerWebCommand::Seek { frame: 18 })
        .expect("seek via web bridge");
    assert_eq!(snap_seek.current_frame, 18);
    assert!(snap_seek.frame_hash.is_some());
    assert!(snap_seek
        .events
        .iter()
        .any(|e| matches!(e, PlayerEvent::Seeked { frame: 18 })));

    let raw_out = bridge
        .handle_json(r#"{"type":"set_rate","rate":1.5}"#)
        .expect("handle_json set_rate");
    let parsed: serde_json::Value = serde_json::from_str(&raw_out).expect("parse snapshot json");
    assert_eq!(parsed["playback_rate"], json!(1.5));
    assert_eq!(parsed["composition_id"], json!("LowerThirds"));
}
