// Circular dilated alpha outline stroke effect.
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
    p0: vec4<f32>, // x=width_px, y=r, z=g, w=b
    p1: vec4<f32>, // x=opacity
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let fg = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let wf = max(u.frame_info.x, 1.0);
    let hf = max(u.frame_info.y, 1.0);
    let radius = clamp(u.p0.x, 1.0, 16.0);
    var max_a = fg.a;
    for (var i: i32 = 0; i < 12; i = i + 1) {
        let ang = f32(i) * 0.52359877;
        let suv = in.uv + vec2<f32>(cos(ang) * radius / wf, sin(ang) * radius / hf);
        if (suv.x >= 0.0 && suv.x <= 1.0 && suv.y >= 0.0 && suv.y <= 1.0) {
            max_a = max(max_a, textureSampleLevel(src_tex, lin_sampler, suv, 0.0).a);
        }
    }
    let st_a = max_a * clamp(u.p1.x, 0.0, 1.0);
    let st_rgb = vec3<f32>(clamp(u.p0.y, 0.0, 1.0), clamp(u.p0.z, 0.0, 1.0), clamp(u.p0.w, 0.0, 1.0));
    let out_a = fg.a + st_a * (1.0 - fg.a);
    let out_rgb = select(vec3<f32>(0.0), (fg.rgb * fg.a + st_rgb * st_a * (1.0 - fg.a)) / max(out_a, 1e-5), out_a > 1e-5);
    return mix(orig, vec4<f32>(out_rgb, out_a), clamp(u.control.x, 0.0, 1.0));
}
