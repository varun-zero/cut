//! Complete Pro GUI panels: Media Bin, Source Monitor, Inspector, Keyframe Curve & Speed Graph
//! Editor, Color Wheels/Curves/HSL/Scopes, Effects & Transitions Browser, Captions Panel,
//! Export Dialog & Render Queue, and History & Snapshots Panel.
//!
//! Every mutating action routes strictly through `SharedProjectSession` (`cut-core` commands).

use crate::autosave::{AutosaveManager, SnapshotSummary};
use crate::theme::{
    accent_action_button, accent_slider, paint_level_meter, paint_rounded_diamond, ACCENT, BG,
    LINE, TEXT, TEXT_DIM,
};
use cut_core::{
    evaluate_keyframes, BlendMode, CaptionCue, ColorGradeSpec, Command, EditActor, HslQualifier,
    InterpolationMode, ProxyStatus, SharedProjectSession, Timeline, ToneMapping,
    TransitionAlignment, TransitionKind,
};
use cut_fx::{
    builtin_effects, builtin_transitions, compute_histogram, compute_rgb_parade,
    compute_vectorscope, compute_waveform,
};
use cut_media::{ExportPreset, VideoExportCodec};
use cut_render::FrameBuffer;
use egui::{CornerRadius, Pos2, Sense, Stroke, Ui, Vec2};
use std::collections::BTreeMap;

/// Active scope mode in the Color & Scopes panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScopeKind {
    #[default]
    Waveform,
    Vectorscope,
    Histogram,
    RgbParade,
}

/// Active graph mode in the Keyframe Curve & Speed Graph Editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyframeGraphMode {
    #[default]
    ValueCurve,
    SpeedGraph,
}

/// Single render queue entry managed by the Export Dialog & Render Queue panel.
#[derive(Debug, Clone)]
pub struct ExportQueueItem {
    pub id: u64,
    pub output_path: String,
    pub codec: VideoExportCodec,
    pub preset_name: String,
    pub progress_0_to_1: f32,
    pub status: String,
    pub cancelled: bool,
}

/// Combined state for all secondary Pro GUI workspace panels.
pub struct PanelStates {
    // Media Bin
    pub media_search: String,
    pub media_bin_filter: String,
    pub media_tag_filter: String,
    pub selected_asset_id: Option<String>,
    pub new_asset_name: String,

    // Source Monitor
    pub source_in_frame: u64,
    pub source_out_frame: u64,
    pub source_playhead: u64,

    // Keyframe Graph Editor
    pub graph_param: String,
    pub graph_mode: KeyframeGraphMode,
    pub graph_interp: InterpolationMode,

    // Color & Scopes
    pub active_scope: ScopeKind,
    pub scope_summary: String,

    // Effects & Transitions Browser
    pub fx_search: String,
    pub fx_tab_transitions: bool,

    // Captions Panel
    pub caption_draft_text: String,
    pub caption_draft_speaker: String,

    // Export Dialog & Render Queue
    pub export_output_path: String,
    pub export_preset: ExportPreset,
    pub export_crf: u8,
    pub export_transparent: bool,
    pub export_chapters: bool,
    pub export_queue: Vec<ExportQueueItem>,
    next_export_id: u64,

    // History & Snapshots
    pub snapshot_label: String,
    pub branch_name: String,
    pub disk_snapshots: Vec<SnapshotSummary>,
}

impl Default for PanelStates {
    fn default() -> Self {
        Self {
            media_search: String::new(),
            media_bin_filter: String::new(),
            media_tag_filter: String::new(),
            selected_asset_id: None,
            new_asset_name: "clip_a".to_string(),
            source_in_frame: 0,
            source_out_frame: 60,
            source_playhead: 0,
            graph_param: "opacity".to_string(),
            graph_mode: KeyframeGraphMode::ValueCurve,
            graph_interp: InterpolationMode::EaseInOut,
            active_scope: ScopeKind::Waveform,
            scope_summary: "Ready".to_string(),
            fx_search: String::new(),
            fx_tab_transitions: false,
            caption_draft_text: String::new(),
            caption_draft_speaker: "Speaker 1".to_string(),
            export_output_path: "out/render.mp4".to_string(),
            export_preset: ExportPreset::Youtube,
            export_crf: 20,
            export_transparent: false,
            export_chapters: true,
            export_queue: Vec::new(),
            next_export_id: 1,
            snapshot_label: "Checkpoint".to_string(),
            branch_name: "alt_cut".to_string(),
            disk_snapshots: Vec::new(),
        }
    }
}

impl PanelStates {
    /// 1. Media Bin panel (search, tags, bins, proxy status, Insert action).
    pub fn show_media_bin(
        &mut self,
        ui: &mut Ui,
        timeline: &Timeline,
        session: &SharedProjectSession,
        playhead_frame: u64,
    ) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Media Bin").color(TEXT).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("+ Asset").clicked() {
                    let id = format!("asset_{}", timeline.assets.len() + 1);
                    let _ = session.execute_as(
                        EditActor::Human,
                        &Command::RegisterAsset {
                            id: id.clone(),
                            path: format!("media/{}.mp4", self.new_asset_name),
                            duration_frames: 300,
                            width: timeline.width,
                            height: timeline.height,
                            fps: timeline.fps,
                        },
                        false,
                        None,
                    );
                    self.selected_asset_id = Some(id);
                }
            });
        });

        ui.horizontal(|ui| {
            ui.label("Search:");
            ui.text_edit_singleline(&mut self.media_search);
        });
        ui.horizontal(|ui| {
            ui.label("Bin:");
            ui.text_edit_singleline(&mut self.media_bin_filter);
            ui.label("Tag:");
            ui.text_edit_singleline(&mut self.media_tag_filter);
        });
        ui.separator();

        let q = self.media_search.trim().to_ascii_lowercase();
        let bf = self.media_bin_filter.trim().to_ascii_lowercase();
        let tf = self.media_tag_filter.trim().to_ascii_lowercase();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for asset in &timeline.assets {
                let meta = timeline.asset_metadata_for(&asset.id);
                if !q.is_empty()
                    && !asset.id.to_ascii_lowercase().contains(&q)
                    && !asset.path.to_ascii_lowercase().contains(&q)
                {
                    continue;
                }
                if !bf.is_empty() && !meta.bin.to_ascii_lowercase().contains(&bf) {
                    continue;
                }
                if !tf.is_empty()
                    && !meta
                        .tags
                        .iter()
                        .any(|t| t.to_ascii_lowercase().contains(&tf))
                {
                    continue;
                }

                let selected = self.selected_asset_id.as_deref() == Some(asset.id.as_str());
                let proxy_badge = match meta.proxy_status {
                    ProxyStatus::None => "ORIG",
                    ProxyStatus::Generating => "PROXY...",
                    ProxyStatus::Ready => "PROXY OK",
                    ProxyStatus::Offline => "OFFLINE",
                };
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(
                            selected,
                            format!(
                                "{} [{}x{} {}f] ({})",
                                asset.id,
                                asset.width,
                                asset.height,
                                asset.duration_frames,
                                proxy_badge
                            ),
                        )
                        .clicked()
                    {
                        self.selected_asset_id = Some(asset.id.clone());
                        self.source_in_frame = 0;
                        self.source_out_frame = asset.duration_frames.clamp(2, 90);
                    }
                    if ui.small_button("Proxy").clicked() {
                        let next_status = match meta.proxy_status {
                            ProxyStatus::Ready => ProxyStatus::None,
                            _ => ProxyStatus::Ready,
                        };
                        let _ = session.execute_as(
                            EditActor::Human,
                            &Command::SetAssetMetadata {
                                asset_id: asset.id.clone(),
                                bin: None,
                                tags: None,
                                proxy_status: Some(next_status),
                            },
                            false,
                            None,
                        );
                    }
                });
            }
        });

        ui.separator();
        if let Some(asset_id) = self.selected_asset_id.clone() {
            if accent_action_button(ui, "Insert").clicked() {
                let target_track = timeline
                    .tracks
                    .iter()
                    .find(|t| t.targeted && !t.locked)
                    .map(|t| t.id.clone())
                    .unwrap_or_else(|| "track_v1".to_string());
                let _ = session.execute_as(
                    EditActor::Human,
                    &Command::InsertEdit {
                        track_id: target_track,
                        asset_id,
                        name: None,
                        source_in_frame: Some(self.source_in_frame),
                        source_out_frame: Some(self.source_out_frame.max(self.source_in_frame + 2)),
                        target_in_frame: playhead_frame,
                        target_out_frame: None,
                    },
                    false,
                    None,
                );
            }
        }
    }

    /// 2. Source Monitor panel (in/out marking, subclip creation, 3-point Insert / Overwrite).
    pub fn show_source_monitor(
        &mut self,
        ui: &mut Ui,
        timeline: &Timeline,
        session: &SharedProjectSession,
        playhead_frame: u64,
    ) {
        ui.label(egui::RichText::new("Source Monitor").color(TEXT).strong());
        let asset = self
            .selected_asset_id
            .as_deref()
            .and_then(|id| timeline.assets.iter().find(|a| a.id == id))
            .or_else(|| timeline.assets.first());

        let Some(asset) = asset else {
            ui.label(
                egui::RichText::new("Select an asset in Media Bin to mark In/Out.").color(TEXT_DIM),
            );
            return;
        };

        let max_f = asset.duration_frames.max(2);
        ui.label(
            egui::RichText::new(format!(
                "{} ({}x{} @ {}fps, {} frames)",
                asset.id, asset.width, asset.height, asset.fps, asset.duration_frames
            ))
            .color(TEXT_DIM),
        );

        let mut sp = self.source_playhead as f64;
        if accent_slider(
            ui,
            &mut sp,
            0.0,
            max_f as f64,
            ui.available_width().min(280.0),
        )
        .changed()
        {
            self.source_playhead = (sp.round() as u64).min(max_f);
        }

        ui.horizontal(|ui| {
            if ui
                .button(format!("Mark In ({}f)", self.source_in_frame))
                .clicked()
            {
                self.source_in_frame = self.source_playhead.min(max_f.saturating_sub(2));
                if self.source_out_frame < self.source_in_frame + 2 {
                    self.source_out_frame = (self.source_in_frame + 2).min(max_f);
                }
            }
            if ui
                .button(format!("Mark Out ({}f)", self.source_out_frame))
                .clicked()
            {
                self.source_out_frame = self
                    .source_playhead
                    .max(self.source_in_frame + 2)
                    .min(max_f);
            }
            if ui.button("Subclip").clicked() {
                let _ = session.execute_as(
                    EditActor::Human,
                    &Command::CreateSubclip {
                        asset_id: asset.id.clone(),
                        name: format!("{}_sub", asset.id),
                        in_frame: self.source_in_frame,
                        out_frame: self.source_out_frame.max(self.source_in_frame + 2),
                    },
                    false,
                    None,
                );
            }
        });

        let target_track = timeline
            .tracks
            .iter()
            .find(|t| t.targeted && !t.locked)
            .map(|t| t.id.clone())
            .unwrap_or_else(|| "track_v1".to_string());

        ui.horizontal(|ui| {
            if accent_action_button(ui, "Insert").clicked() {
                let _ = session.execute_as(
                    EditActor::Human,
                    &Command::InsertEdit {
                        track_id: target_track.clone(),
                        asset_id: asset.id.clone(),
                        name: None,
                        source_in_frame: Some(self.source_in_frame),
                        source_out_frame: Some(self.source_out_frame.max(self.source_in_frame + 2)),
                        target_in_frame: playhead_frame,
                        target_out_frame: None,
                    },
                    false,
                    None,
                );
            }
            if ui.button("Overwrite").clicked() {
                let _ = session.execute_as(
                    EditActor::Human,
                    &Command::OverwriteEdit {
                        track_id: target_track,
                        asset_id: asset.id.clone(),
                        name: None,
                        source_in_frame: Some(self.source_in_frame),
                        source_out_frame: Some(self.source_out_frame.max(self.source_in_frame + 2)),
                        target_in_frame: playhead_frame,
                        target_out_frame: None,
                    },
                    false,
                    None,
                );
            }
        });
    }

    /// 3. Inspector panel covering transform, opacity, blend mode, speed/reverse, audio, effects, masks, and text.
    pub fn show_inspector(
        &mut self,
        ui: &mut Ui,
        timeline: &Timeline,
        session: &SharedProjectSession,
        selected_clip_id: Option<&str>,
    ) {
        ui.label(egui::RichText::new("Inspector").color(TEXT).strong());
        let Some(clip) = selected_clip_id.and_then(|id| timeline.clips.iter().find(|c| c.id == id))
        else {
            ui.label(
                egui::RichText::new("Select a clip on the timeline to inspect.").color(TEXT_DIM),
            );
            return;
        };

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(egui::RichText::new(format!("{} ({})", clip.name, clip.id)).color(TEXT));
            ui.label(
                egui::RichText::new(format!(
                    "Start {}f  |  Dur {}f  |  Track {}",
                    clip.start_frame, clip.duration_frames, clip.track_id
                ))
                .color(TEXT_DIM),
            );
            ui.separator();

            // Transform & Opacity
            let mut tx = clip.transform.position.x;
            let mut ty = clip.transform.position.y;
            let mut sx = clip.transform.scale.x;
            let mut rot = clip.transform.rotation_deg.z;
            let mut opacity = clip.transform.opacity;
            let mut changed_transform = false;

            ui.horizontal(|ui| {
                ui.label("Pos X");
                changed_transform |= accent_slider(ui, &mut tx, -960.0, 960.0, 140.0).changed();
            });
            ui.horizontal(|ui| {
                ui.label("Pos Y");
                changed_transform |= accent_slider(ui, &mut ty, -540.0, 540.0, 140.0).changed();
            });
            ui.horizontal(|ui| {
                ui.label("Scale");
                changed_transform |= accent_slider(ui, &mut sx, 0.1, 4.0, 140.0).changed();
            });
            ui.horizontal(|ui| {
                ui.label("Rot Z");
                changed_transform |= accent_slider(ui, &mut rot, -180.0, 180.0, 140.0).changed();
            });
            ui.horizontal(|ui| {
                ui.label("Opacity");
                changed_transform |= accent_slider(ui, &mut opacity, 0.0, 1.0, 140.0).changed();
            });

            if changed_transform {
                let mut next = clip.transform.clone();
                next.position.x = tx;
                next.position.y = ty;
                next.scale.x = sx;
                next.scale.y = sx;
                next.rotation_deg.z = rot;
                next.opacity = opacity;
                let _ = session.execute_as(
                    EditActor::Human,
                    &Command::SetClipParams {
                        clip_id: clip.id.clone(),
                        reversed: None,
                        freeze_frame: None,
                        transform: Some(next),
                        frame_blending: None,
                        blend_mode: None,
                        motion_blur: None,
                    },
                    false,
                    None,
                );
            }

            // Playback toggles & Blend Mode
            let mut rev = clip.reversed;
            let mut mb = clip.motion_blur;
            ui.horizontal(|ui| {
                if ui.checkbox(&mut rev, "Reverse").changed() {
                    let _ = session.execute_as(
                        EditActor::Human,
                        &Command::SetClipParams {
                            clip_id: clip.id.clone(),
                            reversed: Some(rev),
                            freeze_frame: None,
                            transform: None,
                            frame_blending: None,
                            blend_mode: None,
                            motion_blur: None,
                        },
                        false,
                        None,
                    );
                }
                if ui.checkbox(&mut mb, "Motion Blur").changed() {
                    let _ = session.execute_as(
                        EditActor::Human,
                        &Command::SetClipParams {
                            clip_id: clip.id.clone(),
                            reversed: None,
                            freeze_frame: None,
                            transform: None,
                            frame_blending: None,
                            blend_mode: None,
                            motion_blur: Some(mb),
                        },
                        false,
                        None,
                    );
                }
            });

            ui.horizontal(|ui| {
                ui.label("Blend:");
                for bm in [
                    BlendMode::Normal,
                    BlendMode::Multiply,
                    BlendMode::Screen,
                    BlendMode::Overlay,
                ] {
                    if ui
                        .selectable_label(clip.blend_mode == bm, format!("{bm:?}"))
                        .clicked()
                    {
                        let _ = session.execute_as(
                            EditActor::Human,
                            &Command::SetClipParams {
                                clip_id: clip.id.clone(),
                                reversed: None,
                                freeze_frame: None,
                                transform: None,
                                frame_blending: None,
                                blend_mode: Some(bm),
                                motion_blur: None,
                            },
                            false,
                            None,
                        );
                    }
                }
            });

            ui.separator();
            // Audio Gain & Pan + Orange level meter
            let mut gain_db = clip.audio.gain_db;
            let mut pan = clip.audio.pan;
            let mut audio_changed = false;
            ui.horizontal(|ui| {
                ui.label(format!("Gain ({gain_db:.1} dB)"));
                audio_changed |= accent_slider(ui, &mut gain_db, -48.0, 24.0, 120.0).changed();
            });
            ui.horizontal(|ui| {
                ui.label(format!("Pan ({pan:.2})"));
                audio_changed |= accent_slider(ui, &mut pan, -1.0, 1.0, 120.0).changed();
            });
            if audio_changed {
                let _ = session.execute_as(
                    EditActor::Human,
                    &Command::SetClipAudioParams {
                        clip_id: clip.id.clone(),
                        gain_db: Some(gain_db),
                        pan: Some(pan),
                        speed: None,
                        pitch_semitones: None,
                        pitch_preserve: None,
                    },
                    false,
                    None,
                );
            }
            let (meter_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width().min(220.0), 10.0),
                Sense::hover(),
            );
            let norm_level = (((gain_db + 48.0) / 72.0) as f32).clamp(0.0, 1.0);
            paint_level_meter(ui.painter(), meter_rect, norm_level);

            // Effects stack summary
            ui.separator();
            ui.label(egui::RichText::new(format!("Effects ({})", clip.effects.len())).color(TEXT));
            for fx in &clip.effects {
                let mut enabled = fx.enabled;
                let mut mix = fx.mix;
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut enabled, &fx.effect_id).changed() {
                        let _ = session.execute_as(
                            EditActor::Human,
                            &Command::SetEffectEnabled {
                                clip_id: clip.id.clone(),
                                effect_instance_id: fx.id.clone(),
                                enabled,
                            },
                            false,
                            None,
                        );
                    }
                    if accent_slider(ui, &mut mix, 0.0, 1.0, 80.0).changed() {
                        let _ = session.execute_as(
                            EditActor::Human,
                            &Command::SetEffectMix {
                                clip_id: clip.id.clone(),
                                effect_instance_id: fx.id.clone(),
                                mix,
                            },
                            false,
                            None,
                        );
                    }
                });
            }

            // Masks & Text summary
            if !clip.masks.is_empty() {
                ui.separator();
                ui.label(
                    egui::RichText::new(format!("Masks ({})", clip.masks.len())).color(TEXT_DIM),
                );
            }
            if let Some(ref text) = clip.text {
                ui.separator();
                ui.label(
                    egui::RichText::new(format!("Text font size: {:.1}px", text.font_size))
                        .color(TEXT_DIM),
                );
            }
        });
    }

    /// 4. Keyframe Curve & Speed Graph Editor panel.
    pub fn show_keyframe_graph(
        &mut self,
        ui: &mut Ui,
        timeline: &Timeline,
        session: &SharedProjectSession,
        playhead_frame: u64,
        selected_clip_id: Option<&str>,
    ) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Keyframe Graph").color(TEXT).strong());
            if ui
                .selectable_label(self.graph_mode == KeyframeGraphMode::ValueCurve, "Value")
                .clicked()
            {
                self.graph_mode = KeyframeGraphMode::ValueCurve;
            }
            if ui
                .selectable_label(self.graph_mode == KeyframeGraphMode::SpeedGraph, "Speed")
                .clicked()
            {
                self.graph_mode = KeyframeGraphMode::SpeedGraph;
            }
            ui.separator();
            for p in [
                "opacity",
                "position.x",
                "position.y",
                "scale.x",
                "rotation.z",
            ] {
                if ui.selectable_label(self.graph_param == p, p).clicked() {
                    self.graph_param = p.to_string();
                }
            }
        });

        let Some(clip) = selected_clip_id.and_then(|id| timeline.clips.iter().find(|c| c.id == id))
        else {
            ui.label(egui::RichText::new("Select a clip to edit keyframe curves.").color(TEXT_DIM));
            return;
        };

        ui.horizontal(|ui| {
            if ui.small_button("+ Keyframe at Playhead").clicked() {
                let rel_frame = playhead_frame.saturating_sub(clip.start_frame);
                let _ = session.execute_as(
                    EditActor::Human,
                    &Command::SetKeyframe {
                        clip_id: clip.id.clone(),
                        param: self.graph_param.clone(),
                        frame: rel_frame,
                        value: 1.0,
                        interpolation: Some(self.graph_interp),
                    },
                    false,
                    None,
                );
            }
        });

        let size = ui.available_size().max(Vec2::new(220.0, 96.0));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::same(8), BG);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, LINE),
            egui::StrokeKind::Inside,
        );

        if let Some(track) = clip.keyframes.get(&self.graph_param) {
            if !track.keyframes.is_empty() {
                let dur = clip.duration_frames.max(1) as f64;
                let samples = 64usize;
                let mut prev_pt: Option<Pos2> = None;
                let mut prev_val = 0.0f64;
                for i in 0..=samples {
                    let t = i as f64 / samples as f64;
                    let frame = t * dur;
                    let val = evaluate_keyframes(&track.keyframes, frame).unwrap_or(0.0);
                    let display_y = match self.graph_mode {
                        KeyframeGraphMode::ValueCurve => val.clamp(-2.0, 2.0) * 0.25 + 0.5,
                        KeyframeGraphMode::SpeedGraph => {
                            let dv = if i == 0 {
                                0.0
                            } else {
                                (val - prev_val) * samples as f64 / dur
                            };
                            dv.clamp(-1.0, 1.0) * 0.45 + 0.5
                        }
                    };
                    prev_val = val;
                    let pt = Pos2::new(
                        rect.left() + 8.0 + (rect.width() - 16.0) * t as f32,
                        rect.bottom() - 8.0 - (rect.height() - 16.0) * display_y as f32,
                    );
                    if let Some(p0) = prev_pt {
                        painter.line_segment([p0, pt], Stroke::new(1.8_f32, ACCENT));
                    }
                    prev_pt = Some(pt);
                }
                for kf in &track.keyframes {
                    let tx = (kf.frame as f64 / dur).clamp(0.0, 1.0) as f32;
                    let ty = (kf.value.clamp(-2.0, 2.0) * 0.25 + 0.5) as f32;
                    let center = Pos2::new(
                        rect.left() + 8.0 + (rect.width() - 16.0) * tx,
                        rect.bottom() - 8.0 - (rect.height() - 16.0) * ty,
                    );
                    paint_rounded_diamond(&painter, center, 5.0, true);
                }
            }
        }
    }

    /// 5. Color Wheels / Curves / HSL / Real `cut-fx` Scopes panel.
    pub fn show_color_scopes(
        &mut self,
        ui: &mut Ui,
        timeline: &Timeline,
        session: &SharedProjectSession,
        selected_clip_id: Option<&str>,
        preview_frame: Option<&FrameBuffer>,
    ) {
        ui.label(egui::RichText::new("Color & Scopes").color(TEXT).strong());
        ui.horizontal(|ui| {
            for (kind, name) in [
                (ScopeKind::Waveform, "Waveform"),
                (ScopeKind::Vectorscope, "Vector"),
                (ScopeKind::Histogram, "Histogram"),
                (ScopeKind::RgbParade, "Parade"),
            ] {
                if ui
                    .selectable_label(self.active_scope == kind, name)
                    .clicked()
                {
                    self.active_scope = kind;
                }
            }
        });

        // Compute real `cut-fx` scope metrics from the active preview frame
        if let Some(frame) = preview_frame {
            self.scope_summary = match self.active_scope {
                ScopeKind::Waveform => {
                    let (_, stats) =
                        compute_waveform(&frame.rgba, frame.width, frame.height, 96, 48);
                    format!(
                        "Luma min {:.2} | mean {:.2} | max {:.2}",
                        stats.min_luma, stats.mean_luma, stats.max_luma
                    )
                }
                ScopeKind::Vectorscope => {
                    let (_, stats) =
                        compute_vectorscope(&frame.rgba, frame.width, frame.height, 64);
                    format!(
                        "Cb {:.2} | Cr {:.2} | max chroma {:.2}",
                        stats.mean_cb, stats.mean_cr, stats.max_chroma
                    )
                }
                ScopeKind::Histogram => {
                    let (_, hist) = compute_histogram(&frame.rgba, 96, 48);
                    let peak = hist.luma.iter().copied().max().unwrap_or(0);
                    format!("Histogram 256 bins | luma peak {peak} px")
                }
                ScopeKind::RgbParade => {
                    let (_, stats) =
                        compute_rgb_parade(&frame.rgba, frame.width, frame.height, 96, 48);
                    format!(
                        "R {:.2} | G {:.2} | B {:.2}",
                        stats.mean_r, stats.mean_g, stats.mean_b
                    )
                }
            };
        }
        ui.label(
            egui::RichText::new(&self.scope_summary)
                .color(TEXT_DIM)
                .monospace(),
        );
        ui.separator();

        let Some(clip) = selected_clip_id.and_then(|id| timeline.clips.iter().find(|c| c.id == id))
        else {
            ui.label(
                egui::RichText::new("Select a clip to adjust color wheels & HSL.").color(TEXT_DIM),
            );
            return;
        };

        let mut grade: ColorGradeSpec = clip.color_grade.clone().unwrap_or_default();
        let mut qualifier = grade.qualifier.unwrap_or_default();
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label("Lift");
            changed |= accent_slider(ui, &mut grade.wheels.lift[0], -1.0, 1.0, 130.0).changed();
        });
        ui.horizontal(|ui| {
            ui.label("Gamma");
            changed |= accent_slider(ui, &mut grade.wheels.gamma[0], 0.2, 3.0, 130.0).changed();
        });
        ui.horizontal(|ui| {
            ui.label("Gain");
            changed |= accent_slider(ui, &mut grade.wheels.gain[0], 0.0, 3.0, 130.0).changed();
        });
        ui.horizontal(|ui| {
            ui.label("Offset");
            changed |= accent_slider(ui, &mut grade.wheels.offset[0], -1.0, 1.0, 130.0).changed();
        });
        ui.horizontal(|ui| {
            ui.label("Tone:");
            for tm in [
                ToneMapping::None,
                ToneMapping::Reinhard,
                ToneMapping::AcesFit,
                ToneMapping::Hable,
            ] {
                if ui
                    .selectable_label(grade.tone_mapping == tm, format!("{tm:?}"))
                    .clicked()
                {
                    grade.tone_mapping = tm;
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.checkbox(&mut qualifier.enabled, "HSL Key").changed() {
                changed = true;
            }
            ui.label("Sat");
            if accent_slider(ui, &mut qualifier.sat_scale, 0.0, 2.5, 96.0).changed() {
                qualifier.enabled = true;
                changed = true;
            }
        });
        if changed {
            grade.wheels.lift = [grade.wheels.lift[0]; 3];
            grade.wheels.gamma = [grade.wheels.gamma[0]; 3];
            grade.wheels.gain = [grade.wheels.gain[0]; 3];
            grade.wheels.offset = [grade.wheels.offset[0]; 3];
            grade.qualifier = if qualifier.enabled || qualifier != HslQualifier::default() {
                Some(qualifier)
            } else {
                None
            };
            let _ = session.execute_as(
                EditActor::Human,
                &Command::SetColorGrade {
                    clip_id: clip.id.clone(),
                    color_grade: Some(grade),
                },
                false,
                None,
            );
        }
    }

    /// 6. Effects & Transitions Browser panel backed by `cut-fx` built-in catalogs.
    pub fn show_effects_browser(
        &mut self,
        ui: &mut Ui,
        session: &SharedProjectSession,
        selected_clip_id: Option<&str>,
    ) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Effects & Transitions")
                    .color(TEXT)
                    .strong(),
            );
            if ui
                .selectable_label(!self.fx_tab_transitions, "Effects")
                .clicked()
            {
                self.fx_tab_transitions = false;
            }
            if ui
                .selectable_label(self.fx_tab_transitions, "Transitions")
                .clicked()
            {
                self.fx_tab_transitions = true;
            }
        });
        ui.text_edit_singleline(&mut self.fx_search);
        let q = self.fx_search.trim().to_ascii_lowercase();

        egui::ScrollArea::vertical().show(ui, |ui| {
            if !self.fx_tab_transitions {
                for (manifest, _wgsl) in builtin_effects() {
                    if !q.is_empty() && !manifest.name.to_ascii_lowercase().contains(&q) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        ui.label(&manifest.name);
                        if ui.small_button("Apply").clicked() {
                            if let Some(cid) = selected_clip_id {
                                let _ = session.execute_as(
                                    EditActor::Human,
                                    &Command::ApplyEffect {
                                        clip_id: cid.to_string(),
                                        effect_id: manifest.id.clone(),
                                        instance_id: None,
                                        params: BTreeMap::new(),
                                        mix: Some(1.0),
                                        enabled: Some(true),
                                    },
                                    false,
                                    None,
                                );
                            }
                        }
                    });
                }
            } else {
                for (manifest, _wgsl) in builtin_transitions() {
                    if !q.is_empty() && !manifest.name.to_ascii_lowercase().contains(&q) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        ui.label(&manifest.name);
                        if ui.small_button("In").clicked() {
                            if let Some(cid) = selected_clip_id {
                                let _ = session.execute_as(
                                    EditActor::Human,
                                    &Command::ConfigureTransition {
                                        clip_id: cid.to_string(),
                                        edge: "in".to_string(),
                                        kind: TransitionKind::Dissolve,
                                        duration_frames: 15,
                                        alignment: Some(TransitionAlignment::Center),
                                        angle_deg: Some(0.0),
                                        color: Some([0.0, 0.0, 0.0, 1.0]),
                                        shape: Some(cut_core::ShapeRevealKind::Circle),
                                        custom_id: None,
                                        params: Some(BTreeMap::new()),
                                    },
                                    false,
                                    None,
                                );
                            }
                        }
                    });
                }
            }
        });
    }

    /// 7. Captions Panel editing `Timeline.captions` through `Command::SetCaptionCues`.
    pub fn show_captions_panel(
        &mut self,
        ui: &mut Ui,
        timeline: &Timeline,
        session: &SharedProjectSession,
        playhead_frame: u64,
    ) {
        ui.label(egui::RichText::new("Captions").color(TEXT).strong());
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.caption_draft_text);
            if ui.small_button("+ Cue").clicked() && !self.caption_draft_text.trim().is_empty() {
                let mut next = timeline.captions.clone();
                next.push(CaptionCue {
                    id: format!("cap_{}", next.len() + 1),
                    start_frame: playhead_frame,
                    end_frame: playhead_frame.saturating_add(timeline.fps.max(15) as u64),
                    text: self.caption_draft_text.trim().to_string(),
                    speaker: Some(self.caption_draft_speaker.clone()),
                });
                if session
                    .execute_as(
                        EditActor::Human,
                        &Command::SetCaptionCues {
                            track_id: None,
                            cues: next,
                        },
                        false,
                        None,
                    )
                    .is_ok()
                {
                    self.caption_draft_text.clear();
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for cue in &timeline.captions {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("[{}-{}f]", cue.start_frame, cue.end_frame))
                            .monospace()
                            .color(TEXT_DIM),
                    );
                    ui.label(&cue.text);
                });
            }
        });
    }

    /// 8. Export Dialog & Render Queue panel with orange Export primary action.
    pub fn show_export_queue(&mut self, ui: &mut Ui, timeline: &Timeline) {
        ui.label(
            egui::RichText::new("Export & Render Queue")
                .color(TEXT)
                .strong(),
        );
        ui.horizontal(|ui| {
            ui.label("Output:");
            ui.text_edit_singleline(&mut self.export_output_path);
        });
        ui.horizontal(|ui| {
            for (preset, name) in [
                (ExportPreset::Youtube, "YouTube"),
                (ExportPreset::ShortsReelsTikTok, "Shorts"),
                (ExportPreset::FourK, "4K"),
                (ExportPreset::ProResMaster, "ProRes"),
                (ExportPreset::WebAlpha, "Alpha"),
            ] {
                if ui
                    .selectable_label(self.export_preset == preset, name)
                    .clicked()
                {
                    self.export_preset = preset;
                }
            }
        });
        ui.checkbox(&mut self.export_transparent, "Transparent Alpha");
        ui.checkbox(&mut self.export_chapters, "Chapters from Markers");

        if accent_action_button(ui, "Export").clicked() {
            let id = self.next_export_id;
            self.next_export_id += 1;
            let codec = match self.export_preset {
                ExportPreset::ProResMaster => VideoExportCodec::ProRes422,
                ExportPreset::WebAlpha => VideoExportCodec::Vp9,
                _ => VideoExportCodec::H264,
            };
            self.export_queue.push(ExportQueueItem {
                id,
                output_path: self.export_output_path.clone(),
                codec,
                preset_name: format!(
                    "{:?} ({}x{})",
                    self.export_preset, timeline.width, timeline.height
                ),
                progress_0_to_1: 0.0,
                status: "Queued".to_string(),
                cancelled: false,
            });
        }

        ui.separator();
        for item in &mut self.export_queue {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "#{} {} [{}]",
                    item.id, item.output_path, item.status
                ));
                if !item.cancelled && ui.small_button("Cancel").clicked() {
                    item.cancelled = true;
                    item.status = "Cancelled".to_string();
                }
            });
            let (bar_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width().min(240.0), 8.0),
                Sense::hover(),
            );
            paint_level_meter(ui.painter(), bar_rect, item.progress_0_to_1);
        }
    }

    /// 9. History & Snapshots Panel (Undo/Redo, Checkpoints, Branches, and Crash-Safe Disk Snapshots).
    pub fn show_history_snapshots(
        &mut self,
        ui: &mut Ui,
        timeline: &Timeline,
        session: &SharedProjectSession,
        autosave: Option<&mut AutosaveManager>,
    ) {
        ui.label(
            egui::RichText::new("History & Snapshots")
                .color(TEXT)
                .strong(),
        );
        ui.horizontal(|ui| {
            if ui.button("Undo").clicked() {
                let _ = session.undo_as(EditActor::Human);
            }
            if ui.button("Redo").clicked() {
                let _ = session.redo_as(EditActor::Human);
            }
        });
        ui.separator();

        // In-memory CommandBus checkpoints
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.snapshot_label);
            if ui.small_button("+ Checkpoint").clicked() {
                let _ = session.create_checkpoint(self.snapshot_label.clone());
            }
        });
        for cp in session.list_checkpoints() {
            ui.horizontal(|ui| {
                ui.label(format!("{} ({} clips)", cp.label, cp.clip_count));
                if ui.small_button("Restore").clicked() {
                    let _ = session.restore_checkpoint_as(EditActor::Human, &cp.id);
                }
            });
        }

        // Branches
        ui.separator();
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.branch_name);
            if ui.small_button("+ Branch").clicked() {
                let _ = session.create_branch(self.branch_name.clone(), None);
            }
        });
        for br in session.list_branches() {
            ui.horizontal(|ui| {
                let marker = if br.active { "*" } else { " " };
                ui.label(format!("{marker} {} ({} clips)", br.name, br.clip_count));
                if !br.active && ui.small_button("Switch").clicked() {
                    let _ = session.switch_branch_as(EditActor::Human, &br.name);
                }
            });
        }

        // Crash-safe disk snapshots
        if let Some(mgr) = autosave {
            ui.separator();
            if ui.small_button("Save Disk Snapshot").clicked() {
                let rev = session.events().timeline_revision();
                if mgr
                    .save_snapshot(timeline, rev, &self.snapshot_label)
                    .is_ok()
                {
                    if let Ok(list) = mgr.list_snapshots() {
                        self.disk_snapshots = list;
                    }
                }
            }
            for snap in self.disk_snapshots.clone() {
                ui.horizontal(|ui| {
                    ui.label(format!("{} (rev {})", snap.label, snap.revision));
                    if ui.small_button("Load").clicked() {
                        if let Ok(restored) = mgr.restore_snapshot(&snap.id) {
                            session.replace_timeline(
                                restored,
                                EditActor::Human,
                                format!("Restored snapshot '{}'", snap.id),
                            );
                        }
                    }
                });
            }
        }
    }
}
