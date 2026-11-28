use cut_core::{BlendMode, CornerPin, Transform3D};
use glam::{EulerRot, Mat3, Mat4, Quat, Vec2, Vec3 as GVec3};

/// Converts an 8-bit sRGB channel [0, 255] to linear-light f32 [0.0, 1.0] (IEC 61966-2-1).
#[inline]
pub fn srgb_u8_to_linear(v: u8) -> f32 {
    srgb_to_linear(f32::from(v) / 255.0)
}

/// Converts an sRGB float [0.0, 1.0] to linear-light f32 [0.0, 1.0].
#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Converts a linear-light f32 [0.0, 1.0] to sRGB float [0.0, 1.0].
#[inline]
pub fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Converts a linear-light f32 [0.0, 1.0] to quantized 8-bit sRGB [0, 255].
#[inline]
pub fn linear_to_srgb_u8(c: f32) -> u8 {
    (linear_to_srgb(c) * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Quantizes an f32 to IEEE 754 binary16 (FP16) precision and back to f32,
/// matching GPU `Rgba16Float` intermediate precision in the CPU reference path.
#[inline]
pub fn quantize_fp16(x: f32) -> f32 {
    let bits = x.to_bits();
    let sign = (bits >> 31) & 1;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;

    if exp == 255 {
        return x;
    }
    let half_exp = exp - 127 + 15;
    if half_exp <= 0 {
        return if sign == 1 { -0.0 } else { 0.0 };
    }
    if half_exp >= 31 {
        return if sign == 1 { -65504.0 } else { 65504.0 };
    }
    let half_mant = (mant + 0x0000_1000) >> 13;
    let (final_exp, final_mant) = if half_mant == 0x400 {
        (half_exp + 1, 0)
    } else {
        (half_exp, half_mant)
    };
    if final_exp >= 31 {
        return if sign == 1 { -65504.0 } else { 65504.0 };
    }
    let out_exp = ((final_exp - 15 + 127) as u32) << 23;
    let out_mant = (final_mant & 0x3ff) << 13;
    f32::from_bits((sign << 31) | out_exp | out_mant)
}

/// Encodes `BlendMode` to a shader-friendly integer index matching `compositor.wgsl`.
pub fn blend_mode_index(mode: BlendMode) -> u32 {
    match mode {
        BlendMode::Normal => 0,
        BlendMode::Multiply => 1,
        BlendMode::Screen => 2,
        BlendMode::Overlay => 3,
        BlendMode::Add => 4,
        BlendMode::Darken => 5,
        BlendMode::Lighten => 6,
        BlendMode::Difference => 7,
        BlendMode::Exclusion => 8,
        BlendMode::ColorDodge => 9,
        BlendMode::ColorBurn => 10,
        BlendMode::SoftLight => 11,
        BlendMode::HardLight => 12,
    }
}

/// Evaluates the per-channel W3C Compositing & Blending Level 1 function `B(dst, src)` in linear light.
#[inline]
pub fn blend_channel(mode: BlendMode, dst: f32, src: f32) -> f32 {
    match mode {
        BlendMode::Normal => src,
        BlendMode::Multiply => dst * src,
        BlendMode::Screen => dst + src - dst * src,
        BlendMode::Overlay => {
            if dst < 0.5 {
                2.0 * dst * src
            } else {
                1.0 - 2.0 * (1.0 - dst) * (1.0 - src)
            }
        }
        BlendMode::Add => (dst + src).min(1.0),
        BlendMode::Darken => dst.min(src),
        BlendMode::Lighten => dst.max(src),
        BlendMode::Difference => (dst - src).abs(),
        BlendMode::Exclusion => dst + src - 2.0 * dst * src,
        BlendMode::ColorDodge => {
            if dst <= 0.0 {
                0.0
            } else if src >= 1.0 {
                1.0
            } else {
                (dst / (1.0 - src)).min(1.0)
            }
        }
        BlendMode::ColorBurn => {
            if dst >= 1.0 {
                1.0
            } else if src <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - dst) / src).min(1.0)
            }
        }
        BlendMode::SoftLight => {
            if src <= 0.5 {
                dst - (1.0 - 2.0 * src) * dst * (1.0 - dst)
            } else {
                let d_fn = if dst <= 0.25 {
                    ((16.0 * dst - 12.0) * dst + 4.0) * dst
                } else {
                    dst.sqrt()
                };
                dst + (2.0 * src - 1.0) * (d_fn - dst)
            }
        }
        BlendMode::HardLight => {
            if src <= 0.5 {
                2.0 * dst * src
            } else {
                1.0 - 2.0 * (1.0 - dst) * (1.0 - src)
            }
        }
    }
}

/// W3C Compositing & Blending Level 1 Porter-Duff SrcOver with separable blend mode in linear light.
#[inline]
pub fn composite_linear(dst: [f32; 4], src: [f32; 4], mode: BlendMode) -> [f32; 4] {
    let sa = src[3].clamp(0.0, 1.0);
    let da = dst[3].clamp(0.0, 1.0);
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-6 {
        return [0.0, 0.0, 0.0, 0.0];
    }

    let mut out = [0.0f32; 4];
    for i in 0..3 {
        let blended = blend_channel(mode, dst[i], src[i]);
        let cs_term = sa * (1.0 - da) * src[i];
        let blend_term = sa * da * blended;
        let dst_term = (1.0 - sa) * da * dst[i];
        out[i] = quantize_fp16(((cs_term + blend_term + dst_term) / out_a).clamp(0.0, 1.0));
    }
    out[3] = quantize_fp16(out_a.clamp(0.0, 1.0));
    out
}

/// Solves a projective homography mapping the unit square `(0,0),(1,0),(0,1),(1,1)`
/// onto the four destination quad corners `p00, p10, p01, p11`.
pub fn homography_unit_square_to_quad(p00: Vec2, p10: Vec2, p01: Vec2, p11: Vec2) -> Option<Mat3> {
    let dx1 = p10.x - p11.x;
    let dy1 = p10.y - p11.y;
    let dx2 = p01.x - p11.x;
    let dy2 = p01.y - p11.y;
    let sx = p00.x - p10.x + p11.x - p01.x;
    let sy = p00.y - p10.y + p11.y - p01.y;

    let det = dx1 * dy2 - dx2 * dy1;
    if det.abs() < 1e-8 {
        return None;
    }

    let g = (sx * dy2 - dx2 * sy) / det;
    let h = (dx1 * sy - sx * dy1) / det;
    let a = p10.x - p00.x + g * p10.x;
    let b = p01.x - p00.x + h * p01.x;
    let c = p00.x;
    let d = p10.y - p00.y + g * p10.y;
    let e = p01.y - p00.y + h * p01.y;
    let f = p00.y;

    // Column-major Mat3 such that M * [u, v, 1]^T = [a*u + b*v + c, d*u + e*v + f, g*u + h*v + 1]^T
    Some(Mat3::from_cols(
        GVec3::new(a, d, g),
        GVec3::new(b, e, h),
        GVec3::new(c, f, 1.0),
    ))
}

/// Computes the 3x3 inverse homography `inv_h` mapping destination canvas UV `[0,1]^2`
/// back to source clip UV `[0,1]^2` for both 3D transforms and 4-point corner pins.
pub fn compute_inverse_homography(transform: &Transform3D, width: u32, height: u32) -> Mat3 {
    let forward = if let Some(cp) = transform.corner_pin {
        forward_corner_pin_homography(cp)
    } else {
        forward_transform3d_homography(transform, width, height)
    };

    if forward.determinant().abs() < 1e-8 {
        // Degenerate transform: map everything outside [0, 1] so layer draws transparent.
        Mat3::from_cols(
            GVec3::new(0.0, 0.0, 0.0),
            GVec3::new(0.0, 0.0, 0.0),
            GVec3::new(-10.0, -10.0, 1.0),
        )
    } else {
        forward.inverse()
    }
}

fn forward_corner_pin_homography(cp: CornerPin) -> Mat3 {
    let p00 = Vec2::new(cp.top_left.x as f32, cp.top_left.y as f32);
    let p10 = Vec2::new(cp.top_right.x as f32, cp.top_right.y as f32);
    let p01 = Vec2::new(cp.bottom_left.x as f32, cp.bottom_left.y as f32);
    let p11 = Vec2::new(cp.bottom_right.x as f32, cp.bottom_right.y as f32);
    homography_unit_square_to_quad(p00, p10, p01, p11).unwrap_or(Mat3::IDENTITY)
}

fn forward_transform3d_homography(transform: &Transform3D, width: u32, height: u32) -> Mat3 {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let aspect = w / h;

    let anchor_x = transform.anchor.x as f32;
    let anchor_y = transform.anchor.y as f32;

    let rx = (transform.rotation_deg.x as f32).to_radians();
    let ry = (transform.rotation_deg.y as f32).to_radians();
    let rz = (transform.rotation_deg.z as f32).to_radians();
    let rot = Mat4::from_quat(Quat::from_euler(EulerRot::XYZ, rx, ry, rz));

    let scale = Mat4::from_scale(GVec3::new(
        transform.scale.x as f32,
        transform.scale.y as f32,
        transform.scale.z as f32,
    ));

    // 2D skew matrix in anchor-centered plane.
    let skew_x = (transform.skew.x as f32).to_radians().tan();
    let skew_y = (transform.skew.y as f32).to_radians().tan();
    let skew = Mat4::from_cols_array(&[
        1.0, skew_y, 0.0, 0.0, skew_x, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    let tx = transform.position.x as f32 / w;
    let ty = transform.position.y as f32 / h;
    let tz = transform.position.z as f32 / 1000.0;

    let project_corner = |u: f32, v: f32| -> Vec2 {
        // Aspect-corrected local space centered at anchor so rotations preserve aspect ratio.
        let lx = (u - anchor_x) * aspect;
        let ly = v - anchor_y;
        let p = rot * scale * skew * GVec3::new(lx, ly, 0.0).extend(1.0);
        let z_eye = 2.0_f32;
        let denom = (1.0 - (p.z + tz) / z_eye).max(0.05);
        let px = (p.x / denom) / aspect + anchor_x + tx;
        let py = (p.y / denom) + anchor_y + ty;
        Vec2::new(px, py)
    };

    let p00 = project_corner(0.0, 0.0);
    let p10 = project_corner(1.0, 0.0);
    let p01 = project_corner(0.0, 1.0);
    let p11 = project_corner(1.0, 1.0);

    homography_unit_square_to_quad(p00, p10, p01, p11).unwrap_or(Mat3::IDENTITY)
}

/// Applies inverse homography `inv_h` to destination UV `(u, v)`.
#[inline]
pub fn apply_homography(inv_h: Mat3, uv: Vec2) -> Option<Vec2> {
    let q = inv_h * GVec3::new(uv.x, uv.y, 1.0);
    if q.z.abs() < 1e-6 {
        return None;
    }
    Some(Vec2::new(q.x / q.z, q.y / q.z))
}

/// Computes deterministic shutter velocity vector in UV space for transform motion blur.
pub fn compute_motion_blur_shutter(transform: &Transform3D, width: u32, height: u32) -> Vec2 {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let vx = (transform.position.x as f32 / w) * 0.15
        + (transform.rotation_deg.z as f32 / 360.0) * 0.08
        + (transform.skew.x as f32 / 90.0) * 0.06;
    let vy = (transform.position.y as f32 / h) * 0.15
        + (transform.rotation_deg.x as f32 / 360.0) * 0.08
        + (transform.skew.y as f32 / 90.0) * 0.06;
    let v = Vec2::new(vx, vy);
    if v.length() < 1e-4 {
        // Default 180-degree shutter micro-sweep when motion_blur is enabled on an untransformed clip.
        Vec2::new(0.015, 0.0)
    } else {
        v.clamp_length_max(0.08)
    }
}

/// Serializes `Mat3` rows as 3 `vec4<f32>` (row-major) for WGSL uniform upload without unsafe code.
pub fn mat3_to_wgsl_rows(m: Mat3) -> [[f32; 4]; 3] {
    let r0 = m.row(0);
    let r1 = m.row(1);
    let r2 = m.row(2);
    [
        [r0.x, r0.y, r0.z, 0.0],
        [r1.x, r1.y, r1.z, 0.0],
        [r2.x, r2.y, r2.z, 0.0],
    ]
}
