// Separable 2-pass Gaussian blur (pass 0 = horizontal, pass 1 = vertical) in linear light.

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
    frame_info: vec4<f32>,    // x=width, y=height, z=frame_index, w=pass_index
    control: vec4<f32>, // x=mix, y=0, z=0, w=0
    p0: vec4<f32>,      // x=radius
    p1: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let radius = clamp(u.p0.x, 0.0, 32.0);
    if (radius <= 0.01) {
        return orig;
    }
    let texel = vec2<f32>(1.0 / max(u.frame_info.x, 1.0), 1.0 / max(u.frame_info.y, 1.0));
    let dir = select(vec2<f32>(texel.x, 0.0), vec2<f32>(0.0, texel.y), u.frame_info.w >= 0.5);
    let sigma = max(radius * 0.5, 0.5);
    let inv_two_sigma2 = 1.0 / (2.0 * sigma * sigma);

    var acc = vec4<f32>(0.0);
    var weight_sum = 0.0;
    let taps = i32(clamp(ceil(radius), 1.0, 16.0));
    for (var i: i32 = -16; i <= 16; i = i + 1) {
        if (i >= -taps && i <= taps) {
            let fi = f32(i);
            let w = exp(-(fi * fi) * inv_two_sigma2);
            let suv = clamp(in.uv + dir * fi, vec2<f32>(0.0), vec2<f32>(1.0));
            acc = acc + textureSampleLevel(src_tex, lin_sampler, suv, 0.0) * w;
            weight_sum = weight_sum + w;
        }
    }
    let blurred = acc / max(weight_sum, 1e-6);
    if (u.frame_info.w >= 0.5) {
        return mix(orig, blurred, clamp(u.control.x, 0.0, 1.0));
    }
    return blurred;
}
