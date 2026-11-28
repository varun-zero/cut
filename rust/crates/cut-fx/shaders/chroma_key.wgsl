// Chroma keyer with tolerance, softness, spill suppression, and matte choke.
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
    p0: vec4<f32>, // x=key_r, y=key_g, z=key_b, w=tolerance
    p1: vec4<f32>, // x=softness, y=spill_suppress, z=matte_choke
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

fn chroma_alpha(rgb: vec3<f32>, key: vec3<f32>, tol: f32, soft: f32) -> f32 {
    let cb = rgb.b - rgb.g;
    let cr = rgb.r - rgb.g;
    let kcb = key.b - key.g;
    let kcr = key.r - key.g;
    let dist = length(vec2<f32>(cb - kcb, cr - kcr));
    return smoothstep(tol, tol + max(soft, 0.01), dist);
}

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let c = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let key = vec3<f32>(clamp(u.p0.x, 0.0, 1.0), clamp(u.p0.y, 0.0, 1.0), clamp(u.p0.z, 0.0, 1.0));
    let tol = clamp(u.p0.w, 0.01, 1.5);
    let soft = clamp(u.p1.x, 0.01, 1.0);
    let spill = clamp(u.p1.y, 0.0, 1.0);
    let choke = clamp(u.p1.z, -1.0, 1.0);

    var a = chroma_alpha(c.rgb, key, tol, soft);
    if (abs(choke) > 0.01) {
        let tx = abs(choke) * 2.0 / max(u.frame_info.x, 1.0);
        let ty = abs(choke) * 2.0 / max(u.frame_info.y, 1.0);
        let n = chroma_alpha(textureSampleLevel(src_tex, lin_sampler, clamp(in.uv + vec2<f32>(0.0, -ty), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb, key, tol, soft);
        let s = chroma_alpha(textureSampleLevel(src_tex, lin_sampler, clamp(in.uv + vec2<f32>(0.0,  ty), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb, key, tol, soft);
        let l = chroma_alpha(textureSampleLevel(src_tex, lin_sampler, clamp(in.uv + vec2<f32>(-tx, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb, key, tol, soft);
        let r = chroma_alpha(textureSampleLevel(src_tex, lin_sampler, clamp(in.uv + vec2<f32>( tx, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb, key, tol, soft);
        if (choke > 0.0) {
            a = min(a, min(min(n, s), min(l, r)));
        } else {
            a = max(a, max(max(n, s), max(l, r)));
        }
    }

    var rgb = c.rgb;
    if (spill > 0.0) {
        let avg_rb = (rgb.r + rgb.b) * 0.5;
        if (key.g >= key.r && key.g >= key.b && rgb.g > avg_rb) {
            rgb.g = mix(rgb.g, avg_rb, spill);
        } else if (key.b >= key.r && key.b >= key.g && rgb.b > (rgb.r + rgb.g) * 0.5) {
            rgb.b = mix(rgb.b, (rgb.r + rgb.g) * 0.5, spill);
        }
    }
    return mix(orig, vec4<f32>(rgb, c.a * a), clamp(u.control.x, 0.0, 1.0));
}
