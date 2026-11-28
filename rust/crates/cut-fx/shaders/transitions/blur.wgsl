// Cross-blur transition: blurs both clips symmetrically toward t=0.5 while dissolving.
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
    let r = sin(t * 3.14159265) * 0.035;
    var acc_a = vec4<f32>(0.0);
    var acc_b = vec4<f32>(0.0);
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let off = vec2<f32>(f32(dx), f32(dy)) * r;
            let uv_s = clamp(in.uv + off, vec2<f32>(0.0), vec2<f32>(1.0));
            acc_a = acc_a + textureSampleLevel(tex_a, lin_sampler, uv_s, 0.0);
            acc_b = acc_b + textureSampleLevel(tex_b, lin_sampler, uv_s, 0.0);
        }
    }
    return mix(acc_a / 9.0, acc_b / 9.0, t);
}
