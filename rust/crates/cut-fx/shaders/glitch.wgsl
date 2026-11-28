// Deterministic seeded digital glitch (horizontal slice displacement + RGB split + scanlines).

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
    frame_info: vec4<f32>,    // x=width, y=height, z=frame_index
    control: vec4<f32>, // x=mix
    p0: vec4<f32>,      // x=amount, y=block_size, z=seed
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

fn rand01(idx: u32, frame: u32, seed: u32, salt: u32) -> f32 {
    let h = wang_hash(idx * 374761393u + frame * 668265263u + seed * 1274126177u + salt * 1597334677u);
    return f32(h & 0x00ffffffu) / 16777215.0;
}

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let amount = clamp(u.p0.x, 0.0, 1.0);
    let block_px = max(u.p0.y, 2.0);
    let seed = u32(max(round(u.p0.z), 0.0));
    let frame = u32(max(round(u.frame_info.z), 0.0));

    let band = u32(max(floor(in.uv.y * u.frame_info.y / block_px), 0.0));
    let trigger = rand01(band, frame, seed, 1u);
    var shift = 0.0;
    if (trigger > (1.0 - amount * 0.75)) {
        shift = (rand01(band, frame, seed, 2u) * 2.0 - 1.0) * amount * 0.12;
    }

    let rgb_split = amount * 0.025 * (rand01(band, frame, seed, 3u) * 2.0 - 1.0);
    let uv_base = clamp(vec2<f32>(in.uv.x + shift, in.uv.y), vec2<f32>(0.0), vec2<f32>(1.0));
    let uv_r = clamp(vec2<f32>(uv_base.x + rgb_split, uv_base.y), vec2<f32>(0.0), vec2<f32>(1.0));
    let uv_b = clamp(vec2<f32>(uv_base.x - rgb_split, uv_base.y), vec2<f32>(0.0), vec2<f32>(1.0));

    let r = textureSampleLevel(src_tex, lin_sampler, uv_r, 0.0).r;
    let g_s = textureSampleLevel(src_tex, lin_sampler, uv_base, 0.0);
    let b = textureSampleLevel(src_tex, lin_sampler, uv_b, 0.0).b;

    let row = u32(max(floor(in.uv.y * u.frame_info.y), 0.0));
    let scanline = select(1.0, 1.0 - amount * 0.15, (row & 1u) == 1u);

    let out_col = vec4<f32>(vec3<f32>(r, g_s.g, b) * scanline, g_s.a);
    return mix(orig, out_col, clamp(u.control.x, 0.0, 1.0));
}
