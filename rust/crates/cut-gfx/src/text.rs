use crate::fonts::FontManager;
use crate::shapes::sample_gradient_stops;
use crate::{GfxError, RgbaBuffer};
use cosmic_text::{
    Align, Attrs, Buffer, Color as CtColor, Family, Metrics, Shaping, Stretch, Style, SwashCache,
    SwashContent, Weight, Wrap,
};
use cut_core::{
    MaskVertex, TextAlign, TextAnimator, TextAnimatorPreset, TextAnimatorUnit, TextClipData,
    TextOnPath,
};
use lyon_geom::{point, CubicBezierSegment};
use std::f32::consts::TAU;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

fn map_stretch(width_stretch: Option<f64>) -> Stretch {
    let w = width_stretch.unwrap_or(1.0);
    if w <= 0.625 {
        Stretch::ExtraCondensed
    } else if w <= 0.85 {
        Stretch::Condensed
    } else if w >= 1.25 {
        Stretch::Expanded
    } else if w >= 1.1 {
        Stretch::SemiExpanded
    } else {
        Stretch::Normal
    }
}

fn map_align(align: TextAlign) -> Align {
    match align {
        TextAlign::Left => Align::Left,
        TextAlign::Center => Align::Center,
        TextAlign::Right => Align::Right,
        TextAlign::Justified => Align::Justified,
    }
}

fn rgba_to_ct_color(c: [f64; 4]) -> CtColor {
    CtColor::rgba(
        (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[3].clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

#[derive(Clone)]
struct PositionedGlyph {
    cache_key: cosmic_text::CacheKey,
    x: f32,
    y: f32,
    angle: f32,
    scale: f32,
    color: [f32; 4],
    opacity: f32,
}

#[derive(Clone, Copy)]
struct PathSample {
    x: f32,
    y: f32,
    angle: f32,
    dist: f32,
}

fn sample_bezier_curve(vertices: &[MaskVertex], wf: f32, hf: f32) -> Vec<PathSample> {
    if vertices.len() < 2 {
        return Vec::new();
    }
    let mut pts: Vec<[f32; 2]> = Vec::new();
    for pair in vertices.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let seg = CubicBezierSegment {
            from: point(a.position.x as f32 * wf, a.position.y as f32 * hf),
            ctrl1: point(a.out_handle.x as f32 * wf, a.out_handle.y as f32 * hf),
            ctrl2: point(b.in_handle.x as f32 * wf, b.in_handle.y as f32 * hf),
            to: point(b.position.x as f32 * wf, b.position.y as f32 * hf),
        };
        if pts.is_empty() {
            pts.push([seg.from.x, seg.from.y]);
        }
        for p in seg.flattened(0.5) {
            pts.push([p.x, p.y]);
        }
    }
    if pts.len() < 2 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(pts.len());
    let mut dist = 0.0f32;
    for i in 0..pts.len() {
        if i > 0 {
            let dx = pts[i][0] - pts[i - 1][0];
            let dy = pts[i][1] - pts[i - 1][1];
            dist += (dx * dx + dy * dy).sqrt();
        }
        let next = pts[(i + 1).min(pts.len() - 1)];
        let prev = pts[i.saturating_sub(1)];
        let angle = (next[1] - prev[1]).atan2(next[0] - prev[0]);
        out.push(PathSample {
            x: pts[i][0],
            y: pts[i][1],
            angle,
            dist,
        });
    }
    out
}

fn sample_at_dist(samples: &[PathSample], target_dist: f32) -> PathSample {
    if samples.is_empty() {
        return PathSample {
            x: 0.0,
            y: 0.0,
            angle: 0.0,
            dist: 0.0,
        };
    }
    let total = samples.last().map(|s| s.dist).unwrap_or(0.0).max(1e-4);
    let d = target_dist.clamp(0.0, total);
    for pair in samples.windows(2) {
        if d >= pair[0].dist && d <= pair[1].dist {
            let span = (pair[1].dist - pair[0].dist).max(1e-6);
            let t = (d - pair[0].dist) / span;
            return PathSample {
                x: pair[0].x + (pair[1].x - pair[0].x) * t,
                y: pair[0].y + (pair[1].y - pair[0].y) * t,
                angle: pair[0].angle,
                dist: d,
            };
        }
    }
    *samples.last().unwrap()
}

fn eval_animator_for_unit(
    anim: &TextAnimator,
    unit_idx: usize,
    total_units: usize,
    local_frame: u64,
) -> (f32, f32, f32) {
    let denom = total_units.saturating_sub(1).max(1) as f32;
    let u = (unit_idx as f32) / denom;
    let rs = (anim.range_start + anim.range_offset) as f32;
    let re = (anim.range_end + anim.range_offset) as f32;
    let in_range = u >= rs - 1e-5 && u <= re + 1e-5;
    if !in_range {
        return (0.0, 1.0, 1.0);
    }

    let dur = anim.duration_frames.max(1) as f32;
    let t = (local_frame as f32 / dur).clamp(0.0, 1.0);
    let stagger_t = ((t * 1.4 - u * 0.4) / 1.0).clamp(0.0, 1.0);
    let amp = anim.amplitude as f32;
    let freq = anim.frequency as f32;

    match anim.preset {
        TextAnimatorPreset::FadeIn => (0.0, 1.0, stagger_t),
        TextAnimatorPreset::SlideUpIn => ((1.0 - stagger_t) * amp, 1.0, stagger_t),
        TextAnimatorPreset::ScaleIn => (0.0, 0.35 + 0.65 * stagger_t, stagger_t),
        TextAnimatorPreset::TypewriterIn => {
            let visible = if t >= u { 1.0 } else { 0.0 };
            (0.0, 1.0, visible)
        }
        TextAnimatorPreset::FadeOut => (0.0, 1.0, 1.0 - stagger_t),
        TextAnimatorPreset::SlideDownOut => (stagger_t * amp, 1.0, 1.0 - stagger_t),
        TextAnimatorPreset::WaveLoop => {
            let phase = ((local_frame as f32 / dur) * freq + u) * TAU;
            (phase.sin() * amp, 1.0, 1.0)
        }
        TextAnimatorPreset::PulseLoop => {
            let phase = ((local_frame as f32 / dur) * freq + u) * TAU;
            let op = (0.6 + 0.4 * phase.sin()).clamp(0.0, 1.0);
            (0.0, 1.0, op)
        }
    }
}

fn resolve_css_font_family<'a>(raw_stack: &'a str, fonts: &FontManager) -> Family<'a> {
    for candidate in raw_stack.split(',') {
        let clean = candidate.trim().trim_matches(['"', '\'']).trim();
        if clean.is_empty() {
            continue;
        }
        match clean.to_ascii_lowercase().as_str() {
            "monospace" | "ui-monospace" | "sfmono-regular" | "menlo" | "consolas" => {
                if fonts.has_family(clean) {
                    return Family::Name(clean);
                }
                return Family::Monospace;
            }
            "serif" | "ui-serif" => return Family::Serif,
            "sans-serif" | "system-ui" | "-apple-system" | "blinkmacsystemfont"
            | "ui-sans-serif" => return Family::SansSerif,
            "cursive" => return Family::Cursive,
            "fantasy" => return Family::Fantasy,
            _ => {
                if fonts.has_family(clean) {
                    return Family::Name(clean);
                }
            }
        }
    }
    Family::SansSerif
}

fn shape_buffer_at_scale(
    text: &TextClipData,
    box_w: Option<f32>,
    box_h: Option<f32>,
    scale: f32,
    fonts: &mut FontManager,
) -> (Buffer, f32, f32) {
    let base_size = ((text.font_size as f32) * scale).max(6.0);
    let base_leading = (base_size * (text.leading as f32).max(0.8)).max(base_size);
    let mut buffer = Buffer::new(
        fonts.font_system_mut(),
        Metrics::new(base_size, base_leading),
    );
    buffer.set_wrap(
        fonts.font_system_mut(),
        if box_w.is_some() {
            Wrap::WordOrGlyph
        } else {
            Wrap::None
        },
    );
    buffer.set_size(fonts.font_system_mut(), box_w, box_h);

    let default_family = resolve_css_font_family(&text.font_family, fonts);
    let allow_italic = fonts.has_italic_face();
    let base_attrs = Attrs::new()
        .family(default_family)
        .weight(Weight(text.weight.clamp(100, 900)))
        .style(if text.italic && allow_italic {
            Style::Italic
        } else {
            Style::Normal
        })
        .color(rgba_to_ct_color(text.color));

    // Prepare owned span texts (handling OpenType `smcp` small-caps fallback cleanly).
    let span_strings: Vec<String> = text
        .spans
        .iter()
        .map(|span| {
            let has_smcp = span
                .style
                .opentype_features
                .iter()
                .any(|f| f.eq_ignore_ascii_case("smcp"));
            if has_smcp {
                span.text.to_uppercase()
            } else {
                span.text.clone()
            }
        })
        .collect();

    let mut rich_spans: Vec<(&str, Attrs<'_>)> = Vec::with_capacity(text.spans.len());
    for (idx, span) in text.spans.iter().enumerate() {
        let mut attrs = base_attrs;
        if let Some(ref fam) = span.style.font_family {
            attrs = attrs.family(resolve_css_font_family(fam, fonts));
        }
        if let Some(w) = span.style.weight {
            attrs = attrs.weight(Weight(w.clamp(100, 900)));
        }
        if let Some(it) = span.style.italic {
            attrs = attrs.style(if it && allow_italic {
                Style::Italic
            } else {
                Style::Normal
            });
        }
        if span.style.width_stretch.is_some() {
            attrs = attrs.stretch(map_stretch(span.style.width_stretch));
        }
        if let Some(col) = span.style.color {
            attrs = attrs.color(rgba_to_ct_color(col));
        }
        let span_size = span
            .style
            .font_size
            .map(|s| (s as f32 * scale).max(6.0))
            .unwrap_or(base_size);
        let has_smcp = span
            .style
            .opentype_features
            .iter()
            .any(|f| f.eq_ignore_ascii_case("smcp"));
        let effective_size = if has_smcp {
            span_size * 0.86
        } else {
            span_size
        };
        if (effective_size - base_size).abs() > 0.25 {
            attrs = attrs.metrics(Metrics::new(
                effective_size,
                (effective_size * (text.leading as f32).max(0.8)).max(effective_size),
            ));
        }
        rich_spans.push((span_strings[idx].as_str(), attrs));
    }

    buffer.set_rich_text(
        fonts.font_system_mut(),
        rich_spans,
        base_attrs,
        Shaping::Advanced,
    );
    let align = map_align(text.align);
    for line in &mut buffer.lines {
        line.set_align(Some(align));
    }
    buffer.shape_until_scroll(fonts.font_system_mut(), false);

    let mut max_w = 0.0f32;
    let mut max_h = 0.0f32;
    let mut byte_tracking: Vec<f32> = Vec::new();
    for span in &text.spans {
        let tr = (span.style.tracking.unwrap_or(text.tracking) as f32) * scale;
        byte_tracking.extend(std::iter::repeat_n(tr, span.text.len()));
    }
    for run in buffer.layout_runs() {
        let mut extra_track = 0.0f32;
        for (gi, glyph) in run.glyphs.iter().enumerate() {
            if gi > 0 {
                extra_track += byte_tracking
                    .get(glyph.start)
                    .copied()
                    .unwrap_or(text.tracking as f32 * scale);
            }
        }
        max_w = max_w.max((run.line_w + extra_track).max(0.0));
        max_h = max_h.max(run.line_top + run.line_height);
    }
    (buffer, max_w, max_h)
}

/// Measures the exact shaped pixel `(width, height)` of a `TextClipData` using `cosmic-text`
/// (including multi-span styles, font stack resolution, and letter-spacing tracking).
pub fn measure_text_clip(
    text: &TextClipData,
    max_width: Option<f32>,
    fonts: &mut FontManager,
) -> (f32, f32) {
    let (_buffer, shaped_w, shaped_h) = shape_buffer_at_scale(
        text,
        max_width.map(|w| w.max(4.0)),
        None,
        1.0,
        fonts,
    );
    let min_h = (text.font_size as f32 * (text.leading as f32).max(0.8)).max(text.font_size as f32);
    (shaped_w.ceil(), shaped_h.max(min_h).ceil())
}

fn composite_straight(dst: &mut [u8; 4], src: [f32; 4]) {
    let sa = src[3].clamp(0.0, 1.0);
    if sa <= 1e-6 {
        return;
    }
    let da = f32::from(dst[3]) / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-6 {
        *dst = [0, 0, 0, 0];
        return;
    }
    let dr = f32::from(dst[0]) / 255.0;
    let dg = f32::from(dst[1]) / 255.0;
    let db = f32::from(dst[2]) / 255.0;
    dst[0] = (((src[0] * sa + dr * da * (1.0 - sa)) / out_a).clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[1] = (((src[1] * sa + dg * da * (1.0 - sa)) / out_a).clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[2] = (((src[2] * sa + db * da * (1.0 - sa)) / out_a).clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
}

fn blur_alpha_plane(src: &[f32], width: u32, height: u32, radius: f32) -> Vec<f32> {
    if radius <= 0.25 {
        return src.to_vec();
    }
    let w = width as usize;
    let h = height as usize;
    let r = radius.ceil().clamp(1.0, 16.0) as i32;
    let sigma = (radius * 0.5).max(0.5);
    let inv_2s2 = 1.0 / (2.0 * sigma * sigma);
    let mut weights = Vec::with_capacity((2 * r + 1) as usize);
    let mut wsum = 0.0f32;
    for k in -r..=r {
        let wt = (-(k as f32 * k as f32) * inv_2s2).exp();
        weights.push(wt);
        wsum += wt;
    }
    for wt in &mut weights {
        *wt /= wsum;
    }

    let mut horiz = vec![0.0f32; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = 0.0f32;
            for (i, k) in (-r..=r).enumerate() {
                let sx = (x as i32 + k).clamp(0, (w - 1) as i32) as usize;
                acc += src[row + sx] * weights[i];
            }
            horiz[row + x] = acc;
        }
    }
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0f32;
            for (i, k) in (-r..=r).enumerate() {
                let sy = (y as i32 + k).clamp(0, (h - 1) as i32) as usize;
                acc += horiz[sy * w + x] * weights[i];
            }
            out[y * w + x] = acc;
        }
    }
    out
}

fn dilate_alpha_plane(src: &[f32], width: u32, height: u32, radius: f32) -> Vec<f32> {
    if radius <= 0.1 {
        return src.to_vec();
    }
    let w = width as usize;
    let h = height as usize;
    let r = radius.ceil().clamp(1.0, 12.0) as i32;
    let r2 = radius * radius;
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut m = 0.0f32;
            for dy in -r..=r {
                let sy = y as i32 + dy;
                if sy < 0 || sy >= h as i32 {
                    continue;
                }
                for dx in -r..=r {
                    let d2 = (dx * dx + dy * dy) as f32;
                    if d2 > r2 + 0.5 {
                        continue;
                    }
                    let sx = x as i32 + dx;
                    if sx < 0 || sx >= w as i32 {
                        continue;
                    }
                    let val = src[sy as usize * w + sx as usize];
                    if val > m {
                        m = val;
                    }
                }
            }
            out[y * w + x] = m;
        }
    }
    out
}

fn draw_rounded_box(
    out: &mut RgbaBuffer,
    x0: f32,
    y0: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [f64; 4],
) {
    let Some(mut pm) = Pixmap::new(out.width, out.height) else {
        return;
    };
    let r = radius.clamp(0.0, (w * 0.5).min(h * 0.5));
    let k = r * 0.552_284_8;
    let x1 = x0 + w;
    let y1 = y0 + h;
    let mut pb = PathBuilder::new();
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
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(
            Color::from_rgba(
                color[0] as f32,
                color[1] as f32,
                color[2] as f32,
                color[3] as f32,
            )
            .unwrap_or(Color::BLACK),
        );
        paint.anti_alias = true;
        pm.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        let bg_buf = RgbaBuffer::from_premultiplied_pixmap(&pm);
        for (dst, src) in out
            .rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(bg_buf.rgba.as_chunks::<4>().0.iter())
        {
            if src[3] > 0 {
                composite_straight(
                    dst,
                    [
                        f32::from(src[0]) / 255.0,
                        f32::from(src[1]) / 255.0,
                        f32::from(src[2]) / 255.0,
                        f32::from(src[3]) / 255.0,
                    ],
                );
            }
        }
    }
}

/// Renders a rich `TextClipData` using `cosmic-text` shaping, supporting multi-style spans,
/// variable font weights/stretches, OpenType features, tracking, leading, alignment, auto-fit,
/// RTL/CJK/emoji, background box, shadow, stroke, gradient fill, text-on-path, and animators.
pub fn render_text_clip(
    text: &TextClipData,
    width: u32,
    height: u32,
    local_frame: u64,
    fonts: &mut FontManager,
) -> Result<RgbaBuffer, GfxError> {
    if width == 0 || height == 0 {
        return Err(GfxError::InvalidDimensions(width, height));
    }

    let wf = width as f32;
    let hf = height as f32;
    let target_box_w = text
        .box_width
        .map(|bw| (bw as f32 * wf).max(16.0))
        .unwrap_or(wf * 0.92);
    let target_box_h = text
        .box_height
        .map(|bh| (bh as f32 * hf).max(16.0))
        .unwrap_or(hf * 0.92);

    // Auto-fit to box: iteratively scale down if shaped text exceeds box bounds.
    let mut scale = 1.0f32;
    let (buffer, shaped_w, shaped_h) = if text.auto_fit {
        let mut lo = 0.2f32;
        let mut hi = 1.0f32;
        let mut best_scale = 0.2f32;
        for _ in 0..8 {
            let mid = (lo + hi) * 0.5;
            let (_, mw, mh) = shape_buffer_at_scale(
                text,
                Some(target_box_w),
                Some(target_box_h * 4.0),
                mid,
                fonts,
            );
            if mw <= target_box_w + 1.0 && mh <= target_box_h + 1.0 {
                best_scale = mid;
                lo = mid;
            } else {
                hi = mid;
            }
        }
        scale = best_scale;
        shape_buffer_at_scale(
            text,
            Some(target_box_w),
            Some(target_box_h * 2.0),
            scale,
            fonts,
        )
    } else {
        shape_buffer_at_scale(
            text,
            Some(target_box_w),
            Some(target_box_h * 2.0),
            scale,
            fonts,
        )
    };

    let origin_x = (wf - target_box_w) * 0.5;
    let origin_y = ((hf - shaped_h.min(hf)) * 0.5).max(0.0);

    // Gather positioned glyphs, applying TextOnPath and TextAnimator transforms.
    let path_samples: Option<(Vec<PathSample>, &TextOnPath)> = text
        .text_on_path
        .as_ref()
        .map(|top| (sample_bezier_curve(&top.vertices, wf, hf), top));

    let total_lines = buffer.layout_runs().count().max(1);
    let total_chars: usize = buffer
        .layout_runs()
        .map(|r| r.glyphs.len())
        .sum::<usize>()
        .max(1);

    // Compute word index per byte offset across runs.
    let mut raw_glyphs: Vec<(usize, usize, usize, PositionedGlyph)> = Vec::new();
    let mut char_counter = 0usize;
    let mut word_counter = 0usize;

    // Compute per-byte tracking table from spans so per-span and clip-level tracking work cleanly.
    let mut byte_tracking: Vec<f32> = Vec::new();
    for span in &text.spans {
        let tr = (span.style.tracking.unwrap_or(text.tracking) as f32) * scale;
        byte_tracking.extend(std::iter::repeat_n(tr, span.text.len()));
    }

    for (line_idx, run) in buffer.layout_runs().enumerate() {
        let mut prev_ws = true;
        let mut total_line_tracking = 0.0f32;
        for (gi, glyph) in run.glyphs.iter().enumerate() {
            if gi > 0 {
                total_line_tracking += byte_tracking
                    .get(glyph.start)
                    .copied()
                    .unwrap_or(text.tracking as f32 * scale);
            }
        }
        let tracking_align_shift = match text.align {
            TextAlign::Center => -total_line_tracking * 0.5,
            TextAlign::Right => -total_line_tracking,
            _ => 0.0,
        };
        let mut tracking_accum = 0.0f32;
        for (gi, glyph) in run.glyphs.iter().enumerate() {
            let ch = run
                .text
                .get(glyph.start..glyph.end)
                .and_then(|s| s.chars().next())
                .unwrap_or(' ');
            let is_ws = ch.is_whitespace();
            if !is_ws && prev_ws {
                word_counter += 1;
            }
            prev_ws = is_ws;

            if gi > 0 {
                let tr = byte_tracking
                    .get(glyph.start)
                    .copied()
                    .unwrap_or(text.tracking as f32 * scale);
                tracking_accum += tr;
            }

            let phys = glyph.physical((origin_x, origin_y + run.line_y), 1.0);
            let col = glyph
                .color_opt
                .unwrap_or_else(|| rgba_to_ct_color(text.color));
            let color_f = [
                f32::from(col.r()) / 255.0,
                f32::from(col.g()) / 255.0,
                f32::from(col.b()) / 255.0,
                f32::from(col.a()) / 255.0,
            ];

            let (gx, gy, angle) = if let Some((ref samples, top)) = path_samples {
                let total_len = samples.last().map(|s| s.dist).unwrap_or(1.0);
                let dist = (top.offset as f32) * total_len + glyph.x + tracking_accum;
                let s = sample_at_dist(samples, dist);
                (s.x, s.y, if top.align_to_tangent { s.angle } else { 0.0 })
            } else {
                (
                    phys.x as f32 + tracking_accum + tracking_align_shift,
                    phys.y as f32,
                    0.0,
                )
            };

            raw_glyphs.push((
                char_counter,
                word_counter.saturating_sub(1),
                line_idx,
                PositionedGlyph {
                    cache_key: phys.cache_key,
                    x: gx,
                    y: gy,
                    angle,
                    scale: 1.0,
                    color: color_f,
                    opacity: 1.0,
                },
            ));
            char_counter += 1;
        }
    }
    let total_words = word_counter.max(1);

    let mut glyphs: Vec<PositionedGlyph> = Vec::with_capacity(raw_glyphs.len());
    for (ci, wi, li, mut pg) in raw_glyphs {
        if let Some(ref anim) = text.animator {
            let (uidx, utotal) = match anim.unit {
                TextAnimatorUnit::Char => (ci, total_chars),
                TextAnimatorUnit::Word => (wi, total_words),
                TextAnimatorUnit::Line => (li, total_lines),
            };
            let (dy, sc, op) = eval_animator_for_unit(anim, uidx, utotal, local_frame);
            pg.y += dy;
            pg.scale = sc;
            pg.opacity = op;
        }
        if pg.opacity > 1e-4 {
            glyphs.push(pg);
        }
    }

    // Rasterize foreground glyph RGBA + alpha plane and track ink bounds.
    let mut fg_rgba = RgbaBuffer::transparent(width, height);
    let mut fg_alpha = vec![0.0f32; (width as usize) * (height as usize)];
    let mut min_x = wf;
    let mut min_y = hf;
    let mut max_x = 0.0f32;
    let mut max_y = 0.0f32;
    let mut any_ink = false;

    let mut swash = SwashCache::new();
    for pg in &glyphs {
        let Some(img) = swash.get_image_uncached(fonts.font_system_mut(), pg.cache_key) else {
            continue;
        };
        let gw = img.placement.width as i32;
        let gh = img.placement.height as i32;
        if gw == 0 || gh == 0 {
            continue;
        }
        let cos_a = pg.angle.cos();
        let sin_a = pg.angle.sin();
        let left = img.placement.left as f32;
        let top = img.placement.top as f32;

        for gy in 0..gh {
            for gx in 0..gw {
                let lx = (left + gx as f32) * pg.scale;
                let ly = (-top + gy as f32) * pg.scale;
                let rx = pg.x + lx * cos_a - ly * sin_a;
                let ry = pg.y + lx * sin_a + ly * cos_a;
                let px = rx.round() as i32;
                let py = ry.round() as i32;
                if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                    continue;
                }
                let src_rgba = match img.content {
                    SwashContent::Mask => {
                        let cov = f32::from(img.data[(gy * gw + gx) as usize]) / 255.0;
                        if cov <= 1e-4 {
                            continue;
                        }
                        [
                            pg.color[0],
                            pg.color[1],
                            pg.color[2],
                            pg.color[3] * cov * pg.opacity,
                        ]
                    }
                    SwashContent::Color => {
                        let si = ((gy * gw + gx) * 4) as usize;
                        let a = (f32::from(img.data[si + 3]) / 255.0) * pg.opacity;
                        if a <= 1e-4 {
                            continue;
                        }
                        [
                            f32::from(img.data[si]) / 255.0,
                            f32::from(img.data[si + 1]) / 255.0,
                            f32::from(img.data[si + 2]) / 255.0,
                            a,
                        ]
                    }
                    SwashContent::SubpixelMask => {
                        let si = ((gy * gw + gx) * 3) as usize;
                        let cov = (f32::from(img.data[si])
                            + f32::from(img.data[si + 1])
                            + f32::from(img.data[si + 2]))
                            / (3.0 * 255.0);
                        if cov <= 1e-4 {
                            continue;
                        }
                        [
                            pg.color[0],
                            pg.color[1],
                            pg.color[2],
                            pg.color[3] * cov * pg.opacity,
                        ]
                    }
                };

                any_ink = true;
                min_x = min_x.min(px as f32);
                min_y = min_y.min(py as f32);
                max_x = max_x.max(px as f32 + 1.0);
                max_y = max_y.max(py as f32 + 1.0);

                let idx = (py as usize) * (width as usize) + (px as usize);
                fg_alpha[idx] = fg_alpha[idx].max(src_rgba[3]);
                let p4 = idx * 4;
                let mut dst = [
                    fg_rgba.rgba[p4],
                    fg_rgba.rgba[p4 + 1],
                    fg_rgba.rgba[p4 + 2],
                    fg_rgba.rgba[p4 + 3],
                ];
                composite_straight(&mut dst, src_rgba);
                fg_rgba.rgba[p4..p4 + 4].copy_from_slice(&dst);
            }
        }
    }

    // Apply gradient fill across text ink bounds when configured.
    if let Some(ref grad) = text.gradient_fill {
        if any_ink {
            let bw = (max_x - min_x).max(1.0);
            let bh = (max_y - min_y).max(1.0);
            let rad = (grad.angle_deg as f32).to_radians();
            let dx = rad.cos();
            let dy = rad.sin();
            for y in 0..height {
                for x in 0..width {
                    let idx = (y * width + x) as usize;
                    let a = fg_alpha[idx];
                    if a <= 1e-4 {
                        continue;
                    }
                    let u = ((x as f32 - min_x) / bw) - 0.5;
                    let v = ((y as f32 - min_y) / bh) - 0.5;
                    let t = (u * dx + v * dy + 0.5).clamp(0.0, 1.0);
                    let gc = sample_gradient_stops(&grad.stops, t);
                    let p4 = idx * 4;
                    fg_rgba.rgba[p4] = (gc[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                    fg_rgba.rgba[p4 + 1] = (gc[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                    fg_rgba.rgba[p4 + 2] = (gc[2].clamp(0.0, 1.0) * 255.0).round() as u8;
                    fg_rgba.rgba[p4 + 3] = ((gc[3] * a).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
        }
    }

    // Compose layers back-to-front: background box -> drop shadow -> stroke -> glyph fill.
    let mut out = RgbaBuffer::transparent(width, height);

    if let Some(ref bg) = text.background {
        let (bx, by, bw, bh) = if any_ink {
            (
                (min_x - bg.padding_x as f32).max(0.0),
                (min_y - bg.padding_y as f32).max(0.0),
                (max_x - min_x + 2.0 * bg.padding_x as f32).min(wf),
                (max_y - min_y + 2.0 * bg.padding_y as f32).min(hf),
            )
        } else {
            (origin_x, origin_y, shaped_w.max(12.0), shaped_h.max(12.0))
        };
        draw_rounded_box(&mut out, bx, by, bw, bh, bg.corner_radius as f32, bg.color);
    }

    if let Some(ref sh) = text.shadow {
        let mut shifted = vec![0.0f32; (width as usize) * (height as usize)];
        let ox = sh.offset_x.round() as i32;
        let oy = sh.offset_y.round() as i32;
        for y in 0..height as i32 {
            let sy = y - oy;
            if sy < 0 || sy >= height as i32 {
                continue;
            }
            for x in 0..width as i32 {
                let sx = x - ox;
                if sx < 0 || sx >= width as i32 {
                    continue;
                }
                shifted[(y * width as i32 + x) as usize] =
                    fg_alpha[(sy * width as i32 + sx) as usize];
            }
        }
        let blurred = blur_alpha_plane(&shifted, width, height, sh.blur as f32);
        for (i, dst) in out.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let a = blurred[i] * sh.color[3] as f32;
            if a > 1e-4 {
                composite_straight(
                    dst,
                    [
                        sh.color[0] as f32,
                        sh.color[1] as f32,
                        sh.color[2] as f32,
                        a,
                    ],
                );
            }
        }
    }

    if let Some(ref st) = text.stroke {
        if st.width > 0.05 {
            let dilated = dilate_alpha_plane(&fg_alpha, width, height, st.width as f32);
            for (i, dst) in out.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let a = dilated[i] * st.color[3] as f32;
                if a > 1e-4 {
                    composite_straight(
                        dst,
                        [
                            st.color[0] as f32,
                            st.color[1] as f32,
                            st.color[2] as f32,
                            a,
                        ],
                    );
                }
            }
        }
    }

    for (dst, src) in out
        .rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(fg_rgba.rgba.as_chunks::<4>().0.iter())
    {
        if src[3] > 0 {
            composite_straight(
                dst,
                [
                    f32::from(src[0]) / 255.0,
                    f32::from(src[1]) / 255.0,
                    f32::from(src[2]) / 255.0,
                    f32::from(src[3]) / 255.0,
                ],
            );
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cut_core::{
        GradientStop, Point2D, TextBackground, TextGradient, TextShadow, TextSpan, TextSpanStyle,
        TextStroke,
    };

    fn count_visible(buf: &RgbaBuffer) -> usize {
        buf.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 20)
            .count()
    }

    #[test]
    fn text_renders_rich_spans_styles_auto_fit_rtl_cjk_path_and_animator() {
        let mut fm = FontManager::with_system_fonts();

        // Multi-style spans + stroke + shadow + background + gradient
        let rich = TextClipData {
            spans: vec![
                TextSpan {
                    text: "CUT ".into(),
                    style: TextSpanStyle {
                        weight: Some(700),
                        color: Some([1.0, 0.9, 0.2, 1.0]),
                        opentype_features: vec!["liga".into(), "kern".into()],
                        ..Default::default()
                    },
                },
                TextSpan {
                    text: "Studio".into(),
                    style: TextSpanStyle {
                        italic: Some(true),
                        tracking: Some(2.0),
                        opentype_features: vec!["smcp".into()],
                        ..Default::default()
                    },
                },
            ],
            font_size: 26.0,
            stroke: Some(TextStroke {
                color: [0.0, 0.0, 0.0, 1.0],
                width: 1.5,
            }),
            shadow: Some(TextShadow {
                color: [0.0, 0.0, 0.0, 0.7],
                offset_x: 2.0,
                offset_y: 2.0,
                blur: 2.0,
            }),
            background: Some(TextBackground {
                color: [0.1, 0.15, 0.3, 0.85],
                padding_x: 8.0,
                padding_y: 5.0,
                corner_radius: 6.0,
            }),
            gradient_fill: Some(TextGradient {
                angle_deg: 0.0,
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: [1.0, 0.3, 0.2, 1.0],
                    },
                    GradientStop {
                        offset: 1.0,
                        color: [0.2, 0.8, 1.0, 1.0],
                    },
                ],
            }),
            ..Default::default()
        };
        let rich_buf = render_text_clip(&rich, 192, 96, 0, &mut fm).unwrap();
        assert!(count_visible(&rich_buf) > 500);

        // RTL Arabic
        let rtl = TextClipData {
            spans: vec![TextSpan {
                text: "مرحبا بالعالم".into(),
                style: TextSpanStyle::default(),
            }],
            font_family: "Noto Sans Arabic".into(),
            font_size: 24.0,
            ..Default::default()
        };
        let rtl_buf = render_text_clip(&rtl, 192, 72, 0, &mut fm).unwrap();
        assert!(count_visible(&rtl_buf) > 100);

        // CJK Japanese/Chinese
        let cjk = TextClipData {
            spans: vec![TextSpan {
                text: "映像編集テスト".into(),
                style: TextSpanStyle::default(),
            }],
            font_size: 22.0,
            ..Default::default()
        };
        let cjk_buf = render_text_clip(&cjk, 192, 72, 0, &mut fm).unwrap();
        assert!(count_visible(&cjk_buf) > 80);

        // Text on path + Animator changes across frames
        let animated = TextClipData {
            spans: vec![TextSpan {
                text: "WAVE CURVE".into(),
                style: TextSpanStyle::default(),
            }],
            font_size: 20.0,
            text_on_path: Some(TextOnPath {
                vertices: vec![
                    MaskVertex {
                        position: Point2D { x: 0.1, y: 0.7 },
                        in_handle: Point2D { x: 0.1, y: 0.7 },
                        out_handle: Point2D { x: 0.35, y: 0.15 },
                    },
                    MaskVertex {
                        position: Point2D { x: 0.9, y: 0.7 },
                        in_handle: Point2D { x: 0.65, y: 0.15 },
                        out_handle: Point2D { x: 0.9, y: 0.7 },
                    },
                ],
                offset: 0.05,
                align_to_tangent: true,
            }),
            animator: Some(TextAnimator {
                unit: TextAnimatorUnit::Char,
                preset: TextAnimatorPreset::SlideUpIn,
                range_start: 0.0,
                range_end: 1.0,
                range_offset: 0.0,
                duration_frames: 20,
                amplitude: 16.0,
                frequency: 1.0,
            }),
            ..Default::default()
        };
        let f0 = render_text_clip(&animated, 192, 96, 2, &mut fm).unwrap();
        let f15 = render_text_clip(&animated, 192, 96, 15, &mut fm).unwrap();
        assert_ne!(f0.rgba, f15.rgba);
    }
}
