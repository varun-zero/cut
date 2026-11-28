//! Editor Starter: turnkey embeddable timeline + preview editor built on `cut-core` commands
//! and `cut-ui` components.
//!
//! Every user action (add clip, split, ripple delete, undo/redo, marker add, scrub) dispatches
//! strictly through `SharedProjectSession` (`Command::*`) so embedded instances maintain 1:1
//! undo/redo history and MCP co-editing parity.

use cut_core::{ClipColorLabel, Command, EditActor, SharedProjectSession, Timeline};
use cut_ui::theme::{
    accent_action_button, apply_cut_theme, floating_panel_frame, root_canvas_frame, TEXT, TEXT_DIM,
};
use cut_ui::{PreviewState, TimelineViewState, WorkspaceLayout};
use egui::{RichText, Ui};
use serde::{Deserialize, Serialize};

/// Configuration for the embeddable `EditorStarterWidget`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorStarterConfig {
    pub title: String,
    pub show_toolbar: bool,
    pub show_preview: bool,
    pub show_timeline: bool,
}

impl Default for EditorStarterConfig {
    fn default() -> Self {
        Self {
            title: "CUT Editor Starter".to_string(),
            show_toolbar: true,
            show_preview: true,
            show_timeline: true,
        }
    }
}

/// Turnkey embeddable NLE widget combining Preview + Virtualized Timeline + Core Command Transport.
pub struct EditorStarterWidget {
    pub session: SharedProjectSession,
    pub config: EditorStarterConfig,
    pub preview: PreviewState,
    pub timeline_view: TimelineViewState,
    pub workspace: WorkspaceLayout,
    pub last_status: Option<String>,
}

impl EditorStarterWidget {
    #[must_use]
    pub fn new(session: SharedProjectSession, config: EditorStarterConfig) -> Self {
        Self {
            session,
            config,
            preview: PreviewState::default(),
            timeline_view: TimelineViewState::default(),
            workspace: WorkspaceLayout::default(),
            last_status: None,
        }
    }

    /// Creates a starter editor pre-populated with an empty 1080p 30fps timeline.
    #[must_use]
    pub fn blank(name: &str) -> Self {
        Self::new(
            SharedProjectSession::new(Timeline::new(name, 30, 1920, 1080)),
            EditorStarterConfig::default(),
        )
    }

    /// Executes an atomic `cut-core` command as `EditActor::Human` on the embedded session.
    pub fn dispatch(&mut self, cmd: &Command) -> Result<String, String> {
        match self.session.execute_as(EditActor::Human, cmd, false, None) {
            Ok(outcome) => {
                self.last_status = Some(outcome.summary.clone());
                Ok(outcome.summary)
            }
            Err(err) => {
                let msg = format!("{}: {}", err.code, err.message);
                self.last_status = Some(msg.clone());
                Err(msg)
            }
        }
    }

    /// Splits the currently selected clip at the active playhead frame via `Command::SplitClip`.
    pub fn split_selected_at_playhead(&mut self) -> Result<String, String> {
        let clip_id = self
            .timeline_view
            .primary_selected_clip()
            .map(ToOwned::to_owned)
            .ok_or_else(|| "No clip selected to split.".to_string())?;
        self.dispatch(&Command::SplitClip {
            clip_id,
            frame: self.timeline_view.playhead_frame,
        })
    }

    /// Ripple-deletes the currently selected clip via `Command::DeleteClip { ripple: true }`.
    pub fn ripple_delete_selected(&mut self) -> Result<String, String> {
        let clip_id = self
            .timeline_view
            .primary_selected_clip()
            .map(ToOwned::to_owned)
            .ok_or_else(|| "No clip selected to delete.".to_string())?;
        let res = self.dispatch(&Command::DeleteClip {
            clip_id,
            ripple: true,
        });
        if res.is_ok() {
            self.timeline_view.selected_clip_ids.clear();
        }
        res
    }

    /// Renders the complete embeddable starter editor into an `egui::Ui`.
    pub fn show(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        apply_cut_theme(ctx);
        let timeline = self.session.timeline_snapshot();

        root_canvas_frame().show(ui, |ui| {
            if self.config.show_toolbar {
                floating_panel_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&self.config.title).strong().color(TEXT));
                        ui.separator();
                        let play_lbl = if self.timeline_view.is_playing {
                            "Pause"
                        } else {
                            "Play"
                        };
                        if accent_action_button(ui, play_lbl).clicked() {
                            self.timeline_view.is_playing = !self.timeline_view.is_playing;
                        }
                        if ui.button("Split").clicked() {
                            let _ = self.split_selected_at_playhead();
                        }
                        if ui.button("Ripple Delete").clicked() {
                            let _ = self.ripple_delete_selected();
                        }
                        if ui.button("Marker").clicked() {
                            let _ = self.dispatch(&Command::AddMarker {
                                start_frame: self.timeline_view.playhead_frame,
                                duration_frames: 1,
                                label: format!("M@{}", self.timeline_view.playhead_frame),
                                color: ClipColorLabel::Orange,
                                notes: String::new(),
                            });
                        }
                        if ui.button("Undo").clicked() {
                            let _ = self.session.undo_as(EditActor::Human);
                        }
                        if ui.button("Redo").clicked() {
                            let _ = self.session.redo_as(EditActor::Human);
                        }
                        if let Some(ref st) = self.last_status {
                            ui.separator();
                            ui.label(RichText::new(st).color(TEXT_DIM));
                        }
                    });
                });
                ui.add_space(6.0);
            }

            if self.config.show_preview {
                floating_panel_frame().show(ui, |ui| {
                    let selected_id = self
                        .timeline_view
                        .primary_selected_clip()
                        .map(ToOwned::to_owned);
                    let preview_fb = PreviewState::synthesize_preview_frame(
                        &timeline,
                        self.timeline_view.playhead_frame,
                        self.preview.quality,
                    );
                    let tex_id = self.preview.upload_rgba_fallback(ctx, &preview_fb);
                    self.preview.show(
                        ui,
                        &timeline,
                        &self.session,
                        self.timeline_view.playhead_frame,
                        selected_id.as_deref(),
                        Some(tex_id),
                    );
                });
                ui.add_space(6.0);
            }

            if self.config.show_timeline {
                floating_panel_frame().show(ui, |ui| {
                    self.timeline_view
                        .show(ui, &timeline, &self.session, &mut self.workspace);
                });
            }
        });
    }
}
