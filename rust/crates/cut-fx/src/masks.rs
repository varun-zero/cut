//! Mask evaluation: cubic bezier contour sampling, 2x2 anti-aliased rasterization,
//! morphological expand/contract, separable Gaussian feather, invert, opacity,
//! multi-mask boolean combination (Add / Subtract / Intersect), and keyframe interpolation.

use cut_core::{ClipMask, MaskMode, MaskVertex, Point2D};

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn lerp_pt(a: Point2D, b: Point2D, t: f64) -> Point2D {
    Point2D {
        x: lerp(a.x, b.x, t),
        y: lerp(a.y, b.y, t),
    }
}

fn lerp_vertex(a: &MaskVertex, b: &MaskVertex, t: f64) -> MaskVertex {
    MaskVertex {
        position: lerp_pt(a.position, b.position, t),
        in_handle: lerp_pt(a.in_handle, b.in_handle, t),
        out_handle: lerp_pt(a.out_handle, b.out_handle, t),
    }
}

/// Evaluates a mask's vertex list at `local_frame`, interpolating `path_keyframes` when present.
pub fn evaluate_mask_vertices(mask: &ClipMask, local_frame: u64) -> Vec<MaskVertex> {
    if mask.path_keyframes.is_empty() {
        return mask.vertices.clone();
    }
    let mut kfs = mask.path_keyframes.clone();
    kfs.sort_by_key(|k| k.frame);
    if local_frame <= kfs[0].frame {
        return kfs[0].vertices.clone();
    }
    let last = kfs.len() - 1;
    if local_frame >= kfs[last].frame {
        return kfs[last].vertices.clone();
    }
    for pair in kfs.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if local_frame >= a.frame && local_frame <= b.frame {
            if a.vertices.len() != b.vertices.len() || b.frame == a.frame {
                return a.vertices.clone();
            }
            let t = (local_frame - a.frame) as f64 / (b.frame - a.frame) as f64;
            return a
                .vertices
                .iter()
                .zip(b.vertices.iter())
                .map(|(va, vb)| lerp_vertex(va, vb, t))
                .collect();
        }
    }
    mask.vertices.clone()
}

fn cubic_point(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    t: f32,
) -> (f32, f32) {
    let mt = 1.0 - t;
    let mt2 = mt * mt;
    let t2 = t * t;
    let a = mt2 * mt;
    let b = 3.0 * mt2 * t;
    let c = 3.0 * mt * t2;
    let d = t2 * t;
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

fn sample_bezier_polygon(vertices: &[MaskVertex], width: u32, height: u32) -> Vec<(f32, f32)> {
    if vertices.len() < 3 {
        return Vec::new();
    }
    let wf = width as f32;
    let hf = height as f32;
    let steps = 16usize;
    let mut poly = Vec::with_capacity(vertices.len() * steps);
    for i in 0..vertices.len() {
        let a = &vertices[i];
        let b = &vertices[(i + 1) % vertices.len()];
        let p0 = (a.position.x as f32 * wf, a.position.y as f32 * hf);
        let p1 = (a.out_handle.x as f32 * wf, a.out_handle.y as f32 * hf);
        let p2 = (b.in_handle.x as f32 * wf, b.in_handle.y as f32 * hf);
        let p3 = (b.position.x as f32 * wf, b.position.y as f32 * hf);
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            poly.push(cubic_point(p0, p1, p2, p3, t));
        }
    }
    poly
}

fn point_in_polygon(px: f32, py: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        let intersect = ((yi > py) != (yj > py))
            && (px < (xj - xi) * (py - yi) / ((yj - yi).abs().max(1e-6) * (yj - yi).signum()) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn rasterize_polygon_aa(poly: &[(f32, f32)], width: u32, height: u32) -> Vec<f32> {
    let mut out = vec![0.0f32; (width * height) as usize];
    if poly.len() < 3 {
        return out;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &(x, y) in poly {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let x0 = (min_x.floor().max(0.0) as u32).min(width);
    let y0 = (min_y.floor().max(0.0) as u32).min(height);
    let x1 = ((max_x.ceil() as i32 + 1).max(0) as u32).min(width);
    let y1 = ((max_y.ceil() as i32 + 1).max(0) as u32).min(height);

    let offsets = [0.25f32, 0.75f32];
    for y in y0..y1 {
        for x in x0..x1 {
            let mut hits = 0u32;
            for oy in offsets {
                for ox in offsets {
                    if point_in_polygon(x as f32 + ox, y as f32 + oy, poly) {
                        hits += 1;
                    }
                }
            }
            out[(y * width + x) as usize] = hits as f32 * 0.25;
        }
    }
    out
}

fn apply_expand(mask: &[f32], width: u32, height: u32, expand_px: f32) -> Vec<f32> {
    let r = expand_px.abs().round().clamp(0.0, 24.0) as i32;
    if r == 0 {
        return mask.to_vec();
    }
    let dilate = expand_px > 0.0;
    let w = width as i32;
    let h = height as i32;
    let r2 = r * r;
    let mut out = vec![0.0f32; mask.len()];
    for y in 0..h {
        for x in 0..w {
            let mut best = if dilate { 0.0f32 } else { 1.0f32 };
            for dy in -r..=r {
                let sy = (y + dy).clamp(0, h - 1);
                for dx in -r..=r {
                    if dx * dx + dy * dy > r2 {
                        continue;
                    }
                    let sx = (x + dx).clamp(0, w - 1);
                    let v = mask[(sy * w + sx) as usize];
                    if dilate {
                        if v > best {
                            best = v;
                        }
                    } else if v < best {
                        best = v;
                    }
                }
            }
            out[(y * w + x) as usize] = best;
        }
    }
    out
}

fn apply_feather(mask: &[f32], width: u32, height: u32, radius_px: f32) -> Vec<f32> {
    let radius = radius_px.clamp(0.0, 48.0);
    if radius <= 0.1 {
        return mask.to_vec();
    }
    let sigma = (radius * 0.5).max(0.5);
    let inv_2s2 = 1.0 / (2.0 * sigma * sigma);
    let taps = radius.ceil().clamp(1.0, 24.0) as i32;
    let mut weights = Vec::with_capacity((taps * 2 + 1) as usize);
    let mut wsum = 0.0f32;
    for i in -taps..=taps {
        let fi = i as f32;
        let wt = (-(fi * fi) * inv_2s2).exp();
        weights.push(wt);
        wsum += wt;
    }
    for wt in &mut weights {
        *wt /= wsum.max(1e-6);
    }

    let w = width as i32;
    let h = height as i32;
    let mut pass0 = vec![0.0f32; mask.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0f32;
            for i in -taps..=taps {
                let sx = (x + i).clamp(0, w - 1);
                acc += mask[(y * w + sx) as usize] * weights[(i + taps) as usize];
            }
            pass0[(y * w + x) as usize] = acc;
        }
    }
    let mut out = vec![0.0f32; mask.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0f32;
            for i in -taps..=taps {
                let sy = (y + i).clamp(0, h - 1);
                acc += pass0[(sy * w + x) as usize] * weights[(i + taps) as usize];
            }
            out[(y * w + x) as usize] = acc.clamp(0.0, 1.0);
        }
    }
    out
}

/// Evaluates a single `ClipMask` into a `[0, 1]` coverage buffer of size `width * height`.
pub fn rasterize_single_mask(
    mask: &ClipMask,
    width: u32,
    height: u32,
    local_frame: u64,
) -> Vec<f32> {
    let verts = evaluate_mask_vertices(mask, local_frame);
    let poly = sample_bezier_polygon(&verts, width, height);
    let mut buf = rasterize_polygon_aa(&poly, width, height);
    if mask.expand.abs() > 0.01 {
        buf = apply_expand(&buf, width, height, mask.expand as f32);
    }
    if mask.feather > 0.01 {
        buf = apply_feather(&buf, width, height, mask.feather as f32);
    }
    let opacity = (mask.opacity as f32).clamp(0.0, 1.0);
    for v in &mut buf {
        let val = if mask.invert { 1.0 - *v } else { *v };
        *v = (val * opacity).clamp(0.0, 1.0);
    }
    buf
}

/// Evaluates and combines a clip's mask stack at `local_frame`.
///
/// - If `effects_only_filter` is `Some(true)`, evaluates only masks with `effects_only == true`.
/// - If `effects_only_filter` is `Some(false)`, evaluates only clip-alpha masks (`effects_only == false`).
/// - If `effects_only_filter` is `None`, evaluates all masks on the clip.
///
/// Returns `None` when no matching masks are present (caller should treat coverage as 1.0 everywhere).
pub fn evaluate_clip_masks(
    masks: &[ClipMask],
    width: u32,
    height: u32,
    local_frame: u64,
    effects_only_filter: Option<bool>,
) -> Option<Vec<f32>> {
    let active: Vec<&ClipMask> = masks
        .iter()
        .filter(|m| {
            m.enabled
                && match effects_only_filter {
                    Some(flag) => m.effects_only == flag,
                    None => true,
                }
        })
        .collect();
    if active.is_empty() {
        return None;
    }

    let len = (width * height) as usize;
    let mut acc: Option<Vec<f32>> = None;
    for mask in active {
        let single = rasterize_single_mask(mask, width, height, local_frame);
        acc = match acc {
            None => match mask.mode {
                MaskMode::Subtract => Some(
                    single
                        .into_iter()
                        .map(|v| (1.0 - v).clamp(0.0, 1.0))
                        .collect(),
                ),
                MaskMode::Add | MaskMode::Intersect => Some(single),
            },
            Some(mut cur) => {
                for i in 0..len {
                    cur[i] = match mask.mode {
                        MaskMode::Add => cur[i].max(single[i]),
                        MaskMode::Subtract => (cur[i] * (1.0 - single[i])).clamp(0.0, 1.0),
                        MaskMode::Intersect => (cur[i] * single[i]).clamp(0.0, 1.0),
                    };
                }
                Some(cur)
            }
        };
    }
    acc
}

#[cfg(test)]
mod tests {
    use super::*;
    use cut_core::MaskKeyframe;

    fn rect_mask(id: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> ClipMask {
        ClipMask {
            id: id.into(),
            name: id.into(),
            vertices: vec![
                MaskVertex::corner(x0, y0),
                MaskVertex::corner(x1, y0),
                MaskVertex::corner(x1, y1),
                MaskVertex::corner(x0, y1),
            ],
            closed: true,
            feather: 0.0,
            expand: 0.0,
            invert: false,
            opacity: 1.0,
            mode: MaskMode::Add,
            effects_only: false,
            enabled: true,
            path_keyframes: Vec::new(),
        }
    }

    #[test]
    fn bezier_mask_invert_opacity_expand_and_feather_behave_as_expected() {
        let mut m = rect_mask("m1", 0.25, 0.25, 0.75, 0.75);
        let base = rasterize_single_mask(&m, 64, 64, 0);
        assert!(base[32 * 64 + 32] > 0.95);
        assert!(base[2 * 64 + 2] < 0.05);

        m.invert = true;
        let inv = rasterize_single_mask(&m, 64, 64, 0);
        assert!(inv[32 * 64 + 32] < 0.05);
        assert!(inv[2 * 64 + 2] > 0.95);

        m.invert = false;
        m.opacity = 0.5;
        let half = rasterize_single_mask(&m, 64, 64, 0);
        assert!((half[32 * 64 + 32] - 0.5).abs() < 0.05);

        m.opacity = 1.0;
        m.expand = 6.0;
        let expanded = rasterize_single_mask(&m, 64, 64, 0);
        let base_sum: f32 = base.iter().sum();
        let exp_sum: f32 = expanded.iter().sum();
        assert!(exp_sum > base_sum * 1.15);

        m.expand = 0.0;
        m.feather = 8.0;
        let feathered = rasterize_single_mask(&m, 64, 64, 0);
        // Edge pixel near x=16 (0.25*64) becomes soft intermediate value
        let edge = feathered[32 * 64 + 16];
        assert!(edge > 0.1 && edge < 0.9, "feathered edge={edge}");
    }

    #[test]
    fn multi_mask_add_subtract_intersect_and_keyframe_interpolation() {
        let m1 = rect_mask("m1", 0.1, 0.2, 0.6, 0.8);
        let mut m2 = rect_mask("m2", 0.4, 0.2, 0.9, 0.8);

        m2.mode = MaskMode::Add;
        let add = evaluate_clip_masks(&[m1.clone(), m2.clone()], 64, 64, 0, None).unwrap();
        assert!(add[32 * 64 + 12] > 0.9 && add[32 * 64 + 52] > 0.9);

        m2.mode = MaskMode::Subtract;
        let sub = evaluate_clip_masks(&[m1.clone(), m2.clone()], 64, 64, 0, None).unwrap();
        assert!(sub[32 * 64 + 12] > 0.9);
        assert!(sub[32 * 64 + 32] < 0.05);

        m2.mode = MaskMode::Intersect;
        let inter = evaluate_clip_masks(&[m1.clone(), m2.clone()], 64, 64, 0, None).unwrap();
        assert!(inter[32 * 64 + 12] < 0.05);
        assert!(inter[32 * 64 + 32] > 0.9);
        assert!(inter[32 * 64 + 52] < 0.05);

        // Keyframed path moves rectangle from left to right
        let mut anim = rect_mask("anim", 0.05, 0.2, 0.35, 0.8);
        anim.path_keyframes = vec![
            MaskKeyframe {
                frame: 0,
                vertices: rect_mask("a", 0.05, 0.2, 0.35, 0.8).vertices,
                closed: true,
            },
            MaskKeyframe {
                frame: 20,
                vertices: rect_mask("b", 0.65, 0.2, 0.95, 0.8).vertices,
                closed: true,
            },
        ];
        let at_0 = rasterize_single_mask(&anim, 64, 64, 0);
        let at_10 = rasterize_single_mask(&anim, 64, 64, 10);
        let at_20 = rasterize_single_mask(&anim, 64, 64, 20);
        assert!(at_0[32 * 64 + 12] > 0.9 && at_0[32 * 64 + 52] < 0.05);
        assert!(at_10[32 * 64 + 32] > 0.9);
        assert!(at_20[32 * 64 + 52] > 0.9 && at_20[32 * 64 + 12] < 0.05);
    }
}
