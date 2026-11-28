// Twirl vortex distortion around configurable center and radius.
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
    p0: vec4<f32>, // x=angle_deg, y=radius, z=center_x, w=center_y
    p1: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let ang_rad = u.p0.x * 3.14159265 / 180.0;
    let radius = clamp(u.p0.y, 0.05, 1.0);
    let center = vec2<f32>(u.p0.z, u.p0.w);
    let d = in.uv - center;
    let dist = length(d);
    var suv = in.uv;
    if (dist < radius) {
        let pct = (radius - dist) / radius;
        let theta = pct * pct * ang_rad;
        let c = cos(theta);
        let s = sin(theta);
        suv = center + vec2<f32>(d.x * c - d.y * s, d.x * s + d.y * c);
    }
    let sampled = textureSampleLevel(src_tex, lin_sampler, clamp(suv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    return mix(orig, sampled, clamp(u.control.x, 0.0, 1.0));
}
