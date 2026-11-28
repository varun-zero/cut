use crate::lut::CubeLut;
use cut_core::{
    ColorCurves, ColorGradeSpec, ColorWheels, HslQualifier, InputColorSpace, Point2D, ToneMapping,
};

// --- Transfer Functions (Exact Forward & Inverse) ---

/// IEC 61966-2-1 sRGB EOTF (encoded -> linear).
pub fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// IEC 61966-2-1 sRGB inverse EOTF (linear -> encoded).
pub fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// ITU-R BT.709 inverse OETF (encoded -> linear).
pub fn rec709_to_linear(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v < 0.081 {
        v / 4.5
    } else {
        ((v + 0.099) / 1.099).powf(1.0 / 0.45)
    }
}

/// ITU-R BT.709 OETF (linear -> encoded).
pub fn linear_to_rec709(l: f32) -> f32 {
    let l = l.clamp(0.0, 1.0);
    if l < 0.018 {
        4.5 * l
    } else {
        1.099 * l.powf(0.45) - 0.099
    }
}

/// ITU-R BT.2020 (12-bit precision constants) inverse OETF (encoded -> linear).
pub fn rec2020_to_linear(v: f32) -> f32 {
    const ALPHA: f32 = 1.099_296_8;
    const BETA: f32 = 0.018_053_968;
    let v = v.clamp(0.0, 1.0);
    if v < 4.5 * BETA {
        v / 4.5
    } else {
        ((v + (ALPHA - 1.0)) / ALPHA).powf(1.0 / 0.45)
    }
}

/// ITU-R BT.2020 OETF (linear -> encoded).
pub fn linear_to_rec2020(l: f32) -> f32 {
    const ALPHA: f32 = 1.099_296_8;
    const BETA: f32 = 0.018_053_968;
    let l = l.clamp(0.0, 1.0);
    if l < BETA {
        4.5 * l
    } else {
        ALPHA * l.powf(0.45) - (ALPHA - 1.0)
    }
}

/// ARIB STD-B67 / ITU-R BT.2100 HLG inverse OETF (encoded [0, 1] -> scene linear [0, 1]).
pub fn hlg_to_linear(e: f32) -> f32 {
    const A: f32 = 0.178_832_77;
    const B: f32 = 0.284_668_92;
    const C: f32 = 0.559_910_7;
    let e = e.clamp(0.0, 1.0);
    if e <= 0.5 {
        (e * e) / 3.0
    } else {
        (((e - C) / A).exp() + B) / 12.0
    }
}

/// ARIB STD-B67 / ITU-R BT.2100 HLG OETF (scene linear [0, 1] -> encoded [0, 1]).
pub fn linear_to_hlg(l: f32) -> f32 {
    const A: f32 = 0.178_832_77;
    const B: f32 = 0.284_668_92;
    const C: f32 = 0.559_910_7;
    let l = l.clamp(0.0, 1.0);
    if l <= 1.0 / 12.0 {
        (3.0 * l).sqrt()
    } else {
        A * (12.0 * l - B).ln() + C
    }
}

/// SMPTE ST 2084 / BT.2100 PQ EOTF (encoded [0, 1] -> normalized linear [0, 1], where 1.0 = 10,000 nits).
pub fn pq_to_linear(v: f32) -> f32 {
    const M1: f64 = 2610.0 / 16384.0;
    const M2: f64 = 2523.0 / 4096.0 * 128.0;
    const C1: f64 = 3424.0 / 4096.0;
    const C2: f64 = 2413.0 / 4096.0 * 32.0;
    const C3: f64 = 2392.0 / 4096.0 * 32.0;
    let vp = (v.clamp(0.0, 1.0) as f64).powf(1.0 / M2);
    let num = (vp - C1).max(0.0);
    let den = (C2 - C3 * vp).max(1e-12);
    (num / den).powf(1.0 / M1) as f32
}

/// SMPTE ST 2084 / BT.2100 PQ inverse EOTF (normalized linear [0, 1] -> encoded [0, 1]).
pub fn linear_to_pq(l: f32) -> f32 {
    const M1: f64 = 2610.0 / 16384.0;
    const M2: f64 = 2523.0 / 4096.0 * 128.0;
    const C1: f64 = 3424.0 / 4096.0;
    const C2: f64 = 2413.0 / 4096.0 * 32.0;
    const C3: f64 = 2392.0 / 4096.0 * 32.0;
    let lm = (l.clamp(0.0, 1.0) as f64).powf(M1);
    ((C1 + C2 * lm) / (1.0 + C3 * lm)).powf(M2) as f32
}

/// Sony S-Log3 decode (normalized [0, 1] -> scene linear reflection).
pub fn slog3_to_linear(v: f32) -> f32 {
    let v = f64::from(v);
    let cut = 171.210_294_692_9 / 1023.0;
    let res = if v >= cut {
        10.0_f64.powf((v * 1023.0 - 420.0) / 261.5) * (0.18 + 0.01) - 0.01
    } else {
        (v * 1023.0 - 95.0) * 0.011_250_00 / (171.210_294_692_9 - 95.0)
    };
    res as f32
}

/// Sony S-Log3 encode (scene linear reflection -> normalized [0, 1]).
pub fn linear_to_slog3(l: f32) -> f32 {
    let l = f64::from(l);
    let res = if l >= 0.011_250_00 {
        (420.0 + ((l + 0.01) / (0.18 + 0.01)).log10() * 261.5) / 1023.0
    } else {
        (l * (171.210_294_692_9 - 95.0) / 0.011_250_00 + 95.0) / 1023.0
    };
    res as f32
}

/// Panasonic V-Log decode (normalized [0, 1] -> scene linear reflection).
pub fn vlog_to_linear(v: f32) -> f32 {
    const CUT2: f64 = 0.181;
    const B: f64 = 0.008_73;
    const C: f64 = 0.241_514;
    const D: f64 = 0.598_206;
    let v = f64::from(v);
    let res = if v < CUT2 {
        (v - 0.125) / 5.6
    } else {
        10.0_f64.powf((v - D) / C) - B
    };
    res as f32
}

/// Panasonic V-Log encode (scene linear reflection -> normalized [0, 1]).
pub fn linear_to_vlog(l: f32) -> f32 {
    const CUT1: f64 = 0.01;
    const B: f64 = 0.008_73;
    const C: f64 = 0.241_514;
    const D: f64 = 0.598_206;
    let l = f64::from(l);
    let res = if l < CUT1 {
        5.6 * l + 0.125
    } else {
        C * (l + B).log10() + D
    };
    res as f32
}

/// ARRI LogC3 (EI 800) decode (normalized [0, 1] -> scene linear).
pub fn logc3_to_linear(v: f32) -> f32 {
    const CUT: f64 = 0.010_591;
    const A: f64 = 5.555_556;
    const B: f64 = 0.052_272;
    const C: f64 = 0.247_190;
    const D: f64 = 0.385_537;
    const E: f64 = 5.367_655;
    const F: f64 = 0.092_809;
    let v = f64::from(v);
    let cut_enc = E * CUT + F;
    let res = if v > cut_enc {
        (10.0_f64.powf((v - D) / C) - B) / A
    } else {
        (v - F) / E
    };
    res as f32
}

/// ARRI LogC3 (EI 800) encode (scene linear -> normalized [0, 1]).
pub fn linear_to_logc3(l: f32) -> f32 {
    const CUT: f64 = 0.010_591;
    const A: f64 = 5.555_556;
    const B: f64 = 0.052_272;
    const C: f64 = 0.247_190;
    const D: f64 = 0.385_537;
    const E: f64 = 5.367_655;
    const F: f64 = 0.092_809;
    let l = f64::from(l);
    let res = if l > CUT {
        C * (A * l + B).log10() + D
    } else {
        E * l + F
    };
    res as f32
}

/// Canon Log (C-Log) decode (normalized [0, 1] -> scene linear).
pub fn clog_to_linear(v: f32) -> f32 {
    let v = f64::from(v);
    let res = if v < 0.073_059_7 {
        -(10.0_f64.powf((0.073_059_7 - v) / 0.529_136) - 1.0) / 10.1596
    } else {
        (10.0_f64.powf((v - 0.073_059_7) / 0.529_136) - 1.0) / 10.1596
    };
    res as f32
}

/// Canon Log (C-Log) encode (scene linear -> normalized [0, 1]).
pub fn linear_to_clog(l: f32) -> f32 {
    let l = f64::from(l);
    let res = if l < 0.0 {
        -0.529_136 * (-10.1596 * l + 1.0).log10() + 0.073_059_7
    } else {
        0.529_136 * (10.1596 * l + 1.0).log10() + 0.073_059_7
    };
    res as f32
}

// --- Gamut Matrices (into/out of linear Rec.709 / sRGB D65 working space) ---

fn mat3_mul(m: [[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Linear Rec.2020 (D65) -> Linear Rec.709 (D65).
const REC2020_TO_REC709: [[f32; 3]; 3] = [
    [1.660_491, -0.587_641_1, -0.072_849_86],
    [-0.124_550_48, 1.132_899_9, -0.008_349_42],
    [-0.018_150_76, -0.100_578_9, 1.118_729_7],
];

/// Linear Rec.709 (D65) -> Linear Rec.2020 (D65).
const REC709_TO_REC2020: [[f32; 3]; 3] = [
    [0.627_403_9, 0.329_283_03, 0.043_313_07],
    [0.069_097_29, 0.919_540_4, 0.011_362_32],
    [0.016_391_44, 0.088_013_31, 0.895_595_25],
];

/// Linear Display P3 (D65) -> Linear Rec.709 (D65).
const P3_TO_REC709: [[f32; 3]; 3] = [
    [1.224_940_2, -0.224_940_18, 0.0],
    [-0.042_056_95, 1.042_057, 0.0],
    [-0.019_637_55, -0.078_636_04, 1.098_273_6],
];

/// Linear Rec.709 (D65) -> Linear Display P3 (D65).
const REC709_TO_P3: [[f32; 3]; 3] = [
    [0.822_461_96, 0.177_538_04, 0.0],
    [0.033_194_2, 0.966_805_8, 0.0],
    [0.017_082_63, 0.072_397_44, 0.910_519_9],
];

/// Transforms an encoded RGB triplet in `space` into the linear Rec.709 working space.
pub fn input_to_working_linear(space: InputColorSpace, rgb: [f32; 3]) -> [f32; 3] {
    match space {
        InputColorSpace::Srgb => [
            srgb_to_linear(rgb[0]),
            srgb_to_linear(rgb[1]),
            srgb_to_linear(rgb[2]),
        ],
        InputColorSpace::Rec709 => [
            rec709_to_linear(rgb[0]),
            rec709_to_linear(rgb[1]),
            rec709_to_linear(rgb[2]),
        ],
        InputColorSpace::Rec2020 => {
            let lin = [
                rec2020_to_linear(rgb[0]),
                rec2020_to_linear(rgb[1]),
                rec2020_to_linear(rgb[2]),
            ];
            mat3_mul(REC2020_TO_REC709, lin)
        }
        InputColorSpace::DisplayP3 => {
            let lin = [
                srgb_to_linear(rgb[0]),
                srgb_to_linear(rgb[1]),
                srgb_to_linear(rgb[2]),
            ];
            mat3_mul(P3_TO_REC709, lin)
        }
        InputColorSpace::Hlg => [
            hlg_to_linear(rgb[0]),
            hlg_to_linear(rgb[1]),
            hlg_to_linear(rgb[2]),
        ],
        InputColorSpace::Pq => [
            pq_to_linear(rgb[0]),
            pq_to_linear(rgb[1]),
            pq_to_linear(rgb[2]),
        ],
        InputColorSpace::SLog3 => [
            slog3_to_linear(rgb[0]),
            slog3_to_linear(rgb[1]),
            slog3_to_linear(rgb[2]),
        ],
        InputColorSpace::VLog => [
            vlog_to_linear(rgb[0]),
            vlog_to_linear(rgb[1]),
            vlog_to_linear(rgb[2]),
        ],
        InputColorSpace::LogC3 => [
            logc3_to_linear(rgb[0]),
            logc3_to_linear(rgb[1]),
            logc3_to_linear(rgb[2]),
        ],
        InputColorSpace::CLog => [
            clog_to_linear(rgb[0]),
            clog_to_linear(rgb[1]),
            clog_to_linear(rgb[2]),
        ],
    }
}

/// Transforms a linear Rec.709 working-space RGB triplet back into encoded `space`.
pub fn working_linear_to_space(space: InputColorSpace, rgb: [f32; 3]) -> [f32; 3] {
    match space {
        InputColorSpace::Srgb => [
            linear_to_srgb(rgb[0]),
            linear_to_srgb(rgb[1]),
            linear_to_srgb(rgb[2]),
        ],
        InputColorSpace::Rec709 => [
            linear_to_rec709(rgb[0]),
            linear_to_rec709(rgb[1]),
            linear_to_rec709(rgb[2]),
        ],
        InputColorSpace::Rec2020 => {
            let gamut = mat3_mul(REC709_TO_REC2020, rgb);
            [
                linear_to_rec2020(gamut[0]),
                linear_to_rec2020(gamut[1]),
                linear_to_rec2020(gamut[2]),
            ]
        }
        InputColorSpace::DisplayP3 => {
            let gamut = mat3_mul(REC709_TO_P3, rgb);
            [
                linear_to_srgb(gamut[0]),
                linear_to_srgb(gamut[1]),
                linear_to_srgb(gamut[2]),
            ]
        }
        InputColorSpace::Hlg => [
            linear_to_hlg(rgb[0]),
            linear_to_hlg(rgb[1]),
            linear_to_hlg(rgb[2]),
        ],
        InputColorSpace::Pq => [
            linear_to_pq(rgb[0]),
            linear_to_pq(rgb[1]),
            linear_to_pq(rgb[2]),
        ],
        InputColorSpace::SLog3 => [
            linear_to_slog3(rgb[0]),
            linear_to_slog3(rgb[1]),
            linear_to_slog3(rgb[2]),
        ],
        InputColorSpace::VLog => [
            linear_to_vlog(rgb[0]),
            linear_to_vlog(rgb[1]),
            linear_to_vlog(rgb[2]),
        ],
        InputColorSpace::LogC3 => [
            linear_to_logc3(rgb[0]),
            linear_to_logc3(rgb[1]),
            linear_to_logc3(rgb[2]),
        ],
        InputColorSpace::CLog => [
            linear_to_clog(rgb[0]),
            linear_to_clog(rgb[1]),
            linear_to_clog(rgb[2]),
        ],
    }
}

// --- Tone Mapping Operators ---

fn hable_partial(x: f32) -> f32 {
    const A: f32 = 0.15;
    const B: f32 = 0.50;
    const C: f32 = 0.10;
    const D: f32 = 0.20;
    const E: f32 = 0.02;
    const F: f32 = 0.30;
    ((x * (A * x + C * B) + D * E) / (x * (A * x + B) + D * F)) - E / F
}

/// Applies the selected output tone-mapping operator in linear light.
pub fn apply_tone_mapping(mode: ToneMapping, rgb: [f32; 3]) -> [f32; 3] {
    match mode {
        ToneMapping::None => [
            rgb[0].clamp(0.0, 1.0),
            rgb[1].clamp(0.0, 1.0),
            rgb[2].clamp(0.0, 1.0),
        ],
        ToneMapping::Reinhard => [
            (rgb[0].max(0.0) / (1.0 + rgb[0].max(0.0))).clamp(0.0, 1.0),
            (rgb[1].max(0.0) / (1.0 + rgb[1].max(0.0))).clamp(0.0, 1.0),
            (rgb[2].max(0.0) / (1.0 + rgb[2].max(0.0))).clamp(0.0, 1.0),
        ],
        ToneMapping::AcesFit => {
            // Krzysztof Narkowicz ACES Filmic fitted curve.
            let aces = |x: f32| -> f32 {
                let x = x.max(0.0);
                ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
            };
            [aces(rgb[0]), aces(rgb[1]), aces(rgb[2])]
        }
        ToneMapping::Hable => {
            let white_scale = 1.0 / hable_partial(11.2);
            let hable =
                |x: f32| -> f32 { (hable_partial(x.max(0.0) * 2.0) * white_scale).clamp(0.0, 1.0) };
            [hable(rgb[0]), hable(rgb[1]), hable(rgb[2])]
        }
    }
}

// --- Primary Wheels, Curves, HSL Secondary Qualifier ---

/// Evaluates Lift / Gamma / Gain / Offset primary wheels in linear light.
pub fn apply_color_wheels(rgb: [f32; 3], wheels: &ColorWheels) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for i in 0..3 {
        let lift = wheels.lift[i] as f32;
        let gamma = (wheels.gamma[i] as f32).max(1e-4);
        let gain = wheels.gain[i] as f32;
        let offset = wheels.offset[i] as f32;

        // Standard ASC-CDL / Resolve-style Lift-Gain-Offset-Gamma chain.
        let lifted = rgb[i] + lift * (1.0 - rgb[i]);
        let gained = lifted * gain + offset;
        out[i] = gained.max(0.0).powf(1.0 / gamma);
    }
    out
}

/// Evaluates a piecewise-linear curve given sorted control points `[(x, y)]`.
/// Empty curve returns `default_val` (identity `x` for RGB/Luma, `1.0` for Hue-vs-Sat, `0.0` for Hue-vs-Hue).
pub fn eval_curve_points(points: &[Point2D], x: f32, default_val: f32) -> f32 {
    if points.is_empty() {
        return default_val;
    }
    let mut sorted: Vec<(f32, f32)> = points.iter().map(|p| (p.x as f32, p.y as f32)).collect();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));

    if x <= sorted[0].0 {
        return sorted[0].1;
    }
    if x >= sorted[sorted.len() - 1].0 {
        return sorted[sorted.len() - 1].1;
    }
    for w in sorted.windows(2) {
        if x >= w[0].0 && x <= w[1].0 {
            let span = (w[1].0 - w[0].0).max(1e-6);
            let t = (x - w[0].0) / span;
            return w[0].1 + (w[1].1 - w[0].1) * t;
        }
    }
    default_val
}

pub fn rgb_to_hsl(rgb: [f32; 3]) -> [f32; 3] {
    let r = rgb[0].clamp(0.0, 1.0);
    let g = rgb[1].clamp(0.0, 1.0);
    let b = rgb[2].clamp(0.0, 1.0);
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let l = 0.5 * (max_c + min_c);
    let d = max_c - min_c;
    if d <= 1e-6 {
        return [0.0, 0.0, l];
    }
    let s = if l > 0.5 {
        d / (2.0 - max_c - min_c).max(1e-6)
    } else {
        d / (max_c + min_c).max(1e-6)
    };
    let mut h = if (max_c - r).abs() <= 1e-6 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max_c - g).abs() <= 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h /= 6.0;
    [h.rem_euclid(1.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0)]
}

pub fn hsl_to_rgb(hsl: [f32; 3]) -> [f32; 3] {
    let h = hsl[0].rem_euclid(1.0);
    let s = hsl[1].clamp(0.0, 1.0);
    let l = hsl[2].clamp(0.0, 1.0);
    if s <= 1e-6 {
        return [l, l, l];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| -> f32 {
        t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [hue2rgb(h + 1.0 / 3.0), hue2rgb(h), hue2rgb(h - 1.0 / 3.0)]
}

/// Applies RGB, individual R/G/B, Luma, Hue-vs-Sat, and Hue-vs-Hue grading curves.
pub fn apply_color_curves(rgb: [f32; 3], curves: &ColorCurves) -> [f32; 3] {
    let mut c = [
        eval_curve_points(&curves.rgb, rgb[0].clamp(0.0, 1.0), rgb[0]),
        eval_curve_points(&curves.rgb, rgb[1].clamp(0.0, 1.0), rgb[1]),
        eval_curve_points(&curves.rgb, rgb[2].clamp(0.0, 1.0), rgb[2]),
    ];
    c[0] = eval_curve_points(&curves.red, c[0].clamp(0.0, 1.0), c[0]);
    c[1] = eval_curve_points(&curves.green, c[1].clamp(0.0, 1.0), c[1]);
    c[2] = eval_curve_points(&curves.blue, c[2].clamp(0.0, 1.0), c[2]);

    if !curves.luma.is_empty() {
        let luma = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).clamp(0.0, 1.0);
        let target_luma = eval_curve_points(&curves.luma, luma, luma);
        let delta = target_luma - luma;
        c[0] = (c[0] + delta).max(0.0);
        c[1] = (c[1] + delta).max(0.0);
        c[2] = (c[2] + delta).max(0.0);
    }

    if !curves.hue_vs_sat.is_empty() || !curves.hue_vs_hue.is_empty() {
        let mut hsl = rgb_to_hsl(c);
        if !curves.hue_vs_sat.is_empty() {
            let sat_mult = eval_curve_points(&curves.hue_vs_sat, hsl[0], 1.0);
            hsl[1] = (hsl[1] * sat_mult).clamp(0.0, 1.0);
        }
        if !curves.hue_vs_hue.is_empty() {
            let hue_delta = eval_curve_points(&curves.hue_vs_hue, hsl[0], 0.0);
            hsl[0] = (hsl[0] + hue_delta).rem_euclid(1.0);
        }
        c = hsl_to_rgb(hsl);
    }

    c
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Applies an HSL secondary qualifier key mask and isolated color adjustment.
pub fn apply_hsl_qualifier(rgb: [f32; 3], q: &HslQualifier) -> [f32; 3] {
    if !q.enabled {
        return rgb;
    }
    let hsl = rgb_to_hsl(rgb);
    let hue_deg = hsl[0] * 360.0;
    let center = (q.hue_center as f32).rem_euclid(360.0);
    let mut dist = (hue_deg - center).abs();
    if dist > 180.0 {
        dist = 360.0 - dist;
    }

    let soft_h = (q.softness as f32 * 60.0).max(1e-3);
    let hw = (q.hue_width as f32).max(1e-3);
    let h_mask = 1.0 - smoothstep(hw, hw + soft_h, dist);

    let soft = (q.softness as f32).max(1e-4);
    let s_lo = smoothstep(q.sat_min as f32 - soft, q.sat_min as f32 + soft, hsl[1]);
    let s_hi = 1.0 - smoothstep(q.sat_max as f32 - soft, q.sat_max as f32 + soft, hsl[1]);
    let l_lo = smoothstep(q.luma_min as f32 - soft, q.luma_min as f32 + soft, hsl[2]);
    let l_hi = 1.0 - smoothstep(q.luma_max as f32 - soft, q.luma_max as f32 + soft, hsl[2]);

    let matte = (h_mask * s_lo * s_hi * l_lo * l_hi).clamp(0.0, 1.0);
    if matte <= 1e-6 {
        return rgb;
    }

    let shifted_hsl = [
        (hsl[0] + (q.hue_shift as f32) / 360.0).rem_euclid(1.0),
        (hsl[1] * q.sat_scale as f32).clamp(0.0, 1.0),
        (hsl[2] + q.luma_offset as f32).clamp(0.0, 1.0),
    ];
    let adjusted = hsl_to_rgb(shifted_hsl);
    [
        rgb[0] * (1.0 - matte) + adjusted[0] * matte,
        rgb[1] * (1.0 - matte) + adjusted[1] * matte,
        rgb[2] * (1.0 - matte) + adjusted[2] * matte,
    ]
}

/// Evaluates the full color grade pipeline on an encoded sRGB input RGB pixel `[0, 1]`:
/// Note: Because the compositor stores source layers in linear Rec.709 already for `Srgb`,
/// this helper accepts a **working linear** RGB pixel (converting back to encoded first only
/// when `input_space != Srgb` so non-sRGB camera logs/HDR inputs decode cleanly).
pub fn evaluate_color_grade_working_linear(
    working_linear_rgb: [f32; 3],
    spec: &ColorGradeSpec,
    parsed_lut: Option<&CubeLut>,
) -> [f32; 3] {
    let mut rgb = if spec.input_space == InputColorSpace::Srgb {
        working_linear_rgb
    } else {
        // Recover raw encoded signal values before applying the specified input color space EOTF/log curve.
        let encoded = [
            linear_to_srgb(working_linear_rgb[0]),
            linear_to_srgb(working_linear_rgb[1]),
            linear_to_srgb(working_linear_rgb[2]),
        ];
        input_to_working_linear(spec.input_space, encoded)
    };

    rgb = apply_color_wheels(rgb, &spec.wheels);
    rgb = apply_color_curves(rgb, &spec.curves);
    if let Some(ref q) = spec.qualifier {
        rgb = apply_hsl_qualifier(rgb, q);
    }
    if let Some(lut) = parsed_lut {
        rgb = lut.sample(rgb);
    }
    apply_tone_mapping(spec.tone_mapping, rgb)
}

/// Bakes a complete `ColorGradeSpec` (including input transform, wheels, curves, HSL qualifier,
/// optional `.cube` LUT, and output tone mapping) into a 3D LUT of `size x size x size`
/// indexed in working linear Rec.709 `[0, 1]^3`, ready for single-pass GPU tetrahedral upload.
pub fn bake_color_grade_lut3d(spec: &ColorGradeSpec, size: usize) -> CubeLut {
    let n = size.max(2);
    let parsed_lut = spec
        .lut_cube
        .as_deref()
        .and_then(|txt| CubeLut::parse(txt).ok());
    let mut data = Vec::with_capacity(n * n * n);
    let denom = (n - 1) as f32;
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                let lin = [r as f32 / denom, g as f32 / denom, b as f32 / denom];
                data.push(evaluate_color_grade_working_linear(
                    lin,
                    spec,
                    parsed_lut.as_ref(),
                ));
            }
        }
    }
    CubeLut {
        title: Some("Baked Color Grade".into()),
        domain_min: [0.0, 0.0, 0.0],
        domain_max: [1.0, 1.0, 1.0],
        kind: crate::lut::CubeLutKind::Lut3D { size: n },
        data,
    }
}

/// Gray-world automatic white balance estimator returning linear gain corrections in `ColorWheels`.
pub fn auto_white_balance(rgba: &[u8]) -> ColorWheels {
    let mut sum = [0.0f64; 3];
    let mut count = 0.0f64;
    for px in rgba.as_chunks::<4>().0 {
        if px[3] == 0 {
            continue;
        }
        sum[0] += f64::from(srgb_to_linear(f32::from(px[0]) / 255.0));
        sum[1] += f64::from(srgb_to_linear(f32::from(px[1]) / 255.0));
        sum[2] += f64::from(srgb_to_linear(f32::from(px[2]) / 255.0));
        count += 1.0;
    }
    if count < 1.0 {
        return ColorWheels::default();
    }
    let mean = [sum[0] / count, sum[1] / count, sum[2] / count];
    let gray = (mean[0] + mean[1] + mean[2]) / 3.0;
    let gain = [
        if mean[0] > 1e-4 {
            (gray / mean[0]).clamp(0.25, 4.0)
        } else {
            1.0
        },
        if mean[1] > 1e-4 {
            (gray / mean[1]).clamp(0.25, 4.0)
        } else {
            1.0
        },
        if mean[2] > 1e-4 {
            (gray / mean[2]).clamp(0.25, 4.0)
        } else {
            1.0
        },
    ];
    ColorWheels {
        gain,
        ..ColorWheels::default()
    }
}

/// Matches the linear per-channel mean and standard deviation of `src_rgba` (Clip A)
/// to `ref_rgba` (Clip B), returning `ColorWheels` (`gain` + `offset`).
pub fn color_match(src_rgba: &[u8], ref_rgba: &[u8]) -> ColorWheels {
    let stats = |rgba: &[u8]| -> ([f64; 3], [f64; 3]) {
        let mut sum = [0.0f64; 3];
        let mut sum2 = [0.0f64; 3];
        let mut count = 0.0f64;
        for px in rgba.as_chunks::<4>().0 {
            if px[3] == 0 {
                continue;
            }
            for ch in 0..3 {
                let v = f64::from(srgb_to_linear(f32::from(px[ch]) / 255.0));
                sum[ch] += v;
                sum2[ch] += v * v;
            }
            count += 1.0;
        }
        if count < 1.0 {
            return ([0.5; 3], [0.2; 3]);
        }
        let mut mean = [0.0f64; 3];
        let mut std = [0.0f64; 3];
        for ch in 0..3 {
            mean[ch] = sum[ch] / count;
            let var = (sum2[ch] / count - mean[ch] * mean[ch]).max(0.0);
            std[ch] = var.sqrt();
        }
        (mean, std)
    };

    let (src_mean, src_std) = stats(src_rgba);
    let (ref_mean, ref_std) = stats(ref_rgba);

    let mut gain = [1.0f64; 3];
    let mut offset = [0.0f64; 3];
    for ch in 0..3 {
        let g = if src_std[ch] > 1e-4 {
            (ref_std[ch] / src_std[ch]).clamp(0.2, 5.0)
        } else {
            1.0
        };
        gain[ch] = g;
        offset[ch] = (ref_mean[ch] - src_mean[ch] * g).clamp(-1.0, 1.0);
    }

    ColorWheels {
        gain,
        offset,
        ..ColorWheels::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_roundtrip_scalar(
        name: &str,
        encode: fn(f32) -> f32,
        decode: fn(f32) -> f32,
        samples: &[f32],
        tol: f32,
    ) {
        for &lin in samples {
            let enc = encode(lin);
            let back = decode(enc);
            assert!(
                (back - lin).abs() < tol,
                "{name} round-trip failed for {lin}: encoded={enc}, back={back}"
            );
        }
    }

    #[test]
    fn transfer_srgb_known_values_and_roundtrip() {
        assert!((linear_to_srgb(0.0) - 0.0).abs() < 1e-6);
        assert!((linear_to_srgb(1.0) - 1.0).abs() < 1e-6);
        assert!((linear_to_srgb(0.5) - 0.735_356_9).abs() < 1e-4);
        assert!((srgb_to_linear(0.735_356_9) - 0.5).abs() < 1e-4);
        assert_roundtrip_scalar(
            "sRGB",
            linear_to_srgb,
            srgb_to_linear,
            &[0.0, 0.002, 0.05, 0.18, 0.5, 0.9, 1.0],
            1e-5,
        );
    }

    #[test]
    fn transfer_rec709_known_values_and_roundtrip() {
        assert!((linear_to_rec709(0.0) - 0.0).abs() < 1e-6);
        assert!((linear_to_rec709(0.01) - 0.045).abs() < 1e-5);
        assert!((linear_to_rec709(0.18) - 0.409_007_7).abs() < 1e-4);
        assert!((rec709_to_linear(0.409_007_7) - 0.18).abs() < 1e-4);
        assert_roundtrip_scalar(
            "Rec.709",
            linear_to_rec709,
            rec709_to_linear,
            &[0.0, 0.01, 0.05, 0.18, 0.5, 0.9, 1.0],
            1e-5,
        );
    }

    #[test]
    fn transfer_rec2020_known_values_gamut_and_roundtrip() {
        assert!((linear_to_rec2020(0.0) - 0.0).abs() < 1e-6);
        assert!((linear_to_rec2020(0.18) - 0.408_848_1).abs() < 1e-4);
        assert!((rec2020_to_linear(0.408_848_1) - 0.18).abs() < 1e-4);
        assert_roundtrip_scalar(
            "Rec.2020",
            linear_to_rec2020,
            rec2020_to_linear,
            &[0.0, 0.01, 0.18, 0.5, 1.0],
            1e-5,
        );
        // White point preserved across Rec.2020 <-> Rec.709 gamut matrix
        let enc = working_linear_to_space(InputColorSpace::Rec2020, [0.5, 0.25, 0.7]);
        let back = input_to_working_linear(InputColorSpace::Rec2020, enc);
        for ch in 0..3 {
            assert!((back[ch] - [0.5, 0.25, 0.7][ch]).abs() < 1e-3);
        }
    }

    #[test]
    fn transfer_display_p3_known_values_gamut_and_roundtrip() {
        // Pure Rec.709 red [1, 0, 0] sits inside P3 with ~0.8225 R, ~0.0332 G, ~0.0171 B linear
        let enc_red = working_linear_to_space(InputColorSpace::DisplayP3, [1.0, 0.0, 0.0]);
        assert!((srgb_to_linear(enc_red[0]) - 0.822_462).abs() < 1e-3);
        let back_red = input_to_working_linear(InputColorSpace::DisplayP3, enc_red);
        assert!((back_red[0] - 1.0).abs() < 1e-3);
        assert!(back_red[1].abs() < 1e-3 && back_red[2].abs() < 1e-3);

        for lin in [[0.18, 0.18, 0.18], [0.5, 0.25, 0.7], [0.85, 0.6, 0.15]] {
            let enc = working_linear_to_space(InputColorSpace::DisplayP3, lin);
            let back = input_to_working_linear(InputColorSpace::DisplayP3, enc);
            for ch in 0..3 {
                assert!((back[ch] - lin[ch]).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn transfer_hlg_known_values_and_roundtrip() {
        // ARIB STD-B67: 1/12 scene linear -> 0.5 encoded; 1.0 -> 1.0
        assert!((linear_to_hlg(1.0 / 12.0) - 0.5).abs() < 1e-4);
        assert!((hlg_to_linear(0.5) - (1.0 / 12.0)).abs() < 1e-4);
        assert!((linear_to_hlg(1.0) - 1.0).abs() < 1e-3);
        assert_roundtrip_scalar(
            "HLG",
            linear_to_hlg,
            hlg_to_linear,
            &[0.0, 0.04, 1.0 / 12.0, 0.25, 0.6, 1.0],
            1e-4,
        );
    }

    #[test]
    fn transfer_pq_known_values_and_roundtrip() {
        // SMPTE ST 2084: 100 nits (0.01 of 10,000 nits) -> ~0.5080784
        assert!((linear_to_pq(0.01) - 0.508_078_4).abs() < 1e-4);
        assert!((pq_to_linear(0.508_078_4) - 0.01).abs() < 1e-4);
        assert!((linear_to_pq(1.0) - 1.0).abs() < 1e-5);
        assert_roundtrip_scalar(
            "PQ",
            linear_to_pq,
            pq_to_linear,
            &[0.0, 0.001, 0.01, 0.1, 0.5, 1.0],
            1e-4,
        );
    }

    #[test]
    fn transfer_slog3_known_values_and_roundtrip() {
        // Sony S-Log3 spec: 18% gray -> 420 / 1023
        assert!((linear_to_slog3(0.18) - 420.0 / 1023.0).abs() < 1e-4);
        assert!((slog3_to_linear(420.0 / 1023.0) - 0.18).abs() < 1e-4);
        assert_roundtrip_scalar(
            "S-Log3",
            linear_to_slog3,
            slog3_to_linear,
            &[0.0, 0.005, 0.02, 0.18, 0.5, 0.9],
            1e-4,
        );
    }

    #[test]
    fn transfer_vlog_known_values_and_roundtrip() {
        // Panasonic V-Log spec: 18% gray -> ~0.423311
        assert!((linear_to_vlog(0.18) - 0.423_311).abs() < 1e-4);
        assert!((vlog_to_linear(0.423_311) - 0.18).abs() < 1e-4);
        assert_roundtrip_scalar(
            "V-Log",
            linear_to_vlog,
            vlog_to_linear,
            &[0.0, 0.005, 0.05, 0.18, 0.5, 0.9],
            1e-4,
        );
    }

    #[test]
    fn transfer_logc3_known_values_and_roundtrip() {
        // ARRI LogC3 (EI 800): 18% gray -> ~0.391007
        assert!((linear_to_logc3(0.18) - 0.391_007).abs() < 1e-4);
        assert!((logc3_to_linear(0.391_007) - 0.18).abs() < 1e-4);
        assert_roundtrip_scalar(
            "LogC3",
            linear_to_logc3,
            logc3_to_linear,
            &[0.0, 0.005, 0.05, 0.18, 0.5, 0.9],
            1e-4,
        );
    }

    #[test]
    fn transfer_clog_known_values_and_roundtrip() {
        // Canon C-Log: 0.0 linear -> 0.0730597
        assert!((linear_to_clog(0.0) - 0.073_059_7).abs() < 1e-4);
        assert!((clog_to_linear(0.073_059_7) - 0.0).abs() < 1e-4);
        assert_roundtrip_scalar(
            "C-Log",
            linear_to_clog,
            clog_to_linear,
            &[0.0, 0.05, 0.18, 0.5, 0.9],
            1e-4,
        );
    }

    #[test]
    fn tone_mapping_reinhard_aces_and_hable_compress_hdr_monotonically() {
        // Reinhard exact known value: 1.0 / (1.0 + 1.0) == 0.5
        let r = apply_tone_mapping(ToneMapping::Reinhard, [0.0, 1.0, 3.0]);
        assert!((r[0] - 0.0).abs() < 1e-6);
        assert!((r[1] - 0.5).abs() < 1e-6);
        assert!((r[2] - 0.75).abs() < 1e-6);

        for tm in [
            ToneMapping::Reinhard,
            ToneMapping::AcesFit,
            ToneMapping::Hable,
        ] {
            let mapped = apply_tone_mapping(tm, [0.18, 1.0, 4.0]);
            assert!(mapped[0] > 0.0 && mapped[0] < mapped[1] && mapped[1] < mapped[2]);
            assert!(mapped[2] <= 1.0);
        }
    }

    #[test]
    fn auto_white_balance_neutralizes_tinted_synthetic_frame() {
        let mut warm = Vec::with_capacity(64 * 64 * 4);
        for i in 0..(64 * 64) {
            let d = (i % 16) as u8;
            warm.extend_from_slice(&[210 + d, 150 + d, 85 + d, 255]);
        }
        let awb = auto_white_balance(&warm);
        assert!(awb.gain[0] < 1.0 && awb.gain[2] > 1.0);

        // Apply returned wheels to every pixel in linear space and verify channel means converge to neutral!
        let mut sum = [0.0f64; 3];
        let n = (warm.len() / 4) as f64;
        for px in warm.as_chunks::<4>().0 {
            let lin = [
                srgb_to_linear(f32::from(px[0]) / 255.0),
                srgb_to_linear(f32::from(px[1]) / 255.0),
                srgb_to_linear(f32::from(px[2]) / 255.0),
            ];
            let bal = apply_color_wheels(lin, &awb);
            sum[0] += f64::from(bal[0]);
            sum[1] += f64::from(bal[1]);
            sum[2] += f64::from(bal[2]);
        }
        let mean = [sum[0] / n, sum[1] / n, sum[2] / n];
        assert!(
            (mean[0] - mean[1]).abs() < 0.01 && (mean[1] - mean[2]).abs() < 0.01,
            "AWB output channel means should converge to neutral, got {mean:?}"
        );
    }

    #[test]
    fn color_match_moves_target_mean_toward_reference_within_tolerance() {
        let mut frame_a = Vec::with_capacity(32 * 32 * 4);
        let mut frame_b = Vec::with_capacity(32 * 32 * 4);
        for i in 0..(32 * 32) {
            let v = (i % 64) as u8;
            frame_a.extend_from_slice(&[55 + v / 2, 50 + v / 2, 45 + v / 2, 255]);
            frame_b.extend_from_slice(&[145 + v, 130 + v, 115 + v, 255]);
        }
        let wheels = color_match(&frame_a, &frame_b);

        let mean_linear = |rgba: &[u8], w: Option<&ColorWheels>| -> [f64; 3] {
            let mut sum = [0.0f64; 3];
            let n = (rgba.len() / 4) as f64;
            for px in rgba.as_chunks::<4>().0 {
                let mut lin = [
                    srgb_to_linear(f32::from(px[0]) / 255.0),
                    srgb_to_linear(f32::from(px[1]) / 255.0),
                    srgb_to_linear(f32::from(px[2]) / 255.0),
                ];
                if let Some(wh) = w {
                    lin = apply_color_wheels(lin, wh);
                }
                sum[0] += f64::from(lin[0]);
                sum[1] += f64::from(lin[1]);
                sum[2] += f64::from(lin[2]);
            }
            [sum[0] / n, sum[1] / n, sum[2] / n]
        };

        let mean_a_before = mean_linear(&frame_a, None);
        let mean_a_after = mean_linear(&frame_a, Some(&wheels));
        let mean_b = mean_linear(&frame_b, None);

        for ch in 0..3 {
            let err_before = (mean_a_before[ch] - mean_b[ch]).abs();
            let err_after = (mean_a_after[ch] - mean_b[ch]).abs();
            assert!(
                err_after < 0.02 && err_after < err_before * 0.1,
                "ch={ch} color_match did not converge: before={err_before:.4} after={err_after:.4}"
            );
        }
    }
}
