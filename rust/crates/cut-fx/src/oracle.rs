//! CPU FP16 test-oracle evaluator for built-in effects and color grading.
//! Used strictly for test-oracle verification (`cfg(test)` or `feature = "oracle"`).

use crate::color::bake_color_grade_lut3d;
use crate::plugin::EffectRegistry;
use cut_core::{ColorGradeSpec, EffectInstance};

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn mix_f32(a: f32, b: f32, t: f32) -> f32 {
    a * (1.0 - t) + b * t
}

fn mix_rgba(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        mix_f32(a[0], b[0], t),
        mix_f32(a[1], b[1], t),
        mix_f32(a[2], b[2], t),
        mix_f32(a[3], b[3], t),
    ]
}

fn sample_bilinear(buf: &[[f32; 4]], width: u32, height: u32, u: f32, v: f32) -> [f32; 4] {
    let w = width.max(1);
    let h = height.max(1);
    let fx = (u.clamp(0.0, 1.0) * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (v.clamp(0.0, 1.0) * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let x0 = fx.floor() as u32;
    let y0 = fy.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let c00 = buf[(y0 * w + x0) as usize];
    let c10 = buf[(y0 * w + x1) as usize];
    let c01 = buf[(y1 * w + x0) as usize];
    let c11 = buf[(y1 * w + x1) as usize];

    let mut out = [0.0f32; 4];
    for i in 0..4 {
        let top = c00[i] * (1.0 - tx) + c10[i] * tx;
        let bot = c01[i] * (1.0 - tx) + c11[i] * tx;
        out[i] = top * (1.0 - ty) + bot * ty;
    }
    out
}

fn wang_hash(v: u32) -> u32 {
    let mut x = (v ^ 61u32) ^ (v >> 16);
    x = x.wrapping_mul(9);
    x ^= x >> 4;
    x = x.wrapping_mul(0x27d4_eb2d);
    x ^= x >> 15;
    x
}

fn rand01(idx: u32, frame: u32, seed: u32, salt: u32) -> f32 {
    let h = wang_hash(
        idx.wrapping_mul(374_761_393)
            .wrapping_add(frame.wrapping_mul(668_265_263))
            .wrapping_add(seed.wrapping_mul(1_274_126_177))
            .wrapping_add(salt.wrapping_mul(1_597_334_677)),
    );
    ((h & 0x00ff_ffff) as f32) / 16_777_215.0
}

fn rand_signed(gx: u32, gy: u32, frame: u32, seed: u32, ch: u32) -> f32 {
    let h = wang_hash(
        gx.wrapping_mul(374_761_393)
            .wrapping_add(gy.wrapping_mul(668_265_263))
            .wrapping_add(frame.wrapping_mul(2_147_483_647))
            .wrapping_add(seed.wrapping_mul(1_274_126_177))
            .wrapping_add(ch.wrapping_mul(1_597_334_677)),
    );
    let norm = ((h & 0x00ff_ffff) as f32) / 16_777_215.0;
    norm * 2.0 - 1.0
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Applies one effect instance in linear Rec.709 float space matching the built-in WGSL shaders.
pub fn apply_effect_linear_cpu(
    input: &[[f32; 4]],
    width: u32,
    height: u32,
    frame_index: u64,
    fx: &EffectInstance,
    registry: &EffectRegistry,
) -> Vec<[f32; 4]> {
    if !fx.enabled || fx.mix <= 1e-6 {
        return input.to_vec();
    }
    let mix_amt = (fx.mix as f32).clamp(0.0, 1.0);
    let p = registry.pack_params(&fx.effect_id, &fx.params);
    let w = width.max(1);
    let h = height.max(1);
    let wf = w as f32;
    let hf = h as f32;

    match fx.effect_id.as_str() {
        "gaussian_blur" => {
            let radius = p[0].clamp(0.0, 32.0);
            if radius <= 0.01 {
                return input.to_vec();
            }
            let sigma = (radius * 0.5).max(0.5);
            let inv_2s2 = 1.0 / (2.0 * sigma * sigma);
            let taps = radius.ceil().clamp(1.0, 16.0) as i32;

            let mut pass0 = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let mut acc = [0.0f32; 4];
                    let mut wsum = 0.0f32;
                    for i in -taps..=taps {
                        let fi = i as f32;
                        let wt = (-(fi * fi) * inv_2s2).exp();
                        let s = sample_bilinear(input, w, h, u + fi / wf, v);
                        for ch in 0..4 {
                            acc[ch] += s[ch] * wt;
                        }
                        wsum += wt;
                    }
                    let inv = 1.0 / wsum.max(1e-6);
                    pass0[(y * w + x) as usize] =
                        [acc[0] * inv, acc[1] * inv, acc[2] * inv, acc[3] * inv];
                }
            }
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let mut acc = [0.0f32; 4];
                    let mut wsum = 0.0f32;
                    for i in -taps..=taps {
                        let fi = i as f32;
                        let wt = (-(fi * fi) * inv_2s2).exp();
                        let s = sample_bilinear(&pass0, w, h, u, v + fi / hf);
                        for ch in 0..4 {
                            acc[ch] += s[ch] * wt;
                        }
                        wsum += wt;
                    }
                    let inv = 1.0 / wsum.max(1e-6);
                    let blurred = [acc[0] * inv, acc[1] * inv, acc[2] * inv, acc[3] * inv];
                    let idx = (y * w + x) as usize;
                    out[idx] = mix_rgba(input[idx], blurred, mix_amt);
                }
            }
            out
        }
        "directional_blur" => {
            let radius = p[0].clamp(0.0, 32.0);
            if radius <= 0.01 {
                return input.to_vec();
            }
            let rad = p[1] * std::f32::consts::PI / 180.0;
            let dx = rad.cos() / wf;
            let dy = rad.sin() / hf;
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let mut acc = [0.0f32; 4];
                    for i in 0..11 {
                        let t = (i as f32 - 5.0) / 5.0;
                        let s =
                            sample_bilinear(input, w, h, u + dx * t * radius, v + dy * t * radius);
                        for ch in 0..4 {
                            acc[ch] += s[ch];
                        }
                    }
                    let blurred = [acc[0] / 11.0, acc[1] / 11.0, acc[2] / 11.0, acc[3] / 11.0];
                    let idx = (y * w + x) as usize;
                    out[idx] = mix_rgba(input[idx], blurred, mix_amt);
                }
            }
            out
        }
        "radial_blur" => {
            let strength = p[0].clamp(0.0, 45.0) * std::f32::consts::PI / 180.0;
            if strength <= 1e-4 {
                return input.to_vec();
            }
            let cx = p[1];
            let cy = p[2];
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let rx = u - cx;
                    let ry = v - cy;
                    let mut acc = [0.0f32; 4];
                    for i in 0..11 {
                        let t = (i as f32 - 5.0) / 5.0;
                        let a = t * strength;
                        let ca = a.cos();
                        let sa = a.sin();
                        let su = cx + rx * ca - ry * sa;
                        let sv = cy + rx * sa + ry * ca;
                        let s = sample_bilinear(input, w, h, su, sv);
                        for ch in 0..4 {
                            acc[ch] += s[ch];
                        }
                    }
                    let blurred = [acc[0] / 11.0, acc[1] / 11.0, acc[2] / 11.0, acc[3] / 11.0];
                    let idx = (y * w + x) as usize;
                    out[idx] = mix_rgba(input[idx], blurred, mix_amt);
                }
            }
            out
        }
        "zoom_blur" => {
            let strength = p[0].clamp(0.0, 1.0);
            if strength <= 1e-4 {
                return input.to_vec();
            }
            let cx = p[1];
            let cy = p[2];
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let dx = u - cx;
                    let dy = v - cy;
                    let mut acc = [0.0f32; 4];
                    for i in 0..11 {
                        let t = i as f32 / 10.0;
                        let scale = 1.0 - strength * 0.35 * t;
                        let s = sample_bilinear(input, w, h, cx + dx * scale, cy + dy * scale);
                        for ch in 0..4 {
                            acc[ch] += s[ch];
                        }
                    }
                    let blurred = [acc[0] / 11.0, acc[1] / 11.0, acc[2] / 11.0, acc[3] / 11.0];
                    let idx = (y * w + x) as usize;
                    out[idx] = mix_rgba(input[idx], blurred, mix_amt);
                }
            }
            out
        }
        "box_blur" => {
            let taps = p[0].round().clamp(0.0, 12.0) as i32;
            if taps <= 0 {
                return input.to_vec();
            }
            let mut pass0 = vec![[0.0f32; 4]; input.len()];
            let denom = (2 * taps + 1) as f32;
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let mut acc = [0.0f32; 4];
                    for i in -taps..=taps {
                        let s = sample_bilinear(input, w, h, u + i as f32 / wf, v);
                        for ch in 0..4 {
                            acc[ch] += s[ch];
                        }
                    }
                    pass0[(y * w + x) as usize] = [
                        acc[0] / denom,
                        acc[1] / denom,
                        acc[2] / denom,
                        acc[3] / denom,
                    ];
                }
            }
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let mut acc = [0.0f32; 4];
                    for i in -taps..=taps {
                        let s = sample_bilinear(&pass0, w, h, u, v + i as f32 / hf);
                        for ch in 0..4 {
                            acc[ch] += s[ch];
                        }
                    }
                    let blurred = [
                        acc[0] / denom,
                        acc[1] / denom,
                        acc[2] / denom,
                        acc[3] / denom,
                    ];
                    let idx = (y * w + x) as usize;
                    out[idx] = mix_rgba(input[idx], blurred, mix_amt);
                }
            }
            out
        }
        "sharpen" => {
            let amount = p[0].clamp(0.0, 4.0);
            let radius = p[1].clamp(0.5, 4.0);
            let tx = radius / wf;
            let ty = radius / hf;
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let n = sample_bilinear(input, w, h, u, v - ty);
                    let s = sample_bilinear(input, w, h, u, v + ty);
                    let l = sample_bilinear(input, w, h, u - tx, v);
                    let r = sample_bilinear(input, w, h, u + tx, v);
                    let mut sharp = c;
                    for ch in 0..3 {
                        let avg = (n[ch] + s[ch] + l[ch] + r[ch]) * 0.25;
                        sharp[ch] = clamp01(c[ch] + (c[ch] - avg) * amount);
                    }
                    out[idx] = mix_rgba(c, sharp, mix_amt);
                }
            }
            out
        }
        "glow" => {
            let threshold = p[0].clamp(0.0, 1.0);
            let intensity = p[1].clamp(0.0, 4.0);
            let radius = p[2].clamp(1.0, 24.0);
            let sigma = (radius * 0.5).max(0.5);
            let inv_2s2 = 1.0 / (2.0 * sigma * sigma);
            let taps = radius.ceil().clamp(1.0, 12.0) as i32;

            let bright = |c: [f32; 4]| -> [f32; 3] {
                let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                let factor = (luma - threshold).max(0.0) / luma.max(1e-4);
                [c[0] * factor, c[1] * factor, c[2] * factor]
            };

            let mut pass0 = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let mut acc = [0.0f32; 3];
                    let mut wsum = 0.0f32;
                    for i in -taps..=taps {
                        let fi = i as f32;
                        let wt = (-(fi * fi) * inv_2s2).exp();
                        let s = sample_bilinear(input, w, h, u + fi / wf, v);
                        let br = bright(s);
                        for ch in 0..3 {
                            acc[ch] += br[ch] * wt;
                        }
                        wsum += wt;
                    }
                    let inv = 1.0 / wsum.max(1e-6);
                    let idx = (y * w + x) as usize;
                    pass0[idx] = [acc[0] * inv, acc[1] * inv, acc[2] * inv, input[idx][3]];
                }
            }
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let mut acc = [0.0f32; 3];
                    let mut wsum = 0.0f32;
                    for i in -taps..=taps {
                        let fi = i as f32;
                        let wt = (-(fi * fi) * inv_2s2).exp();
                        let s = sample_bilinear(&pass0, w, h, u, v + fi / hf);
                        for ch in 0..3 {
                            acc[ch] += s[ch] * wt;
                        }
                        wsum += wt;
                    }
                    let inv = 1.0 / wsum.max(1e-6);
                    let idx = (y * w + x) as usize;
                    let orig = input[idx];
                    let combined = [
                        clamp01(orig[0] + acc[0] * inv * intensity),
                        clamp01(orig[1] + acc[1] * inv * intensity),
                        clamp01(orig[2] + acc[2] * inv * intensity),
                        orig[3],
                    ];
                    out[idx] = mix_rgba(orig, combined, mix_amt);
                }
            }
            out
        }
        "vignette" => {
            let strength = p[0].clamp(0.0, 1.0);
            let radius = p[1].clamp(0.05, 1.2);
            let softness = p[2].clamp(0.05, 1.0);
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let d = ((u - 0.5).hypot(v - 0.5)) * std::f32::consts::SQRT_2;
                    let t = ((d - radius) / softness.max(1e-4)).clamp(0.0, 1.0);
                    let smooth_t = t * t * (3.0 - 2.0 * t);
                    let atten = 1.0 - smooth_t * strength;
                    let vig = [c[0] * atten, c[1] * atten, c[2] * atten, c[3]];
                    out[idx] = mix_rgba(c, vig, mix_amt);
                }
            }
            out
        }
        "film_grain" => {
            let amount = p[0].clamp(0.0, 1.0);
            let grain_size = p[1].max(1.0);
            let seed = p[2].round().max(0.0) as u32;
            let frame = frame_index as u32;
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let gy = (((y as f32) + 0.001) / grain_size).floor().max(0.0) as u32;
                for x in 0..w {
                    let gx = (((x as f32) + 0.001) / grain_size).floor().max(0.0) as u32;
                    let nr = rand_signed(gx, gy, frame, seed, 0);
                    let ng = rand_signed(gx, gy, frame, seed, 1);
                    let nb = rand_signed(gx, gy, frame, seed, 2);
                    let mono = (nr + ng + nb) / 3.0;
                    let scale = amount * 0.25;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let gcol = [
                        clamp01(c[0] + mix_f32(mono, nr, 0.35) * scale),
                        clamp01(c[1] + mix_f32(mono, ng, 0.35) * scale),
                        clamp01(c[2] + mix_f32(mono, nb, 0.35) * scale),
                        c[3],
                    ];
                    out[idx] = mix_rgba(c, gcol, mix_amt);
                }
            }
            out
        }
        "chromatic_aberration" => {
            let amount = p[0].clamp(0.0, 32.0);
            let rad = p[1] * std::f32::consts::PI / 180.0;
            let radial = p[2].clamp(0.0, 1.0);
            let lx = rad.cos();
            let ly = rad.sin();
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let ox = mix_f32(lx, (u - 0.5) * 2.0, radial) * amount / wf;
                    let oy = mix_f32(ly, (v - 0.5) * 2.0, radial) * amount / hf;
                    let r = sample_bilinear(input, w, h, u + ox, v + oy)[0];
                    let b = sample_bilinear(input, w, h, u - ox, v - oy)[2];
                    let shifted = [r, c[1], b, c[3]];
                    out[idx] = mix_rgba(c, shifted, mix_amt);
                }
            }
            out
        }
        "glitch" => {
            let amount = p[0].clamp(0.0, 1.0);
            let block_px = p[1].max(2.0);
            let seed = p[2].round().max(0.0) as u32;
            let frame = frame_index as u32;
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                let band = (v * hf / block_px).floor().max(0.0) as u32;
                let trigger = rand01(band, frame, seed, 1);
                let shift = if trigger > (1.0 - amount * 0.75) {
                    (rand01(band, frame, seed, 2) * 2.0 - 1.0) * amount * 0.12
                } else {
                    0.0
                };
                let rgb_split = amount * 0.025 * (rand01(band, frame, seed, 3) * 2.0 - 1.0);
                let row = (v * hf).floor().max(0.0) as u32;
                let scanline = if (row & 1) == 1 {
                    1.0 - amount * 0.15
                } else {
                    1.0
                };
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let ub = (u + shift).clamp(0.0, 1.0);
                    let r = sample_bilinear(input, w, h, (ub + rgb_split).clamp(0.0, 1.0), v)[0];
                    let gs = sample_bilinear(input, w, h, ub, v);
                    let b = sample_bilinear(input, w, h, (ub - rgb_split).clamp(0.0, 1.0), v)[2];
                    let glitched = [r * scanline, gs[1] * scanline, b * scanline, gs[3]];
                    out[idx] = mix_rgba(input[idx], glitched, mix_amt);
                }
            }
            out
        }
        "pixelate" => {
            let block = p[0].clamp(1.0, 64.0);
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                let cy = ((v * hf / block).floor() + 0.5) * block / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let cx = ((u * wf / block).floor() + 0.5) * block / wf;
                    let idx = (y * w + x) as usize;
                    let sampled = sample_bilinear(input, w, h, cx, cy);
                    out[idx] = mix_rgba(input[idx], sampled, mix_amt);
                }
            }
            out
        }
        "halftone" => {
            let dot_size = p[0].clamp(2.0, 32.0);
            let rad = p[1] * std::f32::consts::PI / 180.0;
            let contrast = p[2].clamp(0.2, 4.0);
            let ca = rad.cos();
            let sa = rad.sin();
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let py = y as f32 + 0.5;
                for x in 0..w {
                    let px = x as f32 + 0.5;
                    let rx = px * ca - py * sa;
                    let ry = px * sa + py * ca;
                    let cx = (rx / dot_size).rem_euclid(1.0) - 0.5;
                    let cy = (ry / dot_size).rem_euclid(1.0) - 0.5;
                    let dist = cx.hypot(cy) * std::f32::consts::SQRT_2;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                    let radius = (luma.clamp(0.0, 1.0).sqrt() * contrast).clamp(0.0, 1.0);
                    let mask = 1.0 - smoothstep(radius - 0.08, radius + 0.08, dist);
                    let factor = 0.15 + 0.85 * mask;
                    let ht = [c[0] * factor, c[1] * factor, c[2] * factor, c[3]];
                    out[idx] = mix_rgba(c, ht, mix_amt);
                }
            }
            out
        }
        "vhs_crt" => {
            let scan_amp = p[0].clamp(0.0, 1.0);
            let bleed = p[1].clamp(0.0, 0.05);
            let curv = p[2].clamp(0.0, 0.5);
            let seed = p[3].max(0.0) as u32;
            let noise_amp = p[4].clamp(0.0, 1.0);
            let frame = frame_index as u32;
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                let row = (v * hf).floor().max(0.0) as u32;
                let scan = 1.0 - scan_amp * 0.35 * (row & 1) as f32;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let orig = input[idx];
                    let cx = u - 0.5;
                    let cy = v - 0.5;
                    let r2 = cx * cx + cy * cy;
                    let u_c = 0.5 + cx * (1.0 + curv * r2 * 2.0);
                    let v_c = 0.5 + cy * (1.0 + curv * r2 * 2.0);
                    if !(0.0..=1.0).contains(&u_c) || !(0.0..=1.0).contains(&v_c) {
                        out[idx] = mix_rgba(orig, [0.0, 0.0, 0.0, orig[3]], mix_amt);
                        continue;
                    }
                    let r = sample_bilinear(input, w, h, (u_c + bleed).clamp(0.0, 1.0), v_c)[0];
                    let g = sample_bilinear(input, w, h, u_c, v_c);
                    let b = sample_bilinear(input, w, h, (u_c - bleed).clamp(0.0, 1.0), v_c)[2];
                    let px = (u * wf).floor().max(0.0) as u32;
                    let hv = wang_hash(
                        px.wrapping_mul(374_761_393)
                            .wrapping_add(row.wrapping_mul(668_265_263))
                            .wrapping_add(frame.wrapping_mul(1_274_126_177))
                            .wrapping_add(seed.wrapping_mul(1_597_334_677)),
                    );
                    let n =
                        (((hv & 0x00ff_ffff) as f32) / 16_777_215.0 * 2.0 - 1.0) * noise_amp * 0.18;
                    let fx_col = [
                        clamp01(r * scan + n),
                        clamp01(g[1] * scan + n),
                        clamp01(b * scan + n),
                        g[3],
                    ];
                    out[idx] = mix_rgba(orig, fx_col, mix_amt);
                }
            }
            out
        }
        "fisheye" => {
            let strength = p[0].clamp(-1.0, 1.0);
            let zoom = p[1].clamp(0.5, 2.0);
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let dx = (u - 0.5) * 2.0;
                    let dy = (v - 0.5) * 2.0;
                    let r2 = dx * dx + dy * dy;
                    let factor = (1.0 + strength * r2) / zoom;
                    let su = (0.5 + dx * 0.5 * factor).clamp(0.0, 1.0);
                    let sv = (0.5 + dy * 0.5 * factor).clamp(0.0, 1.0);
                    let idx = (y * w + x) as usize;
                    let s = sample_bilinear(input, w, h, su, sv);
                    out[idx] = mix_rgba(input[idx], s, mix_amt);
                }
            }
            out
        }
        "twirl" => {
            let ang_rad = p[0] * std::f32::consts::PI / 180.0;
            let radius = p[1].clamp(0.05, 1.0);
            let cx = p[2];
            let cy = p[3];
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let dx = u - cx;
                    let dy = v - cy;
                    let dist = dx.hypot(dy);
                    let (su, sv) = if dist < radius {
                        let pct = (radius - dist) / radius;
                        let theta = pct * pct * ang_rad;
                        let (st, ct) = theta.sin_cos();
                        (
                            (cx + dx * ct - dy * st).clamp(0.0, 1.0),
                            (cy + dx * st + dy * ct).clamp(0.0, 1.0),
                        )
                    } else {
                        (u, v)
                    };
                    let idx = (y * w + x) as usize;
                    out[idx] = mix_rgba(input[idx], sample_bilinear(input, w, h, su, sv), mix_amt);
                }
            }
            out
        }
        "bulge" => {
            let strength = p[0].clamp(-1.0, 1.0);
            let radius = p[1].clamp(0.05, 1.0);
            let cx = p[2];
            let cy = p[3];
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let dx = u - cx;
                    let dy = v - cy;
                    let dist = dx.hypot(dy);
                    let (su, sv) = if dist < radius && dist > 1e-5 {
                        let pct = dist / radius;
                        let warped = pct.powf(1.0 + strength);
                        let sc = warped / pct;
                        (
                            (cx + dx * sc).clamp(0.0, 1.0),
                            (cy + dy * sc).clamp(0.0, 1.0),
                        )
                    } else {
                        (u, v)
                    };
                    let idx = (y * w + x) as usize;
                    out[idx] = mix_rgba(input[idx], sample_bilinear(input, w, h, su, sv), mix_amt);
                }
            }
            out
        }
        "ripple" => {
            let amp = p[0].clamp(0.0, 0.1);
            let freq = p[1].clamp(1.0, 60.0);
            let phase = p[2];
            let cx = p[3];
            let cy = p[4];
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let dx = u - cx;
                    let dy = v - cy;
                    let dist = dx.hypot(dy);
                    let (dirx, diry) = if dist > 1e-5 {
                        (dx / dist, dy / dist)
                    } else {
                        (0.0, 0.0)
                    };
                    let disp = (dist * freq * std::f32::consts::TAU - phase).sin() * amp;
                    let su = (u + dirx * disp).clamp(0.0, 1.0);
                    let sv = (v + diry * disp).clamp(0.0, 1.0);
                    let idx = (y * w + x) as usize;
                    out[idx] = mix_rgba(input[idx], sample_bilinear(input, w, h, su, sv), mix_amt);
                }
            }
            out
        }
        "wave" => {
            let ax = p[0].clamp(0.0, 0.15);
            let ay = p[1].clamp(0.0, 0.15);
            let freq = p[2].clamp(0.5, 40.0);
            let phase = p[3];
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let su =
                        (u + (v * freq * std::f32::consts::TAU + phase).sin() * ax).clamp(0.0, 1.0);
                    let sv =
                        (v + (u * freq * std::f32::consts::TAU + phase).cos() * ay).clamp(0.0, 1.0);
                    let idx = (y * w + x) as usize;
                    out[idx] = mix_rgba(input[idx], sample_bilinear(input, w, h, su, sv), mix_amt);
                }
            }
            out
        }
        "mirror" => {
            let mode = p[0].round() as i32;
            let axis = p[1].clamp(0.1, 0.9);
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let mut su = u;
                    let mut sv = v;
                    if (mode == 0 || mode == 2) && su > axis {
                        su = (2.0 * axis - su).max(0.0);
                    }
                    if (mode == 1 || mode == 2) && sv > axis {
                        sv = (2.0 * axis - sv).max(0.0);
                    }
                    let idx = (y * w + x) as usize;
                    out[idx] = mix_rgba(
                        input[idx],
                        sample_bilinear(input, w, h, su.clamp(0.0, 1.0), sv.clamp(0.0, 1.0)),
                        mix_amt,
                    );
                }
            }
            out
        }
        "kaleidoscope" => {
            let segs = p[0].round().clamp(2.0, 16.0);
            let rot = p[1] * std::f32::consts::PI / 180.0;
            let sector = std::f32::consts::TAU / segs;
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let dx = u - 0.5;
                    let dy = v - 0.5;
                    let r = dx.hypot(dy);
                    let mut a = dy.atan2(dx) + rot;
                    a -= (a / sector).floor() * sector;
                    if a > sector * 0.5 {
                        a = sector - a;
                    }
                    let su = (0.5 + a.cos() * r).clamp(0.0, 1.0);
                    let sv = (0.5 + a.sin() * r).clamp(0.0, 1.0);
                    let idx = (y * w + x) as usize;
                    out[idx] = mix_rgba(input[idx], sample_bilinear(input, w, h, su, sv), mix_amt);
                }
            }
            out
        }
        "displacement_map" => {
            let sx = p[0].clamp(-0.2, 0.2);
            let sy = p[1].clamp(-0.2, 0.2);
            let freq = p[2].clamp(1.0, 32.0);
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                    let mx = (u * freq * std::f32::consts::TAU).sin() * 0.5 + (luma - 0.5);
                    let my = (v * freq * std::f32::consts::TAU).cos() * 0.5 + (luma - 0.5);
                    let su = (u + mx * sx).clamp(0.0, 1.0);
                    let sv = (v + my * sy).clamp(0.0, 1.0);
                    out[idx] = mix_rgba(c, sample_bilinear(input, w, h, su, sv), mix_amt);
                }
            }
            out
        }
        "edge_outline" => {
            let strength = p[0].clamp(0.1, 8.0);
            let threshold = p[1];
            let blend_orig = p[2].clamp(0.0, 1.0);
            let er = p[4].clamp(0.0, 1.0);
            let eg = p[5].clamp(0.0, 1.0);
            let eb = p[6].clamp(0.0, 1.0);
            let tx = 1.0 / wf;
            let ty = 1.0 / hf;
            let luma_at = |u: f32, v: f32| {
                let c = sample_bilinear(input, w, h, u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
                0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
            };
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let tl = luma_at(u - tx, v - ty);
                    let t = luma_at(u, v - ty);
                    let tr = luma_at(u + tx, v - ty);
                    let l = luma_at(u - tx, v);
                    let r = luma_at(u + tx, v);
                    let bl = luma_at(u - tx, v + ty);
                    let b = luma_at(u, v + ty);
                    let br = luma_at(u + tx, v + ty);
                    let gx = -tl - 2.0 * l - bl + tr + 2.0 * r + br;
                    let gy = -tl - 2.0 * t - tr + bl + 2.0 * b + br;
                    let mag = gx.hypot(gy) * strength;
                    let edge = ((mag - threshold) / (1.0 - threshold).max(0.05)).clamp(0.0, 1.0);
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let base = [c[0] * blend_orig, c[1] * blend_orig, c[2] * blend_orig];
                    let fx_col = [
                        mix_f32(base[0], er, edge),
                        mix_f32(base[1], eg, edge),
                        mix_f32(base[2], eb, edge),
                        c[3],
                    ];
                    out[idx] = mix_rgba(c, fx_col, mix_amt);
                }
            }
            out
        }
        "emboss" => {
            let strength = p[0].clamp(0.0, 4.0);
            let rad = p[1] * std::f32::consts::PI / 180.0;
            let r = p[2].clamp(0.5, 4.0);
            let ox = rad.cos() * r / wf;
            let oy = rad.sin() * r / hf;
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let a = sample_bilinear(
                        input,
                        w,
                        h,
                        (u - ox).clamp(0.0, 1.0),
                        (v - oy).clamp(0.0, 1.0),
                    );
                    let b = sample_bilinear(
                        input,
                        w,
                        h,
                        (u + ox).clamp(0.0, 1.0),
                        (v + oy).clamp(0.0, 1.0),
                    );
                    let diff =
                        0.2126 * (b[0] - a[0]) + 0.7152 * (b[1] - a[1]) + 0.0722 * (b[2] - a[2]);
                    let gray = clamp01(0.35 + diff * strength * 1.5);
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    out[idx] = mix_rgba(c, [gray, gray, gray, c[3]], mix_amt);
                }
            }
            out
        }
        "drop_shadow" => {
            let ox = p[0] / wf;
            let oy = p[1] / hf;
            let blur = p[2].clamp(0.0, 12.0);
            let op = p[3].clamp(0.0, 1.0);
            let sr = p[4].clamp(0.0, 1.0);
            let sg = p[5].clamp(0.0, 1.0);
            let sb = p[6].clamp(0.0, 1.0);
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let fg = input[idx];
                    let bu = u - ox;
                    let bv = v - oy;
                    let mut acc_a = 0.0f32;
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let su = bu + dx as f32 * blur / wf;
                            let sv = bv + dy as f32 * blur / hf;
                            if (0.0..=1.0).contains(&su) && (0.0..=1.0).contains(&sv) {
                                acc_a += sample_bilinear(input, w, h, su, sv)[3];
                            }
                        }
                    }
                    let sh_a = (acc_a / 9.0) * op;
                    let out_a = fg[3] + sh_a * (1.0 - fg[3]);
                    let fx_col = if out_a > 1e-5 {
                        [
                            (fg[0] * fg[3] + sr * sh_a * (1.0 - fg[3])) / out_a,
                            (fg[1] * fg[3] + sg * sh_a * (1.0 - fg[3])) / out_a,
                            (fg[2] * fg[3] + sb * sh_a * (1.0 - fg[3])) / out_a,
                            out_a,
                        ]
                    } else {
                        [0.0, 0.0, 0.0, 0.0]
                    };
                    out[idx] = mix_rgba(fg, fx_col, mix_amt);
                }
            }
            out
        }
        "stroke" => {
            let radius = p[0].clamp(1.0, 16.0);
            let sr = p[1].clamp(0.0, 1.0);
            let sg = p[2].clamp(0.0, 1.0);
            let sb = p[3].clamp(0.0, 1.0);
            let op = p[4].clamp(0.0, 1.0);
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let fg = input[idx];
                    let mut max_a = fg[3];
                    for i in 0..12 {
                        let ang = i as f32 * std::f32::consts::FRAC_PI_6;
                        let su = u + ang.cos() * radius / wf;
                        let sv = v + ang.sin() * radius / hf;
                        if (0.0..=1.0).contains(&su) && (0.0..=1.0).contains(&sv) {
                            max_a = max_a.max(sample_bilinear(input, w, h, su, sv)[3]);
                        }
                    }
                    let st_a = max_a * op;
                    let out_a = fg[3] + st_a * (1.0 - fg[3]);
                    let fx_col = if out_a > 1e-5 {
                        [
                            (fg[0] * fg[3] + sr * st_a * (1.0 - fg[3])) / out_a,
                            (fg[1] * fg[3] + sg * st_a * (1.0 - fg[3])) / out_a,
                            (fg[2] * fg[3] + sb * st_a * (1.0 - fg[3])) / out_a,
                            out_a,
                        ]
                    } else {
                        [0.0, 0.0, 0.0, 0.0]
                    };
                    out[idx] = mix_rgba(fg, fx_col, mix_amt);
                }
            }
            out
        }
        "light_leaks" => {
            let intensity = p[0].clamp(0.0, 2.0);
            let warmth = p[1].clamp(0.0, 1.0);
            let seed = p[2].max(0.0) as u32;
            let r01 = |salt: u32| {
                ((wang_hash(
                    seed.wrapping_mul(374_761_393)
                        .wrapping_add(salt.wrapping_mul(668_265_263)),
                ) & 0x00ff_ffff) as f32)
                    / 16_777_215.0
            };
            let c1 = (0.15 + 0.25 * r01(1), 0.2 + 0.6 * r01(2));
            let c2 = (0.65 + 0.25 * r01(3), 0.2 + 0.6 * r01(4));
            let col1 = [
                mix_f32(0.9, 1.0, warmth),
                mix_f32(0.2, 0.45, warmth),
                mix_f32(0.6, 0.1, warmth),
            ];
            let col2 = [
                mix_f32(0.3, 1.0, warmth),
                mix_f32(0.5, 0.78, warmth),
                mix_f32(1.0, 0.2, warmth),
            ];
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let d1 = (u - c1.0) * (u - c1.0) + (v - c1.1) * (v - c1.1);
                    let d2 = (u - c2.0) * (u - c2.0) + (v - c2.1) * (v - c2.1);
                    let l1 = (-d1 * 7.5).exp();
                    let l2 = (-d2 * 5.5).exp();
                    let fx_col = [
                        clamp01(
                            c[0] + (col1[0] * l1 + col2[0] * l2 * 0.85)
                                * intensity
                                * (1.0 - c[0] * 0.5),
                        ),
                        clamp01(
                            c[1] + (col1[1] * l1 + col2[1] * l2 * 0.85)
                                * intensity
                                * (1.0 - c[1] * 0.5),
                        ),
                        clamp01(
                            c[2] + (col1[2] * l1 + col2[2] * l2 * 0.85)
                                * intensity
                                * (1.0 - c[2] * 0.5),
                        ),
                        c[3],
                    ];
                    out[idx] = mix_rgba(c, fx_col, mix_amt);
                }
            }
            out
        }
        "lens_flare" => {
            let sx = p[0].clamp(0.0, 1.0);
            let sy = p[1].clamp(0.0, 1.0);
            let intensity = p[2].clamp(0.0, 2.0);
            let streak_amp = p[3].clamp(0.0, 2.0);
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let dx = u - sx;
                    let dy = v - sy;
                    let dist = dx.hypot(dy);
                    let core = (-dist * 10.0).exp() * 0.9;
                    let streak =
                        (-dy.abs() * 42.0).exp() * (-dx.abs() * 3.5).exp() * 0.55 * streak_amp;
                    let gd = (u - (1.0 - sx)).hypot(v - (1.0 - sy));
                    let ghost = (-(gd - 0.11).abs() * 32.0).exp() * 0.4;
                    let fx_col = [
                        clamp01(c[0] + (1.0 * core + 0.5 * streak + 0.9 * ghost) * intensity),
                        clamp01(c[1] + (0.92 * core + 0.75 * streak + 0.55 * ghost) * intensity),
                        clamp01(c[2] + (0.78 * core + 1.0 * streak + 0.3 * ghost) * intensity),
                        c[3],
                    ];
                    out[idx] = mix_rgba(c, fx_col, mix_amt);
                }
            }
            out
        }
        "film_burn" => {
            let amt = p[0].clamp(0.0, 2.0);
            let prog = p[1].clamp(0.0, 1.0);
            let seed = p[2].max(0.0) as u32;
            let value_noise = |px: f32, py: f32, sd: u32| -> f32 {
                let ix = px.floor().max(0.0) as u32;
                let iy = py.floor().max(0.0) as u32;
                let fx = px - px.floor();
                let fy = py - py.floor();
                let sfx = fx * fx * (3.0 - 2.0 * fx);
                let sfy = fy * fy * (3.0 - 2.0 * fy);
                let h = |x: u32, y: u32| {
                    ((wang_hash(
                        x.wrapping_mul(374_761_393)
                            .wrapping_add(y.wrapping_mul(668_265_263))
                            .wrapping_add(sd),
                    ) & 0x00ff_ffff) as f32)
                        / 16_777_215.0
                };
                mix_f32(
                    mix_f32(h(ix, iy), h(ix + 1, iy), sfx),
                    mix_f32(h(ix, iy + 1), h(ix + 1, iy + 1), sfx),
                    sfy,
                )
            };
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let n = value_noise(u * 5.0 + 3.0, v * 5.0 + 2.0, seed) * 0.65
                        + value_noise(u * 11.0 + 7.0, v * 11.0 + 5.0, seed.wrapping_add(17)) * 0.35;
                    let heat = (prog * 1.4 - (1.0 - u) * 0.6 + (n - 0.5) * 0.8).clamp(0.0, 1.0);
                    let f1 = smoothstep(0.25, 0.75, heat);
                    let f2 = smoothstep(0.65, 0.98, heat);
                    let fx_col = [
                        clamp01(c[0] + (1.0 * f1 + 1.0 * f2) * amt),
                        clamp01(c[1] + (0.32 * f1 + 0.92 * f2) * amt),
                        clamp01(c[2] + (0.03 * f1 + 0.55 * f2) * amt),
                        c[3],
                    ];
                    out[idx] = mix_rgba(c, fx_col, mix_amt);
                }
            }
            out
        }
        "fractal_noise" => {
            let scale = p[0].clamp(1.0, 32.0);
            let contrast = p[1].clamp(0.2, 4.0);
            let bright = p[2].clamp(-0.5, 0.5);
            let seed = p[3].max(0.0) as u32;
            let blend = p[4].clamp(0.0, 1.0);
            let value_noise = |px: f32, py: f32, sd: u32| -> f32 {
                let ix = px.floor().max(0.0) as u32;
                let iy = py.floor().max(0.0) as u32;
                let fx = px - px.floor();
                let fy = py - py.floor();
                let sfx = fx * fx * (3.0 - 2.0 * fx);
                let sfy = fy * fy * (3.0 - 2.0 * fy);
                let h = |x: u32, y: u32| {
                    ((wang_hash(
                        x.wrapping_mul(374_761_393)
                            .wrapping_add(y.wrapping_mul(668_265_263))
                            .wrapping_add(sd),
                    ) & 0x00ff_ffff) as f32)
                        / 16_777_215.0
                };
                mix_f32(
                    mix_f32(h(ix, iy), h(ix + 1, iy), sfx),
                    mix_f32(h(ix, iy + 1), h(ix + 1, iy + 1), sfx),
                    sfy,
                )
            };
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let mut val = 0.0f32;
                    let mut amp = 0.5f32;
                    let mut freq = scale;
                    for o in 0u32..4 {
                        val +=
                            value_noise(u * freq + 4.0, v * freq + 4.0, seed.wrapping_add(o * 31))
                                * amp;
                        freq *= 2.0;
                        amp *= 0.5;
                    }
                    let f = ((val - 0.5) * contrast + 0.5 + bright).clamp(0.0, 1.0);
                    let fx_col = [
                        clamp01(mix_f32(f, c[0] * (0.4 + 1.2 * f), blend)),
                        clamp01(mix_f32(f, c[1] * (0.4 + 1.2 * f), blend)),
                        clamp01(mix_f32(f, c[2] * (0.4 + 1.2 * f), blend)),
                        c[3],
                    ];
                    out[idx] = mix_rgba(c, fx_col, mix_amt);
                }
            }
            out
        }
        "gradient_gen" => {
            let mode = p[0].round() as i32;
            let rad = p[1] * std::f32::consts::PI / 180.0;
            let c0 = [clamp01(p[2]), clamp01(p[3]), clamp01(p[4])];
            let c1 = [clamp01(p[5]), clamp01(p[6]), clamp01(p[7])];
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let t = if mode == 1 {
                        ((u - 0.5).hypot(v - 0.5) * std::f32::consts::SQRT_2).clamp(0.0, 1.0)
                    } else {
                        ((u - 0.5) * rad.cos() + (v - 0.5) * rad.sin() + 0.5).clamp(0.0, 1.0)
                    };
                    let fx_col = [
                        mix_f32(c0[0], c1[0], t),
                        mix_f32(c0[1], c1[1], t),
                        mix_f32(c0[2], c1[2], t),
                        c[3],
                    ];
                    out[idx] = mix_rgba(c, fx_col, mix_amt);
                }
            }
            out
        }
        "chroma_key" => {
            let key = [clamp01(p[0]), clamp01(p[1]), clamp01(p[2])];
            let tol = p[3].clamp(0.01, 1.5);
            let soft = p[4].clamp(0.01, 1.0);
            let spill = p[5].clamp(0.0, 1.0);
            let choke = p[6].clamp(-1.0, 1.0);
            let chroma_alpha = |rgb: [f32; 4]| {
                let dist = ((rgb[2] - rgb[1]) - (key[2] - key[1]))
                    .hypot((rgb[0] - rgb[1]) - (key[0] - key[1]));
                smoothstep(tol, tol + soft.max(0.01), dist)
            };
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let mut a = chroma_alpha(c);
                    if choke.abs() > 0.01 {
                        let tx = choke.abs() * 2.0 / wf;
                        let ty = choke.abs() * 2.0 / hf;
                        let n =
                            chroma_alpha(sample_bilinear(input, w, h, u, (v - ty).clamp(0.0, 1.0)));
                        let s =
                            chroma_alpha(sample_bilinear(input, w, h, u, (v + ty).clamp(0.0, 1.0)));
                        let l =
                            chroma_alpha(sample_bilinear(input, w, h, (u - tx).clamp(0.0, 1.0), v));
                        let r =
                            chroma_alpha(sample_bilinear(input, w, h, (u + tx).clamp(0.0, 1.0), v));
                        if choke > 0.0 {
                            a = a.min(n.min(s).min(l.min(r)));
                        } else {
                            a = a.max(n.max(s).max(l.max(r)));
                        }
                    }
                    let mut rgb = [c[0], c[1], c[2]];
                    if spill > 0.0 {
                        let avg_rb = (rgb[0] + rgb[2]) * 0.5;
                        if key[1] >= key[0] && key[1] >= key[2] && rgb[1] > avg_rb {
                            rgb[1] = mix_f32(rgb[1], avg_rb, spill);
                        } else if key[2] >= key[0]
                            && key[2] >= key[1]
                            && rgb[2] > (rgb[0] + rgb[1]) * 0.5
                        {
                            rgb[2] = mix_f32(rgb[2], (rgb[0] + rgb[1]) * 0.5, spill);
                        }
                    }
                    out[idx] = mix_rgba(c, [rgb[0], rgb[1], rgb[2], c[3] * a], mix_amt);
                }
            }
            out
        }
        "luma_key" => {
            let thr = p[0].clamp(0.0, 1.0);
            let soft = p[1].max(0.01);
            let inv = p[2] > 0.5;
            let mut out = vec![[0.0f32; 4]; input.len()];
            for (idx, &c) in input.iter().enumerate() {
                let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                let mut m = smoothstep(thr, thr + soft, luma);
                if inv {
                    m = 1.0 - m;
                }
                out[idx] = mix_rgba(c, [c[0], c[1], c[2], c[3] * m], mix_amt);
            }
            out
        }
        "difference_key" => {
            let ref_c = [clamp01(p[0]), clamp01(p[1]), clamp01(p[2])];
            let thr = p[3].clamp(0.01, 1.5);
            let soft = p[4].max(0.01);
            let mut out = vec![[0.0f32; 4]; input.len()];
            for (idx, &c) in input.iter().enumerate() {
                let dr = c[0] - ref_c[0];
                let dg = c[1] - ref_c[1];
                let db = c[2] - ref_c[2];
                let dist = (dr * dr + dg * dg + db * db).sqrt();
                let m = smoothstep(thr, thr + soft, dist);
                out[idx] = mix_rgba(c, [c[0], c[1], c[2], c[3] * m], mix_amt);
            }
            out
        }
        "color_key" => {
            let key = [clamp01(p[0]), clamp01(p[1]), clamp01(p[2])];
            let tol = p[3].clamp(0.01, 1.0);
            let feather = p[4].max(0.01);
            let mut out = vec![[0.0f32; 4]; input.len()];
            for (idx, &c) in input.iter().enumerate() {
                let max_d = (c[0] - key[0])
                    .abs()
                    .max((c[1] - key[1]).abs())
                    .max((c[2] - key[2]).abs());
                let m = smoothstep(tol, tol + feather, max_d);
                out[idx] = mix_rgba(c, [c[0], c[1], c[2], c[3] * m], mix_amt);
            }
            out
        }
        "denoise" => {
            let strength = p[0].clamp(0.0, 1.0);
            let sigma_c = p[1].max(0.02);
            let inv_2sc2 = 1.0 / (2.0 * sigma_c * sigma_c);
            let tx = 1.0 / wf;
            let ty = 1.0 / hf;
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let center = input[idx];
                    let mut acc = [0.0f32; 3];
                    let mut wsum = 0.0f32;
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let s = sample_bilinear(
                                input,
                                w,
                                h,
                                (u + dx as f32 * tx).clamp(0.0, 1.0),
                                (v + dy as f32 * ty).clamp(0.0, 1.0),
                            );
                            let dc2 = (s[0] - center[0]).powi(2)
                                + (s[1] - center[1]).powi(2)
                                + (s[2] - center[2]).powi(2);
                            let wt = (-dc2 * inv_2sc2).exp()
                                * (-((dx * dx + dy * dy) as f32) * 0.5).exp();
                            for ch in 0..3 {
                                acc[ch] += s[ch] * wt;
                            }
                            wsum += wt;
                        }
                    }
                    let inv = 1.0 / wsum.max(1e-5);
                    let fx_col = [
                        mix_f32(center[0], acc[0] * inv, strength),
                        mix_f32(center[1], acc[1] * inv, strength),
                        mix_f32(center[2], acc[2] * inv, strength),
                        center[3],
                    ];
                    out[idx] = mix_rgba(center, fx_col, mix_amt);
                }
            }
            out
        }
        "deflicker" => {
            let strength = p[0].clamp(0.0, 1.0);
            let target = p[1].clamp(0.05, 0.95);
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let n = sample_bilinear(input, w, h, u, (v - 0.02).clamp(0.0, 1.0));
                    let s = sample_bilinear(input, w, h, u, (v + 0.02).clamp(0.0, 1.0));
                    let avg = [
                        (c[0] + n[0] + s[0]) / 3.0,
                        (c[1] + n[1] + s[1]) / 3.0,
                        (c[2] + n[2] + s[2]) / 3.0,
                    ];
                    let luma = (0.2126 * avg[0] + 0.7152 * avg[1] + 0.0722 * avg[2]).max(0.02);
                    let gain = mix_f32(1.0, target / luma, strength * 0.35).clamp(0.6, 1.6);
                    out[idx] = mix_rgba(
                        c,
                        [
                            clamp01(c[0] * gain),
                            clamp01(c[1] * gain),
                            clamp01(c[2] * gain),
                            c[3],
                        ],
                        mix_amt,
                    );
                }
            }
            out
        }
        "deband" => {
            let thr = p[0].clamp(0.005, 0.25);
            let rad = p[1].clamp(1.0, 12.0);
            let dither_amp = p[2].clamp(0.0, 0.05);
            let seed = p[3].max(0.0) as u32;
            let tx = rad / wf;
            let ty = rad / hf;
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                let py = (v * hf).floor().max(0.0) as u32;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let px = (u * wf).floor().max(0.0) as u32;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let s1 = sample_bilinear(
                        input,
                        w,
                        h,
                        (u + tx).clamp(0.0, 1.0),
                        (v + ty).clamp(0.0, 1.0),
                    );
                    let s2 = sample_bilinear(
                        input,
                        w,
                        h,
                        (u - tx).clamp(0.0, 1.0),
                        (v + ty).clamp(0.0, 1.0),
                    );
                    let s3 = sample_bilinear(
                        input,
                        w,
                        h,
                        (u + tx).clamp(0.0, 1.0),
                        (v - ty).clamp(0.0, 1.0),
                    );
                    let s4 = sample_bilinear(
                        input,
                        w,
                        h,
                        (u - tx).clamp(0.0, 1.0),
                        (v - ty).clamp(0.0, 1.0),
                    );
                    let avg = [
                        (s1[0] + s2[0] + s3[0] + s4[0]) * 0.25,
                        (s1[1] + s2[1] + s3[1] + s4[1]) * 0.25,
                        (s1[2] + s2[2] + s3[2] + s4[2]) * 0.25,
                    ];
                    let diff = ((avg[0] - c[0]).powi(2)
                        + (avg[1] - c[1]).powi(2)
                        + (avg[2] - c[2]).powi(2))
                    .sqrt();
                    let sb = if diff < thr { 1.0 - diff / thr } else { 0.0 };
                    let h1 = ((wang_hash(
                        px.wrapping_mul(374_761_393)
                            .wrapping_add(py.wrapping_mul(668_265_263))
                            .wrapping_add(seed),
                    ) & 0x00ff_ffff) as f32)
                        / 16_777_215.0;
                    let h2 = ((wang_hash(
                        px.wrapping_mul(374_761_393)
                            .wrapping_add(py.wrapping_mul(668_265_263))
                            .wrapping_add(seed)
                            .wrapping_add(97),
                    ) & 0x00ff_ffff) as f32)
                        / 16_777_215.0;
                    let dither = (h1 - h2) * dither_amp;
                    out[idx] = mix_rgba(
                        c,
                        [
                            clamp01(mix_f32(c[0], avg[0], sb) + dither),
                            clamp01(mix_f32(c[1], avg[1], sb) + dither),
                            clamp01(mix_f32(c[2], avg[2], sb) + dither),
                            c[3],
                        ],
                        mix_amt,
                    );
                }
            }
            out
        }
        "particles" => {
            let count = p[0].round().clamp(4.0, 48.0) as u32;
            let psize = p[1].clamp(0.005, 0.08);
            let speed = p[2].clamp(0.0, 2.0);
            let seed = p[3].max(0.0) as u32;
            let ex = p[4].clamp(0.0, 1.0);
            let ey = p[5].clamp(0.0, 1.0);
            let gravity = p[6].clamp(-1.0, 1.0);
            let spread = p[7].clamp(0.05, 1.0);
            let t_frame = frame_index as f32 * 0.035 * speed;
            let aspect = (wf / hf).max(0.1);
            let r01 = |i: u32, salt: u32| {
                ((wang_hash(
                    i.wrapping_mul(374_761_393)
                        .wrapping_add(seed.wrapping_mul(668_265_263))
                        .wrapping_add(salt.wrapping_mul(1_597_334_677)),
                ) & 0x00ff_ffff) as f32)
                    / 16_777_215.0
            };
            let mut out = vec![[0.0f32; 4]; input.len()];
            for y in 0..h {
                let v = (y as f32 + 0.5) / hf;
                for x in 0..w {
                    let u = (x as f32 + 0.5) / wf;
                    let idx = (y * w + x) as usize;
                    let c = input[idx];
                    let mut acc = [0.0f32; 3];
                    for i in 0..count {
                        let phase = (r01(i, 1) + t_frame).rem_euclid(1.0);
                        let ang = (r01(i, 2) * 2.0 - 1.0) * std::f32::consts::PI * spread
                            - std::f32::consts::FRAC_PI_2;
                        let vel = 0.25 + 0.55 * r01(i, 3);
                        let px = ex + ang.cos() * vel * phase;
                        let py = ey + ang.sin() * vel * phase + 0.5 * gravity * phase * phase;
                        let dx = (u - px) * aspect;
                        let dy = v - py;
                        let dist2 = dx * dx + dy * dy;
                        let life = (phase * std::f32::consts::PI).sin();
                        let glow = (-dist2 / (psize * psize).max(1e-5)).exp() * life;
                        acc[0] += 1.0 * glow;
                        acc[1] += (0.45 + 0.5 * r01(i, 4)) * glow;
                        acc[2] += (0.15 + 0.6 * r01(i, 5)) * glow;
                    }
                    out[idx] = mix_rgba(
                        c,
                        [
                            clamp01(c[0] + acc[0]),
                            clamp01(c[1] + acc[1]),
                            clamp01(c[2] + acc[2]),
                            c[3],
                        ],
                        mix_amt,
                    );
                }
            }
            out
        }
        _ => input.to_vec(),
    }
}

/// Applies a clip's `ColorGradeSpec` in linear Rec.709 float space using the exact same
/// 33^3 tetrahedral 3D LUT that the GPU `color_grade.wgsl` shader evaluates.
pub fn apply_color_grade_linear_cpu(input: &[[f32; 4]], spec: &ColorGradeSpec) -> Vec<[f32; 4]> {
    let lut = bake_color_grade_lut3d(spec, 33);
    input
        .iter()
        .map(|px| {
            let graded = lut.sample([px[0], px[1], px[2]]);
            [graded[0], graded[1], graded[2], px[3]]
        })
        .collect()
}
