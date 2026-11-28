// Procedural optical lens flare with core glow, anamorphic streak, and ghost rings.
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
    p0: vec4<f32>, // x=pos_x, y=pos_y, z=intensity, w=streak
    p1: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let c = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let src_p = vec2<f32>(clamp(u.p0.x, 0.0, 1.0), clamp(u.p0.y, 0.0, 1.0));
    let intensity = clamp(u.p0.z, 0.0, 2.0);
    let streak_amp = clamp(u.p0.w, 0.0, 2.0);
    let d = in.uv - src_p;
    let dist = length(d);
    let core = exp(-dist * 10.0) * 0.9;
    let streak = exp(-abs(d.y) * 42.0) * exp(-abs(d.x) * 3.5) * 0.55 * streak_amp;
    let ghost_p = vec2<f32>(1.0, 1.0) - src_p;
    let gd = length(in.uv - ghost_p);
    let ghost = exp(-abs(gd - 0.11) * 32.0) * 0.4;
    let flare = (vec3<f32>(1.0, 0.92, 0.78) * core + vec3<f32>(0.5, 0.75, 1.0) * streak + vec3<f32>(0.9, 0.55, 0.3) * ghost) * intensity;
    let rgb = clamp(c.rgb + flare, vec3<f32>(0.0), vec3<f32>(1.0));
    return mix(orig, vec4<f32>(rgb, c.a), clamp(u.control.x, 0.0, 1.0));
}
