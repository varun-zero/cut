// Polar N-segment kaleidoscope mirror fold.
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
    p0: vec4<f32>, // x=segments (2..16), y=rotation_deg
    p1: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var orig_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_effect(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let segs = clamp(round(u.p0.x), 2.0, 16.0);
    let rot = u.p0.y * 3.14159265 / 180.0;
    let d = in.uv - vec2<f32>(0.5, 0.5);
    let r = length(d);
    let sector = 6.2831853 / segs;
    var a = atan2(d.y, d.x) + rot;
    a = a - floor(a / sector) * sector;
    if (a > sector * 0.5) { a = sector - a; }
    let suv = clamp(vec2<f32>(0.5, 0.5) + vec2<f32>(cos(a), sin(a)) * r, vec2<f32>(0.0), vec2<f32>(1.0));
    let sampled = textureSampleLevel(src_tex, lin_sampler, suv, 0.0);
    return mix(orig, sampled, clamp(u.control.x, 0.0, 1.0));
}
