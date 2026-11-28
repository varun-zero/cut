// Clock wipe transition starting at 12 o'clock clockwise.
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
    let d = in.uv - vec2<f32>(0.5, 0.5);
    let ang = atan2(d.x, -d.y);
    let norm = select(ang / 6.28318530, (ang + 6.28318530) / 6.28318530, ang < 0.0);
    let soft = max(u.control.w, 0.015);
    let edge = mix(-soft, 1.0 + soft, t);
    let m = 1.0 - smoothstep(edge - soft, edge + soft, norm);
    return mix(a, b, m);
}
