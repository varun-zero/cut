// Deterministic seeded film grain using integer Wang hash (exact GPU/CPU parity).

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
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

struct EffectUniforms {
    frame_info: vec4<f32>,    // x=width, y=height, z=frame_index, w=pass_index
    control: vec4<f32>, // x=mix
    p0: vec4<f32>,      // x=amount, y=size, z=seed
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

fn rand_signed(gx: u32, gy: u32, frame: u32, seed: u32, ch: u32) -> f32 {
    let h = wang_hash(gx * 374761393u + gy * 668265263u + frame * 2147483647u + seed * 1274126177u + ch * 1597334677u);
    let norm = f32(h & 0x00ffffffu) / 16777215.0;
    return norm * 2.0 - 1.0;
}

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let c = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let amount = clamp(u.p0.x, 0.0, 1.0);
    let grain_size = max(u.p0.y, 1.0);
    let seed = u32(max(round(u.p0.z), 0.0));
    let frame = u32(max(round(u.frame_info.z), 0.0));

    let px = floor((floor(in.pos.x) + 0.001) / grain_size);
    let py = floor((floor(in.pos.y) + 0.001) / grain_size);
    let gx = u32(max(px, 0.0));
    let gy = u32(max(py, 0.0));

    let nr = rand_signed(gx, gy, frame, seed, 0u);
    let ng = rand_signed(gx, gy, frame, seed, 1u);
    let nb = rand_signed(gx, gy, frame, seed, 2u);
    let mono = (nr + ng + nb) / 3.0;
    let grain = vec3<f32>(
        mix(mono, nr, 0.35),
        mix(mono, ng, 0.35),
        mix(mono, nb, 0.35)
    ) * (amount * 0.25);

    let out_col = vec4<f32>(clamp(c.rgb + grain, vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
    return mix(orig, out_col, clamp(u.control.x, 0.0, 1.0));
}
