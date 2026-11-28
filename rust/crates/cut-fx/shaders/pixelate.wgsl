// Mosaic pixelation effect in linear light.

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
    p0: vec4<f32>, // x=pixel_size
    p1: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let block = clamp(u.p0.x, 1.0, 64.0);
    let res = vec2<f32>(max(u.frame_info.x, 1.0), max(u.frame_info.y, 1.0));
    let cell = (floor(in.uv * res / block) + vec2<f32>(0.5, 0.5)) * block / res;
    let sampled = textureSampleLevel(src_tex, lin_sampler, clamp(cell, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    return mix(orig, sampled, clamp(u.control.x, 0.0, 1.0));
}
