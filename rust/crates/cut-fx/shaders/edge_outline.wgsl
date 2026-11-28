// Sobel edge detection and colored outline overlay.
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
    p0: vec4<f32>, // x=strength, y=threshold, z=blend_orig (0..1)
    p1: vec4<f32>, // x=r, y=g, z=b
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

fn luma_at(uv: vec2<f32>) -> f32 {
    let c = textureSampleLevel(src_tex, lin_sampler, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    return dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let c = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let tx = 1.0 / max(u.frame_info.x, 1.0);
    let ty = 1.0 / max(u.frame_info.y, 1.0);
    let tl = luma_at(in.uv + vec2<f32>(-tx, -ty));
    let t  = luma_at(in.uv + vec2<f32>(0.0, -ty));
    let tr = luma_at(in.uv + vec2<f32>( tx, -ty));
    let l  = luma_at(in.uv + vec2<f32>(-tx, 0.0));
    let r  = luma_at(in.uv + vec2<f32>( tx, 0.0));
    let bl = luma_at(in.uv + vec2<f32>(-tx,  ty));
    let b  = luma_at(in.uv + vec2<f32>(0.0,  ty));
    let br = luma_at(in.uv + vec2<f32>( tx,  ty));

    let gx = -tl - 2.0 * l - bl + tr + 2.0 * r + br;
    let gy = -tl - 2.0 * t - tr + bl + 2.0 * b + br;
    let mag = sqrt(gx * gx + gy * gy) * clamp(u.p0.x, 0.1, 8.0);
    let edge = clamp((mag - u.p0.y) / max(1.0 - u.p0.y, 0.05), 0.0, 1.0);
    let edge_col = vec3<f32>(clamp(u.p1.x, 0.0, 1.0), clamp(u.p1.y, 0.0, 1.0), clamp(u.p1.z, 0.0, 1.0));
    let base = mix(vec3<f32>(0.0), c.rgb, clamp(u.p0.z, 0.0, 1.0));
    let rgb = mix(base, edge_col, edge);
    return mix(orig, vec4<f32>(rgb, c.a), clamp(u.control.x, 0.0, 1.0));
}
