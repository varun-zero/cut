// Linear-light FP16 compositor WGSL shader (Rgba16Float ping-pong + linear->sRGB present).

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = positions[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    // Flip Y so UV (0,0) is top-left matching CPU framebuffer layout.
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

struct LayerUniforms {
    inv_h_row0: vec4<f32>,
    inv_h_row1: vec4<f32>,
    inv_h_row2: vec4<f32>,
    // x = opacity, y = blend_mode (0..8), z = motion_blur_samples (1 or 5), w = frame_blend_weight (0.0 or 0.5)
    params0: vec4<f32>,
    // xy = shutter delta in UV space
    shutter_delta: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: LayerUniforms;
@group(0) @binding(1) var dst_tex: texture_2d<f32>;
@group(0) @binding(2) var src_tex_a: texture_2d<f32>;
@group(0) @binding(3) var src_tex_b: texture_2d<f32>;
@group(0) @binding(4) var lin_sampler: sampler;

fn linear_to_srgb_ch(c: f32) -> f32 {
    let clamped = clamp(c, 0.0, 1.0);
    if (clamped <= 0.0031308) {
        return clamped * 12.92;
    }
    return 1.055 * pow(clamped, 1.0 / 2.4) - 0.055;
}

fn blend_ch(mode: u32, d: f32, s: f32) -> f32 {
    switch (mode) {
        case 1u: { return d * s; }                                    // Multiply
        case 2u: { return d + s - d * s; }                            // Screen
        case 3u: {                                                    // Overlay
            if (d < 0.5) { return 2.0 * d * s; }
            return 1.0 - 2.0 * (1.0 - d) * (1.0 - s);
        }
        case 4u: { return min(d + s, 1.0); }                          // Add
        case 5u: { return min(d, s); }                                // Darken
        case 6u: { return max(d, s); }                                // Lighten
        case 7u: { return abs(d - s); }                               // Difference
        case 8u: { return d + s - 2.0 * d * s; }                      // Exclusion
        case 9u: {                                                    // ColorDodge
            if (d <= 0.0) { return 0.0; }
            if (s >= 1.0) { return 1.0; }
            return min(1.0, d / (1.0 - s));
        }
        case 10u: {                                                   // ColorBurn
            if (d >= 1.0) { return 1.0; }
            if (s <= 0.0) { return 0.0; }
            return 1.0 - min(1.0, (1.0 - d) / s);
        }
        case 11u: {                                                   // SoftLight
            if (s <= 0.5) {
                return d - (1.0 - 2.0 * s) * d * (1.0 - d);
            }
            var dfn: f32 = sqrt(max(d, 0.0));
            if (d <= 0.25) {
                dfn = ((16.0 * d - 12.0) * d + 4.0) * d;
            }
            return d + (2.0 * s - 1.0) * (dfn - d);
        }
        case 12u: {                                                   // HardLight
            if (s <= 0.5) { return 2.0 * d * s; }
            return 1.0 - 2.0 * (1.0 - d) * (1.0 - s);
        }
        default: { return s; }                                        // Normal
    }
}

fn sample_source_linear(uv: vec2<f32>) -> vec4<f32> {
    let qx = dot(u.inv_h_row0.xyz, vec3<f32>(uv.x, uv.y, 1.0));
    let qy = dot(u.inv_h_row1.xyz, vec3<f32>(uv.x, uv.y, 1.0));
    let qz = dot(u.inv_h_row2.xyz, vec3<f32>(uv.x, uv.y, 1.0));

    let valid_w = abs(qz) >= 1e-6;
    let safe_z = select(1.0, qz, valid_w);
    let suv = vec2<f32>(qx / safe_z, qy / safe_z);
    let in_bounds = valid_w && suv.x >= 0.0 && suv.x <= 1.0 && suv.y >= 0.0 && suv.y <= 1.0;

    let clamped_uv = clamp(suv, vec2<f32>(0.0), vec2<f32>(1.0));
    let sample_a = textureSampleLevel(src_tex_a, lin_sampler, clamped_uv, 0.0);
    let sample_b = textureSampleLevel(src_tex_b, lin_sampler, clamped_uv, 0.0);
    let blended = mix(sample_a, sample_b, u.params0.w);

    return select(vec4<f32>(0.0, 0.0, 0.0, 0.0), blended, in_bounds);
}

@fragment
fn fs_composite(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(dst_tex));
    let px = vec2<i32>(floor(in.pos.xy));
    let dst = textureLoad(dst_tex, px, 0);
    let uv = (floor(in.pos.xy) + vec2<f32>(0.5, 0.5)) / max(dims, vec2<f32>(1.0, 1.0));

    let samples = i32(round(u.params0.z));
    var src = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    if (samples <= 1) {
        src = sample_source_linear(uv);
    } else {
        var acc = vec4<f32>(0.0, 0.0, 0.0, 0.0);
        let half = f32(samples - 1) * 0.5;
        for (var i: i32 = 0; i < 5; i = i + 1) {
            if (i < samples) {
                let t = (f32(i) - half) / max(half, 1.0);
                acc = acc + sample_source_linear(uv + u.shutter_delta.xy * t);
            }
        }
        src = acc / f32(samples);
    }

    let sa = clamp(src.a * u.params0.x, 0.0, 1.0);
    let da = clamp(dst.a, 0.0, 1.0);
    let out_a = sa + da * (1.0 - sa);
    if (out_a <= 1e-6) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let mode = u32(round(u.params0.y));
    let br = blend_ch(mode, dst.r, src.r);
    let bg = blend_ch(mode, dst.g, src.g);
    let bb = blend_ch(mode, dst.b, src.b);

    let r = clamp((sa * (1.0 - da) * src.r + sa * da * br + (1.0 - sa) * da * dst.r) / out_a, 0.0, 1.0);
    let g = clamp((sa * (1.0 - da) * src.g + sa * da * bg + (1.0 - sa) * da * dst.g) / out_a, 0.0, 1.0);
    let b = clamp((sa * (1.0 - da) * src.b + sa * da * bb + (1.0 - sa) * da * dst.b) / out_a, 0.0, 1.0);
    return vec4<f32>(r, g, b, clamp(out_a, 0.0, 1.0));
}

@group(0) @binding(0) var linear_in: texture_2d<f32>;
@group(0) @binding(1) var present_sampler: sampler;

@fragment
fn fs_present(in: VsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(floor(in.pos.xy));
    let lin = textureLoad(linear_in, px, 0);
    return vec4<f32>(
        linear_to_srgb_ch(lin.r),
        linear_to_srgb_ch(lin.g),
        linear_to_srgb_ch(lin.b),
        clamp(lin.a, 0.0, 1.0)
    );
}
