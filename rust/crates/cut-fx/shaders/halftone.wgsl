// Rotated-screen halftone dot pattern in linear light.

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
    p0: vec4<f32>, // x=dot_size, y=angle_deg, z=contrast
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
    let dot_size = clamp(u.p0.x, 2.0, 32.0);
    let rad = u.p0.y * 0.01745329252;
    let contrast = clamp(u.p0.z, 0.2, 4.0);

    let px = in.uv * vec2<f32>(max(u.frame_info.x, 1.0), max(u.frame_info.y, 1.0));
    let ca = cos(rad);
    let sa = sin(rad);
    let rot = vec2<f32>(px.x * ca - px.y * sa, px.x * sa + px.y * ca);
    let cell_uv = fract(rot / dot_size) - vec2<f32>(0.5, 0.5);
    let dist = length(cell_uv) * 1.41421356;

    let luma = dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let radius = clamp(sqrt(clamp(luma, 0.0, 1.0)) * contrast, 0.0, 1.0);
    let edge = 0.08;
    let mask = 1.0 - smoothstep(radius - edge, radius + edge, dist);

    let out_col = vec4<f32>(c.rgb * (0.15 + 0.85 * mask), c.a);
    return mix(orig, out_col, clamp(u.control.x, 0.0, 1.0));
}
