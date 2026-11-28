// 3D Cube rotation transition with perspective foreshortening and face shading.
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
    let split = 1.0 - t;
    let persp = 0.18;
    if (in.uv.x < split) {
        let sx = in.uv.x / max(split, 1e-4);
        let depth = (1.0 - sx) * t;
        let sy = (in.uv.y - 0.5) / max(1.0 - depth * persp, 0.2) + 0.5;
        if (sy < 0.0 || sy > 1.0) { return vec4<f32>(0.0, 0.0, 0.0, 1.0); }
        let shade = 1.0 - 0.35 * t;
        let c = textureSampleLevel(tex_a, lin_sampler, vec2<f32>(sx, sy), 0.0);
        return vec4<f32>(c.rgb * shade, c.a);
    } else {
        let sx = (in.uv.x - split) / max(1.0 - split, 1e-4);
        let depth = sx * (1.0 - t);
        let sy = (in.uv.y - 0.5) / max(1.0 - depth * persp, 0.2) + 0.5;
        if (sy < 0.0 || sy > 1.0) { return vec4<f32>(0.0, 0.0, 0.0, 1.0); }
        let shade = 1.0 - 0.35 * (1.0 - t);
        let c = textureSampleLevel(tex_b, lin_sampler, vec2<f32>(sx, sy), 0.0);
        return vec4<f32>(c.rgb * shade, c.a);
    }
}
