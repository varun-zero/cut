use crate::{GfxError, RgbaBuffer};
use cut_core::{
    BooleanOp, FillStyle, GradientStop, MaskVertex, ShapeGeometry, TrimPath, VectorShapeData,
};
use lyon_geom::{point, CubicBezierSegment};
use lyon_path::{Event as LyonEvent, Path as LyonPath};
use std::f32::consts::{PI, TAU};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path as SkiaPath, PathBuilder, Pixmap, Stroke,
    StrokeDash, Transform,
};

/// Evaluates a multi-stop RGBA gradient at `t in [0, 1]`.
pub(crate) fn sample_gradient_stops(stops: &[GradientStop], t: f32) -> [f32; 4] {
    if stops.is_empty() {
        return [1.0, 1.0, 1.0, 1.0];
    }
    if stops.len() == 1 {
        let c = stops[0].color;
        return [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32];
    }
    let mut sorted: Vec<GradientStop> = stops.to_vec();
    sorted.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    let tc = t.clamp(0.0, 1.0);
    if tc <= sorted[0].offset as f32 {
        let c = sorted[0].color;
        return [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32];
    }
    let last = sorted[sorted.len() - 1];
    if tc >= last.offset as f32 {
        let c = last.color;
        return [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32];
    }
    for pair in sorted.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let oa = a.offset as f32;
        let ob = b.offset as f32;
        if tc >= oa && tc <= ob {
            let span = (ob - oa).max(1e-6);
            let f = ((tc - oa) / span).clamp(0.0, 1.0);
            return [
                a.color[0] as f32 * (1.0 - f) + b.color[0] as f32 * f,
                a.color[1] as f32 * (1.0 - f) + b.color[1] as f32 * f,
                a.color[2] as f32 * (1.0 - f) + b.color[2] as f32 * f,
                a.color[3] as f32 * (1.0 - f) + b.color[3] as f32 * f,
            ];
        }
    }
    let c = last.color;
    [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32]
}

fn build_lyon_path(geom: &ShapeGeometry, width: u32, height: u32) -> LyonPath {
    let wf = width as f32;
    let hf = height as f32;
    let min_dim = wf.min(hf);
    let mut builder = LyonPath::builder();

    match geom {
        ShapeGeometry::Rect {
            x,
            y,
            width: rw,
            height: rh,
        } => {
            let x0 = *x as f32 * wf;
            let y0 = *y as f32 * hf;
            let x1 = (*x + *rw) as f32 * wf;
            let y1 = (*y + *rh) as f32 * hf;
            builder.begin(point(x0, y0));
            builder.line_to(point(x1, y0));
            builder.line_to(point(x1, y1));
            builder.line_to(point(x0, y1));
            builder.close();
        }
        ShapeGeometry::RoundedRect {
            x,
            y,
            width: rw,
            height: rh,
            corner_radius,
        } => {
            let x0 = *x as f32 * wf;
            let y0 = *y as f32 * hf;
            let w = (*rw as f32 * wf).max(1.0);
            let h = (*rh as f32 * hf).max(1.0);
            let r = (*corner_radius as f32 * min_dim).clamp(0.0, (w * 0.5).min(h * 0.5));
            let k = r * 0.552_284_8;
            let x1 = x0 + w;
            let y1 = y0 + h;
            builder.begin(point(x0 + r, y0));
            builder.line_to(point(x1 - r, y0));
            builder.cubic_bezier_to(
                point(x1 - r + k, y0),
                point(x1, y0 + r - k),
                point(x1, y0 + r),
            );
            builder.line_to(point(x1, y1 - r));
            builder.cubic_bezier_to(
                point(x1, y1 - r + k),
                point(x1 - r + k, y1),
                point(x1 - r, y1),
            );
            builder.line_to(point(x0 + r, y1));
            builder.cubic_bezier_to(
                point(x0 + r - k, y1),
                point(x0, y1 - r + k),
                point(x0, y1 - r),
            );
            builder.line_to(point(x0, y0 + r));
            builder.cubic_bezier_to(
                point(x0, y0 + r - k),
                point(x0 + r - k, y0),
                point(x0 + r, y0),
            );
            builder.close();
        }
        ShapeGeometry::Ellipse { cx, cy, rx, ry } => {
            let cxp = *cx as f32 * wf;
            let cyp = *cy as f32 * hf;
            let rxp = *rx as f32 * wf;
            let ryp = *ry as f32 * hf;
            let kx = rxp * 0.552_284_8;
            let ky = ryp * 0.552_284_8;
            builder.begin(point(cxp + rxp, cyp));
            builder.cubic_bezier_to(
                point(cxp + rxp, cyp + ky),
                point(cxp + kx, cyp + ryp),
                point(cxp, cyp + ryp),
            );
            builder.cubic_bezier_to(
                point(cxp - kx, cyp + ryp),
                point(cxp - rxp, cyp + ky),
                point(cxp - rxp, cyp),
            );
            builder.cubic_bezier_to(
                point(cxp - rxp, cyp - ky),
                point(cxp - kx, cyp - ryp),
                point(cxp, cyp - ryp),
            );
            builder.cubic_bezier_to(
                point(cxp + kx, cyp - ryp),
                point(cxp + rxp, cyp - ky),
                point(cxp + rxp, cyp),
            );
            builder.close();
        }
        ShapeGeometry::Polygon {
            cx,
            cy,
            radius,
            sides,
            rotation_deg,
        } => {
            let n = (*sides).max(3);
            let cxp = *cx as f32 * wf;
            let cyp = *cy as f32 * hf;
            let rp = *radius as f32 * min_dim;
            let rot = (*rotation_deg as f32).to_radians() - PI * 0.5;
            for i in 0..n {
                let a = rot + TAU * (i as f32) / (n as f32);
                let p = point(cxp + rp * a.cos(), cyp + rp * a.sin());
                if i == 0 {
                    builder.begin(p);
                } else {
                    builder.line_to(p);
                }
            }
            builder.close();
        }
        ShapeGeometry::Star {
            cx,
            cy,
            outer_radius,
            inner_radius,
            points: pts,
            rotation_deg,
        } => {
            let n = (*pts).max(3);
            let cxp = *cx as f32 * wf;
            let cyp = *cy as f32 * hf;
            let ro = *outer_radius as f32 * min_dim;
            let ri = *inner_radius as f32 * min_dim;
            let rot = (*rotation_deg as f32).to_radians() - PI * 0.5;
            let total = n * 2;
            for i in 0..total {
                let a = rot + TAU * (i as f32) / (total as f32);
                let r = if i % 2 == 0 { ro } else { ri };
                let p = point(cxp + r * a.cos(), cyp + r * a.sin());
                if i == 0 {
                    builder.begin(p);
                } else {
                    builder.line_to(p);
                }
            }
            builder.close();
        }
        ShapeGeometry::Path { vertices, closed } => {
            build_vertices_lyon(&mut builder, vertices, *closed, wf, hf);
        }
    }

    builder.build()
}

fn build_vertices_lyon(
    builder: &mut lyon_path::path::Builder,
    vertices: &[MaskVertex],
    closed: bool,
    wf: f32,
    hf: f32,
) {
    if vertices.len() < 2 {
        return;
    }
    let p0 = vertices[0].position;
    builder.begin(point(p0.x as f32 * wf, p0.y as f32 * hf));
    for pair in vertices.windows(2) {
        let a = pair[0];
        let b = pair[1];
        builder.cubic_bezier_to(
            point(a.out_handle.x as f32 * wf, a.out_handle.y as f32 * hf),
            point(b.in_handle.x as f32 * wf, b.in_handle.y as f32 * hf),
            point(b.position.x as f32 * wf, b.position.y as f32 * hf),
        );
    }
    if closed && vertices.len() >= 3 {
        let a = vertices[vertices.len() - 1];
        let b = vertices[0];
        builder.cubic_bezier_to(
            point(a.out_handle.x as f32 * wf, a.out_handle.y as f32 * hf),
            point(b.in_handle.x as f32 * wf, b.in_handle.y as f32 * hf),
            point(b.position.x as f32 * wf, b.position.y as f32 * hf),
        );
        builder.close();
    } else {
        builder.end(false);
    }
}

fn lyon_to_skia_path(path: &LyonPath) -> Option<SkiaPath> {
    let mut pb = PathBuilder::new();
    for ev in path.iter() {
        match ev {
            LyonEvent::Begin { at } => pb.move_to(at.x, at.y),
            LyonEvent::Line { to, .. } => pb.line_to(to.x, to.y),
            LyonEvent::Quadratic { ctrl, to, .. } => pb.quad_to(ctrl.x, ctrl.y, to.x, to.y),
            LyonEvent::Cubic {
                ctrl1, ctrl2, to, ..
            } => pb.cubic_to(ctrl1.x, ctrl1.y, ctrl2.x, ctrl2.y, to.x, to.y),
            LyonEvent::End { close, .. } => {
                if close {
                    pb.close();
                }
            }
        }
    }
    pb.finish()
}

/// Flattens a `LyonPath` into a dense polyline and extracts the normalized arc-length range `[start, end] + offset`.
fn trim_lyon_path_to_skia(path: &LyonPath, trim: TrimPath) -> Option<SkiaPath> {
    let mut pts: Vec<[f32; 2]> = Vec::new();
    for ev in path.iter() {
        match ev {
            LyonEvent::Begin { at } => {
                pts.push([at.x, at.y]);
            }
            LyonEvent::Line { to, .. } => {
                pts.push([to.x, to.y]);
            }
            LyonEvent::Quadratic { from, ctrl, to } => {
                let c1 = point(
                    from.x + (2.0 / 3.0) * (ctrl.x - from.x),
                    from.y + (2.0 / 3.0) * (ctrl.y - from.y),
                );
                let c2 = point(
                    to.x + (2.0 / 3.0) * (ctrl.x - to.x),
                    to.y + (2.0 / 3.0) * (ctrl.y - to.y),
                );
                let seg = CubicBezierSegment {
                    from,
                    ctrl1: c1,
                    ctrl2: c2,
                    to,
                };
                for p in seg.flattened(0.35) {
                    pts.push([p.x, p.y]);
                }
            }
            LyonEvent::Cubic {
                from,
                ctrl1,
                ctrl2,
                to,
            } => {
                let seg = CubicBezierSegment {
                    from,
                    ctrl1,
                    ctrl2,
                    to,
                };
                for p in seg.flattened(0.35) {
                    pts.push([p.x, p.y]);
                }
            }
            LyonEvent::End { last, first, close } => {
                if close && (last.x != first.x || last.y != first.y) {
                    pts.push([first.x, first.y]);
                }
            }
        }
    }
    if pts.len() < 2 {
        return None;
    }

    let mut cum = Vec::with_capacity(pts.len());
    cum.push(0.0f32);
    let mut total = 0.0f32;
    for pair in pts.windows(2) {
        let dx = pair[1][0] - pair[0][0];
        let dy = pair[1][1] - pair[0][1];
        total += (dx * dx + dy * dy).sqrt();
        cum.push(total);
    }
    if total <= 1e-4 {
        return None;
    }

    let s = (trim.start as f32).clamp(0.0, 1.0);
    let e = (trim.end as f32).clamp(0.0, 1.0);
    let (lo, hi) = if s <= e { (s, e) } else { (e, s) };
    if (hi - lo) <= 1e-5 {
        return None;
    }
    let off = (trim.offset as f32).rem_euclid(1.0);
    let mut intervals = Vec::new();
    let a = lo + off;
    let b = hi + off;
    if b <= 1.0 {
        intervals.push((a * total, b * total));
    } else if a >= 1.0 {
        intervals.push(((a - 1.0) * total, (b - 1.0) * total));
    } else {
        intervals.push((a * total, total));
        intervals.push((0.0, (b - 1.0) * total));
    }

    let mut pb = PathBuilder::new();
    for (seg_start, seg_end) in intervals {
        if seg_end <= seg_start + 1e-4 {
            continue;
        }
        let mut started = false;
        for i in 0..(pts.len() - 1) {
            let d0 = cum[i];
            let d1 = cum[i + 1];
            let seg_len = d1 - d0;
            if seg_len <= 1e-6 || d1 < seg_start || d0 > seg_end {
                continue;
            }
            let t0 = ((seg_start - d0) / seg_len).clamp(0.0, 1.0);
            let t1 = ((seg_end - d0) / seg_len).clamp(0.0, 1.0);
            let p0 = [
                pts[i][0] + (pts[i + 1][0] - pts[i][0]) * t0,
                pts[i][1] + (pts[i + 1][1] - pts[i][1]) * t0,
            ];
            let p1 = [
                pts[i][0] + (pts[i + 1][0] - pts[i][0]) * t1,
                pts[i][1] + (pts[i + 1][1] - pts[i][1]) * t1,
            ];
            if !started {
                pb.move_to(p0[0], p0[1]);
                started = true;
            }
            pb.line_to(p1[0], p1[1]);
        }
    }
    pb.finish()
}

fn rasterize_fill_coverage(path: &SkiaPath, width: u32, height: u32) -> Result<Vec<f32>, GfxError> {
    let mut pm = Pixmap::new(width, height).ok_or(GfxError::InvalidDimensions(width, height))?;
    let mut paint = Paint::default();
    paint.set_color(Color::WHITE);
    paint.anti_alias = true;
    pm.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
    let mut cov = Vec::with_capacity((width as usize) * (height as usize));
    for px in pm.data().as_chunks::<4>().0 {
        cov.push(f32::from(px[3]) / 255.0);
    }
    Ok(cov)
}

fn evaluate_fill_pixel(fill: &FillStyle, u: f32, v: f32) -> [f32; 4] {
    match fill {
        FillStyle::None => [0.0, 0.0, 0.0, 0.0],
        FillStyle::Solid { color } => [
            color[0] as f32,
            color[1] as f32,
            color[2] as f32,
            color[3] as f32,
        ],
        FillStyle::LinearGradient { start, end, stops } => {
            let dx = (end.x - start.x) as f32;
            let dy = (end.y - start.y) as f32;
            let len2 = (dx * dx + dy * dy).max(1e-6);
            let t = ((u - start.x as f32) * dx + (v - start.y as f32) * dy) / len2;
            sample_gradient_stops(stops, t)
        }
        FillStyle::RadialGradient {
            center,
            radius,
            stops,
        } => {
            let dx = u - center.x as f32;
            let dy = v - center.y as f32;
            let t = (dx * dx + dy * dy).sqrt() / (*radius as f32).max(1e-6);
            sample_gradient_stops(stops, t)
        }
        FillStyle::ConicGradient {
            center,
            start_angle_deg,
            stops,
        } => {
            let dx = u - center.x as f32;
            let dy = v - center.y as f32;
            let ang = dy.atan2(dx) - (*start_angle_deg as f32).to_radians();
            let t = ang.rem_euclid(TAU) / TAU;
            sample_gradient_stops(stops, t)
        }
    }
}

fn composite_straight_over(dst: &mut [u8; 4], src: [f32; 4]) {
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
    let r = (src[0] * sa + dr * da * (1.0 - sa)) / out_a;
    let g = (src[1] * sa + dg * da * (1.0 - sa)) / out_a;
    let b = (src[2] * sa + db * da * (1.0 - sa)) / out_a;
    dst[0] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
}

/// Renders a `VectorShapeData` (primitive/bezier path, boolean ops, fill/gradients, strokes, dashes, trim path).
pub fn render_shape_clip(
    shape: &VectorShapeData,
    width: u32,
    height: u32,
) -> Result<RgbaBuffer, GfxError> {
    if width == 0 || height == 0 {
        return Err(GfxError::InvalidDimensions(width, height));
    }

    let base_lyon = build_lyon_path(&shape.geometry, width, height);
    let base_skia = lyon_to_skia_path(&base_lyon)
        .ok_or_else(|| GfxError::InvalidPath("base shape produced an empty path".into()))?;

    let mut out = RgbaBuffer::transparent(width, height);

    // 1. Fill pass (supporting boolean layer composition and linear/radial/conic gradients).
    if !matches!(shape.fill, FillStyle::None) {
        let mut cov = rasterize_fill_coverage(&base_skia, width, height)?;
        for layer in &shape.boolean_layers {
            let layer_lyon = build_lyon_path(&layer.geometry, width, height);
            let Some(layer_skia) = lyon_to_skia_path(&layer_lyon) else {
                continue;
            };
            let b_cov = rasterize_fill_coverage(&layer_skia, width, height)?;
            for (a, &b) in cov.iter_mut().zip(b_cov.iter()) {
                *a = match layer.op {
                    BooleanOp::Union => (*a).max(b),
                    BooleanOp::Subtract => (*a) * (1.0 - b),
                    BooleanOp::Intersect => (*a) * b,
                    BooleanOp::Xor => (*a * (1.0 - b) + b * (1.0 - *a)).clamp(0.0, 1.0),
                };
            }
        }

        let wf = width as f32;
        let hf = height as f32;
        for y in 0..height {
            let v = (y as f32 + 0.5) / hf;
            for x in 0..width {
                let idx = (y * width + x) as usize;
                let alpha = cov[idx];
                if alpha <= 1e-4 {
                    continue;
                }
                let u = (x as f32 + 0.5) / wf;
                let mut col = evaluate_fill_pixel(&shape.fill, u, v);
                col[3] *= alpha;
                let px_idx = idx * 4;
                let mut dst = [
                    out.rgba[px_idx],
                    out.rgba[px_idx + 1],
                    out.rgba[px_idx + 2],
                    out.rgba[px_idx + 3],
                ];
                composite_straight_over(&mut dst, col);
                out.rgba[px_idx..px_idx + 4].copy_from_slice(&dst);
            }
        }
    }

    // 2. Stroke pass (supporting dashes and arc-length trim paths via lyon_geom + tiny-skia).
    if let Some(ref st) = shape.stroke {
        let stroke_path = if let Some(trim) = shape.trim_path {
            trim_lyon_path_to_skia(&base_lyon, trim)
        } else {
            Some(base_skia)
        };
        if let Some(sp) = stroke_path {
            let mut pm =
                Pixmap::new(width, height).ok_or(GfxError::InvalidDimensions(width, height))?;
            let mut paint = Paint::default();
            paint.set_color(
                Color::from_rgba(
                    st.color[0] as f32,
                    st.color[1] as f32,
                    st.color[2] as f32,
                    st.color[3] as f32,
                )
                .unwrap_or(Color::WHITE),
            );
            paint.anti_alias = true;

            let dash = if !st.dash_array.is_empty() {
                let intervals: Vec<f32> =
                    st.dash_array.iter().map(|v| (*v as f32).max(0.5)).collect();
                StrokeDash::new(intervals, st.dash_offset as f32)
            } else {
                None
            };

            let stroke = Stroke {
                width: (st.width as f32).max(0.5),
                miter_limit: 4.0,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                dash,
            };
            pm.stroke_path(&sp, &paint, &stroke, Transform::identity(), None);
            let stroke_buf = RgbaBuffer::from_premultiplied_pixmap(&pm);
            for (dst, src) in out
                .rgba
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(stroke_buf.rgba.as_chunks::<4>().0.iter())
            {
                if src[3] > 0 {
                    composite_straight_over(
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

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cut_core::{Point2D, ShapeBooleanLayer, StrokeStyle};

    #[test]
    fn shapes_primitives_booleans_gradients_dashes_and_trim_path_render_distinctly() {
        let rect = VectorShapeData {
            geometry: ShapeGeometry::Rect {
                x: 0.15,
                y: 0.15,
                width: 0.5,
                height: 0.5,
            },
            boolean_layers: Vec::new(),
            fill: FillStyle::Solid {
                color: [0.9, 0.2, 0.2, 1.0],
            },
            stroke: None,
            trim_path: None,
        };
        let circle_layer = ShapeBooleanLayer {
            op: BooleanOp::Subtract,
            geometry: ShapeGeometry::Ellipse {
                cx: 0.45,
                cy: 0.45,
                rx: 0.22,
                ry: 0.22,
            },
        };
        let mut sub_shape = rect.clone();
        sub_shape.boolean_layers.push(circle_layer);

        let a = render_shape_clip(&rect, 96, 64).unwrap();
        let b = render_shape_clip(&sub_shape, 96, 64).unwrap();
        assert_ne!(a.rgba, b.rgba);
        // Subtracting circle leaves center pixel transparent.
        let center_idx = ((28 * 96) + 43) * 4;
        assert!(a.rgba[center_idx + 3] > 200);
        assert_eq!(b.rgba[center_idx + 3], 0);

        // Conic gradient + dashed trimmed stroke renders cleanly.
        let conic = VectorShapeData {
            geometry: ShapeGeometry::Star {
                cx: 0.5,
                cy: 0.5,
                outer_radius: 0.4,
                inner_radius: 0.18,
                points: 5,
                rotation_deg: 0.0,
            },
            boolean_layers: Vec::new(),
            fill: FillStyle::ConicGradient {
                center: Point2D { x: 0.5, y: 0.5 },
                start_angle_deg: 0.0,
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: [1.0, 0.1, 0.1, 1.0],
                    },
                    GradientStop {
                        offset: 0.5,
                        color: [0.1, 1.0, 0.2, 1.0],
                    },
                    GradientStop {
                        offset: 1.0,
                        color: [0.1, 0.2, 1.0, 1.0],
                    },
                ],
            },
            stroke: Some(StrokeStyle {
                color: [1.0, 1.0, 1.0, 1.0],
                width: 3.0,
                dash_array: vec![6.0, 4.0],
                dash_offset: 1.0,
            }),
            trim_path: Some(TrimPath {
                start: 0.0,
                end: 0.65,
                offset: 0.1,
            }),
        };
        let c = render_shape_clip(&conic, 96, 64).unwrap();
        let non_empty = c
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 10)
            .count();
        assert!(non_empty > 200);
    }
}
