//! Embeddable `egui` `CutPlayerWidget` adhering strictly to CUT neutral-gray + signal-orange tokens.

use crate::controller::{PlayerController, PlayerError};
use cut_ui::theme::{
    accent_action_button, accent_slider, floating_panel_frame, BG, CONTROL_RADIUS, LINE, TEXT_DIM,
};
use egui::{
    Color32, ColorImage, CornerRadius, Pos2, Rect, RichText, Stroke, TextureHandle, TextureOptions,
    Ui, Vec2,
};

/// Embeddable `egui` composition player widget with transport controls, scrubber, in/out range,
/// loop toggle, playback rate selector, volume/mute control, and live RGBA preview.
pub struct CutPlayerWidget {
    pub controller: PlayerController,
    texture: Option<TextureHandle>,
    pub last_error: Option<String>,
}

impl CutPlayerWidget {
    #[must_use]
    pub fn new(controller: PlayerController) -> Self {
        Self {
            controller,
            texture: None,
            last_error: None,
        }
    }

    /// Renders the embeddable player into an `egui::Ui` region.
    pub fn show(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        let dt = f64::from(ctx.input(|i| i.stable_dt).clamp(0.0, 0.1));
        if self.controller.is_playing() && dt > 0.0 {
            self.controller.step(dt);
        }

        match self.controller.render_current_frame() {
            Ok(snap) => {
                self.last_error = None;
                let img = ColorImage::from_rgba_unmultiplied(
                    [snap.width as usize, snap.height as usize],
                    &snap.rgba,
                );
                match self.texture.as_mut() {
                    Some(tex) => tex.set(img, TextureOptions::LINEAR),
                    None => {
                        self.texture = Some(ctx.load_texture(
                            "cut_player_widget_tex",
                            img,
                            TextureOptions::LINEAR,
                        ));
                    }
                }
            }
            Err(err) => {
                self.last_error = Some(err.to_string());
            }
        }

        floating_panel_frame().show(ui, |ui| {
            let meta = self.controller.meta().clone();
            let avail_w = ui.available_width().max(200.0);
            let aspect = (meta.width as f32 / meta.height.max(1) as f32).clamp(0.25, 4.0);
            let viewport_h = (avail_w / aspect).clamp(120.0, 420.0);

            let (rect, _resp) =
                ui.allocate_exact_size(Vec2::new(avail_w, viewport_h), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, CornerRadius::same(CONTROL_RADIUS), BG);
            if let Some(ref tex) = self.texture {
                let fit = (rect.width() / meta.width.max(1) as f32)
                    .min(rect.height() / meta.height.max(1) as f32);
                let draw_size = Vec2::new(meta.width as f32 * fit, meta.height as f32 * fit);
                let img_rect = Rect::from_center_size(rect.center(), draw_size);
                painter.image(
                    tex.id(),
                    img_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            painter.rect_stroke(
                rect,
                CornerRadius::same(CONTROL_RADIUS),
                Stroke::new(1.0_f32, LINE),
                egui::StrokeKind::Inside,
            );

            if let Some(ref err) = self.last_error {
                ui.label(RichText::new(err).color(TEXT_DIM));
            }

            if self.controller.show_controls() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let play_label = if self.controller.is_playing() {
                        "Pause"
                    } else {
                        "Play"
                    };
                    if accent_action_button(ui, play_label).clicked() {
                        self.controller.toggle_play();
                    }

                    let mut frame_f = self.controller.current_frame() as f64;
                    let min_f = self.controller.in_frame() as f64;
                    let max_f = self
                        .controller
                        .out_frame()
                        .max(self.controller.in_frame() + 1) as f64;
                    if accent_slider(ui, &mut frame_f, min_f, max_f, (avail_w - 340.0).max(80.0))
                        .changed()
                    {
                        self.controller.seek(frame_f.round() as u64);
                    }

                    ui.label(
                        RichText::new(format!(
                            "{}/{}",
                            self.controller.current_frame(),
                            self.controller.out_frame()
                        ))
                        .monospace()
                        .color(TEXT_DIM),
                    );
                });

                ui.horizontal(|ui| {
                    let looping = self.controller.is_looping();
                    if ui.selectable_label(looping, "Loop").clicked() {
                        self.controller.set_looping(!looping);
                    }

                    for rate in [0.5, 1.0, 1.5, 2.0] {
                        let active = (self.controller.playback_rate() - rate).abs() < 0.01;
                        if ui.selectable_label(active, format!("{rate}x")).clicked() {
                            let _ = self.controller.set_playback_rate(rate);
                        }
                    }

                    ui.separator();
                    let muted = self.controller.is_muted();
                    let mute_label = if muted { "Unmute" } else { "Mute" };
                    if ui.button(mute_label).clicked() {
                        self.controller.set_muted(!muted);
                    }
                    let mut vol = f64::from(self.controller.volume());
                    if accent_slider(ui, &mut vol, 0.0, 1.0, 72.0).changed() {
                        self.controller.set_volume(vol as f32);
                    }

                    ui.separator();
                    let max_f = meta.duration_in_frames.saturating_sub(1) as i64;
                    let mut in_f = self.controller.in_frame() as i64;
                    let mut out_f = self.controller.out_frame() as i64;
                    ui.label(RichText::new("In").color(TEXT_DIM));
                    let in_ch = ui
                        .add(egui::DragValue::new(&mut in_f).range(0..=max_f))
                        .changed();
                    ui.label(RichText::new("Out").color(TEXT_DIM));
                    let out_ch = ui
                        .add(egui::DragValue::new(&mut out_f).range(0..=max_f))
                        .changed();
                    if in_ch || out_ch {
                        let i = in_f.max(0) as u64;
                        let o = (out_f.max(0) as u64).max(i);
                        let _ = self.controller.set_in_out_range(i, o);
                    }
                });
            }
        });

        if self.controller.is_playing() {
            ctx.request_repaint();
        }
    }

    /// Convenience helper exposing the controller's render check.
    pub fn ensure_rendered(&mut self) -> Result<u64, PlayerError> {
        let snap = self.controller.render_current_frame()?;
        Ok(snap.hash)
    }
}
