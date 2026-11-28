// Deflicker luminance stabilization against target exposure and local neighborhood.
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
    p0: vec4<f32>, // x=strength, y=target_luma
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
    let strength = clamp(u.p0.x, 0.0, 1.0);
    let target_luma = clamp(u.p0.y, 0.05, 0.95);
    let n = textureSampleLevel(src_tex, lin_sampler, clamp(in.uv + vec2<f32>(0.0, -0.02), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    let s = textureSampleLevel(src_tex, lin_sampler, clamp(in.uv + vec2<f32>(0.0,  0.02), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    let local_avg = (c.rgb + n + s) / 3.0;
    let luma = max(dot(local_avg, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.02);
    let gain = clamp(mix(1.0, target_luma / luma, strength * 0.35), 0.6, 1.6);
    let stabilized = clamp(c.rgb * gain, vec3<f32>(0.0), vec3<f32>(1.0));
    return mix(orig, vec4<f32>(stabilized, c.a), clamp(u.control.x, 0.0, 1.0));
}
