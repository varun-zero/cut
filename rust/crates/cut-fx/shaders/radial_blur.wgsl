// Radial spin blur around a configurable normalized center in linear light.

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
    p0: vec4<f32>, // x=strength (deg), y=center_x, z=center_y
    p1: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let strength = clamp(u.p0.x, 0.0, 45.0) * 0.01745329252;
    if (strength <= 1e-4) {
        return orig;
    }
    let center = vec2<f32>(u.p0.y, u.p0.z);
    let rel = in.uv - center;

    var acc = vec4<f32>(0.0);
    let samples = 11;
    for (var i: i32 = 0; i < 11; i = i + 1) {
        let t = (f32(i) - 5.0) / 5.0;
        let a = t * strength;
        let ca = cos(a);
        let sa = sin(a);
        let rot = vec2<f32>(rel.x * ca - rel.y * sa, rel.x * sa + rel.y * ca);
        let suv = clamp(center + rot, vec2<f32>(0.0), vec2<f32>(1.0));
        acc = acc + textureSampleLevel(src_tex, lin_sampler, suv, 0.0);
    }
    let blurred = acc / f32(samples);
    return mix(orig, blurred, clamp(u.control.x, 0.0, 1.0));
}
