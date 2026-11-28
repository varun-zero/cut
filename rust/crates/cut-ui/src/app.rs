//! Top-level `CutEditorApp` orchestrating the floating neutral-gray + signal-orange Pro GUI,
//! zero-copy `wgpu` preview presentation, `Ctrl+K` Command Palette modal, Premiere/CapCut/Resolve
//! keymaps, crash-safe autosave + recovery, and live bidirectional human/agent co-editing.

use crate::autosave::AutosaveManager;
use crate::keymap::{KeyAction, Keymap, KeymapPreset};
use crate::palette::CommandPalette;
use crate::panels::PanelStates;
use crate::preview::PreviewState;
use crate::theme::{
    accent_action_button, apply_cut_theme, floating_panel_frame, root_canvas_frame, tab_button,
    ACCENT, GUTTER_F32, LINE, PANEL, RAISED, TEXT, TEXT_DIM,
};
use crate::timeline_view::{TimelineTool, TimelineViewState};
use crate::workspace::{DockZone, PanelId, WorkspaceLayout, WorkspacePreset};
use cut_core::{
    ClipColorLabel, CoEditEventKind, CoEditSubscription, Command, EditActor, SharedProjectSession,
    Timeline,
};
use egui::{CornerRadius, Stroke, TextureId, Ui, Vec2};
use serde_json::Value;
use std::path::PathBuf;

/// Complete native CUT Pro GUI editor application state.
///
/// Works both headless (`render_ui(&mut self, ctx)`) for deterministic layout/interaction tests
/// and natively inside `eframe::run_native` with `wgpu` zero-copy preview presentation when the
/// `native-window` feature is enabled.
pub struct CutEditorApp {
    pub session: SharedProjectSession,
    subscription: CoEditSubscription,
    pub workspace: WorkspaceLayout,
    pub keymap: Keymap,
    pub palette: CommandPalette,
    pub autosave: Option<AutosaveManager>,
    pub preview: PreviewState,
    pub timeline_view: TimelineViewState,
    pub panels: PanelStates,
    pub recovery_banner: Option<String>,
    pub last_agent_event: Option<String>,
    pub coedit_events_applied: u64,
    theme_applied: bool,
    last_autosaved_revision: u64,
    last_timeline_revision: u64,
}

impl CutEditorApp {
    /// Creates a new `CutEditorApp` bound to `session`, performing crash-safe autosave recovery
    /// when `autosave_dir` is provided and an unclean shutdown lockfile is detected.
    #[must_use]
    pub fn new(session: SharedProjectSession, autosave_dir: Option<PathBuf>) -> Self {
        let subscription = session.subscribe();
        let mut recovery_banner = None;
        let mut disk_snapshots = Vec::new();
        let mut autosave = None;

        if let Some(dir) = autosave_dir {
            if let Ok(mgr) = AutosaveManager::new(dir) {
                if let Ok(report) = mgr.check_crash_recovery() {
                    if report.unclean_shutdown_detected {
                        if let Some(recovered) = report.recovered_timeline {
                            session.replace_timeline(
                                recovered,
                                EditActor::System,
                                format!("Recovered project from {}", report.source_label),
                            );
                            recovery_banner = Some(format!(
                                "Recovered after unclean shutdown ({})",
                                report.source_label
                            ));
                        }
                    }
                }
                let _ = mgr.begin_session();
                if let Ok(snaps) = mgr.list_snapshots() {
                    disk_snapshots = snaps;
                }
                autosave = Some(mgr);
            }
        }

        let initial_rev = session.events().timeline_revision();
        let mut panels = PanelStates::default();
        panels.disk_snapshots = disk_snapshots;

        Self {
            session,
            subscription,
            workspace: WorkspaceLayout::default(),
            keymap: Keymap::default(),
            palette: CommandPalette::new(),
            autosave,
            preview: PreviewState::default(),
            timeline_view: TimelineViewState::default(),
            panels,
            recovery_banner,
            last_agent_event: None,
            coedit_events_applied: 0,
            theme_applied: false,
            last_autosaved_revision: initial_rev,
            last_timeline_revision: initial_rev,
        }
    }

    /// Switches the active workspace layout preset (`Edit`, `Color`, `Audio`, `Effects`, `Compact`).
    pub fn set_workspace_preset(&mut self, preset: WorkspacePreset) {
        let saved = std::mem::take(&mut self.workspace.saved_workspaces);
        let tabs = std::mem::take(&mut self.workspace.open_sequence_tabs);
        let active_tab = std::mem::take(&mut self.workspace.active_sequence_tab);
        self.workspace = WorkspaceLayout::from_preset(preset);
        self.workspace.saved_workspaces = saved;
        if !tabs.is_empty() {
            self.workspace.open_sequence_tabs = tabs;
            self.workspace.active_sequence_tab = active_tab;
        }
    }

    /// Switches the active NLE keymap preset (`Premiere`, `CapCut`, `Resolve`).
    pub fn set_keymap_preset(&mut self, preset: KeymapPreset) {
        self.keymap = Keymap::from_preset(preset);
    }

    /// Drains all live `CoEditEvent` notifications from human/agent/system actors, updates UI state
    /// immediately, and triggers crash-safe autosave whenever the timeline revision advances.
    pub fn sync_coedit_events(&mut self) -> usize {
        let events = self.subscription.drain_pending();
        let count = events.len();
        for ev in events {
            self.coedit_events_applied += 1;
            match ev.kind {
                CoEditEventKind::PlayheadMoved { frame } => {
                    self.timeline_view.playhead_frame = frame;
                }
                CoEditEventKind::SelectionChanged { clip_ids } => {
                    self.timeline_view.selected_clip_ids = clip_ids.into_iter().collect();
                }
                CoEditEventKind::CommandExecuted {
                    command_name,
                    summary,
                    ..
                } => {
                    self.last_timeline_revision = ev.timeline_revision;
                    if let EditActor::Agent { agent_id } = ev.actor {
                        self.last_agent_event =
                            Some(format!("{agent_id}: {command_name} — {summary}"));
                    }
                }
                CoEditEventKind::BatchExecuted { command_count, .. } => {
                    self.last_timeline_revision = ev.timeline_revision;
                    if let EditActor::Agent { agent_id } = ev.actor {
                        self.last_agent_event =
                            Some(format!("{agent_id}: batch ({command_count} commands)"));
                    }
                }
                CoEditEventKind::Undo { .. }
                | CoEditEventKind::Redo { .. }
                | CoEditEventKind::CheckpointRestored { .. }
                | CoEditEventKind::BranchSwitched { .. } => {
                    self.last_timeline_revision = ev.timeline_revision;
                }
            }
        }

        let current_rev = self.session.events().timeline_revision();
        if current_rev > self.last_autosaved_revision {
            if let Some(ref mut mgr) = self.autosave {
                let snapshot = self.session.timeline_snapshot();
                if mgr.write_autosave(&snapshot, current_rev).is_ok() {
                    self.last_autosaved_revision = current_rev;
                }
            }
        }
        count
    }

    /// Marks the active autosave session closed cleanly (called on graceful app exit).
    pub fn shutdown_cleanly(&mut self) {
        if let Some(ref mut mgr) = self.autosave {
            let rev = self.session.events().timeline_revision();
            let snapshot = self.session.timeline_snapshot();
            let _ = mgr.write_autosave(&snapshot, rev);
            let _ = mgr.end_session_cleanly();
        }
    }

    /// Executes a keyboard action through `SharedProjectSession` (`cut-core` commands) or view state.
    pub fn trigger_key_action(&mut self, action: KeyAction, timeline: &Timeline) {
        match action {
            KeyAction::PlayPause => {
                self.timeline_view.is_playing = !self.timeline_view.is_playing;
            }
            KeyAction::ShuttleReverse => {
                self.timeline_view.is_playing = true;
                self.timeline_view.playback_rate = -1.0;
            }
            KeyAction::ShuttleStop => {
                self.timeline_view.is_playing = false;
                self.timeline_view.playback_rate = 0.0;
            }
            KeyAction::ShuttleForward => {
                self.timeline_view.is_playing = true;
                self.timeline_view.playback_rate = 1.0;
            }
            KeyAction::StepFrameBackward => {
                self.timeline_view.playhead_frame =
                    self.timeline_view.playhead_frame.saturating_sub(1);
                self.session
                    .notify_playhead(EditActor::Human, self.timeline_view.playhead_frame);
            }
            KeyAction::StepFrameForward => {
                self.timeline_view.playhead_frame =
                    self.timeline_view.playhead_frame.saturating_add(1);
                self.session
                    .notify_playhead(EditActor::Human, self.timeline_view.playhead_frame);
            }
            KeyAction::ToolSelect => self.timeline_view.active_tool = TimelineTool::Select,
            KeyAction::ToolRazor => self.timeline_view.active_tool = TimelineTool::Razor,
            KeyAction::ToolRipple => self.timeline_view.active_tool = TimelineTool::Ripple,
            KeyAction::ToolRoll => self.timeline_view.active_tool = TimelineTool::Roll,
            KeyAction::ToolSlip => self.timeline_view.active_tool = TimelineTool::Slip,
            KeyAction::ToolSlide => self.timeline_view.active_tool = TimelineTool::Slide,
            KeyAction::ToolTrackSelectForward => {
                self.timeline_view.active_tool = TimelineTool::TrackSelectForward;
            }
            KeyAction::SplitAtPlayhead => {
                if let Some(cid) = self
                    .timeline_view
                    .primary_selected_clip()
                    .map(ToOwned::to_owned)
                {
                    let _ = self.session.execute_as(
                        EditActor::Human,
                        &Command::SplitClip {
                            clip_id: cid,
                            frame: self.timeline_view.playhead_frame,
                        },
                        false,
                        None,
                    );
                }
            }
            KeyAction::DeleteClip | KeyAction::RippleDeleteClip => {
                let ripple = action == KeyAction::RippleDeleteClip;
                if let Some(cid) = self
                    .timeline_view
                    .primary_selected_clip()
                    .map(ToOwned::to_owned)
                {
                    if self
                        .session
                        .execute_as(
                            EditActor::Human,
                            &Command::DeleteClip {
                                clip_id: cid.clone(),
                                ripple,
                            },
                            false,
                            None,
                        )
                        .is_ok()
                    {
                        self.timeline_view.selected_clip_ids.remove(&cid);
                    }
                }
            }
            KeyAction::MarkIn => {
                self.panels.source_in_frame = self.panels.source_playhead;
            }
            KeyAction::MarkOut => {
                self.panels.source_out_frame = self
                    .panels
                    .source_playhead
                    .max(self.panels.source_in_frame + 2);
            }
            KeyAction::InsertEdit | KeyAction::OverwriteEdit => {
                let asset_id = self
                    .panels
                    .selected_asset_id
                    .clone()
                    .or_else(|| timeline.assets.first().map(|a| a.id.clone()));
                if let Some(asset_id) = asset_id {
                    let target_track = timeline
                        .tracks
                        .iter()
                        .find(|t| t.targeted && !t.locked)
                        .map(|t| t.id.clone())
                        .unwrap_or_else(|| "track_v1".to_string());
                    let cmd = if action == KeyAction::InsertEdit {
                        Command::InsertEdit {
                            track_id: target_track,
                            asset_id,
                            name: None,
                            source_in_frame: Some(self.panels.source_in_frame),
                            source_out_frame: Some(
                                self.panels
                                    .source_out_frame
                                    .max(self.panels.source_in_frame + 2),
                            ),
                            target_in_frame: self.timeline_view.playhead_frame,
                            target_out_frame: None,
                        }
                    } else {
                        Command::OverwriteEdit {
                            track_id: target_track,
                            asset_id,
                            name: None,
                            source_in_frame: Some(self.panels.source_in_frame),
                            source_out_frame: Some(
                                self.panels
                                    .source_out_frame
                                    .max(self.panels.source_in_frame + 2),
                            ),
                            target_in_frame: self.timeline_view.playhead_frame,
                            target_out_frame: None,
                        }
                    };
                    let _ = self.session.execute_as(EditActor::Human, &cmd, false, None);
                }
            }
            KeyAction::AddMarker => {
                let _ = self.session.execute_as(
                    EditActor::Human,
                    &Command::AddMarker {
                        start_frame: self.timeline_view.playhead_frame,
                        duration_frames: 1,
                        label: format!("M{}", timeline.markers.len() + 1),
                        color: ClipColorLabel::Orange,
                        notes: String::new(),
                    },
                    false,
                    None,
                );
            }
            KeyAction::ToggleSnap => {
                self.timeline_view.magnetic_snap = !self.timeline_view.magnetic_snap;
            }
            KeyAction::FitTimelineToView => {
                let w = self.timeline_view.last_viewport_width;
                self.timeline_view.fit_to_view(timeline, w);
            }
            KeyAction::ZoomIn => {
                self.timeline_view.pixels_per_frame =
                    (self.timeline_view.pixels_per_frame * 1.25).clamp(0.2, 24.0);
            }
            KeyAction::ZoomOut => {
                self.timeline_view.pixels_per_frame =
                    (self.timeline_view.pixels_per_frame * 0.8).clamp(0.2, 24.0);
            }
            KeyAction::Undo => {
                let _ = self.session.undo_as(EditActor::Human);
            }
            KeyAction::Redo => {
                let _ = self.session.redo_as(EditActor::Human);
            }
            KeyAction::OpenCommandPalette => {
                self.palette.toggle();
            }
            KeyAction::OpenExportDialog => {
                self.workspace
                    .dock_panel(PanelId::ExportQueue, DockZone::Right);
            }
            KeyAction::SaveSnapshot => {
                if let Some(ref mut mgr) = self.autosave {
                    let rev = self.session.events().timeline_revision();
                    if mgr
                        .save_snapshot(timeline, rev, &self.panels.snapshot_label)
                        .is_ok()
                    {
                        if let Ok(list) = mgr.list_snapshots() {
                            self.panels.disk_snapshots = list;
                        }
                    }
                } else {
                    let _ = self
                        .session
                        .create_checkpoint(self.panels.snapshot_label.clone());
                }
            }
            KeyAction::ToggleBeforeAfterSplit => {
                self.preview.before_after_split = !self.preview.before_after_split;
            }
            KeyAction::SwitchAngle1
            | KeyAction::SwitchAngle2
            | KeyAction::SwitchAngle3
            | KeyAction::SwitchAngle4 => {
                let idx = match action {
                    KeyAction::SwitchAngle1 => 0,
                    KeyAction::SwitchAngle2 => 1,
                    KeyAction::SwitchAngle3 => 2,
                    _ => 3,
                };
                if let Some(cid) = self
                    .timeline_view
                    .primary_selected_clip()
                    .map(ToOwned::to_owned)
                {
                    let _ = self.session.execute_as(
                        EditActor::Human,
                        &Command::SwitchMulticamAngle {
                            clip_id: cid,
                            angle_index: idx,
                            at_frame: None,
                        },
                        false,
                        None,
                    );
                }
            }
        }
    }

    /// Renders one complete frame of the CUT Pro GUI into `ctx` (headless-safe).
    pub fn render_ui(&mut self, ctx: &egui::Context) {
        self.render_ui_internal(ctx, None);
    }

    #[cfg(feature = "native-window")]
    fn render_ui_with_wgpu(
        &mut self,
        ctx: &egui::Context,
        wgpu_state: Option<&egui_wgpu::RenderState>,
    ) {
        let rev = self.session.events().timeline_revision();
        let timeline = self.session.timeline_snapshot();
        let frame_idx = self.timeline_view.playhead_frame;
        self.ensure_preview_frame(&timeline, frame_idx, rev);
        let tex_id = match (wgpu_state, self.preview.last_rendered_frame.as_ref()) {
            (Some(rs), Some(fb)) => {
                let fb_clone = fb.clone();
                Some(self.preview.upload_gpu_zero_copy(rs, &fb_clone))
            }
            (None, Some(fb)) => {
                let fb_clone = fb.clone();
                Some(self.preview.upload_rgba_fallback(ctx, &fb_clone))
            }
            _ => None,
        };
        self.render_ui_internal(ctx, tex_id);
    }

    fn ensure_preview_frame(&mut self, timeline: &Timeline, frame_idx: u64, revision: u64) {
        if self.preview.last_rendered_index != Some(frame_idx)
            || self.preview.last_rendered_revision != revision
            || self.preview.last_rendered_frame.is_none()
        {
            let fb =
                PreviewState::synthesize_preview_frame(timeline, frame_idx, self.preview.quality);
            self.preview.last_rendered_frame = Some(fb);
            self.preview.last_rendered_index = Some(frame_idx);
            self.preview.last_rendered_revision = revision;
        }
    }

    fn render_ui_internal(&mut self, ctx: &egui::Context, preloaded_tex: Option<TextureId>) {
        if !self.theme_applied {
            apply_cut_theme(ctx);
            self.theme_applied = true;
        }
        self.workspace.sync_hidpi(ctx);
        self.sync_coedit_events();

        let rev = self.session.events().timeline_revision();
        let timeline = self.session.timeline_snapshot();
        let frame_idx = self.timeline_view.playhead_frame;
        self.ensure_preview_frame(&timeline, frame_idx, rev);
        let tex_id = preloaded_tex.or_else(|| {
            self.preview
                .last_rendered_frame
                .clone()
                .map(|fb| self.preview.upload_rgba_fallback(ctx, &fb))
        });

        // Keyboard shortcuts (Ctrl+K always works; other bindings fire when not typing in a text field)
        let triggered = ctx.input(|i| self.keymap.triggered_actions(i));
        let wants_kb = ctx.wants_keyboard_input();
        for action in triggered {
            if action == KeyAction::OpenCommandPalette || !wants_kb {
                self.trigger_key_action(action, &timeline);
            }
        }

        // Top floating header bar (Workspace presets, Keymap preset, Play/Pause, Ctrl+K, Export)
        egui::TopBottomPanel::top("cut_top_bar")
            .frame(root_canvas_frame())
            .show_separator_line(false)
            .show(ctx, |ui| {
                floating_panel_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("CUT").color(TEXT).strong());
                        ui.separator();
                        for preset in [
                            WorkspacePreset::Edit,
                            WorkspacePreset::Color,
                            WorkspacePreset::Audio,
                            WorkspacePreset::Effects,
                            WorkspacePreset::Compact,
                        ] {
                            let active = self.workspace.active_preset == preset;
                            if tab_button(ui, preset.label(), active).clicked() {
                                self.set_workspace_preset(preset);
                            }
                        }
                        ui.separator();
                        for kp in [
                            KeymapPreset::Premiere,
                            KeymapPreset::CapCut,
                            KeymapPreset::Resolve,
                        ] {
                            if ui
                                .selectable_label(self.keymap.preset == kp, kp.label())
                                .clicked()
                            {
                                self.set_keymap_preset(kp);
                            }
                        }
                        ui.separator();
                        let play_lbl = if self.timeline_view.is_playing {
                            "Pause"
                        } else {
                            "Play"
                        };
                        if accent_action_button(ui, play_lbl).clicked() {
                            self.timeline_view.is_playing = !self.timeline_view.is_playing;
                        }
                        let tc = TimelineViewState::format_timecode(
                            self.timeline_view.playhead_frame,
                            timeline.fps,
                        );
                        ui.label(egui::RichText::new(tc).monospace().color(TEXT));

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if accent_action_button(ui, "Export").clicked() {
                                self.workspace
                                    .dock_panel(PanelId::ExportQueue, DockZone::Right);
                            }
                            if ui.button("Ctrl+K Commands").clicked() {
                                self.palette.toggle();
                            }
                            if let Some(ref banner) = self.recovery_banner {
                                ui.label(egui::RichText::new(banner).color(ACCENT));
                            } else if let Some(ref agent_note) = self.last_agent_event {
                                ui.label(egui::RichText::new(agent_note).color(TEXT_DIM));
                            }
                        });
                    });
                });
            });

        // Left collapsible & resizable floating panel dock
        let left_panels = self.workspace.panels_in_zone(DockZone::Left);
        if !left_panels.is_empty() {
            let active_left = if left_panels.contains(&self.workspace.active_left_tab) {
                self.workspace.active_left_tab
            } else {
                left_panels[0]
            };
            self.workspace.active_left_tab = active_left;
            let collapsed = self
                .workspace
                .panels
                .get(&active_left)
                .is_some_and(|p| p.collapsed);
            let width = if collapsed {
                44.0
            } else {
                self.workspace.left_panel_width
            };
            let resp = egui::SidePanel::left("cut_left_dock")
                .resizable(!collapsed)
                .default_width(width)
                .min_width(if collapsed { 40.0 } else { 180.0 })
                .frame(root_canvas_frame())
                .show_separator_line(false)
                .show(ctx, |ui| {
                    floating_panel_frame().show(ui, |ui| {
                        self.render_dock_header(ui, &left_panels, active_left, DockZone::Left);
                        if !collapsed {
                            ui.add_space(4.0);
                            self.render_panel_body(ui, active_left, &timeline, tex_id);
                        }
                    });
                });
            if !collapsed {
                self.workspace.left_panel_width = resp.response.rect.width().max(180.0);
            }
        }

        // Right collapsible & resizable floating panel dock
        let right_panels = self.workspace.panels_in_zone(DockZone::Right);
        if !right_panels.is_empty() {
            let active_right = if right_panels.contains(&self.workspace.active_right_tab) {
                self.workspace.active_right_tab
            } else {
                right_panels[0]
            };
            self.workspace.active_right_tab = active_right;
            let collapsed = self
                .workspace
                .panels
                .get(&active_right)
                .is_some_and(|p| p.collapsed);
            let width = if collapsed {
                44.0
            } else {
                self.workspace.right_panel_width
            };
            let resp = egui::SidePanel::right("cut_right_dock")
                .resizable(!collapsed)
                .default_width(width)
                .min_width(if collapsed { 40.0 } else { 200.0 })
                .frame(root_canvas_frame())
                .show_separator_line(false)
                .show(ctx, |ui| {
                    floating_panel_frame().show(ui, |ui| {
                        self.render_dock_header(ui, &right_panels, active_right, DockZone::Right);
                        if !collapsed {
                            ui.add_space(4.0);
                            self.render_panel_body(ui, active_right, &timeline, tex_id);
                        }
                    });
                });
            if !collapsed {
                self.workspace.right_panel_width = resp.response.rect.width().max(200.0);
            }
        }

        // Bottom collapsible & resizable floating panel dock (Timeline / Keyframe Graph)
        let bottom_panels = self.workspace.panels_in_zone(DockZone::Bottom);
        if !bottom_panels.is_empty() {
            let active_bottom = if bottom_panels.contains(&self.workspace.active_bottom_tab) {
                self.workspace.active_bottom_tab
            } else {
                bottom_panels[0]
            };
            self.workspace.active_bottom_tab = active_bottom;
            let collapsed = self
                .workspace
                .panels
                .get(&active_bottom)
                .is_some_and(|p| p.collapsed);
            let height = if collapsed {
                42.0
            } else {
                self.workspace.bottom_panel_height
            };
            let resp = egui::TopBottomPanel::bottom("cut_bottom_dock")
                .resizable(!collapsed)
                .default_height(height)
                .min_height(if collapsed { 38.0 } else { 140.0 })
                .frame(root_canvas_frame())
                .show_separator_line(false)
                .show(ctx, |ui| {
                    floating_panel_frame().show(ui, |ui| {
                        self.render_dock_header(
                            ui,
                            &bottom_panels,
                            active_bottom,
                            DockZone::Bottom,
                        );
                        if !collapsed {
                            ui.add_space(4.0);
                            self.render_panel_body(ui, active_bottom, &timeline, tex_id);
                        }
                    });
                });
            if !collapsed {
                self.workspace.bottom_panel_height = resp.response.rect.height().max(140.0);
            }
        }

        // Central Program Preview / Source Monitor floating panel
        egui::CentralPanel::default()
            .frame(root_canvas_frame())
            .show(ctx, |ui| {
                floating_panel_frame().show(ui, |ui| {
                    let center_panels = self.workspace.panels_in_zone(DockZone::CenterTop);
                    if !center_panels.is_empty() {
                        let active_center =
                            if center_panels.contains(&self.workspace.active_center_tab) {
                                self.workspace.active_center_tab
                            } else {
                                center_panels[0]
                            };
                        self.workspace.active_center_tab = active_center;
                        self.render_dock_header(
                            ui,
                            &center_panels,
                            active_center,
                            DockZone::CenterTop,
                        );
                        ui.add_space(GUTTER_F32 * 0.5);
                        self.render_panel_body(ui, active_center, &timeline, tex_id);
                    }
                });
            });

        // Detached floating / multi-monitor panels
        let detached = self.workspace.detached_panels();
        for panel_id in detached {
            let spec = self
                .workspace
                .panels
                .get(&panel_id)
                .map(|p| p.detached.clone())
                .unwrap_or_default();
            egui::Window::new(format!("{} [Mon {}]", panel_id.title(), spec.monitor_index))
                .default_pos([spec.pos_x, spec.pos_y])
                .default_size([spec.width, spec.height])
                .frame(floating_panel_frame())
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.small_button("Dock").clicked() {
                            self.workspace.dock_panel(panel_id, DockZone::Right);
                        }
                    });
                    ui.separator();
                    self.render_panel_body(ui, panel_id, &timeline, tex_id);
                });
        }

        // Ctrl+K Command Palette modal
        if self.palette.open {
            self.render_command_palette_modal(ctx);
        }
    }

    fn render_dock_header(
        &mut self,
        ui: &mut Ui,
        panels: &[PanelId],
        active: PanelId,
        zone: DockZone,
    ) {
        ui.horizontal(|ui| {
            for &pid in panels {
                if tab_button(ui, pid.title(), pid == active).clicked() {
                    match zone {
                        DockZone::Left => self.workspace.active_left_tab = pid,
                        DockZone::CenterTop => self.workspace.active_center_tab = pid,
                        DockZone::Right => self.workspace.active_right_tab = pid,
                        DockZone::Bottom => self.workspace.active_bottom_tab = pid,
                        DockZone::Detached => {}
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Pop").clicked() {
                    self.workspace.detach_panel(active, 0, true);
                }
                if zone != DockZone::CenterTop && ui.small_button("_").clicked() {
                    self.workspace.toggle_collapse(active);
                }
            });
        });
    }

    fn render_panel_body(
        &mut self,
        ui: &mut Ui,
        panel: PanelId,
        timeline: &Timeline,
        tex_id: Option<TextureId>,
    ) {
        let playhead = self.timeline_view.playhead_frame;
        let selected = self
            .timeline_view
            .primary_selected_clip()
            .map(ToOwned::to_owned);
        match panel {
            PanelId::MediaBin => {
                self.panels
                    .show_media_bin(ui, timeline, &self.session, playhead);
            }
            PanelId::SourceMonitor => {
                self.panels
                    .show_source_monitor(ui, timeline, &self.session, playhead);
            }
            PanelId::ProgramPreview => {
                self.preview.show(
                    ui,
                    timeline,
                    &self.session,
                    playhead,
                    selected.as_deref(),
                    tex_id,
                );
            }
            PanelId::Timeline => {
                self.timeline_view
                    .show(ui, timeline, &self.session, &mut self.workspace);
            }
            PanelId::Inspector => {
                self.panels
                    .show_inspector(ui, timeline, &self.session, selected.as_deref());
            }
            PanelId::KeyframeGraph => {
                self.panels.show_keyframe_graph(
                    ui,
                    timeline,
                    &self.session,
                    playhead,
                    selected.as_deref(),
                );
            }
            PanelId::ColorScopes => {
                let fb = self.preview.last_rendered_frame.as_ref();
                self.panels
                    .show_color_scopes(ui, timeline, &self.session, selected.as_deref(), fb);
            }
            PanelId::EffectsBrowser => {
                self.panels
                    .show_effects_browser(ui, &self.session, selected.as_deref());
            }
            PanelId::Captions => {
                self.panels
                    .show_captions_panel(ui, timeline, &self.session, playhead);
            }
            PanelId::ExportQueue => {
                self.panels.show_export_queue(ui, timeline);
            }
            PanelId::HistorySnapshots => {
                self.panels.show_history_snapshots(
                    ui,
                    timeline,
                    &self.session,
                    self.autosave.as_mut(),
                );
            }
        }
    }

    fn render_command_palette_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.palette.open;
        egui::Window::new("Command Palette (Ctrl+K)")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size(Vec2::new(520.0, 380.0))
            .frame(floating_panel_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Search:").color(TEXT_DIM));
                    ui.text_edit_singleline(&mut self.palette.query);
                });
                ui.add_space(4.0);

                let matches: Vec<(String, String, &'static str, String)> = self
                    .palette
                    .filtered_entries()
                    .into_iter()
                    .take(18)
                    .map(|e| {
                        (
                            e.command_name.clone(),
                            e.display_title.clone(),
                            e.category.label(),
                            e.default_args_template.clone(),
                        )
                    })
                    .collect();

                if self.palette.selected_index >= matches.len() {
                    self.palette.selected_index = 0;
                }

                egui::ScrollArea::vertical()
                    .max_height(180.0)
                    .show(ui, |ui| {
                        for (idx, (cmd_name, title, cat, tmpl)) in matches.iter().enumerate() {
                            let selected = idx == self.palette.selected_index;
                            let row_frame = egui::Frame::new()
                                .fill(if selected { RAISED } else { PANEL })
                                .stroke(Stroke::new(1.0_f32, if selected { ACCENT } else { LINE }))
                                .corner_radius(CornerRadius::same(6));
                            row_frame.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if ui
                                        .selectable_label(selected, format!("{title} ({cmd_name})"))
                                        .clicked()
                                    {
                                        self.palette.selected_index = idx;
                                        self.palette.args_json = tmpl.clone();
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(egui::RichText::new(*cat).color(TEXT_DIM));
                                        },
                                    );
                                });
                            });
                        }
                    });

                ui.separator();
                ui.label(egui::RichText::new("Arguments JSON:").color(TEXT_DIM));
                ui.text_edit_singleline(&mut self.palette.args_json);
                ui.horizontal(|ui| {
                    if let Some((cmd_name, _, _, tmpl)) = matches.get(self.palette.selected_index) {
                        if ui.button("Run Command").clicked() {
                            let raw = if self.palette.args_json.trim().is_empty() {
                                tmpl.as_str()
                            } else {
                                self.palette.args_json.as_str()
                            };
                            let val: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
                            let _ = self.palette.dispatch_command(&self.session, cmd_name, val);
                        }
                    }
                    if let Some(ref status) = self.palette.last_status {
                        ui.label(egui::RichText::new(status).color(TEXT_DIM));
                    }
                });
            });
        self.palette.open = open;
    }
}

#[cfg(feature = "native-window")]
impl eframe::App for CutEditorApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.render_ui_with_wgpu(ctx, frame.wgpu_render_state());
        if self.timeline_view.is_playing {
            self.timeline_view.playhead_frame = self.timeline_view.playhead_frame.saturating_add(1);
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self) {
        self.shutdown_cleanly();
    }
}

/// Launches the native desktop Pro GUI window powered by `eframe` + `wgpu` zero-copy preview.
#[cfg(feature = "native-window")]
pub fn launch_native_editor(
    session: SharedProjectSession,
    autosave_dir: Option<PathBuf>,
    keymap: KeymapPreset,
    workspace: WorkspacePreset,
) -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("CUT — Native Video Editor")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "CUT — Native Video Editor",
        options,
        Box::new(move |cc| {
            apply_cut_theme(&cc.egui_ctx);
            let mut app = CutEditorApp::new(session, autosave_dir);
            app.set_keymap_preset(keymap);
            app.set_workspace_preset(workspace);
            Ok(Box::new(app))
        }),
    )
}
