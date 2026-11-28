// Glitch transition with deterministic seeded horizontal block tear and RGB split.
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

struct TransitionUniforms {
    frame_info: vec4<f32>,
    control: vec4<f32>,
    color: vec4<f32>,
    p0: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: TransitionUniforms;
@group(0) @binding(1) var tex_a: texture_2d<f32>;
@group(0) @binding(2) var tex_b: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

fn wang_hash(v: u32) -> u32 {
    var x = (v ^ 61u) ^ (v >> 16u);
    x = x * 9u;
    x = x ^ (x >> 4u);
    x = x * 0x27d4eb2du;
    x = x ^ (x >> 15u);
    return x;
}

fn rand01(idx: u32, salt: u32) -> f32 {
    let h = wang_hash(idx * 374761393u + salt * 668265263u + 1337u);
    return f32(h & 0x00ffffffu) / 16777215.0;
}

@fragment
fn fs_transition(in: VsOut) -> @location(0) vec4<f32> {
    let t = clamp(u.control.x, 0.0, 1.0);
    let a = textureSampleLevel(tex_a, lin_sampler, in.uv, 0.0);
    let b = textureSampleLevel(tex_b, lin_sampler, in.uv, 0.0);
    if (t <= 0.0) { return a; }
    if (t >= 1.0) { return b; }
    let env = sin(t * 3.14159265);
    let band = (u32(floor(in.pos.y)) * 16u) / max(u32(u.frame_info.y), 1u);
    let shift = (rand01(band, 1u) * 2.0 - 1.0) * 0.12 * env;
    let rgb = 0.025 * env;
    let uv_s = vec2<f32>(clamp(in.uv.x + shift, 0.0, 1.0), in.uv.y);
    let pick_b = rand01(band, 2u) < t;
    let r_uv = vec2<f32>(clamp(uv_s.x + rgb, 0.0, 1.0), uv_s.y);
    let b_uv = vec2<f32>(clamp(uv_s.x - rgb, 0.0, 1.0), uv_s.y);
    if (pick_b) {
        let r = textureSampleLevel(tex_b, lin_sampler, r_uv, 0.0).r;
        let g = textureSampleLevel(tex_b, lin_sampler, uv_s, 0.0);
        let bl = textureSampleLevel(tex_b, lin_sampler, b_uv, 0.0).b;
        return vec4<f32>(r, g.g, bl, g.a);
    } else {
        let r = textureSampleLevel(tex_a, lin_sampler, r_uv, 0.0).r;
        let g = textureSampleLevel(tex_a, lin_sampler, uv_s, 0.0);
        let bl = textureSampleLevel(tex_a, lin_sampler, b_uv, 0.0).b;
        return vec4<f32>(r, g.g, bl, g.a);
    }
}
