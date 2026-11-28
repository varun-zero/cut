// Difference keyer computing RGB Euclidean distance against a clean-plate reference color.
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
    p0: vec4<f32>, // x=ref_r, y=ref_g, z=ref_b, w=threshold
    p1: vec4<f32>, // x=softness
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let c = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let ref_c = vec3<f32>(clamp(u.p0.x, 0.0, 1.0), clamp(u.p0.y, 0.0, 1.0), clamp(u.p0.z, 0.0, 1.0));
    let dist = length(c.rgb - ref_c);
    let thr = clamp(u.p0.w, 0.01, 1.5);
    let soft = max(u.p1.x, 0.01);
    let m = smoothstep(thr, thr + soft, dist);
    return mix(orig, vec4<f32>(c.rgb, c.a * m), clamp(u.control.x, 0.0, 1.0));
}
