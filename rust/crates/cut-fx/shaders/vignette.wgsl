// Smooth radial vignette in linear light.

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

struct EffectUniforms {
    frame_info: vec4<f32>,
    control: vec4<f32>,
    p0: vec4<f32>, // x=strength, y=radius, z=softness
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
    let radius = clamp(u.p0.y, 0.05, 1.2);
    let softness = clamp(u.p0.z, 0.05, 1.0);

    let d = distance(in.uv, vec2<f32>(0.5, 0.5)) * 1.41421356;
    let t = clamp((d - radius) / max(softness, 1e-4), 0.0, 1.0);
    let smooth_t = t * t * (3.0 - 2.0 * t);
    let atten = 1.0 - smooth_t * strength;
    let out_col = vec4<f32>(c.rgb * atten, c.a);
    return mix(orig, out_col, clamp(u.control.x, 0.0, 1.0));
}
