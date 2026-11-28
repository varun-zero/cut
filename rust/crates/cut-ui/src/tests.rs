use crate::app::CutEditorApp;
use crate::autosave::{AutosaveError, AutosaveManager};
use crate::keymap::{KeyAction, KeyChord, Keymap, KeymapPreset};
use crate::palette::CommandPalette;
use crate::studio::{CutStudioApp, StudioRightTab};
use crate::theme::{
    clip_base_color, clip_border_color, clip_fill_color, clip_waveform_color, cut_visuals,
    floating_panel_frame, ACCENT, ACCENT_DIM, ACCENT_HOVER, BG, CLIP_AUDIO, CLIP_COMP,
    CLIP_OVERLAY, CLIP_RADIUS, CLIP_VIDEO, CONTROL_RADIUS, GUTTER_PX, LINE, ON_ACCENT, PANEL,
    PANEL_RADIUS, RAISED, RAISED_2, TEXT, TEXT_DIM, TEXT_MUTE,
};
use crate::workspace::{DockZone, PanelId, WorkspaceLayout, WorkspacePreset};
use cut_agent::{handle_rpc_on_session, PermissionPolicy, RpcRequest};
use cut_core::{Command, EditActor, SharedProjectSession, Timeline, TrackKind};
use egui::{Color32, CornerRadius, RawInput, Rect, Shadow};
use serde_json::json;

fn sample_session() -> SharedProjectSession {
    let session = SharedProjectSession::new(Timeline::new("M7 Pro GUI Test", 30, 1920, 1080));
    session
        .execute_as(
            EditActor::Human,
            &Command::RegisterAsset {
                id: "asset_cam_a".to_string(),
                path: "media/cam_a.mp4".to_string(),
                duration_frames: 240,
                width: 1920,
                height: 1080,
                fps: 30,
            },
            false,
            None,
        )
        .expect("register asset");
    session
        .execute_as(
            EditActor::Human,
            &Command::AddClip {
                track_id: "track_v1".to_string(),
                asset_id: "asset_cam_a".to_string(),
                name: Some("Opening Shot".to_string()),
                start_frame: 0,
                duration_frames: 90,
            },
            false,
            None,
        )
        .expect("add clip");
    session
}

#[test]
fn ui_headless_egui_layout_theme_tokens_and_all_panels() {
    // 1. Verify exact neutral-gray + signal-orange hex tokens and zero-shadow / zero-purple rules.
    assert_eq!(BG, Color32::from_rgb(0x0B, 0x0B, 0x0B));
    assert_eq!(PANEL, Color32::from_rgb(0x14, 0x14, 0x14));
    assert_eq!(RAISED, Color32::from_rgb(0x1C, 0x1C, 0x1C));
    assert_eq!(RAISED_2, Color32::from_rgb(0x26, 0x26, 0x26));
    assert_eq!(LINE, Color32::from_rgb(0x2E, 0x2E, 0x2E));
    assert_eq!(TEXT, Color32::from_rgb(0xED, 0xED, 0xED));
    assert_eq!(TEXT_DIM, Color32::from_rgb(0x8F, 0x8F, 0x8F));
    assert_eq!(TEXT_MUTE, Color32::from_rgb(0x5A, 0x5A, 0x5A));
    assert_eq!(ACCENT, Color32::from_rgb(0xFF, 0x5A, 0x1F));
    assert_eq!(ACCENT_HOVER, Color32::from_rgb(0xFF, 0x74, 0x40));
    assert_eq!(
        *ACCENT_DIM,
        Color32::from_rgba_unmultiplied(0xFF, 0x5A, 0x1F, 0x1F)
    );
    assert_eq!(ON_ACCENT, Color32::from_rgb(0x0B, 0x0B, 0x0B));
    assert_eq!(CLIP_VIDEO, Color32::from_rgb(0x5E, 0x7A, 0x94));
    assert_eq!(CLIP_AUDIO, Color32::from_rgb(0x5F, 0x8A, 0x6E));
    assert_eq!(CLIP_COMP, Color32::from_rgb(0xA0, 0x8A, 0x6A));
    assert_eq!(CLIP_OVERLAY, Color32::from_rgb(0x8A, 0x7F, 0x99));
    assert_eq!(PANEL_RADIUS, 12);
    assert_eq!(GUTTER_PX, 8);
    assert_eq!(CONTROL_RADIUS, 8);
    assert_eq!(CLIP_RADIUS, 4);

    assert_eq!(clip_fill_color(clip_base_color(TrackKind::Video)).a(), 64);
    assert_eq!(
        clip_border_color(clip_base_color(TrackKind::Audio)).a(),
        140
    );
    assert_eq!(
        clip_waveform_color(clip_base_color(TrackKind::Audio)).a(),
        179
    );

    let visuals = cut_visuals();
    assert_eq!(visuals.panel_fill, BG);
    assert_eq!(visuals.window_fill, PANEL);
    assert_eq!(visuals.window_shadow, Shadow::NONE);
    assert_eq!(visuals.popup_shadow, Shadow::NONE);
    assert_eq!(visuals.window_corner_radius, CornerRadius::same(12));
    assert_eq!(visuals.selection.stroke.color, ACCENT);
    // Verify zero purple anywhere in chrome tokens (no B > R + 20 with R > 80)
    for c in [
        visuals.panel_fill,
        visuals.window_fill,
        visuals.widgets.inactive.bg_fill,
        visuals.widgets.hovered.bg_fill,
        visuals.widgets.active.bg_stroke.color,
        visuals.selection.stroke.color,
    ] {
        assert!(
            !(c.b() > c.r().saturating_add(20) && c.r() > 80),
            "purple chrome forbidden: {c:?}"
        );
    }
    let frame = floating_panel_frame();
    assert_eq!(frame.shadow, Shadow::NONE);
    assert_eq!(frame.corner_radius, CornerRadius::same(12));

    // 2. Verify collapsible, resizable, detachable panels, saved workspaces, and sequence tabs.
    let mut layout = WorkspaceLayout::from_preset(WorkspacePreset::Edit);
    layout.left_panel_width = 310.0;
    layout.save_custom_workspace("my_cut_desk");
    layout.toggle_collapse(PanelId::MediaBin);
    assert!(layout.panels[&PanelId::MediaBin].collapsed);
    layout.detach_panel(PanelId::ColorScopes, 1, true);
    assert_eq!(
        layout.panels[&PanelId::ColorScopes].zone,
        DockZone::Detached
    );
    assert_eq!(
        layout.panels[&PanelId::ColorScopes].detached.monitor_index,
        1
    );
    assert!(layout.load_custom_workspace("my_cut_desk"));
    assert!((layout.left_panel_width - 310.0).abs() < 0.01);
    assert_eq!(layout.panels[&PanelId::ColorScopes].zone, DockZone::Right);
    layout.open_sequence_tab("seq_intro");
    assert_eq!(layout.active_sequence_tab, "seq_intro");
    layout.close_sequence_tab("seq_intro");
    assert_eq!(layout.active_sequence_tab, "main");

    // 3. Run real headless egui frames covering every workspace preset + detached window + Ctrl+K modal.
    let session = sample_session();
    let mut app = CutEditorApp::new(session, None);
    let clip_id = app.session.timeline_snapshot().clips[0].id.clone();
    app.timeline_view.selected_clip_ids.insert(clip_id);
    app.workspace.detach_panel(PanelId::ColorScopes, 1, true);
    app.palette.open = true;

    let ctx = egui::Context::default();
    for preset in [
        WorkspacePreset::Edit,
        WorkspacePreset::Color,
        WorkspacePreset::Audio,
        WorkspacePreset::Effects,
        WorkspacePreset::Compact,
    ] {
        app.set_workspace_preset(preset);
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 900.0),
            )),
            ..RawInput::default()
        };
        let out = ctx.run(raw, |egui_ctx| {
            app.render_ui(egui_ctx);
        });
        assert!(
            !out.shapes.is_empty(),
            "headless egui pass must produce tessellatable shapes for {preset:?}"
        );
    }
    assert!(app.preview.last_rendered_frame.is_some());
}

#[test]
fn ui_command_palette_exposes_all_commands_and_dispatches_via_core() {
    let session = sample_session();
    let mut palette = CommandPalette::new();

    // Every single command in cut-core::Command::ALL_NAMES must be exposed in Ctrl+K palette.
    for &cmd_name in Command::ALL_NAMES {
        assert!(
            palette.entries.iter().any(|e| e.command_name == cmd_name),
            "Command Palette missing cut-core command '{cmd_name}'"
        );
    }

    // Fuzzy search ranks exact/prefix matches first.
    palette.query = "spl".to_string();
    let results = palette.filtered_entries();
    assert!(!results.is_empty());
    assert!(results.iter().any(|e| e.command_name == "split_clip"));

    // Dispatch add_track and split_clip through SharedProjectSession (undoable via cut-core).
    let add_res = palette
        .dispatch_command(
            &session,
            "add_track",
            json!({"name": "Overlay GFX", "kind": "overlay"}),
        )
        .expect("palette add_track should succeed");
    assert!(!add_res.is_empty());
    assert!(session
        .timeline_snapshot()
        .tracks
        .iter()
        .any(|t| t.name == "Overlay GFX"));

    let clip_id = session.timeline_snapshot().clips[0].id.clone();
    palette
        .dispatch_command(
            &session,
            "split_clip",
            json!({"clip_id": clip_id, "frame": 45}),
        )
        .expect("palette split_clip should succeed");
    assert_eq!(session.timeline_snapshot().clips.len(), 2);

    // Undo via Command Palette restores 1 clip.
    palette
        .dispatch_command(&session, "undo", json!({}))
        .expect("palette undo should succeed");
    assert_eq!(session.timeline_snapshot().clips.len(), 1);
}

#[test]
fn ui_keymap_presets_premiere_capcut_resolve_and_rebinding() {
    let premiere = Keymap::from_preset(KeymapPreset::Premiere);
    let capcut = Keymap::from_preset(KeymapPreset::CapCut);
    let resolve = Keymap::from_preset(KeymapPreset::Resolve);

    // Distinct NLE preset bindings match Premiere, CapCut, and Resolve conventions.
    assert_eq!(
        premiere.resolve(&KeyChord::plain("V")),
        Some(KeyAction::ToolSelect)
    );
    assert_eq!(
        premiere.resolve(&KeyChord::plain("C")),
        Some(KeyAction::ToolRazor)
    );
    assert_eq!(
        capcut.resolve(&KeyChord::plain("A")),
        Some(KeyAction::ToolSelect)
    );
    assert_eq!(
        capcut.resolve(&KeyChord::plain("B")),
        Some(KeyAction::ToolRazor)
    );
    assert_eq!(
        resolve.resolve(&KeyChord::plain("F9")),
        Some(KeyAction::InsertEdit)
    );
    assert_eq!(
        resolve.resolve(&KeyChord::plain("F10")),
        Some(KeyAction::OverwriteEdit)
    );

    // Ctrl+K opens Command Palette in every preset.
    for km in [&premiere, &capcut, &resolve] {
        assert_eq!(
            km.resolve(&KeyChord::ctrl("K")),
            Some(KeyAction::OpenCommandPalette)
        );
    }

    // Full user rebinding resolves conflicts cleanly and round-trips through JSON.
    let mut custom = premiere.clone();
    let displaced = custom.rebind(KeyAction::ToolRazor, KeyChord::plain("V"));
    assert_eq!(displaced, Some(KeyAction::ToolSelect));
    assert_eq!(
        custom.resolve(&KeyChord::plain("V")),
        Some(KeyAction::ToolRazor)
    );

    let serialized = serde_json::to_string(&custom).expect("serialize keymap");
    let roundtrip: Keymap = serde_json::from_str(&serialized).expect("deserialize keymap");
    assert_eq!(roundtrip, custom);
}

#[test]
fn ui_autosave_crash_recovery_and_snapshot_restore() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let autosave_dir = tmp.path().join("autosave");

    // 1. Session A runs, mutates timeline, autosaves, saves a named snapshot, and "crashes" (no end_session_cleanly).
    let session_a = sample_session();
    let mut mgr = AutosaveManager::new(&autosave_dir).expect("init autosave");
    mgr.begin_session().expect("lock session");
    let tl_v1 = session_a.timeline_snapshot();
    mgr.write_autosave(&tl_v1, 1).expect("write v1 autosave");
    let snap = mgr
        .save_snapshot(&tl_v1, 1, "Before Split")
        .expect("save named snapshot");

    let clip_id = tl_v1.clips[0].id.clone();
    session_a
        .execute_as(
            EditActor::Human,
            &Command::SplitClip { clip_id, frame: 30 },
            false,
            None,
        )
        .expect("split clip");
    let tl_v2 = session_a.timeline_snapshot();
    mgr.write_autosave(&tl_v2, 2).expect("write v2 autosave");

    // 2. Session B starts after crash -> detects session.lock and recovers v2 (2 clips).
    let app_b = CutEditorApp::new(
        SharedProjectSession::new(Timeline::new("Empty", 30, 1920, 1080)),
        Some(autosave_dir.clone()),
    );
    assert!(app_b.recovery_banner.is_some());
    assert_eq!(app_b.session.timeline_snapshot().clips.len(), 2);

    // 3. Corrupt autosave.latest.json -> recovery must verify SHA-256 and fall back to autosave.prev.json (v1, 1 clip).
    std::fs::write(mgr.latest_path(), b"{corrupted json").expect("corrupt latest");
    let fallback = mgr.check_crash_recovery().expect("check fallback");
    assert!(fallback.unclean_shutdown_detected);
    let recovered_prev = fallback.recovered_timeline.expect("fallback to prev");
    assert_eq!(recovered_prev.clips.len(), 1);

    // 4. Named snapshot restore + path traversal rejection.
    let listed = mgr.list_snapshots().expect("list snapshots");
    assert_eq!(listed.len(), 1);
    let restored = mgr
        .restore_snapshot(&snap.id)
        .expect("restore named snapshot");
    assert_eq!(restored.clips.len(), 1);

    let traversal = mgr.restore_snapshot("../autosave.prev");
    assert!(matches!(
        traversal,
        Err(AutosaveError::InvalidSnapshotId(_))
    ));

    // 5. Clean shutdown removes lockfile so next startup reports no crash.
    mgr.end_session_cleanly().expect("clean shutdown");
    let clean = mgr.check_crash_recovery().expect("check clean");
    assert!(!clean.unclean_shutdown_detected);
}

#[test]
fn ui_coedit_event_bus_human_and_agent_roundtrip() {
    let session = sample_session();
    let mut app = CutEditorApp::new(session.clone(), None);
    let policy = PermissionPolicy::default();

    // 1. Agent executes an MCP tool call on the shared live session.
    let agent_req = RpcRequest {
        jsonrpc: "2.0".to_string(),
        id: json!(1),
        method: "tools/call".to_string(),
        params: json!({
            "name": "set_track_height",
            "arguments": {
                "track_id": "track_v1",
                "height_px": 96
            }
        }),
    };
    let agent_resp = handle_rpc_on_session(&session, "opencode-agent", &policy, agent_req);
    assert!(
        agent_resp.error.is_none(),
        "agent MCP edit failed: {:?}",
        agent_resp.error
    );

    // GUI drains the co-edit event bus and immediately observes the agent's mutation + summary.
    let synced = app.sync_coedit_events();
    assert!(synced >= 1);
    assert_eq!(
        app.session.timeline_snapshot().track_height_px("track_v1"),
        96
    );
    assert!(app
        .last_agent_event
        .as_deref()
        .is_some_and(|s| s.contains("opencode-agent") && s.contains("set_track_height")));

    let cursor_before_human = session.events().latest_seq();

    // 2. Human triggers a GUI keyboard shortcut (AddMarker) + Command Palette edit -> routed through cut-core.
    let tl_snap = app.session.timeline_snapshot();
    app.timeline_view.playhead_frame = 24;
    app.trigger_key_action(KeyAction::AddMarker, &tl_snap);

    // 3. Agent polls `poll_coedit_events` via MCP and receives the human's live edit event.
    let poll_req = RpcRequest {
        jsonrpc: "2.0".to_string(),
        id: json!(2),
        method: "tools/call".to_string(),
        params: json!({
            "name": "poll_coedit_events",
            "arguments": {
                "after_seq": cursor_before_human
            }
        }),
    };
    let poll_resp = handle_rpc_on_session(&session, "opencode-agent", &policy, poll_req);
    assert!(poll_resp.error.is_none());
    let events = poll_resp
        .result
        .expect("poll result")
        .get("events")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    assert!(
        events.iter().any(|ev| {
            ev.get("actor")
                .and_then(|a| a.get("kind"))
                .and_then(|k| k.as_str())
                == Some("human")
                && ev
                    .get("kind")
                    .and_then(|k| k.get("command_name"))
                    .and_then(|c| c.as_str())
                    == Some("add_marker")
        }),
        "Agent must observe human GUI edit on co-edit bus: {events:?}"
    );
}

#[test]
fn ui_studio_mode_folder_tree_schema_props_sequence_writeback_assets_and_error_overlay() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src_dir = tmp.path().join("src");
    let pub_dir = tmp.path().join("public");
    std::fs::create_dir_all(&src_dir).expect("create src");
    std::fs::create_dir_all(&pub_dir).expect("create public");

    let entry_path = src_dir.join("index.tsx");
    let tpl = cut_comp::get_template("lower-thirds").expect("lower-thirds template");
    let initial_tsx = tpl.source_files.get(&tpl.entry_path).expect("entry source");
    std::fs::write(&entry_path, initial_tsx).expect("write entry");

    let ext_asset = tmp.path().join("badge.png");
    std::fs::write(&ext_asset, b"fake_png_bytes").expect("write external asset");

    let session = SharedProjectSession::new(Timeline::new("StudioTest", 30, 1920, 1080));
    let mut studio = CutStudioApp::from_entry_file(session.clone(), &entry_path, json!({}))
        .expect("init studio");

    // 1. Folder tree discovered Broadcast / LowerThirds & sequence spans extracted
    assert_eq!(studio.compositions.len(), 1);
    assert_eq!(studio.compositions[0].folder.as_deref(), Some("Broadcast"));
    assert_eq!(studio.compositions[0].id, "LowerThirds");
    assert_eq!(studio.sequence_spans.len(), 1);
    assert_eq!(
        studio.sequence_spans[0].name.as_deref(),
        Some("LowerThirdBar")
    );

    // 2. Import asset into public/ -> appears in public_assets & registered in cut-core timeline
    let imported = studio
        .import_public_asset(&ext_asset)
        .expect("import public asset");
    assert_eq!(imported.relative_path, "badge.png");
    assert_eq!(studio.public_assets.len(), 1);
    assert!(session
        .timeline_snapshot()
        .assets
        .iter()
        .any(|a| a.id == "public_badge_png"));

    // 3. Edit props -> commit via cut-core -> write back to defaultProps in TSX source
    studio.active_props["speakerName"] = json!("Jordan Blake");
    studio
        .commit_props_to_session()
        .expect("commit valid schema props");
    let written_props_src = studio
        .write_back_props_to_source()
        .expect("write back defaultProps");
    assert!(written_props_src.contains("Jordan Blake"));

    // 4. Edit <Sequence> timing -> writes back to TSX source & updates extracted spans
    let written_seq_src = studio
        .update_sequence_timing(0, 15, Some(60))
        .expect("write back sequence timing");
    assert!(written_seq_src.contains("from={15}"));
    assert!(written_seq_src.contains("durationInFrames={60}"));
    assert_eq!(studio.sequence_spans[0].from, 15);
    assert_eq!(studio.sequence_spans[0].duration_in_frames, Some(60));

    // 5. Render headless egui frames across all right-side tabs + verify rendered RGBA preview
    let ctx = egui::Context::default();
    for tab in [
        StudioRightTab::Props,
        StudioRightTab::Assets,
        StudioRightTab::Templates,
        StudioRightTab::RenderQueue,
    ] {
        studio.right_tab = tab;
        let _ = ctx.run(egui::RawInput::default(), |c| {
            studio.render_ui(c);
        });
    }
    assert!(studio.last_rendered_rgba.is_some());
    assert!(studio.last_error_overlay.is_none());

    // 6. Hot reload error preserves current_frame + active_props + last-good frame and shows source-mapped overlay
    studio.current_frame = 22;
    std::fs::write(
        &entry_path,
        "export const Broken = () => <div style={{ color: 'red' }\n",
    )
    .expect("write broken tsx");
    let outcome = studio.force_hot_reload_now();
    assert!(matches!(
        outcome,
        cut_comp::HotReloadOutcome::KeptLastGood { .. }
    ));
    assert_eq!(studio.current_frame, 22);
    assert_eq!(studio.active_props["speakerName"], json!("Jordan Blake"));
    assert!(studio.last_error_overlay.is_some());

    // 7. Render with error overlay visible + load another template from gallery via cut-core
    let _ = ctx.run(egui::RawInput::default(), |c| {
        studio.render_ui(c);
    });
    studio
        .load_template("tiktok-captions")
        .expect("load tiktok-captions template");
    assert_eq!(studio.active_export_id.as_deref(), Some("TikTokCaptions"));
    assert!(studio.last_error_overlay.is_none());
}
