// Edge-preserving 3x3 bilateral denoise filter.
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
    p0: vec4<f32>, // x=strength, y=sigma_color
    p1: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let center = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let strength = clamp(u.p0.x, 0.0, 1.0);
    let sigma_c = max(u.p0.y, 0.02);
    let inv_2sc2 = 1.0 / (2.0 * sigma_c * sigma_c);
    let tx = 1.0 / max(u.frame_info.x, 1.0);
    let ty = 1.0 / max(u.frame_info.y, 1.0);
    var acc = vec3<f32>(0.0);
    var wsum: f32 = 0.0;
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let suv = clamp(in.uv + vec2<f32>(f32(dx) * tx, f32(dy) * ty), vec2<f32>(0.0), vec2<f32>(1.0));
            let s = textureSampleLevel(src_tex, lin_sampler, suv, 0.0).rgb;
            let dc = s - center.rgb;
            let w_col = exp(-dot(dc, dc) * inv_2sc2);
            let w_sp = exp(-f32(dx * dx + dy * dy) * 0.5);
            let wt = w_col * w_sp;
            acc = acc + s * wt;
            wsum = wsum + wt;
        }
    }
    let denoised = mix(center.rgb, acc / max(wsum, 1e-5), strength);
    return mix(orig, vec4<f32>(denoised, center.a), clamp(u.control.x, 0.0, 1.0));
}
