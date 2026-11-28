// VHS/CRT retro effect: barrel curvature, scanlines, chroma bleed, and seeded tape noise.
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
    p0: vec4<f32>, // x=scanlines, y=chroma_bleed, z=curvature, w=seed
    p1: vec4<f32>, // x=noise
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
    let scan_amp = clamp(u.p0.x, 0.0, 1.0);
    let bleed = clamp(u.p0.y, 0.0, 0.05);
    let curv = clamp(u.p0.z, 0.0, 0.5);
    let seed = u32(max(u.p0.w, 0.0));
    let noise_amp = clamp(u.p1.x, 0.0, 1.0);

    let centered = in.uv - vec2<f32>(0.5, 0.5);
    let r2 = dot(centered, centered);
    let uv_c = vec2<f32>(0.5, 0.5) + centered * (1.0 + curv * r2 * 2.0);
    if (uv_c.x < 0.0 || uv_c.x > 1.0 || uv_c.y < 0.0 || uv_c.y > 1.0) {
        return mix(orig, vec4<f32>(0.0, 0.0, 0.0, orig.a), clamp(u.control.x, 0.0, 1.0));
    }

    let r = textureSampleLevel(src_tex, lin_sampler, clamp(uv_c + vec2<f32>(bleed, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).r;
    let g = textureSampleLevel(src_tex, lin_sampler, uv_c, 0.0);
    let b = textureSampleLevel(src_tex, lin_sampler, clamp(uv_c - vec2<f32>(bleed, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).b;

    let row = u32(floor(in.uv.y * u.frame_info.y));
    let scan = 1.0 - scan_amp * 0.35 * f32(row & 1u);
    let px = u32(floor(in.uv.x * u.frame_info.x));
    let frame = u32(max(u.frame_info.z, 0.0));
    let h = wang_hash(px * 374761393u + row * 668265263u + frame * 1274126177u + seed * 1597334677u);
    let n = (f32(h & 0x00ffffffu) / 16777215.0 * 2.0 - 1.0) * noise_amp * 0.18;
    let rgb = clamp(vec3<f32>(r, g.g, b) * scan + vec3<f32>(n), vec3<f32>(0.0), vec3<f32>(1.0));
    return mix(orig, vec4<f32>(rgb, g.a), clamp(u.control.x, 0.0, 1.0));
}
