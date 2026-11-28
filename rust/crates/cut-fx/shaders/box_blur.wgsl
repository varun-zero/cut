// Separable 2-pass Box blur in linear light.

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
    control: vec4<f32>, // x=mix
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
    let taps = i32(clamp(round(u.p0.x), 0.0, 12.0));
    if (taps <= 0) {
        return orig;
    }
    let texel = vec2<f32>(1.0 / max(u.frame_info.x, 1.0), 1.0 / max(u.frame_info.y, 1.0));
    let dir = select(vec2<f32>(texel.x, 0.0), vec2<f32>(0.0, texel.y), u.frame_info.w >= 0.5);

    var acc = vec4<f32>(0.0);
    var count = 0.0;
    for (var i: i32 = -12; i <= 12; i = i + 1) {
        if (i >= -taps && i <= taps) {
            let suv = clamp(in.uv + dir * f32(i), vec2<f32>(0.0), vec2<f32>(1.0));
            acc = acc + textureSampleLevel(src_tex, lin_sampler, suv, 0.0);
            count = count + 1.0;
        }
    }
    let blurred = acc / max(count, 1.0);
    if (u.frame_info.w >= 0.5) {
        return mix(orig, blurred, clamp(u.control.x, 0.0, 1.0));
    }
    return blurred;
}
