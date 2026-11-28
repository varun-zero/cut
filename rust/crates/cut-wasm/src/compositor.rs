//! Deterministic client-side linear-light frame compositor and WebGPU WGSL shader contract
//! for `cut-wasm`.

use cut_core::{evaluate_clip_transform_at, BlendMode, Clip, Timeline, TrackKind};
use serde::{Deserialize, Serialize};

/// WebGPU WGSL compositor shader executed in browser `<canvas>` WebGPU contexts (`navigator.gpu`)
/// to blend linear-light premultiplied RGBA layers with 2D transforms and blend modes.
pub const WEBGPU_COMPOSITOR_WGSL: &str = r#"
struct LayerUniform {
    canvas_size: vec2<f32>,
    rect_origin: vec2<f32>,
    rect_size: vec2<f32>,
    opacity: f32,
    blend_mode: u32,
    color_rgba: vec4<f32>,
    accent_rgba: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: LayerUniform;
@group(0) @binding(1) var dst_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
    );
    let p = corners[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn srgb_to_linear_ch(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn linear_to_srgb_ch(c: f32) -> f32 {
    let clamped = clamp(c, 0.0, 1.0);
    if (clamped <= 0.0031308) {
        return clamped * 12.92;
    }
    return 1.055 * pow(clamped, 1.0 / 2.4) - 0.055;
}

fn blend_rgb(dst: vec3<f32>, src: vec3<f32>, mode: u32) -> vec3<f32> {
    if (mode == 1u) {
        return dst * src;
    }
    if (mode == 2u) {
        return vec3<f32>(1.0) - (vec3<f32>(1.0) - dst) * (vec3<f32>(1.0) - src);
    }
    if (mode == 3u) {
        return min(dst + src, vec3<f32>(1.0));
    }
    return src;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let px = in.uv * u.canvas_size;
    let dst = textureSample(dst_tex, dst_sampler, in.uv);
    let inside = px.x >= u.rect_origin.x && px.y >= u.rect_origin.y
        && px.x < (u.rect_origin.x + u.rect_size.x)
        && px.y < (u.rect_origin.y + u.rect_size.y);
    if (!inside) {
        return dst;
    }
    let local_u = clamp((px.x - u.rect_origin.x) / max(u.rect_size.x, 1.0), 0.0, 1.0);
    let src_srgb = mix(u.color_rgba, u.accent_rgba, local_u);
    let src_lin = vec3<f32>(
        srgb_to_linear_ch(src_srgb.r),
        srgb_to_linear_ch(src_srgb.g),
        srgb_to_linear_ch(src_srgb.b),
    );
    let dst_lin = vec3<f32>(
        srgb_to_linear_ch(dst.r),
        srgb_to_linear_ch(dst.g),
        srgb_to_linear_ch(dst.b),
    );
    let a = clamp(src_srgb.a * u.opacity, 0.0, 1.0);
    let blended = blend_rgb(dst_lin, src_lin, u.blend_mode);
    let out_lin = mix(dst_lin, blended, a);
    return vec4<f32>(
        linear_to_srgb_ch(out_lin.r),
        linear_to_srgb_ch(out_lin.g),
        linear_to_srgb_ch(out_lin.b),
        clamp(dst.a + a * (1.0 - dst.a), 0.0, 1.0),
    );
}
"#;

/// Packed 16-byte-aligned uniform layout matching `LayerUniform` in [`WEBGPU_COMPOSITOR_WGSL`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WebGpuLayerUniform {
    pub canvas_width: f32,
    pub canvas_height: f32,
    pub rect_x: f32,
    pub rect_y: f32,
    pub rect_w: f32,
    pub rect_h: f32,
    pub opacity: f32,
    pub blend_mode: u32,
    pub color_rgba: [f32; 4],
    pub accent_rgba: [f32; 4],
}

impl WebGpuLayerUniform {
    /// Serializes this uniform struct into exact WGSL std140/std430 little-endian bytes (64 bytes).
    #[must_use]
    pub fn to_wgsl_bytes(&self) -> [u8; 64] {
        let mut out = [0u8; 64];
        let mut offset = 0usize;
        let mut push_f32 = |v: f32| {
            out[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
            offset += 4;
        };
        push_f32(self.canvas_width);
        push_f32(self.canvas_height);
        push_f32(self.rect_x);
        push_f32(self.rect_y);
        push_f32(self.rect_w);
        push_f32(self.rect_h);
        push_f32(self.opacity);
        out[offset..offset + 4].copy_from_slice(&self.blend_mode.to_le_bytes());
        offset += 4;
        for c in self.color_rgba {
            push_f32(c);
        }
        for c in self.accent_rgba {
            push_f32(c);
        }
        out
    }
}

/// Deterministic rendered RGBA8 frame plus FNV-1a hash and WebGPU layer descriptors.
#[derive(Debug, Clone, PartialEq)]
pub struct WasmRenderedFrame {
    pub frame: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub hash: u64,
    pub webgpu_layers: Vec<WebGpuLayerUniform>,
}

/// Renders a single frame of `timeline` at `width x height` in deterministic linear-light RGBA8
/// while emitting matching [`WebGpuLayerUniform`] descriptors for browser WebGPU acceleration.
#[must_use]
pub fn render_timeline_frame_rgba(
    timeline: &Timeline,
    frame: u64,
    width: u32,
    height: u32,
) -> WasmRenderedFrame {
    let w = width.max(2);
    let h = height.max(2);
    let pixel_count = (w as usize) * (h as usize);
    let mut lin_buf = vec![[0.0f32; 4]; pixel_count];

    // Background neutral `#0B0B0B` in linear light.
    let bg_lin = srgb_u8_to_linear(0x0B);
    for px in &mut lin_buf {
        *px = [bg_lin, bg_lin, bg_lin, 1.0];
    }

    // Collect visual tracks bottom-to-top.
    let mut visual_tracks: Vec<&str> = timeline
        .tracks
        .iter()
        .filter(|t| {
            !t.muted && matches!(t.kind, TrackKind::Video | TrackKind::Overlay | TrackKind::Comp)
        })
        .map(|t| t.id.as_str())
        .collect();
    // Preserve track stacking order as defined in `timeline.tracks`.
    if visual_tracks.is_empty() {
        visual_tracks.push("v1");
    }

    let mut webgpu_layers = Vec::new();
    for track_id in &visual_tracks {
        let active_clips: Vec<&Clip> = timeline
            .clips
            .iter()
            .filter(|c| {
                c.track_id == *track_id && frame >= c.start_frame && frame < c.end_frame()
            })
            .collect();

        for clip in active_clips {
            let local_frame = frame.saturating_sub(clip.start_frame);
            let tf = evaluate_clip_transform_at(clip, local_frame as f64);
            let mut opacity = tf.opacity.clamp(0.0, 1.0) as f32;

            // Honor transition-in / transition-out fade envelope deterministically.
            if let Some(ref tr_in) = clip.transition_in {
                if tr_in.duration_frames > 0 && local_frame < tr_in.duration_frames {
                    let t = (local_frame as f32 + 0.5) / (tr_in.duration_frames as f32);
                    opacity *= t.clamp(0.0, 1.0);
                }
            }
            if let Some(ref tr_out) = clip.transition_out {
                let remaining = clip.duration_frames.saturating_sub(local_frame);
                if tr_out.duration_frames > 0 && remaining <= tr_out.duration_frames {
                    let t = (remaining as f32 - 0.5) / (tr_out.duration_frames as f32);
                    opacity *= t.clamp(0.0, 1.0);
                }
            }
            if opacity <= 1e-4 {
                continue;
            }

            let (base_rgba, accent_rgba) = deterministic_clip_palette(clip, local_frame);
            let sx = tf.scale.x.abs().clamp(0.05, 8.0) as f32;
            let sy = tf.scale.y.abs().clamp(0.05, 8.0) as f32;
            let rect_w = (w as f32 * sx).max(1.0);
            let rect_h = (h as f32 * sy).max(1.0);
            let center_x = (w as f32) * 0.5 + (tf.position.x as f32);
            let center_y = (h as f32) * 0.5 + (tf.position.y as f32);
            let rect_x = center_x - rect_w * 0.5;
            let rect_y = center_y - rect_h * 0.5;

            let blend_code = match clip.blend_mode {
                BlendMode::Multiply => 1u32,
                BlendMode::Screen => 2u32,
                BlendMode::Add => 3u32,
                _ => 0u32,
            };

            webgpu_layers.push(WebGpuLayerUniform {
                canvas_width: w as f32,
                canvas_height: h as f32,
                rect_x,
                rect_y,
                rect_w,
                rect_h,
                opacity,
                blend_mode: blend_code,
                color_rgba: base_rgba,
                accent_rgba,
            });

            let x0 = (rect_x.floor() as i64).clamp(0, i64::from(w)) as u32;
            let y0 = (rect_y.floor() as i64).clamp(0, i64::from(h)) as u32;
            let x1 = ((rect_x + rect_w).ceil() as i64).clamp(0, i64::from(w)) as u32;
            let y1 = ((rect_y + rect_h).ceil() as i64).clamp(0, i64::from(h)) as u32;

            for py in y0..y1 {
                for px in x0..x1 {
                    let u = ((px as f32 - rect_x) / rect_w.max(1.0)).clamp(0.0, 1.0);
                    let src_srgb = [
                        base_rgba[0] + (accent_rgba[0] - base_rgba[0]) * u,
                        base_rgba[1] + (accent_rgba[1] - base_rgba[1]) * u,
                        base_rgba[2] + (accent_rgba[2] - base_rgba[2]) * u,
                        (base_rgba[3] + (accent_rgba[3] - base_rgba[3]) * u) * opacity,
                    ];
                    let src_lin = [
                        srgb_f32_to_linear(src_srgb[0]),
                        srgb_f32_to_linear(src_srgb[1]),
                        srgb_f32_to_linear(src_srgb[2]),
                    ];
                    let a = src_srgb[3].clamp(0.0, 1.0);
                    let idx = (py as usize) * (w as usize) + (px as usize);
                    let dst = lin_buf[idx];
                    let blended = [
                        blend_channel(dst[0], src_lin[0], blend_code),
                        blend_channel(dst[1], src_lin[1], blend_code),
                        blend_channel(dst[2], src_lin[2], blend_code),
                    ];
                    lin_buf[idx] = [
                        dst[0] * (1.0 - a) + blended[0] * a,
                        dst[1] * (1.0 - a) + blended[1] * a,
                        dst[2] * (1.0 - a) + blended[2] * a,
                        (dst[3] + a * (1.0 - dst[3])).clamp(0.0, 1.0),
                    ];
                }
            }
        }
    }

    let mut rgba = Vec::with_capacity(pixel_count * 4);
    for px in &lin_buf {
        rgba.push(linear_to_srgb_u8(px[0]));
        rgba.push(linear_to_srgb_u8(px[1]));
        rgba.push(linear_to_srgb_u8(px[2]));
        rgba.push((px[3].clamp(0.0, 1.0) * 255.0).round() as u8);
    }

    let hash = fnv1a_64(&rgba);
    WasmRenderedFrame {
        frame,
        width: w,
        height: h,
        rgba,
        hash,
        webgpu_layers,
    }
}

fn deterministic_clip_palette(clip: &Clip, local_frame: u64) -> ([f32; 4], [f32; 4]) {
    let seed = fnv1a_64(clip.id.as_bytes());
    let phase = ((local_frame % 60) as f32) / 60.0;
    let r = (0.20 + (((seed & 0xFF) as f32) / 255.0) * 0.65).clamp(0.0, 1.0);
    let g = (0.20 + ((((seed >> 8) & 0xFF) as f32) / 255.0) * 0.65).clamp(0.0, 1.0);
    let b = (0.20 + ((((seed >> 16) & 0xFF) as f32) / 255.0) * 0.65).clamp(0.0, 1.0);
    let r2 = (r * (0.7 + 0.3 * phase) + 0.15).clamp(0.0, 1.0);
    let g2 = (g * (0.85 - 0.2 * phase) + 0.10).clamp(0.0, 1.0);
    let b2 = (b * (0.75 + 0.25 * (1.0 - phase)) + 0.12).clamp(0.0, 1.0);
    ([r, g, b, 1.0], [r2, g2, b2, 1.0])
}

fn blend_channel(dst: f32, src: f32, mode: u32) -> f32 {
    match mode {
        1 => dst * src,
        2 => 1.0 - (1.0 - dst) * (1.0 - src),
        3 => (dst + src).min(1.0),
        _ => src,
    }
}

fn srgb_u8_to_linear(v: u8) -> f32 {
    srgb_f32_to_linear(f32::from(v) / 255.0)
}

fn srgb_f32_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_u8(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let srgb = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (srgb.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}
