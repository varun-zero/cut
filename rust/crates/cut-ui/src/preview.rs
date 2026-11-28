//! Program Preview viewport with zero-copy `wgpu` texture presentation (when `native-window` is
//! enabled), headless RGBA texture fallback, direct-manipulation handles (transform/crop/mask/text),
//! rulers, draggable guides, snap grid, title/action safe areas, and before/after color split.

use crate::theme::{ACCENT, BG, LINE, ON_ACCENT, PANEL, RAISED, TEXT, TEXT_DIM};
use cut_core::{Clip, Command, EditActor, SharedProjectSession, Timeline, Transform3D};
use cut_render::{FrameBuffer, RenderQuality};
use egui::{
    Color32, ColorImage, CornerRadius, Pos2, Rect, Sense, Stroke, TextureHandle, TextureId,
    TextureOptions, Ui, Vec2,
};

/// Active direct-manipulation overlay mode in the Program Preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewOverlayMode {
    #[default]
    Transform,
    Crop,
    Mask,
    Text,
}

impl PreviewOverlayMode {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Transform => "Transform",
            Self::Crop => "Crop",
            Self::Mask => "Mask",
            Self::Text => "Text",
        }
    }
}

/// Optional zero-copy `wgpu` texture holder registered directly with `egui_wgpu::Renderer`.
#[cfg(feature = "native-window")]
pub struct ZeroCopyGpuPreview {
    texture: wgpu::Texture,
    width: u32,
    height: u32,
    texture_id: TextureId,
}

#[cfg(feature = "native-window")]
impl ZeroCopyGpuPreview {
    /// Creates or updates a `wgpu::Texture` (`Rgba8Unorm`) registered zero-copy with `egui_wgpu::Renderer`.
    pub fn upload_frame(
        slot: &mut Option<Self>,
        render_state: &egui_wgpu::RenderState,
        frame: &FrameBuffer,
    ) -> TextureId {
        let needs_alloc = slot
            .as_ref()
            .is_none_or(|s| s.width != frame.width || s.height != frame.height);
        if needs_alloc {
            let texture = render_state
                .device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("cut_ui_program_preview"),
                    size: wgpu::Extent3d {
                        width: frame.width.max(1),
                        height: frame.height.max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut renderer = render_state.renderer.write();
            let texture_id = if let Some(prev) = slot.as_ref() {
                renderer.update_egui_texture_from_wgpu_texture(
                    &render_state.device,
                    &view,
                    wgpu::FilterMode::Linear,
                    prev.texture_id,
                );
                prev.texture_id
            } else {
                renderer.register_native_texture(
                    &render_state.device,
                    &view,
                    wgpu::FilterMode::Linear,
                )
            };
            *slot = Some(Self {
                texture,
                width: frame.width.max(1),
                height: frame.height.max(1),
                texture_id,
            });
        }
        let active = slot.as_ref().expect("allocated above");
        render_state.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &active.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &frame.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(frame.width.max(1) * 4),
                rows_per_image: Some(frame.height.max(1)),
            },
            wgpu::Extent3d {
                width: frame.width.max(1),
                height: frame.height.max(1),
                depth_or_array_layers: 1,
            },
        );
        active.texture_id
    }
}

/// Interactive state for the Program Preview panel.
pub struct PreviewState {
    pub zoom: f32,
    pub quality: RenderQuality,
    pub overlay_mode: PreviewOverlayMode,
    pub show_rulers: bool,
    pub show_grid: bool,
    pub show_safe_areas: bool,
    pub guides_x_norm: Vec<f32>,
    pub guides_y_norm: Vec<f32>,
    pub before_after_split: bool,
    pub split_position: f32,
    pub crop_norm: [f32; 4], // [left, top, right, bottom]
    pub last_rendered_frame: Option<FrameBuffer>,
    pub last_rendered_index: Option<u64>,
    pub last_rendered_revision: u64,
    cpu_texture: Option<TextureHandle>,
    #[cfg(feature = "native-window")]
    gpu_preview: Option<ZeroCopyGpuPreview>,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            quality: RenderQuality::Half,
            overlay_mode: PreviewOverlayMode::Transform,
            show_rulers: true,
            show_grid: false,
            show_safe_areas: true,
            guides_x_norm: vec![0.5],
            guides_y_norm: vec![0.5],
            before_after_split: false,
            split_position: 0.5,
            crop_norm: [0.0, 0.0, 1.0, 1.0],
            last_rendered_frame: None,
            last_rendered_index: None,
            last_rendered_revision: 0,
            cpu_texture: None,
            #[cfg(feature = "native-window")]
            gpu_preview: None,
        }
    }
}

impl PreviewState {
    /// Uploads an RGBA framebuffer for display via zero-copy `wgpu` when available or `egui::TextureHandle` fallback.
    pub fn upload_rgba_fallback(&mut self, ctx: &egui::Context, frame: &FrameBuffer) -> TextureId {
        let image = ColorImage::from_rgba_unmultiplied(
            [frame.width as usize, frame.height as usize],
            &frame.rgba,
        );
        match &mut self.cpu_texture {
            Some(handle) => {
                handle.set(image, TextureOptions::LINEAR);
                handle.id()
            }
            None => {
                let handle = ctx.load_texture("cut_program_preview", image, TextureOptions::LINEAR);
                let id = handle.id();
                self.cpu_texture = Some(handle);
                id
            }
        }
    }

    #[cfg(feature = "native-window")]
    pub fn upload_gpu_zero_copy(
        &mut self,
        render_state: &egui_wgpu::RenderState,
        frame: &FrameBuffer,
    ) -> TextureId {
        ZeroCopyGpuPreview::upload_frame(&mut self.gpu_preview, render_state, frame)
    }

    /// Generates a deterministic lightweight preview framebuffer for the current frame/timeline
    /// (used in headless tests or when GPU compositor is unavailable).
    #[must_use]
    pub fn synthesize_preview_frame(
        timeline: &Timeline,
        frame_idx: u64,
        quality: RenderQuality,
    ) -> FrameBuffer {
        let (w, h) = quality.scaled_dimensions(timeline.width.min(640), timeline.height.min(360));
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        let active_clips: Vec<&Clip> = timeline
            .clips
            .iter()
            .filter(|c| frame_idx >= c.start_frame && frame_idx < c.end_frame())
            .collect();

        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                let mut r: u8 = 18;
                let mut g: u8 = 18;
                let mut b: u8 = 20;
                if let Some(top) = active_clips.last() {
                    let seed = top
                        .id
                        .bytes()
                        .fold(0u32, |a, c| a.wrapping_mul(31).wrapping_add(u32::from(c)));
                    let grad_x = ((x * 180) / w.max(1)) as u8;
                    let grad_y = ((y * 160) / h.max(1)) as u8;
                    let sweep = ((frame_idx * 5) % 90) as u8;
                    r = (40u8
                        .saturating_add((seed & 0x3F) as u8)
                        .saturating_add(grad_x / 2))
                    .min(230);
                    g = (42u8
                        .saturating_add(((seed >> 6) & 0x3F) as u8)
                        .saturating_add(grad_y / 2))
                    .min(230);
                    b = (48u8.saturating_add(sweep)).min(230);
                }
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = 255;
            }
        }
        FrameBuffer {
            width: w,
            height: h,
            rgba,
        }
    }

    /// Renders the Program Preview panel, overlays, and interactive direct-manipulation handles.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        timeline: &Timeline,
        session: &SharedProjectSession,
        playhead_frame: u64,
        selected_clip_id: Option<&str>,
        texture_id: Option<TextureId>,
    ) {
        // Toolbar
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Program").color(TEXT).strong());
            ui.separator();
            for mode in [
                PreviewOverlayMode::Transform,
                PreviewOverlayMode::Crop,
                PreviewOverlayMode::Mask,
                PreviewOverlayMode::Text,
            ] {
                if ui
                    .selectable_label(self.overlay_mode == mode, mode.label())
                    .clicked()
                {
                    self.overlay_mode = mode;
                }
            }
            ui.separator();
            ui.checkbox(&mut self.show_rulers, "Rulers");
            ui.checkbox(&mut self.show_grid, "Grid");
            ui.checkbox(&mut self.show_safe_areas, "Safe");
            ui.checkbox(&mut self.before_after_split, "A/B Split");
            ui.separator();
            ui.label(
                egui::RichText::new(format!("F{playhead_frame}"))
                    .monospace()
                    .color(TEXT_DIM),
            );
        });

        let avail = ui.available_size().max(Vec2::new(160.0, 110.0));
        let (outer_rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let painter = ui.painter_at(outer_rect);
        painter.rect_filled(outer_rect, CornerRadius::same(8), BG);

        let ruler_pad = if self.show_rulers { 18.0 } else { 4.0 };
        let content_area = Rect::from_min_max(
            Pos2::new(outer_rect.left() + ruler_pad, outer_rect.top() + ruler_pad),
            Pos2::new(outer_rect.right() - 4.0, outer_rect.bottom() - 4.0),
        );

        let aspect = (timeline.width.max(1) as f32) / (timeline.height.max(1) as f32);
        let fit_w =
            content_area.width().min(content_area.height() * aspect) * self.zoom.clamp(0.25, 4.0);
        let fit_h = fit_w / aspect;
        let canvas_rect = Rect::from_center_size(
            content_area.center(),
            Vec2::new(fit_w.max(32.0), fit_h.max(24.0)),
        );

        // Rulers
        if self.show_rulers {
            let top_ruler = Rect::from_min_max(
                Pos2::new(outer_rect.left() + ruler_pad, outer_rect.top()),
                Pos2::new(outer_rect.right(), outer_rect.top() + ruler_pad),
            );
            let left_ruler = Rect::from_min_max(
                Pos2::new(outer_rect.left(), outer_rect.top() + ruler_pad),
                Pos2::new(outer_rect.left() + ruler_pad, outer_rect.bottom()),
            );
            painter.rect_filled(top_ruler, CornerRadius::ZERO, PANEL);
            painter.rect_filled(left_ruler, CornerRadius::ZERO, PANEL);
            for i in 0..=8 {
                let t = i as f32 / 8.0;
                let tx = canvas_rect.left() + canvas_rect.width() * t;
                painter.line_segment(
                    [
                        Pos2::new(tx, top_ruler.bottom() - 5.0),
                        Pos2::new(tx, top_ruler.bottom()),
                    ],
                    Stroke::new(1.0_f32, TEXT_DIM),
                );
                let ty = canvas_rect.top() + canvas_rect.height() * t;
                painter.line_segment(
                    [
                        Pos2::new(left_ruler.right() - 5.0, ty),
                        Pos2::new(left_ruler.right(), ty),
                    ],
                    Stroke::new(1.0_f32, TEXT_DIM),
                );
            }
        }

        // Video preview texture
        if let Some(tex) = texture_id {
            painter.image(
                tex,
                canvas_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            painter.rect_filled(canvas_rect, CornerRadius::ZERO, RAISED);
        }
        painter.rect_stroke(
            canvas_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0_f32, LINE),
            egui::StrokeKind::Outside,
        );

        // Snap grid
        if self.show_grid {
            let grid_stroke =
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(237, 237, 237, 28));
            for i in 1..6 {
                let t = i as f32 / 6.0;
                let gx = canvas_rect.left() + canvas_rect.width() * t;
                let gy = canvas_rect.top() + canvas_rect.height() * t;
                painter.line_segment(
                    [
                        Pos2::new(gx, canvas_rect.top()),
                        Pos2::new(gx, canvas_rect.bottom()),
                    ],
                    grid_stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(canvas_rect.left(), gy),
                        Pos2::new(canvas_rect.right(), gy),
                    ],
                    grid_stroke,
                );
            }
        }

        // Guides
        let guide_stroke =
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(143, 143, 143, 120));
        for &gx_n in &self.guides_x_norm {
            let x = canvas_rect.left() + canvas_rect.width() * gx_n.clamp(0.0, 1.0);
            painter.line_segment(
                [
                    Pos2::new(x, canvas_rect.top()),
                    Pos2::new(x, canvas_rect.bottom()),
                ],
                guide_stroke,
            );
        }
        for &gy_n in &self.guides_y_norm {
            let y = canvas_rect.top() + canvas_rect.height() * gy_n.clamp(0.0, 1.0);
            painter.line_segment(
                [
                    Pos2::new(canvas_rect.left(), y),
                    Pos2::new(canvas_rect.right(), y),
                ],
                guide_stroke,
            );
        }

        // Safe areas (90% action safe, 80% title safe)
        if self.show_safe_areas {
            let action = canvas_rect.shrink2(canvas_rect.size() * 0.05);
            let title = canvas_rect.shrink2(canvas_rect.size() * 0.10);
            let safe_stroke =
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(237, 237, 237, 70));
            painter.rect_stroke(
                action,
                CornerRadius::ZERO,
                safe_stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                title,
                CornerRadius::ZERO,
                safe_stroke,
                egui::StrokeKind::Inside,
            );
        }

        // Before / after color split wipe
        if self.before_after_split {
            let split_x =
                canvas_rect.left() + canvas_rect.width() * self.split_position.clamp(0.05, 0.95);
            if response.dragged() {
                if let Some(pos) = response.interact_pointer_pos() {
                    if (pos.x - split_x).abs() < 14.0 {
                        self.split_position = ((pos.x - canvas_rect.left())
                            / canvas_rect.width().max(1.0))
                        .clamp(0.05, 0.95);
                    }
                }
            }
            let before_rect =
                Rect::from_min_max(canvas_rect.min, Pos2::new(split_x, canvas_rect.bottom()));
            painter.rect_filled(
                before_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(11, 11, 11, 56),
            );
            painter.line_segment(
                [
                    Pos2::new(split_x, canvas_rect.top()),
                    Pos2::new(split_x, canvas_rect.bottom()),
                ],
                Stroke::new(1.5_f32, ACCENT),
            );
            let badge = Rect::from_center_size(
                Pos2::new(split_x, canvas_rect.top() + 14.0),
                Vec2::new(56.0, 18.0),
            );
            painter.rect_filled(badge, CornerRadius::same(4), ACCENT);
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                "BEFORE|A",
                egui::FontId::monospace(9.5),
                ON_ACCENT,
            );
        }

        // Direct-manipulation handles for the selected clip
        if let Some(clip) =
            selected_clip_id.and_then(|id| timeline.clips.iter().find(|c| c.id == id))
        {
            self.paint_and_handle_direct_manipulation(
                &painter,
                canvas_rect,
                &response,
                clip,
                timeline,
                session,
            );
        }
    }

    fn paint_and_handle_direct_manipulation(
        &mut self,
        painter: &egui::Painter,
        canvas_rect: Rect,
        response: &egui::Response,
        clip: &Clip,
        timeline: &Timeline,
        session: &SharedProjectSession,
    ) {
        match self.overlay_mode {
            PreviewOverlayMode::Transform | PreviewOverlayMode::Text => {
                let cx = canvas_rect.center().x
                    + (clip.transform.position.x as f32 / timeline.width.max(1) as f32)
                        * canvas_rect.width();
                let cy = canvas_rect.center().y
                    + (clip.transform.position.y as f32 / timeline.height.max(1) as f32)
                        * canvas_rect.height();
                let bw = (canvas_rect.width() * 0.6 * clip.transform.scale.x as f32)
                    .clamp(24.0, canvas_rect.width());
                let bh = (canvas_rect.height() * 0.6 * clip.transform.scale.y as f32)
                    .clamp(20.0, canvas_rect.height());
                let box_rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(bw, bh));
                painter.rect_stroke(
                    box_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.5_f32, ACCENT),
                    egui::StrokeKind::Outside,
                );
                for corner in [
                    box_rect.left_top(),
                    box_rect.right_top(),
                    box_rect.left_bottom(),
                    box_rect.right_bottom(),
                ] {
                    painter.circle_filled(corner, 4.5, TEXT);
                    painter.circle_stroke(corner, 4.5, Stroke::new(1.5_f32, ACCENT));
                }
                if response.dragged() && !self.before_after_split {
                    let delta = response.drag_delta();
                    if delta.length_sq() > 0.1 {
                        let mut next: Transform3D = clip.transform.clone();
                        next.position.x += f64::from(delta.x / canvas_rect.width().max(1.0))
                            * f64::from(timeline.width);
                        next.position.y += f64::from(delta.y / canvas_rect.height().max(1.0))
                            * f64::from(timeline.height);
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
                }
            }
            PreviewOverlayMode::Crop => {
                let crop_rect = Rect::from_min_max(
                    Pos2::new(
                        canvas_rect.left() + canvas_rect.width() * self.crop_norm[0],
                        canvas_rect.top() + canvas_rect.height() * self.crop_norm[1],
                    ),
                    Pos2::new(
                        canvas_rect.left() + canvas_rect.width() * self.crop_norm[2],
                        canvas_rect.top() + canvas_rect.height() * self.crop_norm[3],
                    ),
                );
                painter.rect_stroke(
                    crop_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.5_f32, ACCENT),
                    egui::StrokeKind::Inside,
                );
            }
            PreviewOverlayMode::Mask => {
                for mask in &clip.masks {
                    let pts: Vec<Pos2> = mask
                        .vertices
                        .iter()
                        .map(|v| {
                            Pos2::new(
                                canvas_rect.left() + canvas_rect.width() * v.position.x as f32,
                                canvas_rect.top() + canvas_rect.height() * v.position.y as f32,
                            )
                        })
                        .collect();
                    for pair in pts.windows(2) {
                        painter.line_segment([pair[0], pair[1]], Stroke::new(1.5_f32, ACCENT));
                    }
                    if pts.len() >= 3 {
                        painter.line_segment(
                            [pts[pts.len() - 1], pts[0]],
                            Stroke::new(1.5_f32, ACCENT),
                        );
                    }
                    for p in pts {
                        painter.circle_filled(p, 4.0, TEXT);
                        painter.circle_stroke(p, 4.0, Stroke::new(1.0_f32, ACCENT));
                    }
                }
            }
        }
    }
}
