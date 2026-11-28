use crate::error::CompError;
use crate::html_layer::render_html_layer_node;
use crate::layout::{parse_px, LaidOutNode, LayoutRect};
use crate::math::parse_css_color;
use crate::scene::{
    AssetPrefetchCache, CanvasDrawOp, CssLength, LightLeakNodeProps, NodeStyle, SvgPathNodeProps,
    TransitionNodeProps,
};
use crate::scene3d::render_scene3d;
use crate::stdlib::{parse_path, PathInstruction};
use cut_core::{TextAlign, TextClipData, TextSpan, TextSpanStyle};
use cut_gfx::{render_text_clip, FontManager, RgbaBuffer};
use std::io::Cursor;
use tiny_skia::{
    BlendMode as SkiaBlendMode, Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient,
    Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, Rect, SpreadMode,
    Stroke, StrokeDash, Transform,
};

/// Optional callback providing decoded straight RGBA8 video frames for `<Video>` / `<OffthreadVideo>`.
pub trait VideoFrameProvider {
    fn sample_video_frame(
        &mut self,
        src: &str,
        media_frame: f64,
        width: u32,
        height: u32,
    ) -> Option<RgbaBuffer>;
}

/// Renders a laid-out `cut-comp` scene graph into a deterministic straight RGBA8 `RgbaBuffer`.
pub fn render_laid_out_scene(
    root: &LaidOutNode,
    width: u32,
    height: u32,
    fonts: &mut FontManager,
    assets: &mut AssetPrefetchCache,
    video_provider: Option<&mut dyn VideoFrameProvider>,
) -> Result<RgbaBuffer, CompError> {
    if width == 0 || height == 0 {
        return Err(CompError::Render(format!(
            "Invalid render dimensions {width}x{height}."
        )));
    }
    let mut canvas = Pixmap::new(width, height)
        .ok_or_else(|| CompError::Render("Failed to allocate render pixmap.".into()))?;

    let mut ctx = RenderCtx {
        fonts,
        assets,
        video_provider,
    };
    let inherited = InheritedTextStyle::default();
    render_node_recursive(&mut canvas, root, &inherited, 1.0, None, &mut ctx)?;

    Ok(RgbaBuffer::from_premultiplied_pixmap(&canvas))
}

struct RenderCtx<'a, 'b> {
    fonts: &'a mut FontManager,
    assets: &'a mut AssetPrefetchCache,
    video_provider: Option<&'b mut dyn VideoFrameProvider>,
}

#[derive(Debug, Clone)]
struct InheritedTextStyle {
    color: [f64; 4],
    font_size: f64,
    font_weight: u16,
    font_family: String,
    text_align: TextAlign,
    line_height: f64,
    letter_spacing: f64,
}

impl Default for InheritedTextStyle {
    fn default() -> Self {
        Self {
            color: [1.0, 1.0, 1.0, 1.0],
            font_size: 24.0,
            font_weight: 400,
            font_family: "DejaVu Sans".to_string(),
            text_align: TextAlign::Left,
            line_height: 1.25,
            letter_spacing: 0.0,
        }
    }
}

impl InheritedTextStyle {
    fn merge(&self, style: &NodeStyle) -> Self {
        let mut next = self.clone();
        if let Some(ref c) = style.color {
            if let Some(rgba) = parse_css_color(c) {
                next.color = rgba;
            }
        }
        if let Some(px) = parse_px(&style.font_size) {
            next.font_size = f64::from(px).max(6.0);
        }
        if let Some(ref fw) = style.font_weight {
            next.font_weight = parse_font_weight(fw);
        }
        if let Some(ref fam) = style.font_family {
            let clean = fam
                .split(',')
                .next()
                .unwrap_or(fam)
                .trim()
                .trim_matches(['"', '\'']);
            if !clean.is_empty() {
                next.font_family = clean.to_string();
            }
        }
        if let Some(ref ta) = style.text_align {
            next.text_align = match ta.trim().to_ascii_lowercase().as_str() {
                "center" => TextAlign::Center,
                "right" => TextAlign::Right,
                "justify" => TextAlign::Justified,
                _ => TextAlign::Left,
            };
        }
        if let Some(ref lh) = style.line_height {
            match lh {
                CssLength::Number(n) => {
                    next.line_height = if *n <= 4.0 {
                        (*n).max(0.8)
                    } else {
                        (*n / next.font_size).max(0.8)
                    };
                }
                CssLength::String(s) => {
                    let t = s.trim();
                    if let Some(px) = t
                        .strip_suffix("px")
                        .and_then(|v| v.trim().parse::<f64>().ok())
                    {
                        next.line_height = (px / next.font_size).max(0.8);
                    } else if let Ok(mult) = t.parse::<f64>() {
                        next.line_height = mult.max(0.8);
                    }
                }
            }
        }
        if let Some(px) = parse_px(&style.letter_spacing) {
            next.letter_spacing = f64::from(px);
        }
        next
    }
}

fn render_node_recursive(
    target: &mut Pixmap,
    laid: &LaidOutNode,
    inherited: &InheritedTextStyle,
    parent_opacity: f32,
    clip_mask: Option<&Mask>,
    ctx: &mut RenderCtx<'_, '_>,
) -> Result<(), CompError> {
    let style = &laid.node.style;
    if style.display.as_deref() == Some("none") {
        return Ok(());
    }
    let node_opacity = style.opacity.unwrap_or(1.0).clamp(0.0, 1.0) as f32;
    let total_opacity = (parent_opacity * node_opacity).clamp(0.0, 1.0);
    if total_opacity <= 1e-4 {
        return Ok(());
    }

    let next_text_style = inherited.merge(style);

    if laid.node.kind == "transition" {
        if let Some(ref trans) = laid.node.transition {
            return render_transition_node(
                target,
                laid,
                trans,
                &next_text_style,
                total_opacity,
                clip_mask,
                ctx,
            );
        }
    }
    let has_transform = style
        .transform
        .as_deref()
        .is_some_and(|t| !t.trim().is_empty() && t.trim() != "none");
    let has_filter = style
        .filter
        .as_deref()
        .is_some_and(|f| !f.trim().is_empty() && f.trim() != "none");
    let blend_mode = parse_blend_mode(style.mix_blend_mode.as_deref());
    let needs_offscreen = has_transform
        || has_filter
        || blend_mode != SkiaBlendMode::SourceOver
        || (node_opacity < 0.999 && !laid.children.is_empty());

    if needs_offscreen {
        let mut layer = Pixmap::new(target.width(), target.height())
            .ok_or_else(|| CompError::Render("Failed to allocate layer pixmap.".into()))?;
        render_node_direct(
            &mut layer,
            laid,
            &next_text_style,
            if node_opacity < 0.999 && !laid.children.is_empty() {
                1.0
            } else {
                total_opacity
            },
            None,
            ctx,
        )?;
        if let Some(ref filter_str) = style.filter {
            apply_css_filters(&mut layer, filter_str);
        }
        let transform = style
            .transform
            .as_deref()
            .map(|t| parse_css_transform(t, laid.abs_rect))
            .unwrap_or_else(Transform::identity);
        let paint = PixmapPaint {
            opacity: if node_opacity < 0.999 && !laid.children.is_empty() {
                total_opacity
            } else {
                1.0
            },
            blend_mode,
            quality: tiny_skia::FilterQuality::Bilinear,
        };
        target.draw_pixmap(0, 0, layer.as_ref(), &paint, transform, clip_mask);
        return Ok(());
    }

    render_node_direct(
        target,
        laid,
        &next_text_style,
        total_opacity,
        clip_mask,
        ctx,
    )
}

fn render_node_direct(
    target: &mut Pixmap,
    laid: &LaidOutNode,
    text_style: &InheritedTextStyle,
    opacity: f32,
    clip_mask: Option<&Mask>,
    ctx: &mut RenderCtx<'_, '_>,
) -> Result<(), CompError> {
    let style = &laid.node.style;
    let rect = laid.abs_rect;
    let radius = parse_px(&style.border_radius).unwrap_or(0.0).max(0.0);

    // 1. Box shadow (drawn underneath background fill).
    if let Some(ref shadow_str) = style.box_shadow {
        if rect.width > 0.0 && rect.height > 0.0 {
            draw_box_shadow(target, rect, radius, shadow_str, opacity, clip_mask);
        }
    }

    // 2. Background fill (solid color or linear/radial gradient).
    let bg_spec = style
        .background
        .as_deref()
        .or(style.background_color.as_deref());
    if let Some(bg) = bg_spec {
        if rect.width > 0.0 && rect.height > 0.0 {
            draw_background(target, rect, radius, bg, opacity, clip_mask);
        }
    }

    // 3. Border stroke.
    if let (Some(bw), Some(ref bc)) = (parse_px(&style.border_width), &style.border_color) {
        if bw > 0.0 && rect.width > 0.0 && rect.height > 0.0 {
            if let Some(rgba) = parse_css_color(bc) {
                if let Some(path) = build_rounded_rect_path(rect, radius) {
                    let mut paint = Paint::default();
                    paint.set_color(rgba_to_skia(rgba, opacity));
                    paint.anti_alias = true;
                    let stroke = Stroke {
                        width: bw,
                        ..Stroke::default()
                    };
                    target.stroke_path(&path, &paint, &stroke, Transform::identity(), clip_mask);
                }
            }
        }
    }

    // 4. Optional rounded-rect / overflow:hidden child clip mask.
    let overflow_hidden = style.overflow.as_deref() == Some("hidden") || radius > 0.5;
    let local_clip_mask = if overflow_hidden
        && rect.width > 0.0
        && rect.height > 0.0
        && (!laid.children.is_empty()
            || matches!(
                laid.node.kind.as_str(),
                "img"
                    | "video"
                    | "gif"
                    | "lottie"
                    | "canvas2d"
                    | "svg_path"
                    | "scene3d"
                    | "html_layer"
            )) {
        build_clip_mask(target.width(), target.height(), rect, radius, clip_mask)
    } else {
        None
    };
    let active_mask = local_clip_mask.as_ref().or(clip_mask);

    // 5. Leaf content rendering by node kind.
    match laid.node.kind.as_str() {
        "text" => {
            if let Some(ref text) = laid.node.text {
                if !text.is_empty() {
                    draw_text_node(
                        target,
                        inset_by_padding(rect, style),
                        text,
                        text_style,
                        opacity,
                        active_mask,
                        ctx.fonts,
                    )?;
                }
            }
        }
        "canvas2d" => {
            draw_canvas2d_node(target, laid, opacity, active_mask)?;
        }
        "svg_path" => {
            if let Some(ref sp) = laid.node.svg_path {
                draw_svg_path_node(target, rect, sp, opacity, active_mask)?;
            }
        }
        "light_leak" => {
            if let Some(ref leak) = laid.node.light_leak {
                draw_light_leak_node(target, rect, leak, opacity, active_mask);
            }
        }
        "scene3d" => {
            if let Some(ref s3d) = laid.node.scene3d {
                let w = rect.width.ceil().max(2.0) as u32;
                let h = rect.height.ceil().max(2.0) as u32;
                let buf = render_scene3d(s3d, w, h, ctx.assets)?;
                draw_fitted_rgba(target, &buf, rect, "fill", opacity, active_mask);
            }
        }
        "html_layer" => {
            if let Some(ref html) = laid.node.html_layer {
                let w = rect.width.ceil().max(2.0) as u32;
                let h = rect.height.ceil().max(2.0) as u32;
                let buf = render_html_layer_node(html, w, h, ctx.fonts)?;
                draw_fitted_rgba(target, &buf, rect, "fill", opacity, active_mask);
            }
        }
        "img" => {
            if let Some(ref media) = laid.node.media {
                draw_img_node(target, rect, media, opacity, active_mask, ctx.assets)?;
            }
        }
        "gif" => {
            if let Some(ref media) = laid.node.media {
                draw_gif_node(target, rect, media, opacity, active_mask, ctx.assets)?;
            }
        }
        "lottie" => {
            if let Some(ref media) = laid.node.media {
                draw_lottie_node(target, rect, media, opacity, active_mask, ctx.assets)?;
            }
        }
        "video" => {
            if let Some(ref media) = laid.node.media {
                draw_video_node(
                    target,
                    rect,
                    media,
                    opacity,
                    active_mask,
                    &mut ctx.video_provider,
                )?;
            }
        }
        _ => {}
    }

    // 6. Render children in deterministic z-index / DOM order.
    let mut ordered: Vec<(i32, usize, &LaidOutNode)> = laid
        .children
        .iter()
        .enumerate()
        .map(|(idx, child)| (child.node.style.z_index.unwrap_or(0), idx, child))
        .collect();
    ordered.sort_by_key(|(z, idx, _)| (*z, *idx));

    for (_, _, child) in ordered {
        render_node_recursive(target, child, text_style, opacity, active_mask, ctx)?;
    }

    Ok(())
}

fn inset_by_padding(rect: LayoutRect, style: &NodeStyle) -> LayoutRect {
    let (mut top, mut right, mut bottom, mut left) = match &style.padding {
        Some(CssLength::Number(n)) => (*n as f32, *n as f32, *n as f32, *n as f32),
        Some(CssLength::String(s)) => {
            let vals: Vec<f32> = s
                .split_whitespace()
                .filter_map(|p| p.trim().trim_end_matches("px").parse::<f32>().ok())
                .collect();
            match vals.as_slice() {
                [a] => (*a, *a, *a, *a),
                [v, h] => (*v, *h, *v, *h),
                [t, h, b] => (*t, *h, *b, *h),
                [t, r, b, l] => (*t, *r, *b, *l),
                _ => (0.0, 0.0, 0.0, 0.0),
            }
        }
        None => (0.0, 0.0, 0.0, 0.0),
    };
    if let Some(v) = parse_px(&style.padding_top) {
        top = v;
    }
    if let Some(v) = parse_px(&style.padding_right) {
        right = v;
    }
    if let Some(v) = parse_px(&style.padding_bottom) {
        bottom = v;
    }
    if let Some(v) = parse_px(&style.padding_left) {
        left = v;
    }
    LayoutRect {
        x: rect.x + left,
        y: rect.y + top,
        width: (rect.width - left - right).max(4.0),
        height: (rect.height - top - bottom).max(4.0),
    }
}

fn draw_text_node(
    target: &mut Pixmap,
    rect: LayoutRect,
    text: &str,
    text_style: &InheritedTextStyle,
    opacity: f32,
    clip_mask: Option<&Mask>,
    fonts: &mut FontManager,
) -> Result<(), CompError> {
    let w = rect.width.ceil().max(8.0) as u32;
    let h = rect
        .height
        .ceil()
        .max((text_style.font_size * 1.4).ceil() as f32) as u32;
    let mut color = text_style.color;
    color[3] = (color[3] * f64::from(opacity)).clamp(0.0, 1.0);

    let data = TextClipData {
        spans: vec![TextSpan {
            text: text.to_string(),
            style: TextSpanStyle::default(),
        }],
        font_family: text_style.font_family.clone(),
        font_size: text_style.font_size,
        weight: text_style.font_weight,
        italic: false,
        color,
        tracking: text_style.letter_spacing,
        leading: text_style.line_height,
        align: text_style.text_align,
        // `TextClipData.box_width` / `box_height` are normalized (0..=1) fractions of (w, h).
        box_width: Some(1.0),
        box_height: Some(1.0),
        auto_fit: false,
        stroke: None,
        shadow: None,
        background: None,
        gradient_fill: None,
        text_on_path: None,
        animator: None,
    };

    let buf =
        render_text_clip(&data, w, h, 0, fonts).map_err(|e| CompError::Render(e.to_string()))?;
    blit_straight_rgba(
        target,
        &buf,
        rect.x.round() as i32,
        rect.y.round() as i32,
        1.0,
        clip_mask,
    );
    Ok(())
}

fn draw_canvas2d_node(
    target: &mut Pixmap,
    laid: &LaidOutNode,
    opacity: f32,
    clip_mask: Option<&Mask>,
) -> Result<(), CompError> {
    let cw = laid
        .node
        .canvas_width
        .unwrap_or_else(|| laid.abs_rect.width.ceil().max(1.0) as u32);
    let ch = laid
        .node
        .canvas_height
        .unwrap_or_else(|| laid.abs_rect.height.ceil().max(1.0) as u32);
    let mut pm = Pixmap::new(cw, ch)
        .ok_or_else(|| CompError::Render("Failed to allocate Canvas2D pixmap.".into()))?;

    let mut fill_color = [1.0f64, 1.0, 1.0, 1.0];
    let mut stroke_color = [1.0f64, 1.0, 1.0, 1.0];
    let mut line_width = 1.0f32;
    let mut global_alpha = 1.0f32;
    let mut pb = PathBuilder::new();

    for op in &laid.node.canvas_ops {
        match op {
            CanvasDrawOp::BeginPath => pb = PathBuilder::new(),
            CanvasDrawOp::ClosePath => pb.close(),
            CanvasDrawOp::MoveTo { x, y } => pb.move_to(*x as f32, *y as f32),
            CanvasDrawOp::LineTo { x, y } => pb.line_to(*x as f32, *y as f32),
            CanvasDrawOp::QuadraticCurveTo { cpx, cpy, x, y } => {
                pb.quad_to(*cpx as f32, *cpy as f32, *x as f32, *y as f32);
            }
            CanvasDrawOp::BezierCurveTo {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => {
                pb.cubic_to(
                    *cp1x as f32,
                    *cp1y as f32,
                    *cp2x as f32,
                    *cp2y as f32,
                    *x as f32,
                    *y as f32,
                );
            }
            CanvasDrawOp::Arc {
                x,
                y,
                radius,
                start_angle,
                end_angle,
                counterclockwise,
            } => {
                append_arc_to_path(
                    &mut pb,
                    *x as f32,
                    *y as f32,
                    (*radius as f32).max(0.0),
                    *start_angle as f32,
                    *end_angle as f32,
                    *counterclockwise,
                );
            }
            CanvasDrawOp::Rect {
                x,
                y,
                width,
                height,
            } => {
                if let Some(r) =
                    Rect::from_xywh(*x as f32, *y as f32, *width as f32, *height as f32)
                {
                    pb.push_rect(r);
                }
            }
            CanvasDrawOp::FillRect {
                x,
                y,
                width,
                height,
            } => {
                if let Some(r) =
                    Rect::from_xywh(*x as f32, *y as f32, *width as f32, *height as f32)
                {
                    let mut paint = Paint::default();
                    paint.set_color(rgba_to_skia(fill_color, global_alpha));
                    paint.anti_alias = true;
                    pm.fill_rect(r, &paint, Transform::identity(), None);
                }
            }
            CanvasDrawOp::StrokeRect {
                x,
                y,
                width,
                height,
            } => {
                if let Some(r) =
                    Rect::from_xywh(*x as f32, *y as f32, *width as f32, *height as f32)
                {
                    let mut rpb = PathBuilder::new();
                    rpb.push_rect(r);
                    if let Some(path) = rpb.finish() {
                        let mut paint = Paint::default();
                        paint.set_color(rgba_to_skia(stroke_color, global_alpha));
                        paint.anti_alias = true;
                        let stroke = Stroke {
                            width: line_width,
                            line_cap: LineCap::Round,
                            line_join: LineJoin::Round,
                            ..Stroke::default()
                        };
                        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                    }
                }
            }
            CanvasDrawOp::SetFillStyle { color } => {
                if let Some(c) = parse_css_color(color) {
                    fill_color = c;
                }
            }
            CanvasDrawOp::SetStrokeStyle { color } => {
                if let Some(c) = parse_css_color(color) {
                    stroke_color = c;
                }
            }
            CanvasDrawOp::SetLineWidth { width } => {
                line_width = (*width as f32).max(0.1);
            }
            CanvasDrawOp::SetGlobalAlpha { alpha } => {
                global_alpha = (*alpha as f32).clamp(0.0, 1.0);
            }
            CanvasDrawOp::Fill => {
                let current = std::mem::replace(&mut pb, PathBuilder::new());
                if let Some(path) = current.finish() {
                    let mut paint = Paint::default();
                    paint.set_color(rgba_to_skia(fill_color, global_alpha));
                    paint.anti_alias = true;
                    pm.fill_path(
                        &path,
                        &paint,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
            CanvasDrawOp::Stroke => {
                let current = std::mem::replace(&mut pb, PathBuilder::new());
                if let Some(path) = current.finish() {
                    let mut paint = Paint::default();
                    paint.set_color(rgba_to_skia(stroke_color, global_alpha));
                    paint.anti_alias = true;
                    let stroke = Stroke {
                        width: line_width,
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }
            }
        }
    }

    let paint = PixmapPaint {
        opacity,
        blend_mode: SkiaBlendMode::SourceOver,
        quality: tiny_skia::FilterQuality::Bilinear,
    };
    let sx = if laid.abs_rect.width > 0.0 {
        laid.abs_rect.width / cw as f32
    } else {
        1.0
    };
    let sy = if laid.abs_rect.height > 0.0 {
        laid.abs_rect.height / ch as f32
    } else {
        1.0
    };
    let transform = Transform::from_scale(sx, sy).post_translate(laid.abs_rect.x, laid.abs_rect.y);
    target.draw_pixmap(0, 0, pm.as_ref(), &paint, transform, clip_mask);
    Ok(())
}

fn append_arc_to_path(
    pb: &mut PathBuilder,
    cx: f32,
    cy: f32,
    r: f32,
    start: f32,
    end: f32,
    ccw: bool,
) {
    if r <= 0.0 {
        return;
    }
    let mut sweep = end - start;
    if ccw && sweep > 0.0 {
        sweep -= std::f32::consts::TAU;
    } else if !ccw && sweep < 0.0 {
        sweep += std::f32::consts::TAU;
    }
    let steps = ((sweep.abs() / std::f32::consts::TAU) * 48.0)
        .ceil()
        .max(8.0) as usize;
    for i in 0..=steps {
        let a = start + sweep * (i as f32 / steps as f32);
        let px = cx + r * a.cos();
        let py = cy + r * a.sin();
        if i == 0 {
            if pb.is_empty() {
                pb.move_to(px, py);
            } else {
                pb.line_to(px, py);
            }
        } else {
            pb.line_to(px, py);
        }
    }
}

fn draw_img_node(
    target: &mut Pixmap,
    rect: LayoutRect,
    media: &crate::scene::MediaNodeProps,
    opacity: f32,
    clip_mask: Option<&Mask>,
    assets: &mut AssetPrefetchCache,
) -> Result<(), CompError> {
    if media.src.is_empty() || rect.width <= 0.0 || rect.height <= 0.0 {
        return Ok(());
    }
    let bytes = assets.resolve_or_load(&media.src)?;
    let buf = decode_png_bytes(&bytes)?;
    draw_fitted_rgba(
        target,
        &buf,
        rect,
        media.object_fit.as_deref().unwrap_or("fill"),
        opacity,
        clip_mask,
    );
    Ok(())
}

fn draw_gif_node(
    target: &mut Pixmap,
    rect: LayoutRect,
    media: &crate::scene::MediaNodeProps,
    opacity: f32,
    clip_mask: Option<&Mask>,
    assets: &mut AssetPrefetchCache,
) -> Result<(), CompError> {
    if media.src.is_empty() || rect.width <= 0.0 || rect.height <= 0.0 {
        return Ok(());
    }
    let bytes = assets.resolve_or_load(&media.src)?;
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = opts
        .read_info(Cursor::new(bytes))
        .map_err(|e| CompError::Asset {
            path: media.src.clone(),
            message: format!("GIF decode error: {e}"),
        })?;
    let mut frames: Vec<RgbaBuffer> = Vec::new();
    let gw = u32::from(decoder.width());
    let gh = u32::from(decoder.height());
    while let Some(frame) = decoder.read_next_frame().map_err(|e| CompError::Asset {
        path: media.src.clone(),
        message: format!("GIF frame decode error: {e}"),
    })? {
        let mut rgba = vec![0u8; (gw * gh * 4) as usize];
        let fw = u32::from(frame.width);
        let fh = u32::from(frame.height);
        let fx = u32::from(frame.left);
        let fy = u32::from(frame.top);
        for y in 0..fh {
            for x in 0..fw {
                let dx = fx + x;
                let dy = fy + y;
                if dx < gw && dy < gh {
                    let sidx = ((y * fw + x) * 4) as usize;
                    let didx = ((dy * gw + dx) * 4) as usize;
                    if sidx + 3 < frame.buffer.len() && didx + 3 < rgba.len() {
                        rgba[didx..didx + 4].copy_from_slice(&frame.buffer[sidx..sidx + 4]);
                    }
                }
            }
        }
        frames.push(RgbaBuffer {
            width: gw,
            height: gh,
            rgba,
        });
    }
    if frames.is_empty() {
        return Ok(());
    }
    let idx = (media.media_frame.max(0.0).floor() as usize) % frames.len();
    draw_fitted_rgba(
        target,
        &frames[idx],
        rect,
        media.object_fit.as_deref().unwrap_or("contain"),
        opacity,
        clip_mask,
    );
    Ok(())
}

fn draw_video_node(
    target: &mut Pixmap,
    rect: LayoutRect,
    media: &crate::scene::MediaNodeProps,
    opacity: f32,
    clip_mask: Option<&Mask>,
    video_provider: &mut Option<&mut dyn VideoFrameProvider>,
) -> Result<(), CompError> {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return Ok(());
    }
    let w = rect.width.ceil().max(2.0) as u32;
    let h = rect.height.ceil().max(2.0) as u32;
    if let Some(provider) = video_provider.as_deref_mut() {
        if let Some(mut frame) = provider.sample_video_frame(&media.src, media.media_frame, w, h) {
            if let Some(ref tm) = media.tone_mapping {
                apply_video_tone_mapping(&mut frame, tm);
            }
            draw_fitted_rgba(
                target,
                &frame,
                rect,
                media.object_fit.as_deref().unwrap_or("cover"),
                opacity,
                clip_mask,
            );
            return Ok(());
        }
    }
    Ok(())
}

fn apply_video_tone_mapping(buf: &mut RgbaBuffer, mode: &str) {
    let m = mode.trim().to_ascii_lowercase();
    if m.is_empty() || m == "none" {
        return;
    }
    for px in buf.rgba.as_chunks_mut::<4>().0 {
        for value in px.iter_mut().take(3) {
            let v = f32::from(*value) / 255.0;
            let mapped = match m.as_str() {
                "reinhard" => v / (1.0 + v) * 2.0,
                "aces" => {
                    let a = 2.51;
                    let b = 0.03;
                    let c_k = 2.43;
                    let d = 0.59;
                    let e = 0.14;
                    ((v * (a * v + b)) / (v * (c_k * v + d) + e)).clamp(0.0, 1.0)
                }
                "hable" => {
                    let num = v * (0.15 * v + 0.05) + 0.004;
                    let den = v * (0.15 * v + 0.50) + 0.06;
                    ((num / den) - 0.02 / 0.30).clamp(0.0, 1.0) * 1.4
                }
                _ => v,
            };
            *value = (mapped.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
}

fn draw_svg_path_node(
    target: &mut Pixmap,
    rect: LayoutRect,
    spec: &SvgPathNodeProps,
    opacity: f32,
    clip_mask: Option<&Mask>,
) -> Result<(), CompError> {
    if spec.path.trim().is_empty() {
        return Ok(());
    }
    let insts = parse_path(&spec.path)?;
    let mut pb = PathBuilder::new();
    for inst in &insts {
        match *inst {
            PathInstruction::M { x, y } => pb.move_to(x as f32, y as f32),
            PathInstruction::L { x, y } => pb.line_to(x as f32, y as f32),
            PathInstruction::Q { cpx, cpy, x, y } => {
                pb.quad_to(cpx as f32, cpy as f32, x as f32, y as f32);
            }
            PathInstruction::C {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => {
                pb.cubic_to(
                    cp1x as f32,
                    cp1y as f32,
                    cp2x as f32,
                    cp2y as f32,
                    x as f32,
                    y as f32,
                );
            }
            PathInstruction::Z => pb.close(),
        }
    }
    let Some(path) = pb.finish() else {
        return Ok(());
    };

    let sx = match spec.view_box_width {
        Some(vbw) if vbw > 1e-3 && rect.width > 0.0 => rect.width / vbw as f32,
        _ => 1.0,
    };
    let sy = match spec.view_box_height {
        Some(vbh) if vbh > 1e-3 && rect.height > 0.0 => rect.height / vbh as f32,
        _ => 1.0,
    };
    let transform = Transform::from_scale(sx, sy).post_translate(rect.x, rect.y);

    if let Some(ref fill_str) = spec.fill {
        if fill_str != "none" {
            if let Some(rgba) = parse_css_color(fill_str) {
                let mut paint = Paint::default();
                paint.set_color(rgba_to_skia(rgba, opacity));
                paint.anti_alias = true;
                target.fill_path(&path, &paint, FillRule::Winding, transform, clip_mask);
            }
        }
    }

    if let Some(ref stroke_str) = spec.stroke {
        if stroke_str != "none" {
            if let Some(rgba) = parse_css_color(stroke_str) {
                let mut paint = Paint::default();
                paint.set_color(rgba_to_skia(rgba, opacity));
                paint.anti_alias = true;
                let line_cap = match spec.stroke_linecap.as_deref() {
                    Some("round") => LineCap::Round,
                    Some("square") => LineCap::Square,
                    _ => LineCap::Butt,
                };
                let dash = spec.stroke_dasharray.as_deref().and_then(|da| {
                    let vals: Vec<f32> = da
                        .split(|c: char| c.is_whitespace() || c == ',')
                        .filter_map(|t| t.trim().parse::<f32>().ok())
                        .filter(|&v| v >= 0.0)
                        .collect();
                    let offset = spec.stroke_dashoffset.unwrap_or(0.0) as f32;
                    if vals.len() >= 2 {
                        StrokeDash::new(vals, offset)
                    } else if vals.len() == 1 && vals[0] > 0.0 {
                        StrokeDash::new(vec![vals[0], vals[0]], offset)
                    } else {
                        None
                    }
                });
                let stroke = Stroke {
                    width: spec.stroke_width.unwrap_or(2.0).max(0.25) as f32,
                    line_cap,
                    line_join: LineJoin::Round,
                    dash,
                    ..Stroke::default()
                };
                target.stroke_path(&path, &paint, &stroke, transform, clip_mask);
            }
        }
    }

    Ok(())
}

fn render_transition_node(
    target: &mut Pixmap,
    laid: &LaidOutNode,
    trans: &TransitionNodeProps,
    text_style: &InheritedTextStyle,
    opacity: f32,
    clip_mask: Option<&Mask>,
    ctx: &mut RenderCtx<'_, '_>,
) -> Result<(), CompError> {
    let w = target.width();
    let h = target.height();
    let mut layer = Pixmap::new(w, h)
        .ok_or_else(|| CompError::Render("Failed to allocate transition layer pixmap.".into()))?;
    render_node_direct(&mut layer, laid, text_style, 1.0, None, ctx)?;

    let p = trans.progress.clamp(0.0, 1.0) as f32;
    let entering = trans.phase != "exiting";
    let dir = trans.direction.as_deref().unwrap_or("from-right");
    let wf = w as f32;
    let hf = h as f32;

    let mut layer_opacity = opacity;
    let mut transform = Transform::identity();
    let mut mask: Option<Mask> = None;

    match trans.presentation.as_str() {
        "fade" => {
            layer_opacity *= if entering { p } else { 1.0 - p };
        }
        "slide" => {
            let (dx, dy) = match dir {
                "from-left" => (if entering { (p - 1.0) * wf } else { p * wf }, 0.0),
                "from-top" => (0.0, if entering { (p - 1.0) * hf } else { p * hf }),
                "from-bottom" => (0.0, if entering { (1.0 - p) * hf } else { -p * hf }),
                _ => (if entering { (1.0 - p) * wf } else { -p * wf }, 0.0),
            };
            transform = Transform::from_translate(dx, dy);
        }
        "wipe" => {
            if entering {
                let clip_rect = match dir {
                    "from-right" => Rect::from_xywh(wf * (1.0 - p), 0.0, (wf * p).max(0.5), hf),
                    "from-top" => Rect::from_xywh(0.0, 0.0, wf, (hf * p).max(0.5)),
                    "from-bottom" => Rect::from_xywh(0.0, hf * (1.0 - p), wf, (hf * p).max(0.5)),
                    _ => Rect::from_xywh(0.0, 0.0, (wf * p).max(0.5), hf),
                };
                if let Some(r) = clip_rect {
                    if let Some(mut m) = Mask::new(w, h) {
                        let path = PathBuilder::from_rect(r);
                        m.fill_path(&path, FillRule::Winding, true, Transform::identity());
                        mask = Some(m);
                    }
                }
            }
        }
        "flip" => {
            let half = p < 0.5;
            if (entering && half) || (!entering && !half) {
                return Ok(());
            }
            let scale_axis = if entering {
                ((p - 0.5) * 2.0).max(0.02)
            } else {
                ((0.5 - p) * 2.0).max(0.02)
            };
            let cx = wf * 0.5;
            let cy = hf * 0.5;
            transform = match dir {
                "from-top" | "from-bottom" => Transform::from_translate(-cx, -cy)
                    .post_scale(1.0, scale_axis)
                    .post_translate(cx, cy),
                _ => Transform::from_translate(-cx, -cy)
                    .post_scale(scale_axis, 1.0)
                    .post_translate(cx, cy),
            };
        }
        "cube" => {
            let (sx, tx) = if entering {
                let s = p.max(0.02);
                match dir {
                    "from-left" => (s, 0.0),
                    _ => (s, wf * (1.0 - s)),
                }
            } else {
                let s = (1.0 - p).max(0.02);
                match dir {
                    "from-left" => (s, wf * (1.0 - s)),
                    _ => (s, 0.0),
                }
            };
            transform = Transform::from_scale(sx, 1.0).post_translate(tx, 0.0);
        }
        "iris" => {
            if entering {
                let cx = wf * 0.5;
                let cy = hf * 0.5;
                let max_r = cx.hypot(cy);
                let r = (max_r * p).max(1.0);
                if let Some(oval) = Rect::from_xywh(cx - r, cy - r, r * 2.0, r * 2.0) {
                    if let (Some(path), Some(mut m)) =
                        (PathBuilder::from_oval(oval), Mask::new(w, h))
                    {
                        m.fill_path(&path, FillRule::Winding, true, Transform::identity());
                        mask = Some(m);
                    }
                }
            }
        }
        "clockWipe" => {
            if entering {
                let cx = wf * 0.5;
                let cy = hf * 0.5;
                let max_r = cx.hypot(cy) + 2.0;
                let sweep = p * std::f32::consts::TAU;
                let steps = ((p * 64.0).ceil() as usize).max(4);
                let mut pb = PathBuilder::new();
                pb.move_to(cx, cy);
                for s in 0..=steps {
                    let ang = -std::f32::consts::FRAC_PI_2 + sweep * (s as f32 / steps as f32);
                    pb.line_to(cx + max_r * ang.cos(), cy + max_r * ang.sin());
                }
                pb.close();
                if let (Some(path), Some(mut m)) = (pb.finish(), Mask::new(w, h)) {
                    m.fill_path(&path, FillRule::Winding, true, Transform::identity());
                    mask = Some(m);
                }
            }
        }
        _ => {
            layer_opacity *= if entering { p } else { 1.0 - p };
        }
    }

    let paint = PixmapPaint {
        opacity: layer_opacity.clamp(0.0, 1.0),
        blend_mode: SkiaBlendMode::SourceOver,
        quality: tiny_skia::FilterQuality::Bilinear,
    };
    let active_mask = mask.as_ref().or(clip_mask);
    target.draw_pixmap(0, 0, layer.as_ref(), &paint, transform, active_mask);
    Ok(())
}

fn draw_light_leak_node(
    target: &mut Pixmap,
    rect: LayoutRect,
    leak: &LightLeakNodeProps,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let Some(bounds) = Rect::from_xywh(rect.x, rect.y, rect.width, rect.height) else {
        return;
    };
    let path = PathBuilder::from_rect(bounds);
    let p = leak.progress.clamp(0.0, 1.0);
    let envelope = (p * std::f64::consts::PI).sin().clamp(0.0, 1.0);
    let strength = (leak.intensity.clamp(0.0, 2.0) * envelope * f64::from(opacity)).clamp(0.0, 1.0);
    if strength <= 1e-4 {
        return;
    }

    let base_hue = (24.0 + leak.hue_shift + (leak.seed % 45) as f64).rem_euclid(360.0);
    let lobes: [(f32, f32, f32, f64); 3] = [
        (
            rect.x + rect.width * (0.15 + 0.70 * p as f32),
            rect.y + rect.height * 0.25,
            rect.width.max(rect.height) * 0.55,
            base_hue,
        ),
        (
            rect.x + rect.width * (0.85 - 0.55 * p as f32),
            rect.y + rect.height * 0.72,
            rect.width.max(rect.height) * 0.48,
            (base_hue + 28.0).rem_euclid(360.0),
        ),
        (
            rect.x + rect.width * (0.50 + 0.20 * ((p * std::f64::consts::TAU).sin() as f32)),
            rect.y + rect.height * 0.50,
            rect.width.max(rect.height) * 0.35,
            (base_hue + 52.0).rem_euclid(360.0),
        ),
    ];

    for (cx, cy, rad, hue) in lobes {
        let css = format!("hsl({hue:.1}, 95%, 60%)");
        let rgb = parse_css_color(&css).unwrap_or([1.0, 0.55, 0.18, 1.0]);
        let stops = vec![
            GradientStop::new(
                0.0,
                rgba_to_skia([rgb[0], rgb[1], rgb[2], strength * 0.85], 1.0),
            ),
            GradientStop::new(
                0.55,
                rgba_to_skia([rgb[0], rgb[1], rgb[2], strength * 0.32], 1.0),
            ),
            GradientStop::new(1.0, Color::TRANSPARENT),
        ];
        if let Some(shader) = RadialGradient::new(
            Point::from_xy(cx, cy),
            Point::from_xy(cx, cy),
            rad.max(1.0),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let paint = Paint {
                shader,
                blend_mode: SkiaBlendMode::Screen,
                anti_alias: true,
                ..Paint::default()
            };
            target.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                clip_mask,
            );
        }
    }
}

/// Clean-room Lottie JSON vector renderer supporting shape layers (`ty == 4`), rectangles (`rc`),
/// ellipses (`el`), solid fills (`fl`), strokes (`st`), and animated/static `ks` transforms.
fn draw_lottie_node(
    target: &mut Pixmap,
    rect: LayoutRect,
    media: &crate::scene::MediaNodeProps,
    opacity: f32,
    clip_mask: Option<&Mask>,
    assets: &mut AssetPrefetchCache,
) -> Result<(), CompError> {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return Ok(());
    }
    let json_val = if let Some(ref data) = media.lottie_data {
        data.clone()
    } else if !media.src.is_empty() {
        let bytes = assets.resolve_or_load(&media.src)?;
        serde_json::from_slice(&bytes).map_err(|e| CompError::Asset {
            path: media.src.clone(),
            message: format!("Invalid Lottie JSON: {e}"),
        })?
    } else {
        return Ok(());
    };

    let lw = json_val.get("w").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32;
    let lh = json_val.get("h").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32;
    let ip = json_val.get("ip").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let op = json_val.get("op").and_then(|v| v.as_f64()).unwrap_or(60.0);
    let span = (op - ip).max(1.0);
    let lottie_frame = if media.loop_media {
        ip + media.media_frame.rem_euclid(span)
    } else {
        (ip + media.media_frame).clamp(ip, op)
    };

    let sx = rect.width / lw.max(1.0);
    let sy = rect.height / lh.max(1.0);
    let base_transform = Transform::from_scale(sx, sy).post_translate(rect.x, rect.y);

    if let Some(layers) = json_val.get("layers").and_then(|v| v.as_array()) {
        for layer in layers.iter().rev() {
            let l_ip = layer.get("ip").and_then(|v| v.as_f64()).unwrap_or(ip);
            let l_op = layer.get("op").and_then(|v| v.as_f64()).unwrap_or(op);
            if lottie_frame < l_ip || lottie_frame > l_op {
                continue;
            }
            let ks = layer.get("ks");
            let pos = ks
                .and_then(|k| k.get("p"))
                .map(|p| sample_lottie_vec2(p, lottie_frame, [0.0, 0.0]))
                .unwrap_or([0.0, 0.0]);
            let anchor = ks
                .and_then(|k| k.get("a"))
                .map(|a| sample_lottie_vec2(a, lottie_frame, [0.0, 0.0]))
                .unwrap_or([0.0, 0.0]);
            let scale = ks
                .and_then(|k| k.get("s"))
                .map(|s| sample_lottie_vec2(s, lottie_frame, [100.0, 100.0]))
                .unwrap_or([100.0, 100.0]);
            let rot = ks
                .and_then(|k| k.get("r"))
                .map(|r| sample_lottie_scalar(r, lottie_frame, 0.0))
                .unwrap_or(0.0);
            let l_opac = ks
                .and_then(|k| k.get("o"))
                .map(|o| sample_lottie_scalar(o, lottie_frame, 100.0) / 100.0)
                .unwrap_or(1.0);

            let layer_tf = Transform::from_translate(-anchor[0], -anchor[1])
                .post_scale(scale[0] / 100.0, scale[1] / 100.0)
                .post_rotate(rot)
                .post_translate(pos[0], pos[1])
                .post_concat(base_transform);

            if let Some(shapes) = layer.get("shapes").and_then(|v| v.as_array()) {
                draw_lottie_shapes(
                    target,
                    shapes,
                    lottie_frame,
                    layer_tf,
                    (opacity * l_opac).clamp(0.0, 1.0),
                    clip_mask,
                );
            }
        }
    }
    Ok(())
}

fn draw_lottie_shapes(
    target: &mut Pixmap,
    items: &[serde_json::Value],
    frame: f64,
    transform: Transform,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    let mut paths: Vec<Path> = Vec::new();
    let mut fill_rgba: Option<[f64; 4]> = None;
    let mut stroke_rgba: Option<([f64; 4], f32)> = None;

    for item in items {
        let ty = item.get("ty").and_then(|v| v.as_str()).unwrap_or("");
        match ty {
            "gr" => {
                if let Some(sub) = item.get("it").and_then(|v| v.as_array()) {
                    draw_lottie_shapes(target, sub, frame, transform, opacity, clip_mask);
                }
            }
            "rc" => {
                let s = item
                    .get("s")
                    .map(|v| sample_lottie_vec2(v, frame, [50.0, 50.0]))
                    .unwrap_or([50.0, 50.0]);
                let p = item
                    .get("p")
                    .map(|v| sample_lottie_vec2(v, frame, [0.0, 0.0]))
                    .unwrap_or([0.0, 0.0]);
                let r = item
                    .get("r")
                    .map(|v| sample_lottie_scalar(v, frame, 0.0))
                    .unwrap_or(0.0);
                let lrect = LayoutRect {
                    x: p[0] - s[0] * 0.5,
                    y: p[1] - s[1] * 0.5,
                    width: s[0],
                    height: s[1],
                };
                if let Some(path) = build_rounded_rect_path(lrect, r) {
                    paths.push(path);
                }
            }
            "el" => {
                let s = item
                    .get("s")
                    .map(|v| sample_lottie_vec2(v, frame, [50.0, 50.0]))
                    .unwrap_or([50.0, 50.0]);
                let p = item
                    .get("p")
                    .map(|v| sample_lottie_vec2(v, frame, [0.0, 0.0]))
                    .unwrap_or([0.0, 0.0]);
                if let Some(r) = Rect::from_xywh(p[0] - s[0] * 0.5, p[1] - s[1] * 0.5, s[0], s[1]) {
                    if let Some(path) = PathBuilder::from_oval(r) {
                        paths.push(path);
                    }
                }
            }
            "fl" => {
                if let Some(c) = item.get("c").and_then(|v| sample_lottie_color(v, frame)) {
                    let fo = item
                        .get("o")
                        .map(|v| f64::from(sample_lottie_scalar(v, frame, 100.0)) / 100.0)
                        .unwrap_or(1.0);
                    fill_rgba = Some([c[0], c[1], c[2], (c[3] * fo).clamp(0.0, 1.0)]);
                }
            }
            "st" => {
                if let Some(c) = item.get("c").and_then(|v| sample_lottie_color(v, frame)) {
                    let w = item
                        .get("w")
                        .map(|v| sample_lottie_scalar(v, frame, 2.0))
                        .unwrap_or(2.0);
                    stroke_rgba = Some((c, w));
                }
            }
            _ => {}
        }
    }

    if let Some(rgba) = fill_rgba {
        let mut paint = Paint::default();
        paint.set_color(rgba_to_skia(rgba, opacity));
        paint.anti_alias = true;
        for path in &paths {
            target.fill_path(path, &paint, FillRule::Winding, transform, clip_mask);
        }
    }
    if let Some((rgba, sw)) = stroke_rgba {
        let mut paint = Paint::default();
        paint.set_color(rgba_to_skia(rgba, opacity));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: sw,
            ..Stroke::default()
        };
        for path in &paths {
            target.stroke_path(path, &paint, &stroke, transform, clip_mask);
        }
    }
}

fn sample_lottie_scalar(prop: &serde_json::Value, frame: f64, default: f32) -> f32 {
    let animated = prop.get("a").and_then(|v| v.as_u64()).unwrap_or(0) == 1;
    let Some(k) = prop.get("k") else {
        return default;
    };
    if !animated {
        if let Some(n) = k.as_f64() {
            return n as f32;
        }
        if let Some(arr) = k.as_array() {
            return arr
                .first()
                .and_then(|v| v.as_f64())
                .map(|n| n as f32)
                .unwrap_or(default);
        }
        return default;
    }
    let Some(kfs) = k.as_array() else {
        return default;
    };
    interpolate_lottie_keyframes(kfs, frame, 0, default)
}

fn sample_lottie_vec2(prop: &serde_json::Value, frame: f64, default: [f32; 2]) -> [f32; 2] {
    let animated = prop.get("a").and_then(|v| v.as_u64()).unwrap_or(0) == 1;
    let Some(k) = prop.get("k") else {
        return default;
    };
    if !animated {
        if let Some(arr) = k.as_array() {
            let x = arr
                .first()
                .and_then(|v| v.as_f64())
                .unwrap_or(f64::from(default[0])) as f32;
            let y = arr
                .get(1)
                .and_then(|v| v.as_f64())
                .unwrap_or(f64::from(default[1])) as f32;
            return [x, y];
        }
        return default;
    }
    let Some(kfs) = k.as_array() else {
        return default;
    };
    [
        interpolate_lottie_keyframes(kfs, frame, 0, default[0]),
        interpolate_lottie_keyframes(kfs, frame, 1, default[1]),
    ]
}

fn sample_lottie_color(prop: &serde_json::Value, frame: f64) -> Option<[f64; 4]> {
    let animated = prop.get("a").and_then(|v| v.as_u64()).unwrap_or(0) == 1;
    let k = prop.get("k")?;
    if !animated {
        let arr = k.as_array()?;
        let r = arr.first()?.as_f64()?;
        let g = arr.get(1)?.as_f64()?;
        let b = arr.get(2)?.as_f64()?;
        let a = arr.get(3).and_then(|v| v.as_f64()).unwrap_or(1.0);
        return Some([r, g, b, a]);
    }
    let kfs = k.as_array()?;
    Some([
        f64::from(interpolate_lottie_keyframes(kfs, frame, 0, 1.0)),
        f64::from(interpolate_lottie_keyframes(kfs, frame, 1, 1.0)),
        f64::from(interpolate_lottie_keyframes(kfs, frame, 2, 1.0)),
        f64::from(interpolate_lottie_keyframes(kfs, frame, 3, 1.0)),
    ])
}

fn interpolate_lottie_keyframes(
    kfs: &[serde_json::Value],
    frame: f64,
    axis: usize,
    default: f32,
) -> f32 {
    if kfs.is_empty() {
        return default;
    }
    let get_s = |kf: &serde_json::Value| -> Option<f32> {
        kf.get("s")
            .and_then(|s| s.as_array())
            .and_then(|arr| arr.get(axis))
            .and_then(|v| v.as_f64())
            .map(|n| n as f32)
    };
    let first_t = kfs[0].get("t").and_then(|v| v.as_f64()).unwrap_or(0.0);
    if frame <= first_t {
        return get_s(&kfs[0]).unwrap_or(default);
    }
    for pair in kfs.windows(2) {
        let t0 = pair[0].get("t").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let t1 = pair[1].get("t").and_then(|v| v.as_f64()).unwrap_or(t0);
        if frame <= t1 {
            let v0 = get_s(&pair[0]).unwrap_or(default);
            let v1 = get_s(&pair[1])
                .or_else(|| {
                    pair[0]
                        .get("e")
                        .and_then(|e| e.as_array())
                        .and_then(|arr| arr.get(axis))
                        .and_then(|v| v.as_f64())
                        .map(|n| n as f32)
                })
                .unwrap_or(v0);
            let p = if (t1 - t0).abs() < 1e-6 {
                1.0
            } else {
                ((frame - t0) / (t1 - t0)).clamp(0.0, 1.0) as f32
            };
            return v0 + (v1 - v0) * p;
        }
    }
    kfs.last().and_then(get_s).unwrap_or(default)
}

fn decode_png_bytes(bytes: &[u8]) -> Result<RgbaBuffer, CompError> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| CompError::Render(format!("PNG decode failed: {e}")))?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| CompError::Render(format!("PNG frame read failed: {e}")))?;
    let raw = &buf[..info.buffer_size()];
    let mut rgba = vec![0u8; (info.width * info.height * 4) as usize];
    match info.color_type {
        png::ColorType::Rgba => rgba.copy_from_slice(raw),
        png::ColorType::Rgb => {
            for (dst, src) in rgba
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(raw.as_chunks::<3>().0.iter())
            {
                *dst = [src[0], src[1], src[2], 255];
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for (dst, src) in rgba
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(raw.as_chunks::<2>().0.iter())
            {
                *dst = [src[0], src[0], src[0], src[1]];
            }
        }
        png::ColorType::Grayscale => {
            for (dst, &g) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(raw.iter()) {
                *dst = [g, g, g, 255];
            }
        }
        png::ColorType::Indexed => {
            return Err(CompError::Render(
                "Unexpected unexpanded indexed PNG.".into(),
            ));
        }
    }
    Ok(RgbaBuffer {
        width: info.width,
        height: info.height,
        rgba,
    })
}

fn draw_fitted_rgba(
    target: &mut Pixmap,
    src: &RgbaBuffer,
    rect: LayoutRect,
    object_fit: &str,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    if src.width == 0 || src.height == 0 || rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let Some(mut pm) = Pixmap::new(src.width, src.height) else {
        return;
    };
    let dst_bytes = pm.data_mut();
    for (dst, px) in dst_bytes
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.rgba.as_chunks::<4>().0.iter())
    {
        let a = f32::from(px[3]) / 255.0;
        dst[0] = (f32::from(px[0]) * a).round() as u8;
        dst[1] = (f32::from(px[1]) * a).round() as u8;
        dst[2] = (f32::from(px[2]) * a).round() as u8;
        dst[3] = px[3];
    }

    let sw = src.width as f32;
    let sh = src.height as f32;
    let (scale_x, scale_y, dx, dy) = match object_fit {
        "contain" => {
            let s = (rect.width / sw).min(rect.height / sh);
            (
                s,
                s,
                rect.x + (rect.width - sw * s) * 0.5,
                rect.y + (rect.height - sh * s) * 0.5,
            )
        }
        "cover" => {
            let s = (rect.width / sw).max(rect.height / sh);
            (
                s,
                s,
                rect.x + (rect.width - sw * s) * 0.5,
                rect.y + (rect.height - sh * s) * 0.5,
            )
        }
        _ => (rect.width / sw, rect.height / sh, rect.x, rect.y),
    };

    let paint = PixmapPaint {
        opacity,
        blend_mode: SkiaBlendMode::SourceOver,
        quality: tiny_skia::FilterQuality::Bilinear,
    };
    let tf = Transform::from_scale(scale_x, scale_y).post_translate(dx, dy);
    target.draw_pixmap(0, 0, pm.as_ref(), &paint, tf, clip_mask);
}

fn blit_straight_rgba(
    target: &mut Pixmap,
    src: &RgbaBuffer,
    dst_x: i32,
    dst_y: i32,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    if src.width == 0 || src.height == 0 {
        return;
    }
    let Some(mut pm) = Pixmap::new(src.width, src.height) else {
        return;
    };
    let dst_bytes = pm.data_mut();
    for (dst, px) in dst_bytes
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.rgba.as_chunks::<4>().0.iter())
    {
        let a = f32::from(px[3]) / 255.0;
        dst[0] = (f32::from(px[0]) * a).round() as u8;
        dst[1] = (f32::from(px[1]) * a).round() as u8;
        dst[2] = (f32::from(px[2]) * a).round() as u8;
        dst[3] = px[3];
    }
    let paint = PixmapPaint {
        opacity,
        blend_mode: SkiaBlendMode::SourceOver,
        quality: tiny_skia::FilterQuality::Nearest,
    };
    target.draw_pixmap(
        dst_x,
        dst_y,
        pm.as_ref(),
        &paint,
        Transform::identity(),
        clip_mask,
    );
}

fn draw_background(
    target: &mut Pixmap,
    rect: LayoutRect,
    radius: f32,
    bg: &str,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    let Some(path) = build_rounded_rect_path(rect, radius) else {
        return;
    };
    let trimmed = bg.trim();
    if let Some(inner) = strip_css_fn(trimmed, "linear-gradient") {
        if let Some(shader) = parse_linear_gradient(inner, rect, opacity) {
            let paint = Paint {
                shader,
                anti_alias: true,
                ..Paint::default()
            };
            target.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                clip_mask,
            );
            return;
        }
    }
    if let Some(inner) = strip_css_fn(trimmed, "radial-gradient") {
        if let Some(shader) = parse_radial_gradient(inner, rect, opacity) {
            let paint = Paint {
                shader,
                anti_alias: true,
                ..Paint::default()
            };
            target.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                clip_mask,
            );
            return;
        }
    }
    if let Some(rgba) = parse_css_color(trimmed) {
        let mut paint = Paint::default();
        paint.set_color(rgba_to_skia(rgba, opacity));
        paint.anti_alias = true;
        target.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            clip_mask,
        );
    }
}

fn draw_box_shadow(
    target: &mut Pixmap,
    rect: LayoutRect,
    radius: f32,
    shadow_str: &str,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    let tokens = split_css_tokens(shadow_str);
    let mut lengths: Vec<f32> = Vec::new();
    let mut color = [0.0f64, 0.0, 0.0, 0.45];
    for tok in tokens {
        if let Some(c) = parse_css_color(&tok) {
            color = c;
        } else if let Ok(v) = tok.trim_end_matches("px").parse::<f32>() {
            lengths.push(v);
        }
    }
    let ox = lengths.first().copied().unwrap_or(0.0);
    let oy = lengths.get(1).copied().unwrap_or(8.0);
    let blur = lengths.get(2).copied().unwrap_or(16.0).max(0.0);
    let spread = lengths.get(3).copied().unwrap_or(0.0);

    let shadow_rect = LayoutRect {
        x: rect.x + ox - spread,
        y: rect.y + oy - spread,
        width: (rect.width + spread * 2.0).max(1.0),
        height: (rect.height + spread * 2.0).max(1.0),
    };
    let Some(mut layer) = Pixmap::new(target.width(), target.height()) else {
        return;
    };
    if let Some(path) = build_rounded_rect_path(shadow_rect, (radius + spread).max(0.0)) {
        let mut paint = Paint::default();
        paint.set_color(rgba_to_skia(color, opacity));
        paint.anti_alias = true;
        layer.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        if blur > 0.5 {
            box_blur_pixmap(&mut layer, (blur * 0.5).round().clamp(1.0, 24.0) as usize);
        }
        let pp = PixmapPaint::default();
        target.draw_pixmap(0, 0, layer.as_ref(), &pp, Transform::identity(), clip_mask);
    }
}

fn parse_linear_gradient(
    inner: &str,
    rect: LayoutRect,
    opacity: f32,
) -> Option<tiny_skia::Shader<'static>> {
    let args = split_top_level_commas(inner);
    if args.len() < 2 {
        return None;
    }
    let mut angle_deg = 180.0f32;
    let mut stop_start_idx = 0usize;
    let first = args[0].trim().to_ascii_lowercase();
    if let Some(deg_str) = first.strip_suffix("deg") {
        if let Ok(a) = deg_str.trim().parse::<f32>() {
            angle_deg = a;
            stop_start_idx = 1;
        }
    } else if first.starts_with("to ") {
        angle_deg = match first.as_str() {
            "to top" => 0.0,
            "to right" => 90.0,
            "to bottom" => 180.0,
            "to left" => 270.0,
            "to top right" | "to right top" => 45.0,
            "to bottom right" | "to right bottom" => 135.0,
            "to bottom left" | "to left bottom" => 225.0,
            "to top left" | "to left top" => 315.0,
            _ => 180.0,
        };
        stop_start_idx = 1;
    }

    let stops = parse_gradient_stops(&args[stop_start_idx..], opacity);
    if stops.len() < 2 {
        return None;
    }

    // CSS angle: 0deg = bottom->top, 90deg = left->right, 180deg = top->bottom.
    let rad = (angle_deg - 90.0).to_radians();
    let dx = rad.cos();
    let dy = rad.sin();
    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5;
    let half_len = (rect.width * dx.abs() + rect.height * dy.abs()) * 0.5;

    let start = Point::from_xy(cx - dx * half_len, cy - dy * half_len);
    let end = Point::from_xy(cx + dx * half_len, cy + dy * half_len);
    LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity())
}

fn parse_radial_gradient(
    inner: &str,
    rect: LayoutRect,
    opacity: f32,
) -> Option<tiny_skia::Shader<'static>> {
    let args = split_top_level_commas(inner);
    if args.len() < 2 {
        return None;
    }
    let start_idx = if parse_css_color(args[0].split_whitespace().next().unwrap_or("")).is_none() {
        1
    } else {
        0
    };
    let stops = parse_gradient_stops(&args[start_idx..], opacity);
    if stops.len() < 2 {
        return None;
    }
    let center = Point::from_xy(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    let radius = (rect.width.hypot(rect.height) * 0.5).max(1.0);
    RadialGradient::new(
        center,
        center,
        radius,
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    )
}

fn parse_gradient_stops(raw_stops: &[String], opacity: f32) -> Vec<GradientStop> {
    let mut parsed: Vec<(Option<f32>, [f64; 4])> = Vec::new();
    for s in raw_stops {
        let tokens = split_css_tokens(s);
        let mut color: Option<[f64; 4]> = None;
        let mut pos: Option<f32> = None;
        for tok in tokens {
            if color.is_none() {
                if let Some(c) = parse_css_color(&tok) {
                    color = Some(c);
                    continue;
                }
            }
            if let Some(pct) = tok.strip_suffix('%').and_then(|v| v.parse::<f32>().ok()) {
                pos = Some((pct / 100.0).clamp(0.0, 1.0));
            }
        }
        if let Some(c) = color {
            parsed.push((pos, c));
        }
    }
    let n = parsed.len();
    if n < 2 {
        return Vec::new();
    }
    parsed
        .into_iter()
        .enumerate()
        .map(|(i, (pos, c))| {
            let p = pos.unwrap_or_else(|| i as f32 / (n - 1) as f32);
            GradientStop::new(p, rgba_to_skia(c, opacity))
        })
        .collect()
}

fn build_rounded_rect_path(rect: LayoutRect, radius: f32) -> Option<Path> {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    let r = radius.min(rect.width * 0.5).min(rect.height * 0.5).max(0.0);
    let mut pb = PathBuilder::new();
    if r <= 0.25 {
        let sk_rect = Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)?;
        pb.push_rect(sk_rect);
        return pb.finish();
    }
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.x + rect.width;
    let y1 = rect.y + rect.height;
    let k = r * 0.552_284_8;

    pb.move_to(x0 + r, y0);
    pb.line_to(x1 - r, y0);
    pb.cubic_to(x1 - r + k, y0, x1, y0 + r - k, x1, y0 + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    pb.line_to(x0 + r, y1);
    pb.cubic_to(x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r);
    pb.line_to(x0, y0 + r);
    pb.cubic_to(x0, y0 + r - k, x0 + r - k, y0, x0 + r, y0);
    pb.close();
    pb.finish()
}

fn build_clip_mask(
    width: u32,
    height: u32,
    rect: LayoutRect,
    radius: f32,
    parent: Option<&Mask>,
) -> Option<Mask> {
    let path = build_rounded_rect_path(rect, radius)?;
    let mut mask = Mask::new(width, height)?;
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
    if let Some(p) = parent {
        let m_data = mask.data_mut();
        let p_data = p.data();
        for (dst, &src) in m_data.iter_mut().zip(p_data.iter()) {
            *dst = ((u16::from(*dst) * u16::from(src)) / 255) as u8;
        }
    }
    Some(mask)
}

fn parse_css_transform(spec: &str, rect: LayoutRect) -> Transform {
    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5;
    let mut local = Transform::identity();

    let mut rest = spec.trim();
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().to_ascii_lowercase();
        let after = &rest[open + 1..];
        let Some(close) = after.find(')') else {
            break;
        };
        let args_str = &after[..close];
        let args: Vec<&str> = args_str
            .split([',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();

        match name.as_str() {
            "translate" => {
                let tx = args
                    .first()
                    .map(|a| parse_transform_len(a, rect.width))
                    .unwrap_or(0.0);
                let ty = args
                    .get(1)
                    .map(|a| parse_transform_len(a, rect.height))
                    .unwrap_or(0.0);
                local = local.pre_translate(tx, ty);
            }
            "translatex" => {
                let tx = args
                    .first()
                    .map(|a| parse_transform_len(a, rect.width))
                    .unwrap_or(0.0);
                local = local.pre_translate(tx, 0.0);
            }
            "translatey" => {
                let ty = args
                    .first()
                    .map(|a| parse_transform_len(a, rect.height))
                    .unwrap_or(0.0);
                local = local.pre_translate(0.0, ty);
            }
            "scale" => {
                let sx = args
                    .first()
                    .and_then(|a| a.parse::<f32>().ok())
                    .unwrap_or(1.0);
                let sy = args
                    .get(1)
                    .and_then(|a| a.parse::<f32>().ok())
                    .unwrap_or(sx);
                local = local.pre_scale(sx, sy);
            }
            "scalex" => {
                let sx = args
                    .first()
                    .and_then(|a| a.parse::<f32>().ok())
                    .unwrap_or(1.0);
                local = local.pre_scale(sx, 1.0);
            }
            "scaley" => {
                let sy = args
                    .first()
                    .and_then(|a| a.parse::<f32>().ok())
                    .unwrap_or(1.0);
                local = local.pre_scale(1.0, sy);
            }
            "rotate" => {
                if let Some(a) = args.first() {
                    let deg = parse_angle_deg(a);
                    local = local.pre_concat(Transform::from_rotate(deg));
                }
            }
            "skewx" => {
                if let Some(a) = args.first() {
                    let rad = parse_angle_deg(a).to_radians();
                    local = local.pre_concat(Transform::from_skew(rad.tan(), 0.0));
                }
            }
            "skewy" => {
                if let Some(a) = args.first() {
                    let rad = parse_angle_deg(a).to_radians();
                    local = local.pre_concat(Transform::from_skew(0.0, rad.tan()));
                }
            }
            _ => {}
        }

        rest = after[close + 1..].trim();
    }

    Transform::from_translate(-cx, -cy)
        .post_concat(local)
        .post_translate(cx, cy)
}

fn parse_transform_len(s: &str, basis: f32) -> f32 {
    if let Some(pct) = s.strip_suffix('%') {
        pct.trim().parse::<f32>().unwrap_or(0.0) * 0.01 * basis
    } else {
        s.trim_end_matches("px")
            .trim()
            .parse::<f32>()
            .unwrap_or(0.0)
    }
}

fn parse_angle_deg(s: &str) -> f32 {
    let lower = s.trim().to_ascii_lowercase();
    if let Some(r) = lower.strip_suffix("rad") {
        r.trim().parse::<f32>().unwrap_or(0.0).to_degrees()
    } else if let Some(t) = lower.strip_suffix("turn") {
        t.trim().parse::<f32>().unwrap_or(0.0) * 360.0
    } else {
        lower
            .trim_end_matches("deg")
            .trim()
            .parse::<f32>()
            .unwrap_or(0.0)
    }
}

fn parse_blend_mode(spec: Option<&str>) -> SkiaBlendMode {
    match spec.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("multiply") => SkiaBlendMode::Multiply,
        Some("screen") => SkiaBlendMode::Screen,
        Some("overlay") => SkiaBlendMode::Overlay,
        Some("darken") => SkiaBlendMode::Darken,
        Some("lighten") => SkiaBlendMode::Lighten,
        Some("difference") => SkiaBlendMode::Difference,
        Some("exclusion") => SkiaBlendMode::Exclusion,
        Some("color-dodge") => SkiaBlendMode::ColorDodge,
        Some("color-burn") => SkiaBlendMode::ColorBurn,
        Some("soft-light") => SkiaBlendMode::SoftLight,
        Some("hard-light") => SkiaBlendMode::HardLight,
        _ => SkiaBlendMode::SourceOver,
    }
}

fn apply_css_filters(pixmap: &mut Pixmap, filter_str: &str) {
    let mut rest = filter_str.trim();
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().to_ascii_lowercase();
        let after = &rest[open + 1..];
        let Some(close) = after.find(')') else {
            break;
        };
        let arg = after[..close].trim();
        match name.as_str() {
            "blur" => {
                let px = arg
                    .trim_end_matches("px")
                    .trim()
                    .parse::<f32>()
                    .unwrap_or(0.0);
                if px > 0.5 {
                    box_blur_pixmap(pixmap, px.round().clamp(1.0, 24.0) as usize);
                }
            }
            "brightness" => {
                let factor = parse_filter_factor(arg, 1.0);
                map_pixmap_rgb(pixmap, |r, g, b| (r * factor, g * factor, b * factor));
            }
            "contrast" => {
                let factor = parse_filter_factor(arg, 1.0);
                map_pixmap_rgb(pixmap, |r, g, b| {
                    (
                        (r - 0.5) * factor + 0.5,
                        (g - 0.5) * factor + 0.5,
                        (b - 0.5) * factor + 0.5,
                    )
                });
            }
            "grayscale" => {
                let amount = parse_filter_factor(arg, 1.0).clamp(0.0, 1.0);
                map_pixmap_rgb(pixmap, |r, g, b| {
                    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    (
                        r + (lum - r) * amount,
                        g + (lum - g) * amount,
                        b + (lum - b) * amount,
                    )
                });
            }
            "saturate" => {
                let amount = parse_filter_factor(arg, 1.0).max(0.0);
                map_pixmap_rgb(pixmap, |r, g, b| {
                    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    (
                        lum + (r - lum) * amount,
                        lum + (g - lum) * amount,
                        lum + (b - lum) * amount,
                    )
                });
            }
            _ => {}
        }
        rest = after[close + 1..].trim();
    }
}

fn parse_filter_factor(arg: &str, default: f32) -> f32 {
    if let Some(pct) = arg.strip_suffix('%') {
        pct.trim().parse::<f32>().unwrap_or(default * 100.0) / 100.0
    } else {
        arg.parse::<f32>().unwrap_or(default)
    }
}

fn map_pixmap_rgb<F>(pixmap: &mut Pixmap, f: F)
where
    F: Fn(f32, f32, f32) -> (f32, f32, f32),
{
    for px in pixmap.data_mut().as_chunks_mut::<4>().0 {
        let a = px[3];
        if a == 0 {
            continue;
        }
        let af = f32::from(a) / 255.0;
        let r = (f32::from(px[0]) / 255.0) / af;
        let g = (f32::from(px[1]) / 255.0) / af;
        let b = (f32::from(px[2]) / 255.0) / af;
        let (nr, ng, nb) = f(r, g, b);
        px[0] = (nr.clamp(0.0, 1.0) * af * 255.0).round() as u8;
        px[1] = (ng.clamp(0.0, 1.0) * af * 255.0).round() as u8;
        px[2] = (nb.clamp(0.0, 1.0) * af * 255.0).round() as u8;
    }
}

/// Deterministic separable 2-pass box blur on premultiplied RGBA8 pixmap.
fn box_blur_pixmap(pixmap: &mut Pixmap, radius: usize) {
    if radius == 0 {
        return;
    }
    let w = pixmap.width() as usize;
    let h = pixmap.height() as usize;
    let src = pixmap.data().to_vec();
    let mut tmp = vec![0u8; src.len()];
    let denom = (radius * 2 + 1) as u32;

    // Horizontal pass
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0u32; 4];
            for k in 0..=(radius * 2) {
                let sx = (x + k).saturating_sub(radius).min(w - 1);
                let idx = (y * w + sx) * 4;
                for c in 0..4 {
                    acc[c] += u32::from(src[idx + c]);
                }
            }
            let out_idx = (y * w + x) * 4;
            for c in 0..4 {
                tmp[out_idx + c] = (acc[c] / denom) as u8;
            }
        }
    }

    // Vertical pass
    let dst = pixmap.data_mut();
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0u32; 4];
            for k in 0..=(radius * 2) {
                let sy = (y + k).saturating_sub(radius).min(h - 1);
                let idx = (sy * w + x) * 4;
                for c in 0..4 {
                    acc[c] += u32::from(tmp[idx + c]);
                }
            }
            let out_idx = (y * w + x) * 4;
            for c in 0..4 {
                dst[out_idx + c] = (acc[c] / denom) as u8;
            }
        }
    }
}

fn rgba_to_skia(rgba: [f64; 4], opacity: f32) -> Color {
    Color::from_rgba(
        rgba[0].clamp(0.0, 1.0) as f32,
        rgba[1].clamp(0.0, 1.0) as f32,
        rgba[2].clamp(0.0, 1.0) as f32,
        (rgba[3] as f32 * opacity).clamp(0.0, 1.0),
    )
    .unwrap_or(Color::TRANSPARENT)
}

fn parse_font_weight(len: &CssLength) -> u16 {
    match len {
        CssLength::Number(n) => (*n as u16).clamp(100, 900),
        CssLength::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "bold" => 700,
            "semibold" | "semi-bold" => 600,
            "medium" => 500,
            "normal" => 400,
            "light" => 300,
            other => other.parse::<u16>().unwrap_or(400).clamp(100, 900),
        },
    }
}

fn strip_css_fn<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let lower = s.to_ascii_lowercase();
    let prefix = format!("{name}(");
    if lower.starts_with(&prefix) && s.ends_with(')') {
        Some(&s[prefix.len()..s.len() - 1])
    } else {
        None
    }
}

fn split_top_level_commas(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            ',' if depth == 0 => {
                out.push(s[start..idx].trim().to_string());
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start <= s.len() {
        let tail = s[start..].trim();
        if !tail.is_empty() {
            out.push(tail.to_string());
        }
    }
    out
}

fn split_css_tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for ch in s.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.push(ch);
            }
            ')' => {
                depth = (depth - 1).max(0);
                cur.push(ch);
            }
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}
