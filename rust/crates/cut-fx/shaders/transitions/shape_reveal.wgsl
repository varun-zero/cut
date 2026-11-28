// Shape reveal transition supporting Circle (0), Diamond (1), Heart (2), and Star (3).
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

@fragment
fn fs_transition(in: VsOut) -> @location(0) vec4<f32> {
    let a = textureSampleLevel(tex_a, lin_sampler, in.uv, 0.0);
    let b = textureSampleLevel(tex_b, lin_sampler, in.uv, 0.0);
    let t = clamp(u.control.x, 0.0, 1.0);
    if (t <= 0.0) { return a; }
    if (t >= 1.0) { return b; }

    let aspect = max(u.frame_info.w, 0.1);
    let p = vec2<f32>((in.uv.x - 0.5) * 2.0 * aspect, (in.uv.y - 0.5) * 2.0);
    let shape = i32(round(u.control.z));
    var metric: f32 = 0.0;
    if (shape == 1) {
        // Diamond
        metric = (abs(p.x) + abs(p.y)) / (aspect + 1.0);
    } else if (shape == 2) {
        // Heart
        let hx = p.x * 0.9;
        let hy = -p.y * 0.9 + 0.15;
        let q = vec2<f32>(abs(hx), hy - sqrt(abs(hx)) * 0.45);
        metric = length(q) / (aspect + 0.6);
    } else if (shape == 3) {
        // 5-point Star
        let r = length(p);
        let ang = atan2(p.y, p.x);
        let mod_r = 0.72 + 0.28 * cos(ang * 5.0 - 1.5707963);
        metric = (r / max(mod_r, 0.15)) / max(length(vec2<f32>(aspect, 1.0)), 1.0);
    } else {
        // Circle
        metric = length(p) / max(length(vec2<f32>(aspect, 1.0)), 1.0);
    }

    let soft = max(u.control.w, 0.02);
    let edge = mix(-soft, 1.05 + soft, t);
    let m = 1.0 - smoothstep(edge - soft, edge + soft, metric);
    return mix(a, b, m);
}
