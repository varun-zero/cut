// Seeded low-amplitude gradient debanding with neighborhood smoothing and TPDF micro-dither.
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
    p0: vec4<f32>, // x=threshold, y=radius_px, z=dither_amp, w=seed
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

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let c = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let thr = clamp(u.p0.x, 0.005, 0.25);
    let rad = clamp(u.p0.y, 1.0, 12.0);
    let dither_amp = clamp(u.p0.z, 0.0, 0.05);
    let seed = u32(max(u.p0.w, 0.0));
    let tx = rad / max(u.frame_info.x, 1.0);
    let ty = rad / max(u.frame_info.y, 1.0);
    let s1 = textureSampleLevel(src_tex, lin_sampler, clamp(in.uv + vec2<f32>(tx, ty), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    let s2 = textureSampleLevel(src_tex, lin_sampler, clamp(in.uv + vec2<f32>(-tx, ty), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    let s3 = textureSampleLevel(src_tex, lin_sampler, clamp(in.uv + vec2<f32>(tx, -ty), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    let s4 = textureSampleLevel(src_tex, lin_sampler, clamp(in.uv + vec2<f32>(-tx, -ty), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    let avg = (s1 + s2 + s3 + s4) * 0.25;
    let diff = length(avg - c.rgb);
    let smooth_blend = select(0.0, 1.0 - diff / thr, diff < thr);
    let px = u32(floor(in.uv.x * u.frame_info.x));
    let py = u32(floor(in.uv.y * u.frame_info.y));
    let h1 = f32(wang_hash(px * 374761393u + py * 668265263u + seed) & 0x00ffffffu) / 16777215.0;
    let h2 = f32(wang_hash(px * 374761393u + py * 668265263u + seed + 97u) & 0x00ffffffu) / 16777215.0;
    let dither = (h1 - h2) * dither_amp;
    let rgb = clamp(mix(c.rgb, avg, smooth_blend) + vec3<f32>(dither), vec3<f32>(0.0), vec3<f32>(1.0));
    return mix(orig, vec4<f32>(rgb, c.a), clamp(u.control.x, 0.0, 1.0));
}
