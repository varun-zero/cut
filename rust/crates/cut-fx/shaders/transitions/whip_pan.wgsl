// Whip pan transition with directional motion blur smear.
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
    let t = clamp(u.control.x, 0.0, 1.0);
    if (t <= 0.0) { return textureSampleLevel(tex_a, lin_sampler, in.uv, 0.0); }
    if (t >= 1.0) { return textureSampleLevel(tex_b, lin_sampler, in.uv, 0.0); }
    let ang = u.control.y;
    let dir = vec2<f32>(cos(ang), sin(ang));
    let blur_amp = sin(t * 3.14159265) * 0.16;
    var acc_a = vec4<f32>(0.0);
    var acc_b = vec4<f32>(0.0);
    for (var i: i32 = -4; i <= 4; i = i + 1) {
        let s = f32(i) / 4.0 * blur_amp;
        let uv_a = clamp(in.uv - dir * t * 0.5 + dir * s, vec2<f32>(0.0), vec2<f32>(1.0));
        let uv_b = clamp(in.uv + dir * (1.0 - t) * 0.5 + dir * s, vec2<f32>(0.0), vec2<f32>(1.0));
        acc_a = acc_a + textureSampleLevel(tex_a, lin_sampler, uv_a, 0.0);
        acc_b = acc_b + textureSampleLevel(tex_b, lin_sampler, uv_b, 0.0);
    }
    return mix(acc_a / 9.0, acc_b / 9.0, smoothstep(0.25, 0.75, t));
}
