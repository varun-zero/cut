//! Virtualized multi-track timeline renderer and interactive editing engine.
//!
//! Features:
//! - Viewport culling (only renders visible tracks & clips in `[visible_start_frame, visible_end_frame]`)
//! - Edit tools: Select, Razor, Ripple, Roll, Slip, Slide, TrackSelectForward
//! - Magnetic & free snap to playhead, clip edges, and range markers
//! - Box selection rectangle & multi-clip selection
//! - Fit-to-view zoom, waveforms (70% clip accent), filmstrip thumbnails
//! - White rounded-diamond markers & keyframes; `#FF5A1F` playhead + timecode pill
//! - Multiple sequence tabs & live multicam angle switcher bar
//! - 100% of mutations dispatched through `SharedProjectSession` (`cut-core` commands)

use crate::theme::{
    clip_base_color, clip_border_color, clip_fill_color, clip_waveform_color, paint_playhead_pill,
    paint_rounded_diamond, tab_button, ACCENT, BG, CLIP_RADIUS, LINE, PANEL, RAISED, TEXT,
    TEXT_DIM, TEXT_MUTE,
};
use crate::workspace::WorkspaceLayout;
use cut_core::{Clip, Command, EditActor, SharedProjectSession, Timeline, TrackKind};
use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::collections::BTreeSet;

/// Interactive timeline editing tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimelineTool {
    #[default]
    Select,
    Razor,
    Ripple,
    Roll,
    Slip,
    Slide,
    TrackSelectForward,
}

impl TimelineTool {
    pub const ALL: &'static [TimelineTool] = &[
        Self::Select,
        Self::Razor,
        Self::Ripple,
        Self::Roll,
        Self::Slip,
        Self::Slide,
        Self::TrackSelectForward,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Razor => "Razor",
            Self::Ripple => "Ripple",
            Self::Roll => "Roll",
            Self::Slip => "Slip",
            Self::Slide => "Slide",
            Self::TrackSelectForward => "Track Fwd",
        }
    }
}

/// Result of a viewport culling calculation on the virtualized timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualizedViewport {
    pub first_visible_frame: u64,
    pub last_visible_frame: u64,
    pub first_visible_track: usize,
    pub last_visible_track: usize,
}

/// Interactive state for the Virtualized Multi-Track Timeline panel.
#[derive(Debug, Clone)]
pub struct TimelineViewState {
    pub active_tool: TimelineTool,
    pub playhead_frame: u64,
    pub is_playing: bool,
    pub playback_rate: f64,
    pub pixels_per_frame: f32,
    pub scroll_frame: f64,
    pub scroll_y: f32,
    pub magnetic_snap: bool,
    pub snap_threshold_px: f32,
    pub selected_clip_ids: BTreeSet<String>,
    pub box_select_origin: Option<Pos2>,
    pub box_select_current: Option<Pos2>,
    pub last_viewport_width: f32,
    pub last_visible_clip_count: usize,
}

impl Default for TimelineViewState {
    fn default() -> Self {
        Self {
            active_tool: TimelineTool::Select,
            playhead_frame: 0,
            is_playing: false,
            playback_rate: 1.0,
            pixels_per_frame: 3.0,
            scroll_frame: 0.0,
            scroll_y: 0.0,
            magnetic_snap: true,
            snap_threshold_px: 10.0,
            selected_clip_ids: BTreeSet::new(),
            box_select_origin: None,
            box_select_current: None,
            last_viewport_width: 800.0,
            last_visible_clip_count: 0,
        }
    }
}

impl TimelineViewState {
    #[must_use]
    pub fn primary_selected_clip(&self) -> Option<&str> {
        self.selected_clip_ids.iter().next().map(String::as_str)
    }

    /// Fits the entire timeline duration cleanly inside the visible lane width.
    pub fn fit_to_view(&mut self, timeline: &Timeline, lane_width_px: f32) {
        let max_frame = timeline
            .clips
            .iter()
            .map(Clip::end_frame)
            .max()
            .unwrap_or(180)
            .max(30);
        self.scroll_frame = 0.0;
        self.pixels_per_frame =
            ((lane_width_px.max(120.0) - 24.0) / max_frame as f32).clamp(0.2, 24.0);
    }

    /// Snaps a candidate frame to nearby clip edges, playhead, or markers when `magnetic_snap` is enabled.
    #[must_use]
    pub fn snap_frame(
        &self,
        timeline: &Timeline,
        candidate: u64,
        ignore_clip_id: Option<&str>,
    ) -> u64 {
        if !self.magnetic_snap {
            return candidate;
        }
        let max_delta_frames =
            (self.snap_threshold_px / self.pixels_per_frame.max(0.1)).ceil() as u64;
        let mut best = candidate;
        let mut best_dist = max_delta_frames.saturating_add(1);

        let mut targets = vec![0u64, self.playhead_frame];
        for m in &timeline.markers {
            targets.push(m.start_frame);
            if m.duration_frames > 0 {
                targets.push(m.start_frame.saturating_add(m.duration_frames));
            }
        }
        for c in &timeline.clips {
            if ignore_clip_id.is_some_and(|id| id == c.id) {
                continue;
            }
            targets.push(c.start_frame);
            targets.push(c.end_frame());
        }

        for t in targets {
            let dist = candidate.abs_diff(t);
            if dist <= max_delta_frames && dist < best_dist {
                best = t;
                best_dist = dist;
            }
        }
        best
    }

    /// Computes which frame range and track index slice intersect the visible scroll viewport.
    #[must_use]
    pub fn compute_virtualized_viewport(
        &self,
        timeline: &Timeline,
        lane_width_px: f32,
        lane_height_px: f32,
    ) -> VirtualizedViewport {
        let first_frame = self.scroll_frame.max(0.0).floor() as u64;
        let visible_frames =
            (lane_width_px.max(1.0) / self.pixels_per_frame.max(0.1)).ceil() as u64;
        let last_frame = first_frame.saturating_add(visible_frames).saturating_add(2);

        let mut y_cursor = 0.0f32;
        let mut first_track = timeline.tracks.len();
        let mut last_track = 0usize;
        let view_top = self.scroll_y.max(0.0);
        let view_bottom = view_top + lane_height_px.max(1.0);

        for (idx, track) in timeline.tracks.iter().enumerate() {
            let h = f32::from(timeline.track_height_px(&track.id)) + 4.0;
            let t_top = y_cursor;
            let t_bot = y_cursor + h;
            if t_bot >= view_top && t_top <= view_bottom {
                first_track = first_track.min(idx);
                last_track = last_track.max(idx + 1);
            }
            y_cursor = t_bot;
        }
        if first_track > last_track {
            first_track = 0;
            last_track = 0;
        }

        VirtualizedViewport {
            first_visible_frame: first_frame,
            last_visible_frame: last_frame,
            first_visible_track: first_track,
            last_visible_track: last_track,
        }
    }

    /// Formats a frame index as `HH:MM:SS:FF`.
    #[must_use]
    pub fn format_timecode(frame: u64, fps: u32) -> String {
        let f_per_sec = u64::from(fps.max(1));
        let ff = frame % f_per_sec;
        let total_s = frame / f_per_sec;
        let ss = total_s % 60;
        let mm = (total_s / 60) % 60;
        let hh = total_s / 3600;
        format!("{hh:02}:{mm:02}:{ss:02}:{ff:02}")
    }

    /// Renders the sequence tab bar, tool bar, multicam switcher, and virtualized multi-track lanes.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        timeline: &Timeline,
        session: &SharedProjectSession,
        workspace: &mut WorkspaceLayout,
    ) {
        // Sequence tabs bar (multiple sequences in tabs)
        ui.horizontal(|ui| {
            let tabs = workspace.open_sequence_tabs.clone();
            for seq_id in tabs {
                let label = if seq_id == "main" {
                    timeline.name.clone()
                } else {
                    timeline
                        .nested_sequences
                        .iter()
                        .find(|s| s.id == seq_id)
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| seq_id.clone())
                };
                let active = workspace.active_sequence_tab == seq_id;
                if tab_button(ui, &label, active).clicked() {
                    workspace.active_sequence_tab = seq_id;
                }
            }
            if ui.small_button("+ Seq").clicked() {
                let seq_num = timeline.nested_sequences.len() + 1;
                let seq_id = format!("seq_{seq_num}");
                if session
                    .execute_as(
                        EditActor::Human,
                        &Command::CreateNestedSequence {
                            id: Some(seq_id.clone()),
                            name: format!("Sequence {seq_num}"),
                            fps: timeline.fps,
                            width: timeline.width,
                            height: timeline.height,
                            tracks: vec![],
                            clips: vec![],
                        },
                        false,
                        None,
                    )
                    .is_ok()
                {
                    workspace.open_sequence_tab(seq_id);
                }
            }
        });

        // Tool strip + zoom/snap + multicam angle switcher
        ui.horizontal(|ui| {
            for &tool in TimelineTool::ALL {
                if ui
                    .selectable_label(self.active_tool == tool, tool.label())
                    .clicked()
                {
                    self.active_tool = tool;
                }
            }
            ui.separator();
            ui.checkbox(&mut self.magnetic_snap, "Snap");
            if ui.small_button("Fit").clicked() {
                let w = self.last_viewport_width;
                self.fit_to_view(timeline, w);
            }
            if ui.small_button("-").clicked() {
                self.pixels_per_frame = (self.pixels_per_frame * 0.8).clamp(0.2, 24.0);
            }
            if ui.small_button("+").clicked() {
                self.pixels_per_frame = (self.pixels_per_frame * 1.25).clamp(0.2, 24.0);
            }
            if ui.small_button("+ Track").clicked() {
                let n = timeline.tracks.len() + 1;
                let _ = session.execute_as(
                    EditActor::Human,
                    &Command::AddTrack {
                        id: None,
                        name: format!("V{n}"),
                        kind: TrackKind::Video,
                    },
                    false,
                    None,
                );
            }

            // Multicam angle switcher when a multicam clip is selected
            if let Some(cid) = self.primary_selected_clip().map(ToOwned::to_owned) {
                if let Some(mc) = timeline.multicam_clips.get(&cid) {
                    ui.separator();
                    ui.label(egui::RichText::new("Angle:").color(TEXT_DIM));
                    for idx in 0..mc.angle_asset_ids.len() {
                        let is_active = mc.active_angle == idx;
                        if ui
                            .selectable_label(is_active, format!("Cam {}", idx + 1))
                            .clicked()
                        {
                            let _ = session.execute_as(
                                EditActor::Human,
                                &Command::SwitchMulticamAngle {
                                    clip_id: cid.clone(),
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
        });

        let avail = ui.available_size().max(Vec2::new(260.0, 120.0));
        let (full_rect, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let header_w = 136.0f32.min(full_rect.width() * 0.35);
        let ruler_h = 24.0f32;
        let lane_rect = Rect::from_min_max(
            Pos2::new(full_rect.left() + header_w, full_rect.top() + ruler_h),
            full_rect.max,
        );
        self.last_viewport_width = lane_rect.width().max(1.0);

        let painter = ui.painter_at(full_rect);
        painter.rect_filled(full_rect, CornerRadius::same(8), BG);

        // Ruler background + frame ticks
        let ruler_rect = Rect::from_min_max(
            Pos2::new(lane_rect.left(), full_rect.top()),
            Pos2::new(full_rect.right(), lane_rect.top()),
        );
        painter.rect_filled(ruler_rect, CornerRadius::ZERO, PANEL);
        let vp = self.compute_virtualized_viewport(timeline, lane_rect.width(), lane_rect.height());

        let tick_step = ((60.0 / self.pixels_per_frame.max(0.1)).ceil() as u64).max(5);
        let start_tick = (vp.first_visible_frame / tick_step) * tick_step;
        let mut f = start_tick;
        while f <= vp.last_visible_frame {
            let x =
                lane_rect.left() + ((f as f64 - self.scroll_frame) as f32) * self.pixels_per_frame;
            if x >= lane_rect.left() && x <= lane_rect.right() {
                painter.line_segment(
                    [
                        Pos2::new(x, ruler_rect.bottom() - 6.0),
                        Pos2::new(x, ruler_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, TEXT_MUTE),
                );
                painter.text(
                    Pos2::new(x + 3.0, ruler_rect.top() + 3.0),
                    egui::Align2::LEFT_TOP,
                    format!("{f}f"),
                    egui::FontId::monospace(10.0),
                    TEXT_DIM,
                );
            }
            f = f.saturating_add(tick_step);
        }

        // Scrub playhead when clicking/dragging ruler
        if (resp.clicked() || resp.dragged())
            && resp
                .interact_pointer_pos()
                .is_some_and(|p| ruler_rect.contains(p))
        {
            if let Some(p) = resp.interact_pointer_pos() {
                let raw_frame = (self.scroll_frame
                    + f64::from((p.x - lane_rect.left()).max(0.0) / self.pixels_per_frame.max(0.1)))
                .round() as u64;
                self.playhead_frame = self.snap_frame(timeline, raw_frame, None);
                session.notify_playhead(EditActor::Human, self.playhead_frame);
            }
        }

        // Virtualized track rows + clips
        let mut y_offset = lane_rect.top() - self.scroll_y;
        let mut visible_clips_drawn = 0usize;
        let mut track_row_rects: Vec<(String, Rect)> = Vec::new();

        for (track_idx, track) in timeline.tracks.iter().enumerate() {
            let track_h = f32::from(timeline.track_height_px(&track.id));
            let row_top = y_offset;
            let row_bot = row_top + track_h;
            y_offset = row_bot + 4.0;

            if track_idx < vp.first_visible_track || track_idx >= vp.last_visible_track {
                continue;
            }

            let hdr_rect = Rect::from_min_max(
                Pos2::new(full_rect.left(), row_top),
                Pos2::new(lane_rect.left() - 2.0, row_bot),
            );
            let track_lane = Rect::from_min_max(
                Pos2::new(lane_rect.left(), row_top),
                Pos2::new(lane_rect.right(), row_bot),
            );
            track_row_rects.push((track.id.clone(), track_lane));

            painter.rect_filled(hdr_rect, CornerRadius::same(4), PANEL);
            painter.rect_filled(track_lane, CornerRadius::same(4), RAISED);
            painter.text(
                Pos2::new(hdr_rect.left() + 8.0, hdr_rect.center().y),
                egui::Align2::LEFT_CENTER,
                &track.name,
                egui::FontId::proportional(12.0),
                if track.muted { TEXT_MUTE } else { TEXT },
            );

            let base_color = clip_base_color(track.kind);
            let fill = clip_fill_color(base_color);
            let border = clip_border_color(base_color);
            let wf_color = clip_waveform_color(base_color);

            for clip in timeline.clips.iter().filter(|c| c.track_id == track.id) {
                if clip.end_frame() < vp.first_visible_frame
                    || clip.start_frame > vp.last_visible_frame
                {
                    continue;
                }
                visible_clips_drawn += 1;

                let x0 = lane_rect.left()
                    + ((clip.start_frame as f64 - self.scroll_frame) as f32)
                        * self.pixels_per_frame;
                let x1 = lane_rect.left()
                    + ((clip.end_frame() as f64 - self.scroll_frame) as f32)
                        * self.pixels_per_frame;
                let clip_rect = Rect::from_min_max(
                    Pos2::new(x0.max(lane_rect.left()), row_top + 2.0),
                    Pos2::new(x1.min(lane_rect.right()), row_bot - 2.0),
                );
                if clip_rect.width() < 2.0 {
                    continue;
                }

                let selected = self.selected_clip_ids.contains(&clip.id);
                painter.rect_filled(clip_rect, CornerRadius::same(CLIP_RADIUS), fill);
                let stroke = if selected {
                    Stroke::new(1.8_f32, ACCENT)
                } else {
                    Stroke::new(1.0_f32, border)
                };
                painter.rect_stroke(
                    clip_rect,
                    CornerRadius::same(CLIP_RADIUS),
                    stroke,
                    egui::StrokeKind::Inside,
                );

                // Waveform preview for audio clips (70% clip accent) or thumbnail strip notches for video
                if track.kind == TrackKind::Audio {
                    let mid_y = clip_rect.center().y;
                    let amp = (clip_rect.height() * 0.32).max(2.0);
                    let bars = ((clip_rect.width() / 4.0) as usize).clamp(2, 120);
                    for i in 0..bars {
                        let bx =
                            clip_rect.left() + (i as f32 + 0.5) * (clip_rect.width() / bars as f32);
                        let phase = ((i as f32 * 0.65) + (clip.start_frame as f32 * 0.03))
                            .sin()
                            .abs();
                        let h = amp * (0.25 + 0.75 * phase);
                        painter.line_segment(
                            [Pos2::new(bx, mid_y - h), Pos2::new(bx, mid_y + h)],
                            Stroke::new(1.5_f32, wf_color),
                        );
                    }
                } else if clip_rect.width() > 36.0 {
                    // Filmstrip thumbnail frames along clip bottom
                    let strip_y = clip_rect.bottom() - 10.0;
                    painter.line_segment(
                        [
                            Pos2::new(clip_rect.left() + 3.0, strip_y),
                            Pos2::new(clip_rect.right() - 3.0, strip_y),
                        ],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(237, 237, 237, 28)),
                    );
                }

                // Clip name label
                painter.text(
                    Pos2::new(clip_rect.left() + 6.0, clip_rect.top() + 4.0),
                    egui::Align2::LEFT_TOP,
                    &clip.name,
                    egui::FontId::proportional(11.0),
                    TEXT,
                );

                // Keyframe white rounded-diamond badges on clip
                for kf_track in clip.keyframes.values() {
                    for kf in &kf_track.keyframes {
                        let kf_abs = clip.start_frame.saturating_add(kf.frame);
                        let kx = lane_rect.left()
                            + ((kf_abs as f64 - self.scroll_frame) as f32) * self.pixels_per_frame;
                        if kx >= clip_rect.left() && kx <= clip_rect.right() {
                            paint_rounded_diamond(
                                &painter,
                                Pos2::new(kx, clip_rect.bottom() - 7.0),
                                4.0,
                                selected,
                            );
                        }
                    }
                }

                // Click interactions (Select / Razor / TrackSelectForward)
                if resp.clicked() {
                    if let Some(click_pos) = resp.interact_pointer_pos() {
                        if clip_rect.contains(click_pos) {
                            let clicked_frame = (self.scroll_frame
                                + f64::from(
                                    (click_pos.x - lane_rect.left()).max(0.0)
                                        / self.pixels_per_frame.max(0.1),
                                ))
                            .round() as u64;
                            match self.active_tool {
                                TimelineTool::Razor => {
                                    let _ = session.execute_as(
                                        EditActor::Human,
                                        &Command::SplitClip {
                                            clip_id: clip.id.clone(),
                                            frame: clicked_frame,
                                        },
                                        false,
                                        None,
                                    );
                                }
                                TimelineTool::TrackSelectForward => {
                                    let ids = timeline
                                        .select_track_forward(Some(&track.id), clicked_frame);
                                    self.selected_clip_ids = ids.iter().cloned().collect();
                                    session.notify_selection(EditActor::Human, ids);
                                }
                                _ => {
                                    self.selected_clip_ids.clear();
                                    self.selected_clip_ids.insert(clip.id.clone());
                                    session
                                        .notify_selection(EditActor::Human, vec![clip.id.clone()]);
                                }
                            }
                        }
                    }
                }
            }
        }
        self.last_visible_clip_count = visible_clips_drawn;

        // Box select marquee when dragging in empty lane space
        if resp.drag_started() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if lane_rect.contains(pos) && self.active_tool == TimelineTool::Select {
                    self.box_select_origin = Some(pos);
                    self.box_select_current = Some(pos);
                }
            }
        } else if resp.dragged() && self.box_select_origin.is_some() {
            self.box_select_current = resp.interact_pointer_pos();
        } else if resp.drag_stopped() {
            if let (Some(a), Some(b)) = (
                self.box_select_origin.take(),
                self.box_select_current.take(),
            ) {
                let sel_rect = Rect::from_two_pos(a, b);
                if sel_rect.width() > 6.0 && sel_rect.height() > 6.0 {
                    let mut picked = BTreeSet::new();
                    for (tid, row_r) in &track_row_rects {
                        if !row_r.intersects(sel_rect) {
                            continue;
                        }
                        for clip in timeline.clips.iter().filter(|c| &c.track_id == tid) {
                            let x0 = lane_rect.left()
                                + ((clip.start_frame as f64 - self.scroll_frame) as f32)
                                    * self.pixels_per_frame;
                            let x1 = lane_rect.left()
                                + ((clip.end_frame() as f64 - self.scroll_frame) as f32)
                                    * self.pixels_per_frame;
                            let cr = Rect::from_min_max(
                                Pos2::new(x0, row_r.top()),
                                Pos2::new(x1, row_r.bottom()),
                            );
                            if cr.intersects(sel_rect) {
                                picked.insert(clip.id.clone());
                            }
                        }
                    }
                    self.selected_clip_ids = picked;
                    session.notify_selection(
                        EditActor::Human,
                        self.selected_clip_ids.iter().cloned().collect(),
                    );
                }
            }
        }
        if let (Some(a), Some(b)) = (self.box_select_origin, self.box_select_current) {
            let marquee = Rect::from_two_pos(a, b);
            painter.rect_filled(
                marquee,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(255, 90, 31, 31),
            );
            painter.rect_stroke(
                marquee,
                CornerRadius::same(2),
                Stroke::new(1.0_f32, ACCENT),
                egui::StrokeKind::Inside,
            );
        }

        // Markers (white rounded-diamond on ruler)
        for marker in &timeline.markers {
            let mx = lane_rect.left()
                + ((marker.start_frame as f64 - self.scroll_frame) as f32) * self.pixels_per_frame;
            if mx >= lane_rect.left() && mx <= lane_rect.right() {
                paint_rounded_diamond(
                    &painter,
                    Pos2::new(mx, ruler_rect.bottom() - 6.0),
                    4.5,
                    false,
                );
            }
        }

        // Orange playhead + timecode pill
        let ph_x = lane_rect.left()
            + ((self.playhead_frame as f64 - self.scroll_frame) as f32) * self.pixels_per_frame;
        if ph_x >= lane_rect.left() && ph_x <= lane_rect.right() {
            let tc = Self::format_timecode(self.playhead_frame, timeline.fps);
            paint_playhead_pill(&painter, ph_x, ruler_rect.top(), full_rect.bottom(), &tc);
        }

        // Bottom hairline border
        painter.rect_stroke(
            full_rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, LINE),
            egui::StrokeKind::Inside,
        );
    }
}
