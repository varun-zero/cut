// Seeded deterministic emitter-based particle system animated by frame_index.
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
    p0: vec4<f32>, // x=count (4..48), y=size, z=speed, w=seed
    p1: vec4<f32>, // x=emitter_x, y=emitter_y, z=gravity, w=spread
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

fn r01(idx: u32, seed: u32, salt: u32) -> f32 {
    return f32(wang_hash(idx * 374761393u + seed * 668265263u + salt * 1597334677u) & 0x00ffffffu) / 16777215.0;
}

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let c = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let count = u32(clamp(round(u.p0.x), 4.0, 48.0));
    let psize = clamp(u.p0.y, 0.005, 0.08);
    let speed = clamp(u.p0.z, 0.0, 2.0);
    let seed = u32(max(u.p0.w, 0.0));
    let emitter = vec2<f32>(clamp(u.p1.x, 0.0, 1.0), clamp(u.p1.y, 0.0, 1.0));
    let gravity = clamp(u.p1.z, -1.0, 1.0);
    let spread = clamp(u.p1.w, 0.05, 1.0);
    let t_frame = u.frame_info.z * 0.035 * speed;
    let aspect = max(u.frame_info.x / max(u.frame_info.y, 1.0), 0.1);

    var acc = vec3<f32>(0.0);
    for (var i: u32 = 0u; i < count; i = i + 1u) {
        let phase = fract(r01(i, seed, 1u) + t_frame);
        let ang = (r01(i, seed, 2u) * 2.0 - 1.0) * 3.14159265 * spread - 1.5707963;
        let vel = 0.25 + 0.55 * r01(i, seed, 3u);
        let pos = emitter + vec2<f32>(cos(ang) * vel * phase, sin(ang) * vel * phase + 0.5 * gravity * phase * phase);
        let diff = vec2<f32>((in.uv.x - pos.x) * aspect, in.uv.y - pos.y);
        let dist = length(diff);
        let life = sin(phase * 3.14159265);
        let glow = exp(-(dist * dist) / max(psize * psize, 1e-5)) * life;
        let warm = vec3<f32>(1.0, 0.45 + 0.5 * r01(i, seed, 4u), 0.15 + 0.6 * r01(i, seed, 5u));
        acc = acc + warm * glow;
    }
    let rgb = clamp(c.rgb + acc, vec3<f32>(0.0), vec3<f32>(1.0));
    return mix(orig, vec4<f32>(rgb, c.a), clamp(u.control.x, 0.0, 1.0));
}
