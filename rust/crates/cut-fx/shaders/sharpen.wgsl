// Unsharp-mask sharpen in linear light.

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
    p0: vec4<f32>, // x=amount, y=radius
    p1: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let dims = max(u.frame_info.xy, vec2<f32>(1.0, 1.0));
    let uv = (floor(in.pos.xy) + vec2<f32>(0.5, 0.5)) / dims;
    let orig = textureSampleLevel(orig_tex, lin_sampler, uv, 0.0);
    let amount = clamp(u.p0.x, 0.0, 4.0);
    let radius = clamp(u.p0.y, 0.5, 4.0);
    let texel = vec2<f32>(radius / dims.x, radius / dims.y);

    let c = textureSampleLevel(src_tex, lin_sampler, uv, 0.0);
    let n = textureSampleLevel(src_tex, lin_sampler, clamp(uv + vec2<f32>(0.0, -texel.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s = textureSampleLevel(src_tex, lin_sampler, clamp(uv + vec2<f32>(0.0, texel.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let w = textureSampleLevel(src_tex, lin_sampler, clamp(uv + vec2<f32>(-texel.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let e = textureSampleLevel(src_tex, lin_sampler, clamp(uv + vec2<f32>(texel.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);

    let avg = (n + s + w + e) * 0.25;
    let sharp_rgb = clamp(c.rgb + (c.rgb - avg.rgb) * amount, vec3<f32>(0.0), vec3<f32>(1.0));
    let out_col = vec4<f32>(sharp_rgb, c.a);
    return mix(orig, out_col, clamp(u.control.x, 0.0, 1.0));
}
