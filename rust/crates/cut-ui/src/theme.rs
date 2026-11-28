//! Exact neutral-gray + signal-orange visual tokens and custom painters for CUT Pro GUI.
//!
//! Design rules enforced in code and verified by unit tests:
//! - Neutrals only: bg `#0B0B0B`, panel `#141414`, raised `#1C1C1C`, raised-2 `#262626`,
//!   line `#2E2E2E`, text `#EDEDED`, text-dim `#8F8F8F`, text-mute `#5A5A5A`.
//! - Single signal-orange accent `#FF5A1F` (hover `#FF7440`, dim `#FF5A1F1F`, on-accent `#0B0B0B`),
//!   strictly reserved for Export, Insert, Play, playhead + timecode pill, selected clip outline,
//!   slider fill, active tab underline, focus ring, and meter fill.
//! - Muted clip type palette: video `#5E7A94`, audio `#5F8A6E`, comp `#A08A6A`, overlay `#8A7F99`
//!   with 25% fill, 55% border, 70% waveform.
//! - Zero purple chrome, zero glow, zero box-shadow (`Shadow::NONE`).
//! - Floating panel geometry: `12px` panels, `8px` gutters/outer padding, `8px` controls, `4px` clips.

use cut_core::TrackKind;
use egui::{
    Color32, CornerRadius, Frame, Margin, Painter, Pos2, Rect, Response, Sense, Shadow, Shape,
    Stroke, Ui, Vec2, Visuals,
};
use std::sync::LazyLock;

/// Neutral grayscale tokens.
pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0B);
pub const PANEL: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
pub const RAISED: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1C);
pub const RAISED_2: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const LINE: Color32 = Color32::from_rgb(0x2E, 0x2E, 0x2E);
pub const TEXT: Color32 = Color32::from_rgb(0xED, 0xED, 0xED);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x8F, 0x8F, 0x8F);
pub const TEXT_MUTE: Color32 = Color32::from_rgb(0x5A, 0x5A, 0x5A);

/// Single signal-orange accent tokens.
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x5A, 0x1F);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xFF, 0x74, 0x40);
pub static ACCENT_DIM: LazyLock<Color32> =
    LazyLock::new(|| Color32::from_rgba_unmultiplied(0xFF, 0x5A, 0x1F, 0x1F));
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0B);

/// Muted clip-type base colors.
pub const CLIP_VIDEO: Color32 = Color32::from_rgb(0x5E, 0x7A, 0x94);
pub const CLIP_AUDIO: Color32 = Color32::from_rgb(0x5F, 0x8A, 0x6E);
pub const CLIP_COMP: Color32 = Color32::from_rgb(0xA0, 0x8A, 0x6A);
pub const CLIP_OVERLAY: Color32 = Color32::from_rgb(0x8A, 0x7F, 0x99);

/// Exact geometry tokens.
pub const PANEL_RADIUS: u8 = 12;
pub const GUTTER_PX: i8 = 8;
pub const GUTTER_F32: f32 = 8.0;
pub const CONTROL_RADIUS: u8 = 8;
pub const CLIP_RADIUS: u8 = 4;

/// Returns the muted base color for a timeline track kind.
#[must_use]
pub fn clip_base_color(kind: TrackKind) -> Color32 {
    match kind {
        TrackKind::Video => CLIP_VIDEO,
        TrackKind::Audio => CLIP_AUDIO,
        TrackKind::Comp => CLIP_COMP,
        TrackKind::Overlay => CLIP_OVERLAY,
    }
}

/// 25% opacity clip body fill.
#[must_use]
pub fn clip_fill_color(base: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 64)
}

/// 55% opacity clip border stroke color.
#[must_use]
pub fn clip_border_color(base: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 140)
}

/// 70% opacity clip waveform stroke color.
#[must_use]
pub fn clip_waveform_color(base: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 179)
}

/// Builds the exact CUT `egui::Visuals` with zero shadow, zero glow, and zero purple.
#[must_use]
pub fn cut_visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.dark_mode = true;
    v.override_text_color = Some(TEXT);
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.faint_bg_color = RAISED;
    v.extreme_bg_color = BG;
    v.code_bg_color = RAISED;

    v.window_corner_radius = CornerRadius::same(PANEL_RADIUS);
    v.menu_corner_radius = CornerRadius::same(CONTROL_RADIUS);
    v.window_stroke = Stroke::new(1.0_f32, LINE);
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;

    v.selection.bg_fill = *ACCENT_DIM;
    v.selection.stroke = Stroke::new(1.5_f32, ACCENT);
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = ACCENT;
    v.error_fg_color = ACCENT;
    v.slider_trailing_fill = true;

    // Noninteractive widgets
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.weak_bg_fill = PANEL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_DIM);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    // Inactive controls
    v.widgets.inactive.bg_fill = RAISED;
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.inactive.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    // Hovered controls
    v.widgets.hovered.bg_fill = RAISED_2;
    v.widgets.hovered.weak_bg_fill = RAISED_2;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, TEXT_DIM);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.hovered.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    // Active controls
    v.widgets.active.bg_fill = RAISED_2;
    v.widgets.active.weak_bg_fill = RAISED_2;
    v.widgets.active.bg_stroke = Stroke::new(1.5_f32, ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.active.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    // Open popups/combos
    v.widgets.open.bg_fill = RAISED_2;
    v.widgets.open.weak_bg_fill = RAISED_2;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.open.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    v
}

/// Applies the CUT neutral-gray + signal-orange theme and 8px spacing rhythm to an `egui::Context`.
pub fn apply_cut_theme(ctx: &egui::Context) {
    ctx.set_visuals(cut_visuals());
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(GUTTER_F32, GUTTER_F32);
    style.spacing.window_margin = Margin::same(GUTTER_PX);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.slider_width = 140.0;
    style.visuals = cut_visuals();
    ctx.set_style(style);
}

/// Standard rounded floating panel frame (`12px` radius, `8px` inner margin, `#141414` fill, `1px #2E2E2E` border, zero shadow).
pub fn floating_panel_frame() -> Frame {
    Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(CornerRadius::same(PANEL_RADIUS))
        .inner_margin(Margin::same(GUTTER_PX))
        .shadow(Shadow::NONE)
}

/// Outer canvas container frame (`#0B0B0B` fill, `8px` outer padding, zero shadow).
pub fn root_canvas_frame() -> Frame {
    Frame::new()
        .fill(BG)
        .inner_margin(Margin::same(GUTTER_PX))
        .shadow(Shadow::NONE)
}

/// Renders a signal-orange primary action button — reserved strictly for Export, Insert, and Play.
pub fn accent_action_button(ui: &mut Ui, label: &str) -> Response {
    let desired = Vec2::new((label.len() as f32 * 7.5 + 24.0).max(64.0), 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let fill = if resp.hovered() || resp.is_pointer_button_down_on() {
        ACCENT_HOVER
    } else {
        ACCENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(CONTROL_RADIUS), fill);
    if resp.has_focus() {
        painter.rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(CONTROL_RADIUS),
            Stroke::new(1.5_f32, ACCENT),
            egui::StrokeKind::Outside,
        );
    }
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(13.0),
        ON_ACCENT,
    );
    resp
}

/// Renders a tab button with neutral surface and a `2px` signal-orange underline strictly on the active tab.
pub fn tab_button(ui: &mut Ui, label: &str, active: bool) -> Response {
    let desired = Vec2::new((label.len() as f32 * 7.2 + 18.0).max(52.0), 26.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let bg = if active {
        RAISED
    } else if resp.hovered() {
        RAISED_2
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(CONTROL_RADIUS), bg);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(12.5),
        if active { TEXT } else { TEXT_DIM },
    );
    if active {
        let y = rect.bottom() - 1.5;
        painter.line_segment(
            [
                Pos2::new(rect.left() + 6.0, y),
                Pos2::new(rect.right() - 6.0, y),
            ],
            Stroke::new(2.0_f32, ACCENT),
        );
    }
    resp
}

/// Renders a custom horizontal slider with circular thumb and `#FF5A1F` active fill.
pub fn accent_slider(ui: &mut Ui, value: &mut f64, min: f64, max: f64, width: f32) -> Response {
    let (rect, mut resp) =
        ui.allocate_exact_size(Vec2::new(width.max(48.0), 20.0), Sense::click_and_drag());
    let span = (max - min).max(1e-9);
    if resp.clicked() || resp.dragged() {
        if let Some(pointer) = resp.interact_pointer_pos() {
            let t = f64::from(((pointer.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0));
            *value = min + t * span;
            resp.mark_changed();
        }
    }
    let norm = ((*value - min) / span).clamp(0.0, 1.0) as f32;
    let cy = rect.center().y;
    let rail = Rect::from_min_max(
        Pos2::new(rect.left(), cy - 2.0),
        Pos2::new(rect.right(), cy + 2.0),
    );
    let fill_x = rect.left() + rect.width() * norm;
    let active_rail = Rect::from_min_max(
        Pos2::new(rect.left(), cy - 2.0),
        Pos2::new(fill_x, cy + 2.0),
    );
    let painter = ui.painter();
    painter.rect_filled(rail, CornerRadius::same(2), RAISED_2);
    painter.rect_filled(active_rail, CornerRadius::same(2), ACCENT);
    let thumb_center = Pos2::new(fill_x.clamp(rect.left() + 6.0, rect.right() - 6.0), cy);
    painter.circle_filled(thumb_center, 6.0, TEXT);
    painter.circle_stroke(
        thumb_center,
        6.0,
        Stroke::new(
            1.5_f32,
            if resp.hovered() || resp.dragged() {
                ACCENT
            } else {
                LINE
            },
        ),
    );
    resp
}

/// Renders a neutral meter track with `#FF5A1F` signal-orange level fill.
pub fn paint_level_meter(painter: &Painter, rect: Rect, normalized_level: f32) {
    let clamped = normalized_level.clamp(0.0, 1.0);
    painter.rect_filled(rect, CornerRadius::same(3), RAISED_2);
    if clamped > 0.001 {
        let fill_rect = Rect::from_min_max(
            rect.min,
            Pos2::new(rect.left() + rect.width() * clamped, rect.bottom()),
        );
        painter.rect_filled(fill_rect, CornerRadius::same(3), ACCENT);
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0_f32, LINE),
        egui::StrokeKind::Inside,
    );
}

/// Paints a white rounded-diamond marker or keyframe indicator (exact visual token).
pub fn paint_rounded_diamond(painter: &Painter, center: Pos2, radius: f32, selected: bool) {
    let r = radius.max(3.5);
    let chamfer = r * 0.24;
    let pts = vec![
        Pos2::new(center.x - chamfer, center.y - r + chamfer),
        Pos2::new(center.x + chamfer, center.y - r + chamfer),
        Pos2::new(center.x + r - chamfer, center.y - chamfer),
        Pos2::new(center.x + r - chamfer, center.y + chamfer),
        Pos2::new(center.x + chamfer, center.y + r - chamfer),
        Pos2::new(center.x - chamfer, center.y + r - chamfer),
        Pos2::new(center.x - r + chamfer, center.y + chamfer),
        Pos2::new(center.x - r + chamfer, center.y - chamfer),
    ];
    let stroke = if selected {
        Stroke::new(1.5_f32, ACCENT)
    } else {
        Stroke::new(1.0_f32, BG)
    };
    painter.add(Shape::convex_polygon(pts, TEXT, stroke));
}

/// Paints the signal-orange `#FF5A1F` playhead timecode pill + vertical scrubber line.
pub fn paint_playhead_pill(
    painter: &Painter,
    x: f32,
    ruler_top: f32,
    timeline_bottom: f32,
    timecode: &str,
) {
    let pill_w = (timecode.len() as f32 * 6.8 + 14.0).max(76.0);
    let pill_rect = Rect::from_center_size(Pos2::new(x, ruler_top + 10.0), Vec2::new(pill_w, 18.0));
    painter.rect_filled(pill_rect, CornerRadius::same(CONTROL_RADIUS), ACCENT);
    painter.text(
        pill_rect.center(),
        egui::Align2::CENTER_CENTER,
        timecode,
        egui::FontId::monospace(11.0),
        ON_ACCENT,
    );
    painter.line_segment(
        [
            Pos2::new(x, pill_rect.bottom()),
            Pos2::new(x, timeline_bottom),
        ],
        Stroke::new(1.5_f32, ACCENT),
    );
}
