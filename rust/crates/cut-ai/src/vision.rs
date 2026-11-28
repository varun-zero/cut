use crate::AiError;
use cut_core::{Command, InterpolationMode, MaskVertex, MotionTrack, Point2D, TrackSample};
use cut_render::FrameBuffer;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

fn validate_frame(frame: &FrameBuffer) -> Result<(), AiError> {
    let expected = (frame.width as usize)
        .saturating_mul(frame.height as usize)
        .saturating_mul(4);
    if frame.width == 0 || frame.height == 0 || frame.rgba.len() != expected {
        return Err(AiError::InvalidInput(format!(
            "Invalid FrameBuffer {}x{} with {} bytes (expected {}).",
            frame.width,
            frame.height,
            frame.rgba.len(),
            expected
        )));
    }
    Ok(())
}

#[inline]
fn luma_at(frame: &FrameBuffer, x: i32, y: i32) -> f64 {
    let cx = x.clamp(0, frame.width as i32 - 1) as usize;
    let cy = y.clamp(0, frame.height as i32 - 1) as usize;
    let idx = (cy * frame.width as usize + cx) * 4;
    0.2126 * f64::from(frame.rgba[idx])
        + 0.7152 * f64::from(frame.rgba[idx + 1])
        + 0.0722 * f64::from(frame.rgba[idx + 2])
}

#[inline]
fn sample_rgba_bilinear(frame: &FrameBuffer, x: f64, y: f64) -> [u8; 4] {
    let w = frame.width as i32;
    let h = frame.height as i32;
    let fx = x.clamp(0.0, f64::from(w - 1));
    let fy = y.clamp(0.0, f64::from(h - 1));
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - f64::from(x0);
    let ty = fy - f64::from(y0);

    let idx = |px: i32, py: i32| ((py as usize) * (frame.width as usize) + (px as usize)) * 4;
    let i00 = idx(x0, y0);
    let i10 = idx(x1, y0);
    let i01 = idx(x0, y1);
    let i11 = idx(x1, y1);

    let mut out = [0u8; 4];
    for (c, slot) in out.iter_mut().enumerate() {
        let top = f64::from(frame.rgba[i00 + c]) * (1.0 - tx) + f64::from(frame.rgba[i10 + c]) * tx;
        let bot = f64::from(frame.rgba[i01 + c]) * (1.0 - tx) + f64::from(frame.rgba[i11 + c]) * tx;
        let val = top * (1.0 - ty) + bot * ty;
        *slot = val.round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// Computes Normalized Cross-Correlation (NCC) between a template patch in `prev` centered at `(px, py)`
/// and a candidate patch in `curr` centered at `(cx, cy)`.
fn patch_ncc(
    prev: &FrameBuffer,
    px: i32,
    py: i32,
    curr: &FrameBuffer,
    cx: i32,
    cy: i32,
    radius: i32,
) -> f64 {
    let mut sum_a: f64 = 0.0;
    let mut sum_b: f64 = 0.0;
    let mut count: f64 = 0.0;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            sum_a += luma_at(prev, px + dx, py + dy);
            sum_b += luma_at(curr, cx + dx, cy + dy);
            count += 1.0;
        }
    }
    let mean_a = sum_a / count.max(1.0);
    let mean_b = sum_b / count.max(1.0);

    let mut num = 0.0;
    let mut den_a = 0.0;
    let mut den_b = 0.0;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let da = luma_at(prev, px + dx, py + dy) - mean_a;
            let db = luma_at(curr, cx + dx, cy + dy) - mean_b;
            num += da * db;
            den_a += da * da;
            den_b += db * db;
        }
    }
    let denom = (den_a * den_b).sqrt();
    if denom < 1e-6 {
        // Uniform regions: fall back to inverse mean intensity delta.
        let diff = (mean_a - mean_b).abs() / 255.0;
        return (1.0 - diff).clamp(0.0, 1.0);
    }
    ((num / denom) * 0.5 + 0.5).clamp(0.0, 1.0)
}

fn track_single_point_step(
    prev: &FrameBuffer,
    curr: &FrameBuffer,
    px: i32,
    py: i32,
    patch_radius: i32,
    search_radius: i32,
) -> (i32, i32, f64) {
    let w = curr.width as i32;
    let h = curr.height as i32;
    let mut best_x = px.clamp(0, w - 1);
    let mut best_y = py.clamp(0, h - 1);
    let mut best_score = -1.0f64;

    for sy in -search_radius..=search_radius {
        let cy = py + sy;
        if cy < 0 || cy >= h {
            continue;
        }
        for sx in -search_radius..=search_radius {
            let cx = px + sx;
            if cx < 0 || cx >= w {
                continue;
            }
            let score = patch_ncc(prev, px, py, curr, cx, cy, patch_radius);
            if score > best_score {
                best_score = score;
                best_x = cx;
                best_y = cy;
            }
        }
    }
    (best_x, best_y, best_score.clamp(0.0, 1.0))
}

/// Configuration for single-point 2D NCC motion tracking.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PointTrackConfig {
    pub label: String,
    pub init_x_norm: f64,
    pub init_y_norm: f64,
    pub patch_radius: i32,
    pub search_radius: i32,
}

/// Configuration for 4-corner planar patch motion tracking (translation, scale, rotation).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PlanarTrackConfig {
    pub label: String,
    pub center_x_norm: f64,
    pub center_y_norm: f64,
    pub half_w_norm: f64,
    pub half_h_norm: f64,
    pub patch_radius: i32,
    pub search_radius: i32,
}

/// Tracks a single 2D feature point across a sequence of RGBA frames using Normalized Cross-Correlation.
pub fn track_point_sequence(
    frames: &[FrameBuffer],
    clip_id: &str,
    track_id: &str,
    config: &PointTrackConfig,
) -> Result<MotionTrack, AiError> {
    if frames.is_empty() {
        return Err(AiError::InvalidInput(
            "Point tracking requires at least one frame.".to_string(),
        ));
    }
    for f in frames {
        validate_frame(f)?;
    }
    let w = f64::from(frames[0].width);
    let h = f64::from(frames[0].height);
    let mut cur_x = (config.init_x_norm.clamp(0.0, 1.0) * (w - 1.0)).round() as i32;
    let mut cur_y = (config.init_y_norm.clamp(0.0, 1.0) * (h - 1.0)).round() as i32;
    let pr = config.patch_radius.max(1);
    let sr = config.search_radius.max(1);

    let mut samples = Vec::with_capacity(frames.len());
    samples.push(TrackSample {
        frame: 0,
        x: f64::from(cur_x) / (w - 1.0).max(1.0),
        y: f64::from(cur_y) / (h - 1.0).max(1.0),
        scale: 1.0,
        rotation_deg: 0.0,
        confidence: 1.0,
    });

    for idx in 1..frames.len() {
        let (nx, ny, conf) =
            track_single_point_step(&frames[idx - 1], &frames[idx], cur_x, cur_y, pr, sr);
        cur_x = nx;
        cur_y = ny;
        samples.push(TrackSample {
            frame: idx as u64,
            x: f64::from(cur_x) / (w - 1.0).max(1.0),
            y: f64::from(cur_y) / (h - 1.0).max(1.0),
            scale: 1.0,
            rotation_deg: 0.0,
            confidence: conf,
        });
    }

    Ok(MotionTrack {
        id: track_id.to_string(),
        clip_id: clip_id.to_string(),
        label: config.label.clone(),
        samples,
    })
}

/// Tracks a planar 4-corner patch across frames to recover translation, uniform scale, and rotation.
pub fn track_planar_box_sequence(
    frames: &[FrameBuffer],
    clip_id: &str,
    track_id: &str,
    config: &PlanarTrackConfig,
) -> Result<MotionTrack, AiError> {
    if frames.is_empty() {
        return Err(AiError::InvalidInput(
            "Planar tracking requires at least one frame.".to_string(),
        ));
    }
    let hw = config.half_w_norm.clamp(0.02, 0.45);
    let hh = config.half_h_norm.clamp(0.02, 0.45);
    let corners_init = [
        (config.center_x_norm - hw, config.center_y_norm - hh),
        (config.center_x_norm + hw, config.center_y_norm - hh),
        (config.center_x_norm + hw, config.center_y_norm + hh),
        (config.center_x_norm - hw, config.center_y_norm + hh),
    ];

    let mut corner_tracks = Vec::with_capacity(4);
    for (ci, &(cx, cy)) in corners_init.iter().enumerate() {
        let pt_cfg = PointTrackConfig {
            label: config.label.clone(),
            init_x_norm: cx,
            init_y_norm: cy,
            patch_radius: config.patch_radius,
            search_radius: config.search_radius,
        };
        corner_tracks.push(track_point_sequence(
            frames,
            clip_id,
            &format!("{track_id}_c{ci}"),
            &pt_cfg,
        )?);
    }

    let init_dx = corner_tracks[1].samples[0].x - corner_tracks[0].samples[0].x;
    let init_dy = corner_tracks[1].samples[0].y - corner_tracks[0].samples[0].y;
    let init_len = (init_dx * init_dx + init_dy * init_dy).sqrt().max(1e-6);
    let init_angle = init_dy.atan2(init_dx);

    let mut samples = Vec::with_capacity(frames.len());
    for f in 0..frames.len() {
        let mut mx = 0.0;
        let mut my = 0.0;
        let mut conf = 0.0;
        for ct in &corner_tracks {
            mx += ct.samples[f].x;
            my += ct.samples[f].y;
            conf += ct.samples[f].confidence;
        }
        mx /= 4.0;
        my /= 4.0;
        conf /= 4.0;

        let dx = corner_tracks[1].samples[f].x - corner_tracks[0].samples[f].x;
        let dy = corner_tracks[1].samples[f].y - corner_tracks[0].samples[f].y;
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        let scale = (len / init_len).clamp(0.1, 10.0);
        let rot_deg = (dy.atan2(dx) - init_angle) * 180.0 / PI;

        samples.push(TrackSample {
            frame: f as u64,
            x: mx,
            y: my,
            scale,
            rotation_deg: rot_deg,
            confidence: conf.clamp(0.0, 1.0),
        });
    }

    Ok(MotionTrack {
        id: track_id.to_string(),
        clip_id: clip_id.to_string(),
        label: config.label.clone(),
        samples,
    })
}

/// Converts a `MotionTrack` into animated `Command::SetMaskKeyframe` commands for tracked masks
/// and color power windows.
#[must_use]
pub fn build_tracked_mask_commands(
    clip_id: &str,
    mask_id: &str,
    base_vertices: &[MaskVertex],
    closed: bool,
    motion_track: &MotionTrack,
) -> Vec<Command> {
    let Some(base) = motion_track.samples.first().copied() else {
        return Vec::new();
    };
    motion_track
        .samples
        .iter()
        .map(|s| {
            let dx = s.x - base.x;
            let dy = s.y - base.y;
            let vertices = base_vertices
                .iter()
                .map(|v| MaskVertex {
                    position: Point2D {
                        x: v.position.x + dx,
                        y: v.position.y + dy,
                    },
                    in_handle: Point2D {
                        x: v.in_handle.x + dx,
                        y: v.in_handle.y + dy,
                    },
                    out_handle: Point2D {
                        x: v.out_handle.x + dx,
                        y: v.out_handle.y + dy,
                    },
                })
                .collect();
            Command::SetMaskKeyframe {
                clip_id: clip_id.to_string(),
                mask_id: mask_id.to_string(),
                frame: s.frame,
                vertices,
                closed: Some(closed),
            }
        })
        .collect()
}

/// Estimates global translational shift `(dx, dy)` in pixels from `prev` to `curr` via SAD search.
pub fn estimate_frame_translation(
    prev: &FrameBuffer,
    curr: &FrameBuffer,
    max_shift: i32,
) -> Result<(f64, f64), AiError> {
    validate_frame(prev)?;
    validate_frame(curr)?;
    if prev.width != curr.width || prev.height != curr.height {
        return Err(AiError::InvalidInput(
            "Frames must have identical dimensions for motion estimation.".to_string(),
        ));
    }
    let w = prev.width as i32;
    let h = prev.height as i32;
    let sr = max_shift.max(1).min((w.min(h) / 4).max(1));
    let step = (w.min(h) / 24).max(1);

    let mut best_dx = 0;
    let mut best_dy = 0;
    let mut best_sad = f64::INFINITY;

    for dy in -sr..=sr {
        for dx in -sr..=sr {
            let mut sad: f64 = 0.0;
            let mut count: f64 = 0.0;
            let mut y = sr;
            while y < h - sr {
                let mut x = sr;
                while x < w - sr {
                    let a = luma_at(prev, x, y);
                    let b = luma_at(curr, x + dx, y + dy);
                    sad += (a - b).abs();
                    count += 1.0;
                    x += step;
                }
                y += step;
            }
            let avg = sad / count.max(1.0);
            if avg < best_sad {
                best_sad = avg;
                best_dx = dx;
                best_dy = dy;
            }
        }
    }
    Ok((f64::from(best_dx), f64::from(best_dy)))
}

/// Output of deterministic video stabilization.
#[derive(Debug, Clone)]
pub struct StabilizationResult {
    pub frames: Vec<FrameBuffer>,
    pub raw_trajectory_x: Vec<f64>,
    pub raw_trajectory_y: Vec<f64>,
    pub smooth_trajectory_x: Vec<f64>,
    pub smooth_trajectory_y: Vec<f64>,
    pub crop_scale: f64,
}

/// Stabilizes camera shake across a frame sequence using translational trajectory estimation,
/// Gaussian temporal smoothing, and bilinear motion-compensated warping with border crop-scale.
pub fn stabilize_frame_sequence(
    frames: &[FrameBuffer],
    smooth_radius: usize,
    max_shift: i32,
) -> Result<StabilizationResult, AiError> {
    if frames.is_empty() {
        return Err(AiError::InvalidInput(
            "Stabilization requires at least one frame.".to_string(),
        ));
    }
    for f in frames {
        validate_frame(f)?;
    }
    let n = frames.len();
    let mut raw_x = vec![0.0f64; n];
    let mut raw_y = vec![0.0f64; n];
    for i in 1..n {
        let (dx, dy) = estimate_frame_translation(&frames[i - 1], &frames[i], max_shift)?;
        raw_x[i] = raw_x[i - 1] + dx;
        raw_y[i] = raw_y[i - 1] + dy;
    }

    let rad = smooth_radius.max(1);
    let sigma = (rad as f64 / 2.0).max(0.8);
    let mut smooth_x = vec![0.0f64; n];
    let mut smooth_y = vec![0.0f64; n];
    for (i, (sx_slot, sy_slot)) in smooth_x.iter_mut().zip(smooth_y.iter_mut()).enumerate() {
        let mut wx = 0.0;
        let mut wy = 0.0;
        let mut wsum = 0.0;
        let start = i.saturating_sub(rad);
        let end = (i + rad).min(n - 1);
        for j in start..=end {
            let d = (j as f64) - (i as f64);
            let w = (-0.5 * (d / sigma) * (d / sigma)).exp();
            wx += raw_x[j] * w;
            wy += raw_y[j] * w;
            wsum += w;
        }
        *sx_slot = wx / wsum.max(1e-9);
        *sy_slot = wy / wsum.max(1e-9);
    }

    let w_f = f64::from(frames[0].width);
    let h_f = f64::from(frames[0].height);
    let mut max_corr_x = 0.0f64;
    let mut max_corr_y = 0.0f64;
    for ((&sx, &rx), (&sy, &ry)) in smooth_x
        .iter()
        .zip(raw_x.iter())
        .zip(smooth_y.iter().zip(raw_y.iter()))
    {
        max_corr_x = max_corr_x.max((sx - rx).abs());
        max_corr_y = max_corr_y.max((sy - ry).abs());
    }
    let scale_x = w_f / (w_f - 2.0 * max_corr_x).max(w_f * 0.5);
    let scale_y = h_f / (h_f - 2.0 * max_corr_y).max(h_f * 0.5);
    let crop_scale = scale_x.max(scale_y).clamp(1.0, 1.5);

    let mut out_frames = Vec::with_capacity(n);
    let cx = (w_f - 1.0) * 0.5;
    let cy = (h_f - 1.0) * 0.5;
    for (i, src) in frames.iter().enumerate() {
        let corr_x = raw_x[i] - smooth_x[i];
        let corr_y = raw_y[i] - smooth_y[i];
        let mut rgba = vec![0u8; src.rgba.len()];
        for y in 0..src.height {
            for x in 0..src.width {
                let sx = cx + (f64::from(x) - cx) / crop_scale + corr_x;
                let sy = cy + (f64::from(y) - cy) / crop_scale + corr_y;
                let px = sample_rgba_bilinear(src, sx, sy);
                let dst = ((y * src.width + x) * 4) as usize;
                rgba[dst..dst + 4].copy_from_slice(&px);
            }
        }
        out_frames.push(FrameBuffer {
            width: src.width,
            height: src.height,
            rgba,
        });
    }

    Ok(StabilizationResult {
        frames: out_frames,
        raw_trajectory_x: raw_x,
        raw_trajectory_y: raw_y,
        smooth_trajectory_x: smooth_x,
        smooth_trajectory_y: smooth_y,
        crop_scale,
    })
}

/// Detected visual focal point for a single frame (normalized `[0.0, 1.0]` coordinates).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct FocalPoint {
    pub frame: u64,
    pub x_norm: f64,
    pub y_norm: f64,
    pub saliency_score: f64,
}

/// Detects the primary visual subject center using Sobel edge energy and local luma contrast saliency.
pub fn detect_focal_point(frame: &FrameBuffer, frame_index: u64) -> Result<FocalPoint, AiError> {
    validate_frame(frame)?;
    let w = frame.width as i32;
    let h = frame.height as i32;
    let mut mean_luma = 0.0;
    let total_px = f64::from(w * h).max(1.0);
    for y in 0..h {
        for x in 0..w {
            mean_luma += luma_at(frame, x, y);
        }
    }
    mean_luma /= total_px;

    let mut sum_w = 0.0;
    let mut sum_x = 0.0;
    let mut sum_y = 0.0;
    for y in 1..(h - 1).max(1) {
        for x in 1..(w - 1).max(1) {
            let gx = -luma_at(frame, x - 1, y - 1)
                - 2.0 * luma_at(frame, x - 1, y)
                - luma_at(frame, x - 1, y + 1)
                + luma_at(frame, x + 1, y - 1)
                + 2.0 * luma_at(frame, x + 1, y)
                + luma_at(frame, x + 1, y + 1);
            let gy = -luma_at(frame, x - 1, y - 1)
                - 2.0 * luma_at(frame, x, y - 1)
                - luma_at(frame, x + 1, y - 1)
                + luma_at(frame, x - 1, y + 1)
                + 2.0 * luma_at(frame, x, y + 1)
                + luma_at(frame, x + 1, y + 1);
            let grad = (gx * gx + gy * gy).sqrt() / 1020.0;
            let contrast = (luma_at(frame, x, y) - mean_luma).abs() / 255.0;
            let saliency = grad * 0.65 + contrast * 0.35;
            if saliency > 0.05 {
                let weight = saliency * saliency;
                sum_w += weight;
                sum_x += f64::from(x) * weight;
                sum_y += f64::from(y) * weight;
            }
        }
    }

    if sum_w <= 1e-6 {
        return Ok(FocalPoint {
            frame: frame_index,
            x_norm: 0.5,
            y_norm: 0.5,
            saliency_score: 0.0,
        });
    }
    Ok(FocalPoint {
        frame: frame_index,
        x_norm: (sum_x / sum_w / f64::from((w - 1).max(1))).clamp(0.0, 1.0),
        y_norm: (sum_y / sum_w / f64::from((h - 1).max(1))).clamp(0.0, 1.0),
        saliency_score: (sum_w / total_px).min(1.0),
    })
}

/// Computes subject-aware auto-reframe `SetKeyframe` commands (e.g. 16:9 -> 9:16 or 1:1)
/// keeping the detected focal subject centered across frames.
pub fn compute_auto_reframe_commands(
    frames: &[FrameBuffer],
    clip_id: &str,
    target_width: u32,
    target_height: u32,
) -> Result<(Vec<FocalPoint>, Vec<Command>), AiError> {
    if frames.is_empty() || target_width == 0 || target_height == 0 {
        return Err(AiError::InvalidInput(
            "Auto-reframe requires at least one frame and positive target dimensions.".to_string(),
        ));
    }
    let src_w = f64::from(frames[0].width);
    let src_h = f64::from(frames[0].height);
    let dst_w = f64::from(target_width);
    let dst_h = f64::from(target_height);

    // Cover-fit scale so target canvas has no black bars.
    let fill_scale = (dst_w / src_w).max(dst_h / src_h);
    let scaled_w = src_w * fill_scale;
    let scaled_h = src_h * fill_scale;
    let max_pan_x = ((scaled_w - dst_w) * 0.5).max(0.0);
    let max_pan_y = ((scaled_h - dst_h) * 0.5).max(0.0);

    let mut focals = Vec::with_capacity(frames.len());
    for (idx, frame) in frames.iter().enumerate() {
        focals.push(detect_focal_point(frame, idx as u64)?);
    }

    let mut commands = Vec::with_capacity(focals.len() * 2 + 2);
    commands.push(Command::SetKeyframe {
        clip_id: clip_id.to_string(),
        param: "scale.x".to_string(),
        frame: 0,
        value: fill_scale,
        interpolation: Some(InterpolationMode::Linear),
    });
    commands.push(Command::SetKeyframe {
        clip_id: clip_id.to_string(),
        param: "scale.y".to_string(),
        frame: 0,
        value: fill_scale,
        interpolation: Some(InterpolationMode::Linear),
    });

    for fp in &focals {
        let desired_x = (0.5 - fp.x_norm) * scaled_w;
        let desired_y = (0.5 - fp.y_norm) * scaled_h;
        let clamped_x = desired_x.clamp(-max_pan_x, max_pan_x);
        let clamped_y = desired_y.clamp(-max_pan_y, max_pan_y);
        commands.push(Command::SetKeyframe {
            clip_id: clip_id.to_string(),
            param: "position.x".to_string(),
            frame: fp.frame,
            value: clamped_x,
            interpolation: Some(InterpolationMode::EaseInOut),
        });
        commands.push(Command::SetKeyframe {
            clip_id: clip_id.to_string(),
            param: "position.y".to_string(),
            frame: fp.frame,
            value: clamped_y,
            interpolation: Some(InterpolationMode::EaseInOut),
        });
    }

    Ok((focals, commands))
}

/// Detected content-based scene cut between `frame - 1` and `frame`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct SceneCutCandidate {
    pub frame: u64,
    pub histogram_distance: f64,
    pub luma_delta: f64,
    pub confidence: f64,
}

fn rgb_histogram_64(frame: &FrameBuffer) -> ([f64; 64], f64) {
    let mut bins = [0.0f64; 64];
    let mut luma_sum = 0.0f64;
    let total = (frame.width as usize * frame.height as usize).max(1) as f64;
    for px in frame.rgba.as_chunks::<4>().0 {
        let r = (px[0] >> 6) as usize;
        let g = (px[1] >> 6) as usize;
        let b = (px[2] >> 6) as usize;
        bins[(r << 4) | (g << 2) | b] += 1.0;
        luma_sum +=
            0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]);
    }
    for bin in &mut bins {
        *bin /= total;
    }
    (bins, luma_sum / (total * 255.0))
}

/// Detects visual scene cuts across frames using 64-bin RGB histogram Bhattacharyya distance
/// combined with mean luma delta (`threshold` typically in `[0.25, 0.65]`).
pub fn detect_content_scene_cuts(
    frames: &[FrameBuffer],
    threshold: f64,
) -> Result<Vec<SceneCutCandidate>, AiError> {
    if frames.len() < 2 {
        return Ok(Vec::new());
    }
    for f in frames {
        validate_frame(f)?;
    }
    let mut prev = rgb_histogram_64(&frames[0]);
    let mut cuts = Vec::new();
    for (idx, frame) in frames.iter().enumerate().skip(1) {
        let cur = rgb_histogram_64(frame);
        let bc: f64 = prev
            .0
            .iter()
            .zip(cur.0.iter())
            .map(|(&a, &b)| (a * b).sqrt())
            .sum();
        let bhatt_dist = (1.0 - bc.clamp(0.0, 1.0)).sqrt();
        let luma_delta = (cur.1 - prev.1).abs();
        let combined = (bhatt_dist * 0.8 + luma_delta * 0.2).clamp(0.0, 1.0);
        if combined >= threshold {
            cuts.push(SceneCutCandidate {
                frame: idx as u64,
                histogram_distance: bhatt_dist,
                luma_delta,
                confidence: combined,
            });
        }
        prev = cur;
    }
    Ok(cuts)
}

/// Configuration for deterministic border-seeded background removal / foreground matte extraction.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
pub struct AiMatteConfig {
    /// Normalized RGB distance threshold above which a pixel is foreground (default `0.18`).
    pub color_threshold: f64,
    /// Soft transition feather band width (default `0.10`).
    pub feather_width: f64,
    /// Border ring thickness in pixels used to estimate the background color distribution.
    pub border_sample_px: u32,
}

impl Default for AiMatteConfig {
    fn default() -> Self {
        Self {
            color_threshold: 0.18,
            feather_width: 0.10,
            border_sample_px: 2,
        }
    }
}

/// Result of `compute_ai_matte` containing the 8-bit alpha mask and RGBA foreground cutout.
#[derive(Debug, Clone)]
pub struct AiMatteResult {
    pub alpha: Vec<u8>,
    pub cutout: FrameBuffer,
    pub foreground_ratio: f64,
}

/// Segments foreground subject from background using a border-seeded statistical background
/// color model with edge-aware soft feathering and 3x3 matte denoising.
pub fn compute_ai_matte(
    frame: &FrameBuffer,
    config: &AiMatteConfig,
) -> Result<AiMatteResult, AiError> {
    validate_frame(frame)?;
    let w = frame.width as usize;
    let h = frame.height as usize;
    let max_border = (w / 2).min(h / 2).max(1);
    let border = (config.border_sample_px as usize).clamp(1, max_border);

    let mut sum_rgb = [0.0f64; 3];
    let mut border_count = 0.0f64;
    for y in 0..h {
        for x in 0..w {
            let on_border = x < border || x >= w - border || y < border || y >= h - border;
            if on_border {
                let idx = (y * w + x) * 4;
                sum_rgb[0] += f64::from(frame.rgba[idx]) / 255.0;
                sum_rgb[1] += f64::from(frame.rgba[idx + 1]) / 255.0;
                sum_rgb[2] += f64::from(frame.rgba[idx + 2]) / 255.0;
                border_count += 1.0;
            }
        }
    }
    let bg = [
        sum_rgb[0] / border_count.max(1.0),
        sum_rgb[1] / border_count.max(1.0),
        sum_rgb[2] / border_count.max(1.0),
    ];

    let lo = config.color_threshold.clamp(0.01, 0.95);
    let hi = (lo + config.feather_width.max(0.01)).min(1.5);
    let mut raw_alpha = vec![0.0f64; w * h];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            let dr = f64::from(frame.rgba[idx]) / 255.0 - bg[0];
            let dg = f64::from(frame.rgba[idx + 1]) / 255.0 - bg[1];
            let db = f64::from(frame.rgba[idx + 2]) / 255.0 - bg[2];
            let dist = (dr * dr + dg * dg + db * db).sqrt() / 1.732_050_8;
            let t = ((dist - lo) / (hi - lo)).clamp(0.0, 1.0);
            raw_alpha[y * w + x] = t * t * (3.0 - 2.0 * t);
        }
    }

    // 3x3 gentle smoothing for clean anti-aliased alpha edges.
    let mut alpha = vec![0u8; w * h];
    let mut cutout_rgba = frame.rgba.clone();
    let mut fg_sum = 0.0;
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            let mut cnt = 0.0;
            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(h - 1);
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            for yy in y0..=y1 {
                for xx in x0..=x1 {
                    let weight = if xx == x && yy == y { 4.0 } else { 1.0 };
                    acc += raw_alpha[yy * w + xx] * weight;
                    cnt += weight;
                }
            }
            let a = (acc / cnt).clamp(0.0, 1.0);
            fg_sum += a;
            let a_u8 = (a * 255.0).round() as u8;
            alpha[y * w + x] = a_u8;
            cutout_rgba[(y * w + x) * 4 + 3] = a_u8;
        }
    }

    Ok(AiMatteResult {
        alpha,
        cutout: FrameBuffer {
            width: frame.width,
            height: frame.height,
            rgba: cutout_rgba,
        },
        foreground_ratio: fg_sum / (w * h).max(1) as f64,
    })
}

fn lanczos3_kernel(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 1e-9 {
        return 1.0;
    }
    if ax >= 3.0 {
        return 0.0;
    }
    let pix = PI * ax;
    (pix.sin() / pix) * ((pix / 3.0).sin() / (pix / 3.0))
}

/// Upscales an RGBA `FrameBuffer` by `factor` (`2` or `4`) using separable Lanczos-3 resampling
/// plus optional unsharp-mask edge enhancement (`sharpen` in `[0.0, 1.0]`).
pub fn upscale_rgba(
    frame: &FrameBuffer,
    factor: u32,
    sharpen: f32,
) -> Result<FrameBuffer, AiError> {
    validate_frame(frame)?;
    if factor != 2 && factor != 4 {
        return Err(AiError::InvalidInput(format!(
            "Upscale factor must be 2 or 4, got {factor}."
        )));
    }
    let out_w = frame.width.saturating_mul(factor);
    let out_h = frame.height.saturating_mul(factor);

    // Horizontal Lanczos-3 pass: (src_w, src_h) -> (out_w, src_h)
    let mut horiz = vec![0.0f64; (out_w as usize) * (frame.height as usize) * 4];
    for y in 0..frame.height as usize {
        for ox in 0..out_w as usize {
            let sx = (ox as f64 + 0.5) / f64::from(factor) - 0.5;
            let center = sx.floor() as i32;
            let mut accum = [0.0f64; 4];
            let mut wsum = 0.0;
            for k in -2..=3 {
                let ix = (center + k).clamp(0, frame.width as i32 - 1) as usize;
                let w = lanczos3_kernel(sx - f64::from(center + k));
                let src_idx = (y * frame.width as usize + ix) * 4;
                for c in 0..4 {
                    accum[c] += f64::from(frame.rgba[src_idx + c]) * w;
                }
                wsum += w;
            }
            let dst_idx = (y * out_w as usize + ox) * 4;
            for c in 0..4 {
                horiz[dst_idx + c] = (accum[c] / wsum.max(1e-9)).clamp(0.0, 255.0);
            }
        }
    }

    // Vertical Lanczos-3 pass: (out_w, src_h) -> (out_w, out_h)
    let mut scaled = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    for oy in 0..out_h as usize {
        let sy = (oy as f64 + 0.5) / f64::from(factor) - 0.5;
        let center = sy.floor() as i32;
        for ox in 0..out_w as usize {
            let mut accum = [0.0f64; 4];
            let mut wsum = 0.0;
            for k in -2..=3 {
                let iy = (center + k).clamp(0, frame.height as i32 - 1) as usize;
                let w = lanczos3_kernel(sy - f64::from(center + k));
                let src_idx = (iy * out_w as usize + ox) * 4;
                for c in 0..4 {
                    accum[c] += horiz[src_idx + c] * w;
                }
                wsum += w;
            }
            let dst_idx = (oy * out_w as usize + ox) * 4;
            for c in 0..4 {
                scaled[dst_idx + c] = (accum[c] / wsum.max(1e-9)).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    let sharp = sharpen.clamp(0.0, 1.0);
    if sharp <= 1e-4 {
        return Ok(FrameBuffer {
            width: out_w,
            height: out_h,
            rgba: scaled,
        });
    }

    // Unsharp mask detail pass.
    let w = out_w as usize;
    let h = out_h as usize;
    let mut sharpened = scaled.clone();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let idx = (y * w + x) * 4;
            let up = ((y - 1) * w + x) * 4;
            let dn = ((y + 1) * w + x) * 4;
            let lt = (y * w + (x - 1)) * 4;
            let rt = (y * w + (x + 1)) * 4;
            for c in 0..3 {
                let center = f32::from(scaled[idx + c]);
                let blur = (f32::from(scaled[up + c])
                    + f32::from(scaled[dn + c])
                    + f32::from(scaled[lt + c])
                    + f32::from(scaled[rt + c]))
                    * 0.25;
                let detail = center - blur;
                sharpened[idx + c] =
                    (center + detail * sharp * 0.75).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    Ok(FrameBuffer {
        width: out_w,
        height: out_h,
        rgba: sharpened,
    })
}

/// Block-based dense motion vector field between two consecutive frames.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct FlowField {
    pub width: u32,
    pub height: u32,
    pub block_size: u32,
    pub cols: u32,
    pub rows: u32,
    pub vx: Vec<f32>,
    pub vy: Vec<f32>,
}

/// Estimates a deterministic block-matching optical flow field from `a` to `b`.
pub fn estimate_block_optical_flow(
    a: &FrameBuffer,
    b: &FrameBuffer,
    block_size: u32,
    search_radius: i32,
) -> Result<FlowField, AiError> {
    validate_frame(a)?;
    validate_frame(b)?;
    if a.width != b.width || a.height != b.height {
        return Err(AiError::InvalidInput(
            "Optical flow requires identical frame dimensions.".to_string(),
        ));
    }
    let bs = block_size.max(2);
    let sr = search_radius.max(1);
    let cols = a.width.div_ceil(bs);
    let rows = a.height.div_ceil(bs);
    let mut vx = vec![0.0f32; (cols * rows) as usize];
    let mut vy = vec![0.0f32; (cols * rows) as usize];

    for by in 0..rows {
        for bx in 0..cols {
            let x0 = (bx * bs) as i32;
            let y0 = (by * bs) as i32;
            let x1 = ((bx + 1) * bs).min(a.width) as i32;
            let y1 = ((by + 1) * bs).min(a.height) as i32;

            let mut best_dx = 0;
            let mut best_dy = 0;
            let mut best_sad = f64::INFINITY;
            for dy in -sr..=sr {
                for dx in -sr..=sr {
                    let mut sad = 0.0;
                    for y in y0..y1 {
                        for x in x0..x1 {
                            sad += (luma_at(a, x, y) - luma_at(b, x + dx, y + dy)).abs();
                        }
                    }
                    // Tiny zero-motion preference breaks ties cleanly on flat regions.
                    let penalty = (dx * dx + dy * dy) as f64 * 1e-3;
                    if sad + penalty < best_sad {
                        best_sad = sad + penalty;
                        best_dx = dx;
                        best_dy = dy;
                    }
                }
            }
            let idx = (by * cols + bx) as usize;
            vx[idx] = best_dx as f32;
            vy[idx] = best_dy as f32;
        }
    }

    Ok(FlowField {
        width: a.width,
        height: a.height,
        block_size: bs,
        cols,
        rows,
        vx,
        vy,
    })
}

/// Synthesizes an intermediate frame at fractional position `t in [0.0, 1.0]` between `a` and `b`
/// using bidirectional motion-compensated optical flow warping.
pub fn interpolate_frame_optical_flow(
    a: &FrameBuffer,
    b: &FrameBuffer,
    t: f32,
    block_size: u32,
    search_radius: i32,
) -> Result<FrameBuffer, AiError> {
    validate_frame(a)?;
    validate_frame(b)?;
    let tf = f64::from(t.clamp(0.0, 1.0));
    if tf <= 1e-5 {
        return Ok(a.clone());
    }
    if tf >= 1.0 - 1e-5 {
        return Ok(b.clone());
    }
    let flow = estimate_block_optical_flow(a, b, block_size, search_radius)?;
    let bs = flow.block_size;
    let mut rgba = vec![0u8; a.rgba.len()];
    for y in 0..a.height {
        let by = (y / bs).min(flow.rows - 1);
        for x in 0..a.width {
            let bx = (x / bs).min(flow.cols - 1);
            let fidx = (by * flow.cols + bx) as usize;
            let dx = f64::from(flow.vx[fidx]);
            let dy = f64::from(flow.vy[fidx]);

            let pa = sample_rgba_bilinear(a, f64::from(x) - dx * tf, f64::from(y) - dy * tf);
            let pb = sample_rgba_bilinear(
                b,
                f64::from(x) + dx * (1.0 - tf),
                f64::from(y) + dy * (1.0 - tf),
            );
            let dst = ((y * a.width + x) * 4) as usize;
            for c in 0..4 {
                let blended = f64::from(pa[c]) * (1.0 - tf) + f64::from(pb[c]) * tf;
                rgba[dst + c] = blended.round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    Ok(FrameBuffer {
        width: a.width,
        height: a.height,
        rgba,
    })
}

/// Retimes an input frame sequence to `target_frame_count` using optical-flow frame interpolation
/// (smooth slow-motion / speed-ramp synthesis).
pub fn render_optical_flow_speed_ramp(
    frames: &[FrameBuffer],
    target_frame_count: usize,
    block_size: u32,
    search_radius: i32,
) -> Result<Vec<FrameBuffer>, AiError> {
    if frames.is_empty() || target_frame_count == 0 {
        return Err(AiError::InvalidInput(
            "Optical-flow speed ramp requires non-empty input frames and target_frame_count > 0."
                .to_string(),
        ));
    }
    if frames.len() == 1 || target_frame_count == 1 {
        return Ok(vec![frames[0].clone(); target_frame_count]);
    }

    let max_src = (frames.len() - 1) as f64;
    let max_dst = (target_frame_count - 1) as f64;
    let mut out = Vec::with_capacity(target_frame_count);
    for i in 0..target_frame_count {
        let pos = (i as f64 / max_dst) * max_src;
        let idx0 = (pos.floor() as usize).min(frames.len() - 1);
        let idx1 = (idx0 + 1).min(frames.len() - 1);
        let frac = (pos - idx0 as f64) as f32;
        if idx0 == idx1 || frac <= 1e-5 {
            out.push(frames[idx0].clone());
        } else {
            out.push(interpolate_frame_optical_flow(
                &frames[idx0],
                &frames[idx1],
                frac,
                block_size,
                search_radius,
            )?);
        }
    }
    Ok(out)
}
