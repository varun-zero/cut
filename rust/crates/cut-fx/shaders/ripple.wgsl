// Concentric sinusoidal ripple distortion.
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
    p0: vec4<f32>, // x=amplitude, y=frequency, z=phase, w=center_x
    p1: vec4<f32>, // x=center_y
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let amp = clamp(u.p0.x, 0.0, 0.1);
    let freq = clamp(u.p0.y, 1.0, 60.0);
    let phase = u.p0.z;
    let center = vec2<f32>(u.p0.w, u.p1.x);
    let d = in.uv - center;
    let dist = length(d);
    let dir = select(vec2<f32>(0.0, 0.0), d / dist, dist > 1e-5);
    let disp = sin(dist * freq * 6.2831853 - phase) * amp;
    let suv = clamp(in.uv + dir * disp, vec2<f32>(0.0), vec2<f32>(1.0));
    let sampled = textureSampleLevel(src_tex, lin_sampler, suv, 0.0);
    return mix(orig, sampled, clamp(u.control.x, 0.0, 1.0));
}
