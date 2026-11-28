// Page peel transition with curled paper highlight and drop shadow over clip B.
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
    let a = textureSampleLevel(tex_a, lin_sampler, in.uv, 0.0);
    let b = textureSampleLevel(tex_b, lin_sampler, in.uv, 0.0);
    if (t <= 0.0) { return a; }
    if (t >= 1.0) { return b; }
    let diag = (1.0 - in.uv.x) * 0.7 + (1.0 - in.uv.y) * 0.3;
    let curl_pos = t * 1.15;
    let curl_w = 0.14;
    if (diag < curl_pos - curl_w) {
        let shadow = smoothstep(curl_pos - curl_w - 0.08, curl_pos - curl_w, diag);
        return vec4<f32>(b.rgb * (1.0 - 0.35 * shadow), b.a);
    } else if (diag < curl_pos) {
        let local = (diag - (curl_pos - curl_w)) / curl_w;
        let reflect_uv = clamp(vec2<f32>(1.0 - in.uv.x * 0.5, in.uv.y), vec2<f32>(0.0), vec2<f32>(1.0));
        let back = textureSampleLevel(tex_a, lin_sampler, reflect_uv, 0.0);
        let sheen = 0.55 + 0.45 * sin(local * 3.14159265);
        return vec4<f32>(mix(back.rgb * 0.75, vec3<f32>(0.92, 0.92, 0.92), 0.35) * sheen, 1.0);
    }
    return a;
}
