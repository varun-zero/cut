// Procedural linear/radial two-stop gradient generator.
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
    p0: vec4<f32>, // x=mode (0=linear, 1=radial), y=angle_deg, z=r0, w=g0
    p1: vec4<f32>, // x=b0, y=r1, z=g1, w=b1
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let mode = i32(round(u.p0.x));
    let rad = u.p0.y * 3.14159265 / 180.0;
    let c0 = vec3<f32>(clamp(u.p0.z, 0.0, 1.0), clamp(u.p0.w, 0.0, 1.0), clamp(u.p1.x, 0.0, 1.0));
    let c1 = vec3<f32>(clamp(u.p1.y, 0.0, 1.0), clamp(u.p1.z, 0.0, 1.0), clamp(u.p1.w, 0.0, 1.0));
    var t: f32 = 0.0;
    if (mode == 1) {
        t = clamp(length(in.uv - vec2<f32>(0.5, 0.5)) * 1.41421356, 0.0, 1.0);
    } else {
        t = clamp(dot(in.uv - vec2<f32>(0.5, 0.5), vec2<f32>(cos(rad), sin(rad))) + 0.5, 0.0, 1.0);
    }
    let rgb = mix(c0, c1, t);
    return mix(orig, vec4<f32>(rgb, orig.a), clamp(u.control.x, 0.0, 1.0));
}
