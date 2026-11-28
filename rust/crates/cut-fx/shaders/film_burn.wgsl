// Seeded organic film burn fiery edge flare.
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
    p0: vec4<f32>, // x=amount, y=progress, z=seed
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

fn value_noise(p: vec2<f32>, seed: u32) -> f32 {
    let i = vec2<u32>(u32(max(floor(p.x), 0.0)), u32(max(floor(p.y), 0.0)));
    let f = fract(p);
    let sf = f * f * (3.0 - 2.0 * f);
    let h00 = f32(wang_hash(i.x * 374761393u + i.y * 668265263u + seed) & 0x00ffffffu) / 16777215.0;
    let h10 = f32(wang_hash((i.x + 1u) * 374761393u + i.y * 668265263u + seed) & 0x00ffffffu) / 16777215.0;
    let h01 = f32(wang_hash(i.x * 374761393u + (i.y + 1u) * 668265263u + seed) & 0x00ffffffu) / 16777215.0;
    let h11 = f32(wang_hash((i.x + 1u) * 374761393u + (i.y + 1u) * 668265263u + seed) & 0x00ffffffu) / 16777215.0;
    return mix(mix(h00, h10, sf.x), mix(h01, h11, sf.x), sf.y);
}

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let c = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let amt = clamp(u.p0.x, 0.0, 2.0);
    let prog = clamp(u.p0.y, 0.0, 1.0);
    let seed = u32(max(u.p0.z, 0.0));
    let n = value_noise(in.uv * 5.0 + vec2<f32>(3.0, 2.0), seed) * 0.65
          + value_noise(in.uv * 11.0 + vec2<f32>(7.0, 5.0), seed + 17u) * 0.35;
    let heat = clamp((prog * 1.4 - (1.0 - in.uv.x) * 0.6 + (n - 0.5) * 0.8), 0.0, 1.0);
    let fire = vec3<f32>(1.0, 0.32, 0.03) * smoothstep(0.25, 0.75, heat)
             + vec3<f32>(1.0, 0.92, 0.55) * smoothstep(0.65, 0.98, heat);
    let rgb = clamp(c.rgb + fire * amt, vec3<f32>(0.0), vec3<f32>(1.0));
    return mix(orig, vec4<f32>(rgb, c.a), clamp(u.control.x, 0.0, 1.0));
}
