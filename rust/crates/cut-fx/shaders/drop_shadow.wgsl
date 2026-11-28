// Soft alpha-aware drop shadow effect.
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
    p0: vec4<f32>, // x=offset_x, y=offset_y, z=blur_px, w=opacity
    p1: vec4<f32>, // x=r, y=g, z=b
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
    let base_uv = in.uv - vec2<f32>(u.p0.x / wf, u.p0.y / hf);
    let blur = clamp(u.p0.z, 0.0, 12.0);
    var acc_a: f32 = 0.0;
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let suv = base_uv + vec2<f32>(f32(dx) * blur / wf, f32(dy) * blur / hf);
            if (suv.x >= 0.0 && suv.x <= 1.0 && suv.y >= 0.0 && suv.y <= 1.0) {
                acc_a = acc_a + textureSampleLevel(src_tex, lin_sampler, suv, 0.0).a;
            }
        }
    }
    let sh_a = (acc_a / 9.0) * clamp(u.p0.w, 0.0, 1.0);
    let sh_rgb = vec3<f32>(clamp(u.p1.x, 0.0, 1.0), clamp(u.p1.y, 0.0, 1.0), clamp(u.p1.z, 0.0, 1.0));
    let out_a = fg.a + sh_a * (1.0 - fg.a);
    let out_rgb = select(vec3<f32>(0.0), (fg.rgb * fg.a + sh_rgb * sh_a * (1.0 - fg.a)) / max(out_a, 1e-5), out_a > 1e-5);
    return mix(orig, vec4<f32>(out_rgb, out_a), clamp(u.control.x, 0.0, 1.0));
}
