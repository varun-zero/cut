use crate::error::CompError;
use crate::html_layer::render_html_layer_node;
use crate::layout::{apply_text_transform_str, parse_px, LaidOutNode, LayoutRect};
use crate::math::parse_css_color;
use crate::scene::{
    AssetPrefetchCache, CanvasDrawOp, CssLength, LightLeakNodeProps, NodeStyle,
    ParticleFieldNodeProps, PostProcessNodeProps, RichTextSpan, SceneNode, SvgDocNodeProps,
    SvgPathNodeProps, TransitionNodeProps,
};
use crate::scene3d::render_scene3d;
use crate::stdlib::{parse_path, PathInstruction};
use cut_core::{
    GradientStop as CoreGradientStop, SvgData, TextAlign, TextClipData, TextGradient, TextShadow,
    TextSpan, TextSpanStyle,
};
use cut_gfx::{
    measure_text_clip, render_svg_clip_with_fonts, render_text_clip, FontManager, RgbaBuffer,
};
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
    italic: bool,
    font_family: String,
    text_align: TextAlign,
    line_height: f64,
    letter_spacing: f64,
    text_transform: Option<String>,
    text_shadow: Option<String>,
    white_space: Option<String>,
}

impl Default for InheritedTextStyle {
    fn default() -> Self {
        Self {
            color: [1.0, 1.0, 1.0, 1.0],
            font_size: 24.0,
            font_weight: 400,
            italic: false,
            font_family: "DejaVu Sans".to_string(),
            text_align: TextAlign::Left,
            line_height: 1.25,
            letter_spacing: 0.0,
            text_transform: None,
            text_shadow: None,
            white_space: None,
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
        if let Some(ref fs) = style.font_style {
            next.italic = matches!(
                fs.trim().to_ascii_lowercase().as_str(),
                "italic" | "oblique"
            );
        }
        if let Some(ref fam) = style.font_family {
            let trimmed = fam.trim();
            if !trimmed.is_empty() {
                next.font_family = trimmed.to_string();
            }
        }
        if let Some(ref ta) = style.text_align {
            next.text_align = match ta.trim().to_ascii_lowercase().as_str() {
                "center" => TextAlign::Center,
                "right" | "end" => TextAlign::Right,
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
        if let Some(ref tt) = style.text_transform {
            let clean = tt.trim().to_ascii_lowercase();
            if clean == "none" || clean.is_empty() {
                next.text_transform = None;
            } else {
                next.text_transform = Some(clean);
            }
        }
        if let Some(ref ts) = style.text_shadow {
            let clean = ts.trim();
            if clean.eq_ignore_ascii_case("none") || clean.is_empty() {
                next.text_shadow = None;
            } else {
                next.text_shadow = Some(clean.to_string());
            }
        }
        if let Some(ref ws) = style.white_space {
            let clean = ws.trim().to_ascii_lowercase();
            if !clean.is_empty() {
                next.white_space = Some(clean);
            }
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
            .map(|t| parse_css_transform(t, style.transform_origin.as_deref(), laid.abs_rect))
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
    let radii = resolve_border_radii(style, rect);
    let has_radius = radii.iter().any(|&r| r > 0.5);

    // Optional CSS clip-path (clips the node's own backdrop, shadow, fill, border, content, and children).
    let clip_path_mask = style.clip_path.as_deref().and_then(|cp| {
        if rect.width > 0.0 && rect.height > 0.0 {
            build_css_clip_path_mask(target.width(), target.height(), rect, cp, clip_mask)
        } else {
            None
        }
    });
    let self_mask = clip_path_mask.as_ref().or(clip_mask);

    // 0. Optional CSS backdrop-filter (e.g. frosted glass blur behind translucent cards).
    if let Some(ref bf) = style.backdrop_filter {
        if rect.width > 0.0 && rect.height > 0.0 && !bf.trim().eq_ignore_ascii_case("none") {
            draw_backdrop_filter(target, rect, radii, bf, opacity, self_mask);
        }
    }

    // 1. Box shadows (multi-layer, drawn underneath background fill).
    if let Some(ref shadow_str) = style.box_shadow {
        if rect.width > 0.0
            && rect.height > 0.0
            && !shadow_str.trim().eq_ignore_ascii_case("none")
        {
            draw_box_shadows(target, rect, radii, shadow_str, opacity, self_mask);
        }
    }

    // 2. Background fill (backgroundColor + multi-layer linear/radial/conic gradients + tiled backgroundSize).
    // Skip painting box background when `background-clip: text` is active so gradient paints only inside glyphs.
    if rect.width > 0.0 && rect.height > 0.0 && !is_bg_clip_text(style) {
        draw_background_spec(target, rect, radii, style, opacity, self_mask);
    }

    // 3. Border stroke (shorthand `border`, per-side `borderTop/Right/Bottom/Left`, and uniform rounded borders).
    if rect.width > 0.0 && rect.height > 0.0 {
        draw_borders(target, rect, radii, style, opacity, self_mask);
    }

    // 4. Optional rounded-rect / overflow:hidden child & leaf clip mask.
    let overflow_hidden = matches!(style.overflow.as_deref(), Some("hidden" | "clip")) || has_radius;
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
                    | "svg"
                    | "svg_path"
                    | "scene3d"
                    | "html_layer"
            )) {
        build_clip_mask_corners(target.width(), target.height(), rect, radii, self_mask)
    } else {
        None
    };
    let active_mask = local_clip_mask.as_ref().or(self_mask);

    // 5. Leaf content rendering by node kind.
    match laid.node.kind.as_str() {
        "text" => {
            let has_text = laid.node.text.as_deref().is_some_and(|t| !t.is_empty())
                || !laid.node.rich_spans.is_empty();
            if has_text {
                draw_text_node(
                    target,
                    inset_by_padding(rect, style),
                    &laid.node,
                    text_style,
                    opacity,
                    active_mask,
                    ctx.fonts,
                )?;
            }
        }
        "svg" => {
            if let Some(ref svg_doc) = laid.node.svg_doc {
                draw_svg_doc_node(target, rect, svg_doc, opacity, active_mask, ctx.fonts)?;
            }
        }
        "canvas2d" => {
            draw_canvas2d_node(target, laid, opacity, active_mask, ctx.fonts)?;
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
        "particles" => {
            if let Some(ref pfield) = laid.node.particles {
                draw_particles_node(target, rect, pfield, opacity, active_mask);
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

    // 7. Native cinematic post-processing pass (works both as wrapper around children and as overlay sibling).
    if laid.node.kind == "post_process" {
        if let Some(ref pp) = laid.node.post_process {
            apply_post_process_node(target, pp, opacity);
        }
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
    if let Some(v) = parse_px(&style.padding_inline) {
        left = v;
        right = v;
    }
    if let Some(v) = parse_px(&style.padding_block) {
        top = v;
        bottom = v;
    }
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

fn build_rich_text_spans(
    node: &SceneNode,
    text_style: &InheritedTextStyle,
    opacity: f32,
) -> Vec<TextSpan> {
    if !node.rich_spans.is_empty() {
        return node
            .rich_spans
            .iter()
            .map(|rs: &RichTextSpan| {
                let tt = rs
                    .style
                    .text_transform
                    .as_deref()
                    .or(text_style.text_transform.as_deref());
                let span_text = apply_text_transform_str(&rs.text, tt);
                let span_op = rs.style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
                let span_color = rs
                    .style
                    .color
                    .as_deref()
                    .and_then(parse_css_color)
                    .map(|mut rgba| {
                        rgba[3] = (rgba[3] * f64::from(opacity) * span_op).clamp(0.0, 1.0);
                        rgba
                    })
                    .or_else(|| {
                        if span_op < 0.999 {
                            let mut rgba = text_style.color;
                            rgba[3] = (rgba[3] * f64::from(opacity) * span_op).clamp(0.0, 1.0);
                            Some(rgba)
                        } else {
                            None
                        }
                    });
                let span_italic = rs.style.font_style.as_deref().map(|fs| {
                    matches!(
                        fs.trim().to_ascii_lowercase().as_str(),
                        "italic" | "oblique"
                    )
                });
                let span_family = rs
                    .style
                    .font_family
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                TextSpan {
                    text: span_text,
                    style: TextSpanStyle {
                        font_family: span_family,
                        font_size: parse_px(&rs.style.font_size).map(|p| f64::from(p).max(6.0)),
                        weight: rs.style.font_weight.as_ref().map(parse_font_weight),
                        italic: span_italic,
                        width_stretch: None,
                        color: span_color,
                        tracking: parse_px(&rs.style.letter_spacing).map(f64::from),
                        opentype_features: Vec::new(),
                    },
                }
            })
            .collect();
    }

    let raw = node.text.as_deref().unwrap_or("");
    let transformed = apply_text_transform_str(raw, text_style.text_transform.as_deref());
    vec![TextSpan {
        text: transformed,
        style: TextSpanStyle::default(),
    }]
}

fn parse_text_shadow(spec: &str, opacity: f32) -> Option<TextShadow> {
    let first_layer = split_top_level_commas(spec).into_iter().next()?;
    let tokens = split_css_tokens(&first_layer);
    let mut lengths: Vec<f64> = Vec::new();
    let mut color = [0.0f64, 0.0, 0.0, 0.6];
    for tok in tokens {
        if let Some(c) = parse_css_color(&tok) {
            color = c;
        } else if let Ok(v) = tok.trim_end_matches("px").parse::<f64>() {
            lengths.push(v);
        }
    }
    if lengths.len() < 2 {
        return None;
    }
    color[3] = (color[3] * f64::from(opacity)).clamp(0.0, 1.0);
    Some(TextShadow {
        color,
        offset_x: lengths[0],
        offset_y: lengths[1],
        blur: lengths.get(2).copied().unwrap_or(0.0).max(0.0),
    })
}

fn is_bg_clip_text(style: &NodeStyle) -> bool {
    style
        .background_clip
        .as_deref()
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("text"))
}

fn parse_text_gradient(style: &NodeStyle, opacity: f32) -> Option<TextGradient> {
    if !is_bg_clip_text(style) {
        return None;
    }
    let raw = style
        .background_image
        .as_deref()
        .or(style.background.as_deref())?
        .trim();
    let first_layer = split_top_level_commas(raw).into_iter().next()?;
    let inner = strip_css_fn(first_layer.trim(), "linear-gradient")
        .or_else(|| strip_css_fn(first_layer.trim(), "repeating-linear-gradient"))?;
    let args = split_top_level_commas(inner);
    if args.len() < 2 {
        return None;
    }
    let mut css_deg = 180.0f64;
    let mut stop_start_idx = 0usize;
    let first = args[0].trim().to_ascii_lowercase();
    if let Some(deg_str) = first.strip_suffix("deg") {
        if let Ok(a) = deg_str.trim().parse::<f64>() {
            css_deg = a;
            stop_start_idx = 1;
        }
    } else if first.starts_with("to ") {
        css_deg = match first.as_str() {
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
    let skia_stops = parse_gradient_stops(&args[stop_start_idx..], opacity);
    if skia_stops.len() < 2 {
        return None;
    }
    let stops = skia_stops
        .into_iter()
        .map(|s| {
            let c = s.color();
            CoreGradientStop {
                offset: f64::from(s.position()),
                color: [
                    f64::from(c.red()),
                    f64::from(c.green()),
                    f64::from(c.blue()),
                    f64::from(c.alpha()),
                ],
            }
        })
        .collect();
    Some(TextGradient {
        angle_deg: css_deg - 90.0,
        stops,
    })
}

fn draw_text_node(
    target: &mut Pixmap,
    rect: LayoutRect,
    node: &SceneNode,
    text_style: &InheritedTextStyle,
    opacity: f32,
    clip_mask: Option<&Mask>,
    fonts: &mut FontManager,
) -> Result<(), CompError> {
    let gradient_fill = parse_text_gradient(&node.style, opacity);
    let mut color = text_style.color;
    color[3] = (color[3] * f64::from(opacity)).clamp(0.0, 1.0);
    let mut spans = build_rich_text_spans(node, text_style, opacity);
    if gradient_fill.is_some() {
        // Ensure glyph coverage mask is opaque so gradient fill paints across text-transparent glyphs.
        color = [1.0, 1.0, 1.0, f64::from(opacity).clamp(0.0, 1.0)];
        for sp in &mut spans {
            sp.style.color = None;
        }
    }
    let shadow = text_style
        .text_shadow
        .as_deref()
        .and_then(|s| parse_text_shadow(s, opacity));

    let mut data = TextClipData {
        spans,
        font_family: text_style.font_family.clone(),
        font_size: text_style.font_size,
        weight: text_style.font_weight,
        italic: text_style.italic,
        color,
        tracking: text_style.letter_spacing,
        leading: text_style.line_height,
        align: text_style.text_align,
        box_width: Some(1.0),
        box_height: Some(1.0),
        auto_fit: false,
        stroke: None,
        shadow,
        background: None,
        gradient_fill,
        text_on_path: None,
        animator: None,
    };

    let no_wrap = matches!(text_style.white_space.as_deref(), Some("nowrap" | "pre"));
    let mut box_w_f = rect.width.ceil().max(8.0);
    let mut dst_x = rect.x;
    if no_wrap {
        let (natural_w, _) = measure_text_clip(&data, None, fonts);
        if natural_w > box_w_f {
            let extra = natural_w - box_w_f;
            match text_style.text_align {
                TextAlign::Center => dst_x -= extra * 0.5,
                TextAlign::Right => dst_x -= extra,
                _ => {}
            }
            box_w_f = natural_w.ceil();
        }
    }

    let w = box_w_f as u32;
    let h = rect
        .height
        .ceil()
        .max((text_style.font_size * 1.4).ceil() as f32) as u32;

    let pad = data
        .shadow
        .map(|sh| {
            (sh.blur.abs().ceil() + sh.offset_x.abs().ceil().max(sh.offset_y.abs().ceil()) + 4.0)
                .clamp(0.0, 48.0) as u32
        })
        .unwrap_or(0);

    let render_w = w.saturating_add(pad.saturating_mul(2));
    let render_h = h.saturating_add(pad.saturating_mul(2));
    if pad > 0 {
        data.box_width = Some(f64::from(w) / f64::from(render_w));
        data.box_height = Some(f64::from(h) / f64::from(render_h));
    }

    let buf = render_text_clip(&data, render_w, render_h, 0, fonts)
        .map_err(|e| CompError::Render(e.to_string()))?;
    blit_straight_rgba(
        target,
        &buf,
        dst_x.round() as i32 - pad as i32,
        rect.y.round() as i32 - pad as i32,
        1.0,
        clip_mask,
    );
    Ok(())
}

fn draw_svg_doc_node(
    target: &mut Pixmap,
    rect: LayoutRect,
    spec: &SvgDocNodeProps,
    opacity: f32,
    clip_mask: Option<&Mask>,
    fonts: &FontManager,
) -> Result<(), CompError> {
    if spec.xml.trim().is_empty() || rect.width <= 0.0 || rect.height <= 0.0 {
        return Ok(());
    }
    let w = rect.width.ceil().max(1.0) as u32;
    let h = rect.height.ceil().max(1.0) as u32;
    let svg_data = SvgData {
        xml: spec.xml.clone(),
        preserve_aspect: spec.preserve_aspect,
    };
    let buf = render_svg_clip_with_fonts(&svg_data, w, h, fonts)
        .map_err(|e| CompError::Render(e.to_string()))?;
    draw_fitted_rgba(target, &buf, rect, "fill", opacity, clip_mask);
    Ok(())
}

#[derive(Debug, Clone)]
enum CanvasPathCmd {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Arc {
        cx: f32,
        cy: f32,
        r: f32,
        start: f32,
        end: f32,
        ccw: bool,
    },
    Rect(f32, f32, f32, f32),
    RoundRect(f32, f32, f32, f32, f32),
    Close,
}

#[derive(Debug, Clone)]
struct CanvasState {
    fill_color: [f64; 4],
    stroke_color: [f64; 4],
    line_width: f32,
    line_cap: LineCap,
    line_join: LineJoin,
    line_dash: Vec<f32>,
    line_dash_offset: f32,
    global_alpha: f32,
    transform: Transform,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            fill_color: [1.0, 1.0, 1.0, 1.0],
            stroke_color: [1.0, 1.0, 1.0, 1.0],
            line_width: 1.0,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            line_dash: Vec::new(),
            line_dash_offset: 0.0,
            global_alpha: 1.0,
            transform: Transform::identity(),
        }
    }
}

fn build_canvas_path(cmds: &[CanvasPathCmd]) -> Option<Path> {
    if cmds.is_empty() {
        return None;
    }
    let mut pb = PathBuilder::new();
    for cmd in cmds {
        match *cmd {
            CanvasPathCmd::MoveTo(x, y) => pb.move_to(x, y),
            CanvasPathCmd::LineTo(x, y) => pb.line_to(x, y),
            CanvasPathCmd::QuadTo(cpx, cpy, x, y) => pb.quad_to(cpx, cpy, x, y),
            CanvasPathCmd::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                pb.cubic_to(c1x, c1y, c2x, c2y, x, y);
            }
            CanvasPathCmd::Arc {
                cx,
                cy,
                r,
                start,
                end,
                ccw,
            } => append_arc_to_path(&mut pb, cx, cy, r, start, end, ccw),
            CanvasPathCmd::Rect(x, y, w, h) => {
                if let Some(r) = Rect::from_xywh(x, y, w, h) {
                    pb.push_rect(r);
                }
            }
            CanvasPathCmd::RoundRect(x, y, w, h, rad) => {
                push_rounded_rect_to_builder(
                    &mut pb,
                    LayoutRect {
                        x,
                        y,
                        width: w,
                        height: h,
                    },
                    [rad; 4],
                );
            }
            CanvasPathCmd::Close => pb.close(),
        }
    }
    pb.finish()
}

fn make_canvas_stroke(state: &CanvasState) -> Stroke {
    let dash = if state.line_dash.len() >= 2 {
        StrokeDash::new(state.line_dash.clone(), state.line_dash_offset)
    } else if state.line_dash.len() == 1 && state.line_dash[0] > 0.0 {
        StrokeDash::new(
            vec![state.line_dash[0], state.line_dash[0]],
            state.line_dash_offset,
        )
    } else {
        None
    };
    Stroke {
        width: state.line_width,
        line_cap: state.line_cap,
        line_join: state.line_join,
        dash,
        ..Stroke::default()
    }
}

fn parse_canvas_font(font: &str) -> (f64, u16, bool, String) {
    let mut size = 16.0f64;
    let mut weight = 400u16;
    let mut italic = false;
    let mut family = "DejaVu Sans".to_string();
    let trimmed = font.trim();
    if trimmed.is_empty() {
        return (size, weight, italic, family);
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let mut size_idx: Option<usize> = None;
    for (idx, tok) in tokens.iter().enumerate() {
        let lower = tok.to_ascii_lowercase();
        if lower == "italic" || lower == "oblique" {
            italic = true;
        } else if lower == "bold" {
            weight = 700;
        } else if let Ok(w) = lower.parse::<u16>() {
            if (100..=900).contains(&w) {
                weight = w;
            }
        } else if let Some(px_str) = lower.split('/').next().and_then(|s| s.strip_suffix("px")) {
            if let Ok(px) = px_str.parse::<f64>() {
                size = px.max(6.0);
                size_idx = Some(idx);
                break;
            }
        }
    }
    if let Some(idx) = size_idx {
        if idx + 1 < tokens.len() {
            let fam = tokens[idx + 1..].join(" ");
            if !fam.trim().is_empty() {
                family = fam;
            }
        }
    }
    (size, weight, italic, family)
}

fn draw_canvas2d_node(
    target: &mut Pixmap,
    laid: &LaidOutNode,
    opacity: f32,
    clip_mask: Option<&Mask>,
    fonts: &mut FontManager,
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

    let mut state = CanvasState::default();
    let mut stack: Vec<CanvasState> = Vec::new();
    let mut path_cmds: Vec<CanvasPathCmd> = Vec::new();

    for op in &laid.node.canvas_ops {
        match op {
            CanvasDrawOp::BeginPath => path_cmds.clear(),
            CanvasDrawOp::ClosePath => path_cmds.push(CanvasPathCmd::Close),
            CanvasDrawOp::MoveTo { x, y } => {
                path_cmds.push(CanvasPathCmd::MoveTo(*x as f32, *y as f32));
            }
            CanvasDrawOp::LineTo { x, y } => {
                path_cmds.push(CanvasPathCmd::LineTo(*x as f32, *y as f32));
            }
            CanvasDrawOp::QuadraticCurveTo { cpx, cpy, x, y } => {
                path_cmds.push(CanvasPathCmd::QuadTo(
                    *cpx as f32,
                    *cpy as f32,
                    *x as f32,
                    *y as f32,
                ));
            }
            CanvasDrawOp::BezierCurveTo {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => {
                path_cmds.push(CanvasPathCmd::CubicTo(
                    *cp1x as f32,
                    *cp1y as f32,
                    *cp2x as f32,
                    *cp2y as f32,
                    *x as f32,
                    *y as f32,
                ));
            }
            CanvasDrawOp::Arc {
                x,
                y,
                radius,
                start_angle,
                end_angle,
                counterclockwise,
            } => {
                path_cmds.push(CanvasPathCmd::Arc {
                    cx: *x as f32,
                    cy: *y as f32,
                    r: (*radius as f32).max(0.0),
                    start: *start_angle as f32,
                    end: *end_angle as f32,
                    ccw: *counterclockwise,
                });
            }
            CanvasDrawOp::Rect {
                x,
                y,
                width,
                height,
            } => {
                path_cmds.push(CanvasPathCmd::Rect(
                    *x as f32,
                    *y as f32,
                    *width as f32,
                    *height as f32,
                ));
            }
            CanvasDrawOp::RoundRect {
                x,
                y,
                width,
                height,
                radius,
            } => {
                path_cmds.push(CanvasPathCmd::RoundRect(
                    *x as f32,
                    *y as f32,
                    *width as f32,
                    *height as f32,
                    (*radius as f32).max(0.0),
                ));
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
                    paint.set_color(rgba_to_skia(state.fill_color, state.global_alpha));
                    paint.anti_alias = true;
                    pm.fill_rect(r, &paint, state.transform, None);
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
                        paint.set_color(rgba_to_skia(state.stroke_color, state.global_alpha));
                        paint.anti_alias = true;
                        let stroke = make_canvas_stroke(&state);
                        pm.stroke_path(&path, &paint, &stroke, state.transform, None);
                    }
                }
            }
            CanvasDrawOp::ClearRect {
                x,
                y,
                width,
                height,
            } => {
                if let Some(r) =
                    Rect::from_xywh(*x as f32, *y as f32, *width as f32, *height as f32)
                {
                    let mut paint = Paint::default();
                    paint.set_color(Color::TRANSPARENT);
                    paint.blend_mode = SkiaBlendMode::Clear;
                    pm.fill_rect(r, &paint, state.transform, None);
                }
            }
            CanvasDrawOp::SetFillStyle { color } => {
                if let Some(c) = parse_css_color(color) {
                    state.fill_color = c;
                }
            }
            CanvasDrawOp::SetStrokeStyle { color } => {
                if let Some(c) = parse_css_color(color) {
                    state.stroke_color = c;
                }
            }
            CanvasDrawOp::SetLineWidth { width } => {
                state.line_width = (*width as f32).max(0.1);
            }
            CanvasDrawOp::SetLineCap { cap } => {
                state.line_cap = match cap.trim().to_ascii_lowercase().as_str() {
                    "round" => LineCap::Round,
                    "square" => LineCap::Square,
                    _ => LineCap::Butt,
                };
            }
            CanvasDrawOp::SetLineJoin { join } => {
                state.line_join = match join.trim().to_ascii_lowercase().as_str() {
                    "round" => LineJoin::Round,
                    "bevel" => LineJoin::Bevel,
                    _ => LineJoin::Miter,
                };
            }
            CanvasDrawOp::SetLineDash { segments } => {
                state.line_dash = segments
                    .iter()
                    .filter_map(|&v| {
                        if v.is_finite() && v >= 0.0 {
                            Some(v as f32)
                        } else {
                            None
                        }
                    })
                    .collect();
            }
            CanvasDrawOp::SetLineDashOffset { offset } => {
                if offset.is_finite() {
                    state.line_dash_offset = *offset as f32;
                }
            }
            CanvasDrawOp::SetGlobalAlpha { alpha } => {
                state.global_alpha = (*alpha as f32).clamp(0.0, 1.0);
            }
            CanvasDrawOp::Save => stack.push(state.clone()),
            CanvasDrawOp::Restore => {
                if let Some(prev) = stack.pop() {
                    state = prev;
                }
            }
            CanvasDrawOp::Translate { x, y } => {
                state.transform = state.transform.pre_translate(*x as f32, *y as f32);
            }
            CanvasDrawOp::Scale { x, y } => {
                state.transform = state.transform.pre_scale(*x as f32, *y as f32);
            }
            CanvasDrawOp::Rotate { angle } => {
                let deg = (*angle as f32).to_degrees();
                state.transform = state.transform.pre_concat(Transform::from_rotate(deg));
            }
            CanvasDrawOp::FillText {
                text,
                x,
                y,
                font,
                align,
            } => {
                if !text.is_empty() {
                    let (font_size, weight, italic, font_family) = parse_canvas_font(font);
                    let mut col = state.fill_color;
                    col[3] = (col[3] * f64::from(state.global_alpha)).clamp(0.0, 1.0);
                    let text_align = match align.trim().to_ascii_lowercase().as_str() {
                        "center" => TextAlign::Center,
                        "right" | "end" => TextAlign::Right,
                        _ => TextAlign::Left,
                    };
                    let data = TextClipData {
                        spans: vec![TextSpan {
                            text: text.clone(),
                            style: TextSpanStyle::default(),
                        }],
                        font_family,
                        font_size,
                        weight,
                        italic,
                        color: col,
                        tracking: 0.0,
                        leading: 1.2,
                        align: text_align,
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
                    let (mw, mh) = measure_text_clip(&data, None, fonts);
                    let tw = mw.ceil().max(8.0) as u32;
                    let th = mh.ceil().max((font_size * 1.4).ceil() as f32) as u32;
                    if let Ok(buf) = render_text_clip(&data, tw, th, 0, fonts) {
                        if let Some(mut tpm) = Pixmap::new(buf.width, buf.height) {
                            let dst_bytes = tpm.data_mut();
                            for (dst, px) in dst_bytes
                                .as_chunks_mut::<4>()
                                .0
                                .iter_mut()
                                .zip(buf.rgba.as_chunks::<4>().0.iter())
                            {
                                let a = f32::from(px[3]) / 255.0;
                                dst[0] = (f32::from(px[0]) * a).round() as u8;
                                dst[1] = (f32::from(px[1]) * a).round() as u8;
                                dst[2] = (f32::from(px[2]) * a).round() as u8;
                                dst[3] = px[3];
                            }
                            let dx = match text_align {
                                TextAlign::Center => *x as f32 - tw as f32 * 0.5,
                                TextAlign::Right => *x as f32 - tw as f32,
                                _ => *x as f32,
                            };
                            // HTML Canvas fillText y is baseline; offset upward by ~0.82 * font_size.
                            let dy = *y as f32 - (font_size as f32 * 0.82);
                            let tf = state.transform.pre_translate(dx, dy);
                            let pp = PixmapPaint {
                                opacity: 1.0,
                                blend_mode: SkiaBlendMode::SourceOver,
                                quality: tiny_skia::FilterQuality::Bilinear,
                            };
                            pm.draw_pixmap(0, 0, tpm.as_ref(), &pp, tf, None);
                        }
                    }
                }
            }
            CanvasDrawOp::Fill => {
                if let Some(path) = build_canvas_path(&path_cmds) {
                    let mut paint = Paint::default();
                    paint.set_color(rgba_to_skia(state.fill_color, state.global_alpha));
                    paint.anti_alias = true;
                    pm.fill_path(&path, &paint, FillRule::Winding, state.transform, None);
                }
            }
            CanvasDrawOp::Stroke => {
                if let Some(path) = build_canvas_path(&path_cmds) {
                    let mut paint = Paint::default();
                    paint.set_color(rgba_to_skia(state.stroke_color, state.global_alpha));
                    paint.anti_alias = true;
                    let stroke = make_canvas_stroke(&state);
                    pm.stroke_path(&path, &paint, &stroke, state.transform, None);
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

fn fnv1a_seed(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn hash_f32(seed: u64, salt: u64) -> f32 {
    let mut z = seed.wrapping_add(salt.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    ((z >> 40) as f32) / ((1u32 << 24) as f32)
}

/// Deterministic, frame-scrubbable native particle field renderer (`<Particles />`).
fn draw_particles_node(
    target: &mut Pixmap,
    rect: LayoutRect,
    spec: &ParticleFieldNodeProps,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 || opacity <= 1e-4 || spec.count == 0 {
        return;
    }
    let count = spec.count.min(400);
    let seed_hash = fnv1a_seed(spec.seed.as_bytes());
    let mut palette: Vec<[f64; 4]> = spec
        .colors
        .iter()
        .filter_map(|c| parse_css_color(c))
        .collect();
    if palette.is_empty() {
        palette.push([0.40, 0.85, 1.0, 1.0]);
        palette.push([0.75, 0.55, 1.0, 1.0]);
        palette.push([1.0, 1.0, 1.0, 1.0]);
    }

    let t = (spec.frame / spec.fps.max(1.0) * spec.speed) as f32;
    let min_sz = spec.min_size.max(0.5) as f32;
    let max_sz = spec.max_size.max(spec.min_size).max(0.5) as f32;
    let glow = spec.glow.clamp(0.0, 2.0) as f32;
    let tau = std::f32::consts::TAU;
    let mode = spec.mode.trim().to_ascii_lowercase();

    for i in 0..count {
        let base = u64::from(i) * 6;
        let u0 = hash_f32(seed_hash, base);
        let u1 = hash_f32(seed_hash, base + 1);
        let u2 = hash_f32(seed_hash, base + 2);
        let u3 = hash_f32(seed_hash, base + 3);
        let u4 = hash_f32(seed_hash, base + 4);
        let u5 = hash_f32(seed_hash, base + 5);

        let mut rad = min_sz + (max_sz - min_sz) * u5;
        let (nx, ny, alpha, blend) = match mode.as_str() {
            "embers" => {
                let speed_y = 0.10 + u2 * 0.24;
                let y = (u1 - t * speed_y).rem_euclid(1.0);
                let sway = 0.035 * (t * (1.4 + u3 * 2.2) + u4 * tau).sin();
                let x = (u0 + sway).rem_euclid(1.0);
                let life_fade = (y * 3.5).min(1.0) * ((1.0 - y) * 3.0).min(1.0);
                let flicker = 0.65 + 0.35 * (t * (4.0 + u3 * 5.0) + u4 * tau).sin();
                (x, y, (life_fade * flicker).clamp(0.0, 1.0), SkiaBlendMode::Screen)
            }
            "snow" => {
                let speed_y = 0.05 + u2 * 0.14;
                let y = (u1 + t * speed_y).rem_euclid(1.0);
                let sway = 0.03 * (t * (0.9 + u3 * 1.4) + u4 * tau).sin();
                let x = (u0 + sway).rem_euclid(1.0);
                let a = 0.45 + 0.45 * u5;
                (x, y, a, SkiaBlendMode::SourceOver)
            }
            "bokeh" => {
                rad *= 2.4;
                let vx = (u2 - 0.5) * 0.06;
                let vy = (u3 - 0.5) * 0.05;
                let x = (u0 + t * vx).rem_euclid(1.0);
                let y = (u1 + t * vy).rem_euclid(1.0);
                let pulse = 0.20 + 0.24 * (0.5 + 0.5 * (t * (0.7 + u4) + u5 * tau).sin());
                (x, y, pulse, SkiaBlendMode::Screen)
            }
            "burst" => {
                let angle = u0 * tau;
                let spd = 0.14 + u1 * 0.62;
                let elapsed = t.max(0.0);
                let dist = (1.0 - (-elapsed * 2.1).exp()) * spd;
                let x = 0.5 + angle.cos() * dist;
                let y = 0.5 + angle.sin() * dist + 0.08 * elapsed * elapsed;
                let fade = (1.0 - elapsed * 0.42).clamp(0.0, 1.0);
                (x, y, fade * (0.55 + 0.45 * u4), SkiaBlendMode::Screen)
            }
            _ => {
                let vx = (u2 - 0.5) * 0.08;
                let vy = (u3 - 0.5) * 0.08;
                let x = (u0 + t * vx).rem_euclid(1.0);
                let y = (u1 + t * vy).rem_euclid(1.0);
                let twinkle = 0.45 + 0.55 * (0.5 + 0.5 * (t * (1.2 + u4 * 2.4) + u5 * tau).sin());
                (x, y, twinkle, SkiaBlendMode::Screen)
            }
        };

        let eff_alpha = (alpha * opacity).clamp(0.0, 1.0);
        if eff_alpha <= 1e-3 || !(-0.15..=1.15).contains(&nx) || !(-0.15..=1.15).contains(&ny) {
            continue;
        }

        let cx = rect.x + nx * rect.width;
        let cy = rect.y + ny * rect.height;
        let col = palette[(i as usize) % palette.len()];

        if glow > 0.02 {
            let halo_rad = (rad * (1.8 + glow * 2.2)).max(1.5);
            if let Some(halo_rect) =
                Rect::from_xywh(cx - halo_rad, cy - halo_rad, halo_rad * 2.0, halo_rad * 2.0)
            {
                if let Some(halo_path) = PathBuilder::from_oval(halo_rect) {
                    let halo_a = (f64::from(eff_alpha) * f64::from(glow) * 0.52).clamp(0.0, 1.0);
                    let stops = vec![
                        GradientStop::new(0.0, rgba_to_skia([col[0], col[1], col[2], halo_a], 1.0)),
                        GradientStop::new(
                            0.45,
                            rgba_to_skia([col[0], col[1], col[2], halo_a * 0.35], 1.0),
                        ),
                        GradientStop::new(1.0, Color::TRANSPARENT),
                    ];
                    if let Some(shader) = RadialGradient::new(
                        Point::from_xy(cx, cy),
                        Point::from_xy(cx, cy),
                        halo_rad,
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
                            &halo_path,
                            &paint,
                            FillRule::Winding,
                            Transform::identity(),
                            clip_mask,
                        );
                    }
                }
            }
        }

        if let Some(core_rect) = Rect::from_xywh(cx - rad, cy - rad, rad * 2.0, rad * 2.0) {
            if let Some(core_path) = PathBuilder::from_oval(core_rect) {
                let mut paint = Paint {
                    blend_mode: blend,
                    anti_alias: true,
                    ..Paint::default()
                };
                paint.set_color(rgba_to_skia(col, eff_alpha));
                target.fill_path(
                    &core_path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    clip_mask,
                );
            }
        }
    }
}

/// Native cinematic post-processing pass (`<PostProcess />`):
/// luminance-thresholded bloom, radial RGB chromatic aberration, exposure/contrast/saturation/temperature
/// color grade, optical vignette, scanlines, and deterministic frame-seeded film grain.
fn apply_post_process_node(target: &mut Pixmap, pp: &PostProcessNodeProps, opacity: f32) {
    let strength = opacity.clamp(0.0, 1.0);
    if strength <= 1e-4 {
        return;
    }
    let w = target.width() as usize;
    let h = target.height() as usize;
    if w == 0 || h == 0 {
        return;
    }

    // 1. Bright-pass luminance-thresholded bloom with 2-iteration separable blur.
    let bloom_str = (pp.bloom_strength as f32 * strength).clamp(0.0, 3.0);
    if bloom_str > 1e-3 {
        if let Some(mut bright) = Pixmap::new(target.width(), target.height()) {
            let thresh = (pp.bloom_threshold as f32).clamp(0.05, 0.98);
            let inv_range = 1.0 / (1.0 - thresh).max(0.05);
            let src = target.data();
            let bdst = bright.data_mut();
            for i in (0..src.len()).step_by(4) {
                let a = src[i + 3];
                if a == 0 {
                    continue;
                }
                let af = f32::from(a) / 255.0;
                let r = (f32::from(src[i]) / 255.0) / af;
                let g = (f32::from(src[i + 1]) / 255.0) / af;
                let b = (f32::from(src[i + 2]) / 255.0) / af;
                let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let excess = ((lum - thresh) * inv_range).clamp(0.0, 1.0);
                if excess > 1e-4 {
                    let scale = excess * af * 255.0;
                    bdst[i] = (r * scale).round().clamp(0.0, 255.0) as u8;
                    bdst[i + 1] = (g * scale).round().clamp(0.0, 255.0) as u8;
                    bdst[i + 2] = (b * scale).round().clamp(0.0, 255.0) as u8;
                    bdst[i + 3] = a;
                }
            }
            let rad = (pp.bloom_radius as f32 * 0.6).round().clamp(1.0, 18.0) as usize;
            box_blur_pixmap(&mut bright, rad);
            box_blur_pixmap(&mut bright, (rad / 2).max(1));

            let bsrc = bright.data();
            let dst = target.data_mut();
            for i in (0..dst.len()).step_by(4) {
                let br = f32::from(bsrc[i]) * bloom_str;
                let bg = f32::from(bsrc[i + 1]) * bloom_str;
                let bb = f32::from(bsrc[i + 2]) * bloom_str;
                if br <= 0.1 && bg <= 0.1 && bb <= 0.1 {
                    continue;
                }
                let ba = f32::from(bsrc[i + 3]) * bloom_str;
                let na = (f32::from(dst[i + 3]) + ba * 0.5).clamp(0.0, 255.0);
                let nr = (f32::from(dst[i]) + br).clamp(0.0, na);
                let ng = (f32::from(dst[i + 1]) + bg).clamp(0.0, na);
                let nb = (f32::from(dst[i + 2]) + bb).clamp(0.0, na);
                dst[i] = nr.round() as u8;
                dst[i + 1] = ng.round() as u8;
                dst[i + 2] = nb.round() as u8;
                dst[i + 3] = na.round() as u8;
            }
        }
    }

    // 2. Radial RGB chromatic aberration.
    let ca_shift = (pp.chromatic_aberration as f32 * strength).clamp(-24.0, 24.0);
    if ca_shift.abs() > 0.05 {
        let src = target.data().to_vec();
        let dst = target.data_mut();
        let wf = w as f32;
        let hf = h as f32;
        let max_x = (w - 1) as isize;
        let max_y = (h - 1) as isize;
        for y in 0..h {
            let ny = (y as f32 / hf - 0.5) * 2.0;
            for x in 0..w {
                let nx = (x as f32 / wf - 0.5) * 2.0;
                let rx = (x as f32 + nx * ca_shift).round() as isize;
                let ry = (y as f32 + ny * ca_shift).round() as isize;
                let bx = (x as f32 - nx * ca_shift).round() as isize;
                let by = (y as f32 - ny * ca_shift).round() as isize;

                let r_idx = (ry.clamp(0, max_y) as usize * w + rx.clamp(0, max_x) as usize) * 4;
                let g_idx = (y * w + x) * 4;
                let b_idx = (by.clamp(0, max_y) as usize * w + bx.clamp(0, max_x) as usize) * 4;

                let a = src[g_idx + 3];
                dst[g_idx] = src[r_idx].min(a);
                dst[g_idx + 1] = src[g_idx + 1].min(a);
                dst[g_idx + 2] = src[b_idx + 2].min(a);
                dst[g_idx + 3] = a;
            }
        }
    }

    // 3. Combined grade + vignette + scanlines + film grain pass.
    let has_grade = pp.exposure.abs() > 1e-3
        || (pp.contrast - 1.0).abs() > 1e-3
        || (pp.saturation - 1.0).abs() > 1e-3
        || pp.temperature.abs() > 1e-3
        || pp.vignette > 1e-3
        || pp.scanlines > 1e-3
        || pp.grain > 1e-3;
    if !has_grade {
        return;
    }

    let exp_mul = 2.0_f32.powf((pp.exposure as f32 * strength).clamp(-4.0, 4.0));
    let contrast = 1.0 + (pp.contrast as f32 - 1.0) * strength;
    let sat = 1.0 + (pp.saturation as f32 - 1.0) * strength;
    let temp = (pp.temperature as f32 * strength).clamp(-1.0, 1.0);
    let vig = (pp.vignette as f32 * strength).clamp(0.0, 1.0);
    let scan = (pp.scanlines as f32 * strength).clamp(0.0, 1.0);
    let grain = (pp.grain as f32 * strength).clamp(0.0, 0.5);
    let grain_seed = pp.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0xa5a5_5a5a_f0f0_0f0f;
    let wf = w as f32;
    let hf = h as f32;

    let dst = target.data_mut();
    for y in 0..h {
        let ny = (y as f32 / hf - 0.5) * 2.0;
        let scan_mul = if scan > 1e-4 && (y & 1) == 1 {
            1.0 - scan * 0.32
        } else {
            1.0
        };
        for x in 0..w {
            let idx = (y * w + x) * 4;
            let a = dst[idx + 3];
            if a == 0 {
                continue;
            }
            let af = f32::from(a) / 255.0;
            let mut r = (f32::from(dst[idx]) / 255.0) / af;
            let mut g = (f32::from(dst[idx + 1]) / 255.0) / af;
            let mut b = (f32::from(dst[idx + 2]) / 255.0) / af;

            // Exposure & color temperature
            r *= exp_mul * (1.0 + 0.14 * temp);
            g *= exp_mul;
            b *= exp_mul * (1.0 - 0.14 * temp);

            // Contrast
            r = (r - 0.5) * contrast + 0.5;
            g = (g - 0.5) * contrast + 0.5;
            b = (b - 0.5) * contrast + 0.5;

            // Saturation
            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            r = lum + (r - lum) * sat;
            g = lum + (g - lum) * sat;
            b = lum + (b - lum) * sat;

            // Optical vignette
            if vig > 1e-4 {
                let nx = (x as f32 / wf - 0.5) * 2.0;
                let r2 = nx * nx + ny * ny;
                let v = (1.0 - vig * 0.58 * (r2 - 0.22).max(0.0)).clamp(0.12, 1.0);
                r *= v;
                g *= v;
                b *= v;
            }

            // Scanlines
            r *= scan_mul;
            g *= scan_mul;
            b *= scan_mul;

            // Deterministic film grain
            if grain > 1e-4 {
                let n = (hash_f32(grain_seed, (y * w + x) as u64) * 2.0 - 1.0) * grain * 0.30;
                r += n;
                g += n;
                b += n;
            }

            let scale = af * 255.0;
            dst[idx] = (r.clamp(0.0, 1.0) * scale).round() as u8;
            dst[idx + 1] = (g.clamp(0.0, 1.0) * scale).round() as u8;
            dst[idx + 2] = (b.clamp(0.0, 1.0) * scale).round() as u8;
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

fn parse_single_radius(raw: &str, min_dim: f32) -> Option<f32> {
    let t = raw.trim();
    if let Some(pct) = t.strip_suffix('%') {
        pct.trim()
            .parse::<f32>()
            .ok()
            .map(|p| (p * 0.01 * min_dim).max(0.0))
    } else {
        t.trim_end_matches("px")
            .trim()
            .parse::<f32>()
            .ok()
            .map(|v| v.max(0.0))
    }
}

fn parse_radius_len(val: &Option<CssLength>, min_dim: f32) -> Option<f32> {
    match val {
        Some(CssLength::Number(n)) => Some((*n as f32).max(0.0)),
        Some(CssLength::String(s)) => parse_single_radius(s, min_dim),
        None => None,
    }
}

/// Resolves CSS `borderRadius` (including `%` such as `"50%"` and 1–4 corner shorthands)
/// plus per-corner overrides into `[top_left, top_right, bottom_right, bottom_left]`.
fn resolve_border_radii(style: &NodeStyle, rect: LayoutRect) -> [f32; 4] {
    let min_dim = rect.width.min(rect.height).max(0.0);
    let mut radii = match &style.border_radius {
        Some(CssLength::Number(n)) => [(*n as f32).max(0.0); 4],
        Some(CssLength::String(s)) => {
            let main = s.split('/').next().unwrap_or(s);
            let vals: Vec<f32> = main
                .split_whitespace()
                .filter_map(|tok| parse_single_radius(tok, min_dim))
                .collect();
            match vals.as_slice() {
                [a] => [*a, *a, *a, *a],
                [tl_br, tr_bl] => [*tl_br, *tr_bl, *tl_br, *tr_bl],
                [tl, tr_bl, br] => [*tl, *tr_bl, *br, *tr_bl],
                [tl, tr, br, bl, ..] => [*tl, *tr, *br, *bl],
                _ => [0.0; 4],
            }
        }
        None => [0.0; 4],
    };
    if let Some(v) = parse_radius_len(&style.border_top_left_radius, min_dim) {
        radii[0] = v;
    }
    if let Some(v) = parse_radius_len(&style.border_top_right_radius, min_dim) {
        radii[1] = v;
    }
    if let Some(v) = parse_radius_len(&style.border_bottom_right_radius, min_dim) {
        radii[2] = v;
    }
    if let Some(v) = parse_radius_len(&style.border_bottom_left_radius, min_dim) {
        radii[3] = v;
    }
    radii
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct BorderSide {
    width: f32,
    color: [f64; 4],
    style_kind: BorderLineStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BorderLineStyle {
    Solid,
    Dashed,
    Dotted,
    None,
}

fn parse_border_line_style(s: &str) -> Option<BorderLineStyle> {
    match s.trim().to_ascii_lowercase().as_str() {
        "solid" | "double" | "groove" | "ridge" | "inset" | "outset" => {
            Some(BorderLineStyle::Solid)
        }
        "dashed" => Some(BorderLineStyle::Dashed),
        "dotted" => Some(BorderLineStyle::Dotted),
        "none" | "hidden" => Some(BorderLineStyle::None),
        _ => None,
    }
}

fn parse_border_shorthand(spec: &str) -> Option<BorderSide> {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") || trimmed == "0" {
        return Some(BorderSide {
            width: 0.0,
            color: [0.0; 4],
            style_kind: BorderLineStyle::None,
        });
    }
    let mut width: Option<f32> = None;
    let mut color: Option<[f64; 4]> = None;
    let mut style_kind: Option<BorderLineStyle> = None;
    for tok in split_css_tokens(trimmed) {
        if let Some(st) = parse_border_line_style(&tok) {
            style_kind = Some(st);
        } else if let Some(c) = parse_css_color(&tok) {
            color = Some(c);
        } else if let Ok(px) = tok.trim_end_matches("px").parse::<f32>() {
            width = Some(px.max(0.0));
        }
    }
    let sk = style_kind.unwrap_or(BorderLineStyle::Solid);
    if sk == BorderLineStyle::None {
        return Some(BorderSide {
            width: 0.0,
            color: [0.0; 4],
            style_kind: BorderLineStyle::None,
        });
    }
    let w = width.unwrap_or(1.0);
    if w <= 0.0 {
        return None;
    }
    Some(BorderSide {
        width: w,
        color: color.unwrap_or([1.0, 1.0, 1.0, 1.0]),
        style_kind: sk,
    })
}

fn border_stroke(width: f32, style_kind: BorderLineStyle) -> Stroke {
    let dash = match style_kind {
        BorderLineStyle::Dashed => StrokeDash::new(vec![(width * 3.0).max(4.0), (width * 2.0).max(3.0)], 0.0),
        BorderLineStyle::Dotted => StrokeDash::new(vec![width.max(1.0), (width * 2.0).max(2.0)], 0.0),
        BorderLineStyle::Solid | BorderLineStyle::None => None,
    };
    Stroke {
        width,
        dash,
        ..Stroke::default()
    }
}

fn draw_borders(
    target: &mut Pixmap,
    rect: LayoutRect,
    radii: [f32; 4],
    style: &NodeStyle,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    let mut base = BorderSide {
        width: 0.0,
        color: [1.0, 1.0, 1.0, 1.0],
        style_kind: BorderLineStyle::Solid,
    };
    if let Some(ref b) = style.border {
        if let Some(parsed) = parse_border_shorthand(b) {
            base = parsed;
        }
    }
    if let Some(ref bs) = style.border_style {
        if let Some(sk) = parse_border_line_style(bs) {
            base.style_kind = sk;
            if sk == BorderLineStyle::None {
                base.width = 0.0;
            }
        }
    }
    if let Some(bw) = parse_px(&style.border_width) {
        base.width = bw.max(0.0);
    }
    if let Some(ref bc) = style.border_color {
        if let Some(c) = parse_css_color(bc) {
            base.color = c;
        }
    }

    let apply_side = |mut side: BorderSide,
                      shorthand: &Option<String>,
                      w: &Option<CssLength>,
                      c: &Option<String>|
     -> BorderSide {
        if let Some(ref s) = shorthand {
            if let Some(parsed) = parse_border_shorthand(s) {
                side = parsed;
            }
        }
        if let Some(bw) = parse_px(w) {
            side.width = bw.max(0.0);
        }
        if let Some(ref bc) = c {
            if let Some(col) = parse_css_color(bc) {
                side.color = col;
            }
        }
        side
    };

    let top = apply_side(
        base,
        &style.border_top,
        &style.border_top_width,
        &style.border_top_color,
    );
    let right = apply_side(
        base,
        &style.border_right,
        &style.border_right_width,
        &style.border_right_color,
    );
    let bottom = apply_side(
        base,
        &style.border_bottom,
        &style.border_bottom_width,
        &style.border_bottom_color,
    );
    let left = apply_side(
        base,
        &style.border_left,
        &style.border_left_width,
        &style.border_left_color,
    );

    if top.width <= 0.0 && right.width <= 0.0 && bottom.width <= 0.0 && left.width <= 0.0 {
        return;
    }

    let uniform = top == right && top == bottom && top == left;
    if uniform && top.width > 0.0 && top.style_kind != BorderLineStyle::None {
        let half = top.width * 0.5;
        let inset_rect = LayoutRect {
            x: rect.x + half,
            y: rect.y + half,
            width: (rect.width - top.width).max(0.5),
            height: (rect.height - top.width).max(0.5),
        };
        let inset_radii = [
            (radii[0] - half).max(0.0),
            (radii[1] - half).max(0.0),
            (radii[2] - half).max(0.0),
            (radii[3] - half).max(0.0),
        ];
        if let Some(path) = build_rounded_rect_path_corners(inset_rect, inset_radii) {
            let mut paint = Paint::default();
            paint.set_color(rgba_to_skia(top.color, opacity));
            paint.anti_alias = true;
            let stroke = border_stroke(top.width, top.style_kind);
            target.stroke_path(&path, &paint, &stroke, Transform::identity(), clip_mask);
        }
        return;
    }

    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.x + rect.width;
    let y1 = rect.y + rect.height;

    let draw_edge = |target: &mut Pixmap, side: BorderSide, ax: f32, ay: f32, bx: f32, by: f32| {
        if side.width <= 0.0 || side.style_kind == BorderLineStyle::None {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(ax, ay);
        pb.line_to(bx, by);
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(rgba_to_skia(side.color, opacity));
            paint.anti_alias = true;
            let stroke = border_stroke(side.width, side.style_kind);
            target.stroke_path(&path, &paint, &stroke, Transform::identity(), clip_mask);
        }
    };

    if top.width > 0.0 {
        let hy = y0 + top.width * 0.5;
        draw_edge(target, top, x0, hy, x1, hy);
    }
    if right.width > 0.0 {
        let hx = x1 - right.width * 0.5;
        draw_edge(target, right, hx, y0, hx, y1);
    }
    if bottom.width > 0.0 {
        let hy = y1 - bottom.width * 0.5;
        draw_edge(target, bottom, x0, hy, x1, hy);
    }
    if left.width > 0.0 {
        let hx = x0 + left.width * 0.5;
        draw_edge(target, left, hx, y0, hx, y1);
    }
}

fn draw_backdrop_filter(
    target: &mut Pixmap,
    rect: LayoutRect,
    radii: [f32; 4],
    bf: &str,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    let mut blur_px = 0.0f32;
    for (name, arg) in parse_css_function_list(bf) {
        if name == "blur" {
            blur_px = arg
                .trim_end_matches("px")
                .trim()
                .parse::<f32>()
                .unwrap_or(0.0);
        }
    }
    if blur_px <= 0.5 {
        return;
    }
    let blur_r = (blur_px * 0.5).round().clamp(1.0, 20.0) as usize;
    let pad = blur_r as i32;
    let tw = target.width() as i32;
    let th = target.height() as i32;
    let x0 = (rect.x.floor() as i32 - pad).clamp(0, tw);
    let y0 = (rect.y.floor() as i32 - pad).clamp(0, th);
    let x1 = ((rect.x + rect.width).ceil() as i32 + pad).clamp(0, tw);
    let y1 = ((rect.y + rect.height).ceil() as i32 + pad).clamp(0, th);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let sw = (x1 - x0) as u32;
    let sh = (y1 - y0) as u32;
    let Some(mut sub) = Pixmap::new(sw, sh) else {
        return;
    };
    let src = target.data();
    let dst = sub.data_mut();
    let stride = target.width() as usize * 4;
    let row_bytes = sw as usize * 4;
    for row in 0..sh as usize {
        let sy = (y0 as usize + row) * stride + x0 as usize * 4;
        let dy = row * row_bytes;
        dst[dy..dy + row_bytes].copy_from_slice(&src[sy..sy + row_bytes]);
    }
    box_blur_pixmap(&mut sub, blur_r);
    if let Some(mask) = build_clip_mask_corners(target.width(), target.height(), rect, radii, clip_mask) {
        let pp = PixmapPaint {
            opacity,
            blend_mode: SkiaBlendMode::SourceOver,
            quality: tiny_skia::FilterQuality::Nearest,
        };
        target.draw_pixmap(x0, y0, sub.as_ref(), &pp, Transform::identity(), Some(&mask));
    }
}

fn parse_background_tile_size(spec: Option<&str>) -> Option<(u32, u32)> {
    let s = spec?.trim();
    if s.is_empty()
        || s.eq_ignore_ascii_case("cover")
        || s.eq_ignore_ascii_case("contain")
        || s.eq_ignore_ascii_case("auto")
    {
        return None;
    }
    let vals: Vec<f32> = s
        .split_whitespace()
        .filter_map(|t| t.trim().trim_end_matches("px").parse::<f32>().ok())
        .filter(|&v| v >= 2.0)
        .collect();
    match vals.as_slice() {
        [a] => Some((a.round().clamp(2.0, 512.0) as u32, a.round().clamp(2.0, 512.0) as u32)),
        [w, h, ..] => Some((w.round().clamp(2.0, 512.0) as u32, h.round().clamp(2.0, 512.0) as u32)),
        _ => None,
    }
}

fn draw_background_spec(
    target: &mut Pixmap,
    rect: LayoutRect,
    radii: [f32; 4],
    style: &NodeStyle,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    let Some(path) = build_rounded_rect_path_corners(rect, radii) else {
        return;
    };
    if let Some(ref bg_col) = style.background_color {
        if let Some(rgba) = parse_css_color(bg_col.trim()) {
            let mut paint = Paint::default();
            paint.set_color(rgba_to_skia(rgba, opacity));
            paint.anti_alias = true;
            target.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), clip_mask);
        }
    }

    let tile_size = parse_background_tile_size(style.background_size.as_deref());
    let draw_layer_list = |target: &mut Pixmap, raw: &str| {
        let layers = split_top_level_commas(raw);
        if layers.is_empty() {
            return;
        }
        // Tiled CSS pattern (e.g. grid lines or dot matrix via backgroundImage + backgroundSize).
        if let Some((tw, th)) = tile_size {
            let has_gradient = layers.iter().any(|l| {
                let low = l.trim().to_ascii_lowercase();
                low.starts_with("linear-gradient(")
                    || low.starts_with("repeating-linear-gradient(")
                    || low.starts_with("radial-gradient(")
            });
            if has_gradient {
                if let Some(mut tile) = Pixmap::new(tw, th) {
                    let tile_rect = LayoutRect {
                        x: 0.0,
                        y: 0.0,
                        width: tw as f32,
                        height: th as f32,
                    };
                    if let Some(tile_path) = build_rounded_rect_path_corners(tile_rect, [0.0; 4]) {
                        for layer in layers.iter().rev() {
                            fill_single_bg_layer(&mut tile, &tile_path, tile_rect, layer, opacity, None);
                        }
                        if let Some(mask) = build_clip_mask_corners(
                            target.width(),
                            target.height(),
                            rect,
                            radii,
                            clip_mask,
                        ) {
                            let pp = PixmapPaint {
                                opacity: 1.0,
                                blend_mode: SkiaBlendMode::SourceOver,
                                quality: tiny_skia::FilterQuality::Nearest,
                            };
                            let start_x = rect.x.floor() as i32;
                            let start_y = rect.y.floor() as i32;
                            let end_x = (rect.x + rect.width).ceil() as i32;
                            let end_y = (rect.y + rect.height).ceil() as i32;
                            let mut y = start_y;
                            while y < end_y {
                                let mut x = start_x;
                                while x < end_x {
                                    target.draw_pixmap(
                                        x,
                                        y,
                                        tile.as_ref(),
                                        &pp,
                                        Transform::identity(),
                                        Some(&mask),
                                    );
                                    x += tw as i32;
                                }
                                y += th as i32;
                            }
                            return;
                        }
                    }
                }
            }
        }
        // Standard CSS multi-layer backgrounds paint back-to-front.
        for layer in layers.iter().rev() {
            fill_single_bg_layer(target, &path, rect, layer, opacity, clip_mask);
        }
    };

    if let Some(ref bg) = style.background {
        let t = bg.trim();
        if !t.is_empty() && !t.eq_ignore_ascii_case("none") {
            draw_layer_list(target, t);
        }
    }
    if let Some(ref bg_img) = style.background_image {
        let t = bg_img.trim();
        if !t.is_empty() && !t.eq_ignore_ascii_case("none") {
            draw_layer_list(target, t);
        }
    }
}

fn fill_single_bg_layer(
    target: &mut Pixmap,
    path: &Path,
    rect: LayoutRect,
    layer: &str,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    let trimmed = layer.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return;
    }
    if let Some(inner) = strip_css_fn(trimmed, "linear-gradient")
        .or_else(|| strip_css_fn(trimmed, "repeating-linear-gradient"))
    {
        if let Some(shader) = parse_linear_gradient(inner, rect, opacity) {
            let paint = Paint {
                shader,
                anti_alias: true,
                ..Paint::default()
            };
            target.fill_path(path, &paint, FillRule::Winding, Transform::identity(), clip_mask);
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
            target.fill_path(path, &paint, FillRule::Winding, Transform::identity(), clip_mask);
            return;
        }
    }
    if let Some(inner) = strip_css_fn(trimmed, "conic-gradient") {
        draw_conic_gradient_layer(target, path, rect, inner, opacity, clip_mask);
        return;
    }
    if let Some(rgba) = parse_css_color(trimmed) {
        let mut paint = Paint::default();
        paint.set_color(rgba_to_skia(rgba, opacity));
        paint.anti_alias = true;
        target.fill_path(path, &paint, FillRule::Winding, Transform::identity(), clip_mask);
    }
}

fn draw_conic_gradient_layer(
    target: &mut Pixmap,
    path: &Path,
    rect: LayoutRect,
    inner: &str,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    let args = split_top_level_commas(inner);
    if args.len() < 2 {
        return;
    }
    let mut from_deg = 0.0f32;
    let mut cx = rect.width * 0.5;
    let mut cy = rect.height * 0.5;
    let mut start_idx = 0usize;
    let first_tok = args[0].split_whitespace().next().unwrap_or("");
    if parse_css_color(first_tok).is_none() {
        start_idx = 1;
        let low = args[0].to_ascii_lowercase();
        if let Some(from_pos) = low.find("from ") {
            let rest = &low[from_pos + 5..];
            if let Some(tok) = rest.split_whitespace().next() {
                from_deg = parse_angle_deg(tok);
            }
        }
        if let Some(at_pos) = low.find(" at ") {
            let parts: Vec<&str> = low[at_pos + 4..].split_whitespace().collect();
            if let Some(px) = parts.first() {
                cx = parse_position_axis(px, rect.width, 0.5);
            }
            if let Some(py) = parts.get(1) {
                cy = parse_position_axis(py, rect.height, 0.5);
            }
        }
    }
    let stops = parse_gradient_stops(&args[start_idx..], opacity);
    if stops.len() < 2 {
        return;
    }

    let w = rect.width.ceil().max(1.0) as u32;
    let h = rect.height.ceil().max(1.0) as u32;
    let Some(mut pm) = Pixmap::new(w, h) else {
        return;
    };
    let from_rad = from_deg.to_radians();
    let data = pm.data_mut();
    for y in 0..h {
        let dy = y as f32 + 0.5 - cy;
        for x in 0..w {
            let dx = x as f32 + 0.5 - cx;
            // CSS conic-gradient: 0deg is straight up (12 o'clock), increasing clockwise.
            let mut ang = dx.atan2(-dy) - from_rad;
            ang = ang.rem_euclid(std::f32::consts::TAU);
            let t = ang / std::f32::consts::TAU;
            let col = sample_skia_stops(&stops, t);
            let a = col.alpha();
            let idx = ((y * w + x) * 4) as usize;
            data[idx] = (col.red() * a * 255.0).round().clamp(0.0, 255.0) as u8;
            data[idx + 1] = (col.green() * a * 255.0).round().clamp(0.0, 255.0) as u8;
            data[idx + 2] = (col.blue() * a * 255.0).round().clamp(0.0, 255.0) as u8;
            data[idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    let Some(mut shape_mask) = Mask::new(target.width(), target.height()) else {
        return;
    };
    shape_mask.fill_path(path, FillRule::Winding, true, Transform::identity());
    if let Some(parent) = clip_mask {
        for (dst, src) in shape_mask.data_mut().iter_mut().zip(parent.data().iter()) {
            *dst = ((u16::from(*dst) * u16::from(*src) + 127) / 255) as u8;
        }
    }
    let pp = PixmapPaint {
        opacity: 1.0,
        blend_mode: SkiaBlendMode::SourceOver,
        quality: tiny_skia::FilterQuality::Bilinear,
    };
    target.draw_pixmap(
        rect.x.round() as i32,
        rect.y.round() as i32,
        pm.as_ref(),
        &pp,
        Transform::identity(),
        Some(&shape_mask),
    );
}

fn sample_skia_stops(stops: &[GradientStop], t: f32) -> Color {
    if stops.is_empty() {
        return Color::TRANSPARENT;
    }
    let u = t.clamp(0.0, 1.0);
    if u <= stops[0].position() {
        return stops[0].color();
    }
    for pair in stops.windows(2) {
        let p0 = pair[0].position();
        let p1 = pair[1].position();
        if u <= p1 {
            let span = (p1 - p0).max(1e-5);
            let f = ((u - p0) / span).clamp(0.0, 1.0);
            let c0 = pair[0].color();
            let c1 = pair[1].color();
            return Color::from_rgba(
                c0.red() + (c1.red() - c0.red()) * f,
                c0.green() + (c1.green() - c0.green()) * f,
                c0.blue() + (c1.blue() - c0.blue()) * f,
                c0.alpha() + (c1.alpha() - c0.alpha()) * f,
            )
            .unwrap_or(c0);
        }
    }
    stops[stops.len() - 1].color()
}

fn draw_box_shadows(
    target: &mut Pixmap,
    rect: LayoutRect,
    radii: [f32; 4],
    shadow_str: &str,
    opacity: f32,
    clip_mask: Option<&Mask>,
) {
    let layers = split_top_level_commas(shadow_str);
    for layer_str in layers.iter().rev() {
        let tokens = split_css_tokens(layer_str);
        if tokens.iter().any(|t| t.eq_ignore_ascii_case("inset")) {
            continue;
        }
        let mut lengths: Vec<f32> = Vec::new();
        let mut color = [0.0f64, 0.0, 0.0, 0.45];
        for tok in tokens {
            if let Some(c) = parse_css_color(&tok) {
                color = c;
            } else if let Ok(v) = tok.trim_end_matches("px").parse::<f32>() {
                lengths.push(v);
            }
        }
        if lengths.len() < 2 {
            continue;
        }
        let ox = lengths[0];
        let oy = lengths[1];
        let blur = lengths.get(2).copied().unwrap_or(0.0).max(0.0);
        let spread = lengths.get(3).copied().unwrap_or(0.0);

        let shadow_rect = LayoutRect {
            x: rect.x + ox - spread,
            y: rect.y + oy - spread,
            width: (rect.width + spread * 2.0).max(1.0),
            height: (rect.height + spread * 2.0).max(1.0),
        };
        let shadow_radii = [
            (radii[0] + spread).max(0.0),
            (radii[1] + spread).max(0.0),
            (radii[2] + spread).max(0.0),
            (radii[3] + spread).max(0.0),
        ];
        let Some(mut layer) = Pixmap::new(target.width(), target.height()) else {
            return;
        };
        if let Some(path) = build_rounded_rect_path_corners(shadow_rect, shadow_radii) {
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

fn parse_position_axis(tok: &str, basis: f32, default_frac: f32) -> f32 {
    match tok.trim().to_ascii_lowercase().as_str() {
        "left" | "top" => 0.0,
        "center" => basis * 0.5,
        "right" | "bottom" => basis,
        other => {
            if let Some(pct) = other.strip_suffix('%') {
                pct.trim()
                    .parse::<f32>()
                    .map(|p| p * 0.01 * basis)
                    .unwrap_or(basis * default_frac)
            } else {
                other
                    .trim_end_matches("px")
                    .trim()
                    .parse::<f32>()
                    .unwrap_or(basis * default_frac)
            }
        }
    }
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
    let first_tok = args[0].split_whitespace().next().unwrap_or("");
    let has_prelude = parse_css_color(first_tok).is_none();
    let start_idx = usize::from(has_prelude);
    let stops = parse_gradient_stops(&args[start_idx..], opacity);
    if stops.len() < 2 {
        return None;
    }

    let mut cx = rect.x + rect.width * 0.5;
    let mut cy = rect.y + rect.height * 0.5;
    if has_prelude {
        let lower = args[0].to_ascii_lowercase();
        if let Some(at_idx) = lower.find("at ") {
            let pos_tokens: Vec<&str> = lower[at_idx + 3..].split_whitespace().collect();
            if let Some(&tx) = pos_tokens.first() {
                cx = rect.x + parse_position_axis(tx, rect.width, 0.5);
            }
            if let Some(&ty) = pos_tokens.get(1) {
                cy = rect.y + parse_position_axis(ty, rect.height, 0.5);
            }
        }
    }

    let center = Point::from_xy(cx, cy);
    let dx = (cx - rect.x).max(rect.x + rect.width - cx);
    let dy = (cy - rect.y).max(rect.y + rect.height - cy);
    let radius = dx.hypot(dy).max(1.0);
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

fn push_rounded_rect_to_builder(pb: &mut PathBuilder, rect: LayoutRect, radii: [f32; 4]) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let max_r = (rect.width * 0.5).min(rect.height * 0.5);
    let tl = radii[0].clamp(0.0, max_r);
    let tr = radii[1].clamp(0.0, max_r);
    let br = radii[2].clamp(0.0, max_r);
    let bl = radii[3].clamp(0.0, max_r);
    if tl <= 0.25 && tr <= 0.25 && br <= 0.25 && bl <= 0.25 {
        if let Some(sk_rect) = Rect::from_xywh(rect.x, rect.y, rect.width, rect.height) {
            pb.push_rect(sk_rect);
        }
        return;
    }
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.x + rect.width;
    let y1 = rect.y + rect.height;
    let k = 0.552_284_8f32;

    pb.move_to(x0 + tl, y0);
    pb.line_to(x1 - tr, y0);
    if tr > 0.0 {
        let kt = tr * k;
        pb.cubic_to(x1 - tr + kt, y0, x1, y0 + tr - kt, x1, y0 + tr);
    }
    pb.line_to(x1, y1 - br);
    if br > 0.0 {
        let kb = br * k;
        pb.cubic_to(x1, y1 - br + kb, x1 - br + kb, y1, x1 - br, y1);
    }
    pb.line_to(x0 + bl, y1);
    if bl > 0.0 {
        let kl = bl * k;
        pb.cubic_to(x0 + bl - kl, y1, x0, y1 - bl + kl, x0, y1 - bl);
    }
    pb.line_to(x0, y0 + tl);
    if tl > 0.0 {
        let kt = tl * k;
        pb.cubic_to(x0, y0 + tl - kt, x0 + tl - kt, y0, x0 + tl, y0);
    }
    pb.close();
}

fn build_rounded_rect_path_corners(rect: LayoutRect, radii: [f32; 4]) -> Option<Path> {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    let mut pb = PathBuilder::new();
    push_rounded_rect_to_builder(&mut pb, rect, radii);
    pb.finish()
}

fn build_rounded_rect_path(rect: LayoutRect, radius: f32) -> Option<Path> {
    build_rounded_rect_path_corners(rect, [radius; 4])
}

fn intersect_mask(mut mask: Mask, parent: Option<&Mask>) -> Mask {
    if let Some(p) = parent {
        let m_data = mask.data_mut();
        let p_data = p.data();
        for (dst, &src) in m_data.iter_mut().zip(p_data.iter()) {
            *dst = ((u16::from(*dst) * u16::from(src)) / 255) as u8;
        }
    }
    mask
}

fn build_clip_mask_corners(
    width: u32,
    height: u32,
    rect: LayoutRect,
    radii: [f32; 4],
    parent: Option<&Mask>,
) -> Option<Mask> {
    let path = build_rounded_rect_path_corners(rect, radii)?;
    let mut mask = Mask::new(width, height)?;
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
    Some(intersect_mask(mask, parent))
}

fn build_css_clip_path_mask(
    width: u32,
    height: u32,
    rect: LayoutRect,
    spec: &str,
    parent: Option<&Mask>,
) -> Option<Mask> {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return None;
    }
    let path = if let Some(inner) = strip_css_fn(trimmed, "inset") {
        let mut parts = inner.split("round");
        let edges_str = parts.next().unwrap_or("");
        let round_str = parts.next().map(str::trim);
        let vals: Vec<&str> = edges_str.split_whitespace().collect();
        let (t, r, b, l) = match vals.as_slice() {
            [a] => (
                parse_transform_len(a, rect.height),
                parse_transform_len(a, rect.width),
                parse_transform_len(a, rect.height),
                parse_transform_len(a, rect.width),
            ),
            [v, h] => (
                parse_transform_len(v, rect.height),
                parse_transform_len(h, rect.width),
                parse_transform_len(v, rect.height),
                parse_transform_len(h, rect.width),
            ),
            [t_s, h, b_s] => (
                parse_transform_len(t_s, rect.height),
                parse_transform_len(h, rect.width),
                parse_transform_len(b_s, rect.height),
                parse_transform_len(h, rect.width),
            ),
            [t_s, r_s, b_s, l_s, ..] => (
                parse_transform_len(t_s, rect.height),
                parse_transform_len(r_s, rect.width),
                parse_transform_len(b_s, rect.height),
                parse_transform_len(l_s, rect.width),
            ),
            _ => return None,
        };
        let clip_rect = LayoutRect {
            x: rect.x + l,
            y: rect.y + t,
            width: (rect.width - l - r).max(0.0),
            height: (rect.height - t - b).max(0.0),
        };
        if clip_rect.width <= 0.0 || clip_rect.height <= 0.0 {
            // Empty clip path masks out everything cleanly.
            let empty_mask = Mask::new(width, height)?;
            return Some(intersect_mask(empty_mask, parent));
        }
        let rad = round_str
            .and_then(|rs| parse_single_radius(rs, clip_rect.width.min(clip_rect.height)))
            .unwrap_or(0.0);
        build_rounded_rect_path_corners(clip_rect, [rad; 4])?
    } else if let Some(inner) = strip_css_fn(trimmed, "circle") {
        let lower = inner.to_ascii_lowercase();
        let (rad_str, at_str) = match lower.split_once("at ") {
            Some((r, a)) => (r.trim(), Some(a.trim())),
            None => (lower.trim(), None),
        };
        let diag = (rect.width.hypot(rect.height)) / std::f32::consts::SQRT_2;
        let rad = if rad_str.is_empty() {
            rect.width.min(rect.height) * 0.5
        } else {
            parse_transform_len(rad_str, diag).max(0.0)
        };
        let (cx, cy) = if let Some(at) = at_str {
            let toks: Vec<&str> = at.split_whitespace().collect();
            let x = toks
                .first()
                .map(|t| rect.x + parse_position_axis(t, rect.width, 0.5))
                .unwrap_or(rect.x + rect.width * 0.5);
            let y = toks
                .get(1)
                .map(|t| rect.y + parse_position_axis(t, rect.height, 0.5))
                .unwrap_or(rect.y + rect.height * 0.5);
            (x, y)
        } else {
            (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
        };
        if rad <= 0.0 {
            let empty_mask = Mask::new(width, height)?;
            return Some(intersect_mask(empty_mask, parent));
        }
        let oval = Rect::from_xywh(cx - rad, cy - rad, rad * 2.0, rad * 2.0)?;
        PathBuilder::from_oval(oval)?
    } else if let Some(inner) = strip_css_fn(trimmed, "polygon") {
        let mut pb = PathBuilder::new();
        let mut count = 0usize;
        for pt in inner.split(',') {
            let coords: Vec<&str> = pt.split_whitespace().collect();
            if coords.len() >= 2 {
                let px = rect.x + parse_transform_len(coords[0], rect.width);
                let py = rect.y + parse_transform_len(coords[1], rect.height);
                if count == 0 {
                    pb.move_to(px, py);
                } else {
                    pb.line_to(px, py);
                }
                count += 1;
            }
        }
        if count < 3 {
            return None;
        }
        pb.close();
        pb.finish()?
    } else {
        return None;
    };

    let mut mask = Mask::new(width, height)?;
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
    Some(intersect_mask(mask, parent))
}

fn parse_transform_origin(origin: Option<&str>, rect: LayoutRect) -> (f32, f32) {
    let default = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    let Some(spec) = origin.map(str::trim).filter(|s| !s.is_empty()) else {
        return default;
    };
    let tokens: Vec<&str> = spec.split_whitespace().collect();
    match tokens.as_slice() {
        [only] => {
            let low = only.to_ascii_lowercase();
            match low.as_str() {
                "top" => (rect.x + rect.width * 0.5, rect.y),
                "bottom" => (rect.x + rect.width * 0.5, rect.y + rect.height),
                _ => (
                    rect.x + parse_position_axis(only, rect.width, 0.5),
                    rect.y + rect.height * 0.5,
                ),
            }
        }
        [a, b, ..] => (
            rect.x + parse_position_axis(a, rect.width, 0.5),
            rect.y + parse_position_axis(b, rect.height, 0.5),
        ),
        _ => default,
    }
}

fn parse_css_transform(spec: &str, origin: Option<&str>, rect: LayoutRect) -> Transform {
    let (cx, cy) = parse_transform_origin(origin, rect);
    let mut local = Transform::identity();

    for (name, args_str) in parse_css_function_list(spec) {
        let args: Vec<&str> = args_str
            .split([',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();

        match name.as_str() {
            "translate" | "translate3d" => {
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
            "scale" | "scale3d" => {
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
            "rotate" | "rotatez" => {
                if let Some(a) = args.first() {
                    let deg = parse_angle_deg(a);
                    local = local.pre_concat(Transform::from_rotate(deg));
                }
            }
            "rotatex" => {
                if let Some(a) = args.first() {
                    let rad = parse_angle_deg(a).to_radians();
                    let sy = rad.cos().max(0.08);
                    let shear = rad.sin() * 0.14;
                    local = local.pre_concat(Transform::from_skew(shear, 0.0));
                    local = local.pre_scale(1.0, sy);
                }
            }
            "rotatey" => {
                if let Some(a) = args.first() {
                    let rad = parse_angle_deg(a).to_radians();
                    let sx = rad.cos().max(0.08);
                    let shear = -rad.sin() * 0.14;
                    local = local.pre_concat(Transform::from_skew(0.0, shear));
                    local = local.pre_scale(sx, 1.0);
                }
            }
            "perspective" | "translatez" => {
                // Perspective depth is approximated by rotateX/rotateY foreshortening above.
            }
            "skew" => {
                let sx = args
                    .first()
                    .map(|a| parse_angle_deg(a).to_radians().tan())
                    .unwrap_or(0.0);
                let sy = args
                    .get(1)
                    .map(|a| parse_angle_deg(a).to_radians().tan())
                    .unwrap_or(0.0);
                local = local.pre_concat(Transform::from_skew(sx, sy));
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
            "matrix" if args.len() >= 6 => {
                let nums: Vec<f32> = args
                    .iter()
                    .take(6)
                    .filter_map(|a| a.parse::<f32>().ok())
                    .collect();
                if nums.len() == 6 {
                    local = local.pre_concat(Transform::from_row(
                        nums[0], nums[1], nums[2], nums[3], nums[4], nums[5],
                    ));
                }
            }
            _ => {}
        }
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

/// Parses a space-separated CSS function list while preserving nested parentheses (e.g. `drop-shadow(0 0 12px rgba(0,255,255,0.6))`).
fn parse_css_function_list(spec: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = spec.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && bytes[i] != b'(' && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'(' {
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            continue;
        }
        let name = spec[name_start..i].trim().to_ascii_lowercase();
        i += 1; // skip '('
        let arg_start = i;
        let mut depth = 1i32;
        while i < bytes.len() && depth > 0 {
            if bytes[i] == b'(' {
                depth += 1;
            } else if bytes[i] == b')' {
                depth -= 1;
            }
            i += 1;
        }
        if depth == 0 {
            let arg = spec[arg_start..i - 1].trim().to_string();
            if !name.is_empty() {
                out.push((name, arg));
            }
        }
    }
    out
}

fn apply_drop_shadow_filter(pixmap: &mut Pixmap, arg: &str) {
    let tokens = split_css_tokens(arg);
    let mut lengths: Vec<f32> = Vec::new();
    let mut color = [0.0f64, 0.0, 0.0, 0.6];
    for tok in tokens {
        if let Some(c) = parse_css_color(&tok) {
            color = c;
        } else if let Ok(v) = tok.trim_end_matches("px").parse::<f32>() {
            lengths.push(v);
        }
    }
    let ox = lengths.first().copied().unwrap_or(0.0).round() as i32;
    let oy = lengths.get(1).copied().unwrap_or(0.0).round() as i32;
    let blur = lengths.get(2).copied().unwrap_or(0.0).max(0.0);
    let w = pixmap.width();
    let h = pixmap.height();
    let Some(mut shadow) = Pixmap::new(w, h) else {
        return;
    };
    let src = pixmap.data();
    let dst = shadow.data_mut();
    let cr = color[0].clamp(0.0, 1.0) as f32;
    let cg = color[1].clamp(0.0, 1.0) as f32;
    let cb = color[2].clamp(0.0, 1.0) as f32;
    let ca = color[3].clamp(0.0, 1.0) as f32;
    let wi = w as i32;
    let hi = h as i32;
    for y in 0..hi {
        let dy = y + oy;
        if dy < 0 || dy >= hi {
            continue;
        }
        for x in 0..wi {
            let dx = x + ox;
            if dx < 0 || dx >= wi {
                continue;
            }
            let sidx = ((y * wi + x) * 4) as usize;
            let sa = src[sidx + 3];
            if sa == 0 {
                continue;
            }
            let a = (f32::from(sa) / 255.0) * ca;
            let didx = ((dy * wi + dx) * 4) as usize;
            dst[didx] = (cr * a * 255.0).round() as u8;
            dst[didx + 1] = (cg * a * 255.0).round() as u8;
            dst[didx + 2] = (cb * a * 255.0).round() as u8;
            dst[didx + 3] = (a * 255.0).round() as u8;
        }
    }
    if blur > 0.5 {
        box_blur_pixmap(&mut shadow, (blur * 0.5).round().clamp(1.0, 24.0) as usize);
    }
    let pp = PixmapPaint::default();
    shadow.draw_pixmap(0, 0, pixmap.as_ref(), &pp, Transform::identity(), None);
    *pixmap = shadow;
}

fn apply_css_filters(pixmap: &mut Pixmap, filter_str: &str) {
    for (name, arg) in parse_css_function_list(filter_str) {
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
            "drop-shadow" => {
                apply_drop_shadow_filter(pixmap, &arg);
            }
            "brightness" => {
                let factor = parse_filter_factor(&arg, 1.0);
                map_pixmap_rgb(pixmap, |r, g, b| (r * factor, g * factor, b * factor));
            }
            "contrast" => {
                let factor = parse_filter_factor(&arg, 1.0);
                map_pixmap_rgb(pixmap, |r, g, b| {
                    (
                        (r - 0.5) * factor + 0.5,
                        (g - 0.5) * factor + 0.5,
                        (b - 0.5) * factor + 0.5,
                    )
                });
            }
            "grayscale" => {
                let amount = parse_filter_factor(&arg, 1.0).clamp(0.0, 1.0);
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
                let amount = parse_filter_factor(&arg, 1.0).max(0.0);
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
