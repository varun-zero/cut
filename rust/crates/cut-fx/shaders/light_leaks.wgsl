// Seeded warm optical light leaks overlay.
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, };
@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    let p = positions[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}
struct EffectUniforms {
    frame_info: vec4<f32>,
    control: vec4<f32>,
    p0: vec4<f32>, // x=intensity, y=warmth, z=seed
    p1: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

fn wang_hash(v: u32) -> u32 {
    var x = (v ^ 61u) ^ (v >> 16u);
    x = x * 9u;
    x = x ^ (x >> 4u);
    x = x * 0x27d4eb2du;
    x = x ^ (x >> 15u);
    return x;
}

fn r01(seed: u32, salt: u32) -> f32 {
    return f32(wang_hash(seed * 374761393u + salt * 668265263u) & 0x00ffffffu) / 16777215.0;
}

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let c = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let intensity = clamp(u.p0.x, 0.0, 2.0);
    let warmth = clamp(u.p0.y, 0.0, 1.0);
    let seed = u32(max(u.p0.z, 0.0));
    let c1 = vec2<f32>(0.15 + 0.25 * r01(seed, 1u), 0.2 + 0.6 * r01(seed, 2u));
    let c2 = vec2<f32>(0.65 + 0.25 * r01(seed, 3u), 0.2 + 0.6 * r01(seed, 4u));
    let l1 = exp(-dot(in.uv - c1, in.uv - c1) * 7.5);
    let l2 = exp(-dot(in.uv - c2, in.uv - c2) * 5.5);
    let col1 = mix(vec3<f32>(0.9, 0.2, 0.6), vec3<f32>(1.0, 0.45, 0.1), warmth);
    let col2 = mix(vec3<f32>(0.3, 0.5, 1.0), vec3<f32>(1.0, 0.78, 0.2), warmth);
    let leak = (col1 * l1 + col2 * l2 * 0.85) * intensity;
    let rgb = clamp(c.rgb + leak * (1.0 - c.rgb * 0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    return mix(orig, vec4<f32>(rgb, c.a), clamp(u.control.x, 0.0, 1.0));
}
