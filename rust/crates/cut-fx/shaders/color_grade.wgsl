// Single-pass GPU 3D tetrahedral LUT color grading shader in linear Rec.709 FP16 working space.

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

struct LutUniforms {
    // x = lut_size (e.g. 33.0), y = mix (1.0), z = 0, w = 0
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: LutUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var lut_tex: texture_3d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

fn load_lut(r: i32, g: i32, b: i32) -> vec3<f32> {
    return textureLoad(lut_tex, vec3<i32>(r, g, b), 0).rgb;
}

fn sample_tetrahedral(rgb: vec3<f32>, size_f: f32) -> vec3<f32> {
    let max_idx = i32(size_f) - 1;
    let clamped = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * f32(max_idx);

    let r0 = min(i32(floor(clamped.r)), max_idx);
    let g0 = min(i32(floor(clamped.g)), max_idx);
    let b0 = min(i32(floor(clamped.b)), max_idx);
    let r1 = min(r0 + 1, max_idx);
    let g1 = min(g0 + 1, max_idx);
    let b1 = min(b0 + 1, max_idx);

    let dr = clamped.r - f32(r0);
    let dg = clamped.g - f32(g0);
    let db = clamped.b - f32(b0);

    let c000 = load_lut(r0, g0, b0);
    let c111 = load_lut(r1, g1, b1);

    if (dr >= dg) {
        if (dg >= db) {
            let ca = load_lut(r1, g0, b0);
            let cb = load_lut(r1, g1, b0);
            return c000 + (ca - c000) * dr + (cb - ca) * dg + (c111 - cb) * db;
        } else if (dr >= db) {
            let ca = load_lut(r1, g0, b0);
            let cb = load_lut(r1, g0, b1);
            return c000 + (ca - c000) * dr + (cb - ca) * db + (c111 - cb) * dg;
        } else {
            let ca = load_lut(r0, g0, b1);
            let cb = load_lut(r1, g0, b1);
            return c000 + (ca - c000) * db + (cb - ca) * dr + (c111 - cb) * dg;
        }
    } else if (db > dg) {
        let ca = load_lut(r0, g0, b1);
        let cb = load_lut(r0, g1, b1);
        return c000 + (ca - c000) * db + (cb - ca) * dg + (c111 - cb) * dr;
    } else if (db > dr) {
        let ca = load_lut(r0, g1, b0);
        let cb = load_lut(r0, g1, b1);
        return c000 + (ca - c000) * dg + (cb - ca) * db + (c111 - cb) * dr;
    } else {
        let ca = load_lut(r0, g1, b0);
        let cb = load_lut(r1, g1, b0);
        return c000 + (ca - c000) * dg + (cb - ca) * dr + (c111 - cb) * db;
    }
}

@fragment
fn fs_color_grade(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(src_tex, lin_sampler, in.uv, 0.0);
    let graded = sample_tetrahedral(c.rgb, u.params.x);
    let out_rgb = mix(c.rgb, graded, clamp(u.params.y, 0.0, 1.0));
    return vec4<f32>(out_rgb, c.a);
}
