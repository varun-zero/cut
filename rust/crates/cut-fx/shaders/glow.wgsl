// Linear-light Bloom / Glow (3-pass: pass 0 = bright threshold + H blur, pass 1 = V blur + additive composite).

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
    p0: vec4<f32>,      // x=threshold, y=intensity, z=radius
    p1: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

fn bright_extract(c: vec3<f32>, threshold: f32) -> vec3<f32> {
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let factor = max(luma - threshold, 0.0) / max(luma, 1e-4);
    return c * factor;
}

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let threshold = clamp(u.p0.x, 0.0, 1.0);
    let intensity = clamp(u.p0.y, 0.0, 4.0);
    let radius = clamp(u.p0.z, 1.0, 24.0);
    let texel = vec2<f32>(1.0 / max(u.frame_info.x, 1.0), 1.0 / max(u.frame_info.y, 1.0));
    let sigma = max(radius * 0.5, 0.5);
    let inv_two_sigma2 = 1.0 / (2.0 * sigma * sigma);
    let taps = i32(clamp(ceil(radius), 1.0, 12.0));

    if (u.frame_info.w < 0.5) {
        // Pass 0: threshold + horizontal Gaussian blur
        var acc = vec3<f32>(0.0);
        var wsum = 0.0;
        for (var i: i32 = -12; i <= 12; i = i + 1) {
            if (i >= -taps && i <= taps) {
                let fi = f32(i);
                let w = exp(-(fi * fi) * inv_two_sigma2);
                let suv = clamp(in.uv + vec2<f32>(texel.x * fi, 0.0), vec2<f32>(0.0), vec2<f32>(1.0));
                let s = textureSampleLevel(src_tex, lin_sampler, suv, 0.0).rgb;
                acc = acc + bright_extract(s, threshold) * w;
                wsum = wsum + w;
            }
        }
        return vec4<f32>(acc / max(wsum, 1e-6), orig.a);
    } else {
        // Pass 1: vertical Gaussian blur + additive bloom onto original
        var acc = vec3<f32>(0.0);
        var wsum = 0.0;
        for (var i: i32 = -12; i <= 12; i = i + 1) {
            if (i >= -taps && i <= taps) {
                let fi = f32(i);
                let w = exp(-(fi * fi) * inv_two_sigma2);
                let suv = clamp(in.uv + vec2<f32>(0.0, texel.y * fi), vec2<f32>(0.0), vec2<f32>(1.0));
                let s = textureSampleLevel(src_tex, lin_sampler, suv, 0.0).rgb;
                acc = acc + s * w;
                wsum = wsum + w;
            }
        }
        let bloom = acc / max(wsum, 1e-6);
        let combined = clamp(orig.rgb + bloom * intensity, vec3<f32>(0.0), vec3<f32>(1.0));
        let out_col = vec4<f32>(combined, orig.a);
        return mix(orig, out_col, clamp(u.control.x, 0.0, 1.0));
    }
}
