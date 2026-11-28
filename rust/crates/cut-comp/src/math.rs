use crate::error::CompError;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI};

/// Extrapolation strategy outside `[input_range[0], input_range[last]]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExtrapolateMode {
    #[default]
    Extend,
    Clamp,
    Identity,
}

/// Clean-room implementation of standard animation easing functions.
#[derive(Debug, Clone, PartialEq)]
pub enum Easing {
    Linear,
    Quad,
    Cubic,
    Quart,
    Quint,
    Sin,
    Exp,
    Circ,
    Back(f64),
    Elastic(f64),
    Bounce,
    Bezier(f64, f64, f64, f64),
    In(Box<Easing>),
    Out(Box<Easing>),
    InOut(Box<Easing>),
}

impl Easing {
    pub fn linear() -> Self {
        Self::Linear
    }

    pub fn quad() -> Self {
        Self::Quad
    }

    pub fn cubic() -> Self {
        Self::Cubic
    }

    pub fn quart() -> Self {
        Self::Quart
    }

    pub fn quint() -> Self {
        Self::Quint
    }

    pub fn sin() -> Self {
        Self::Sin
    }

    pub fn exp() -> Self {
        Self::Exp
    }

    pub fn circ() -> Self {
        Self::Circ
    }

    pub fn back(s: f64) -> Self {
        Self::Back(s)
    }

    pub fn elastic(bounciness: f64) -> Self {
        Self::Elastic(bounciness)
    }

    pub fn bounce() -> Self {
        Self::Bounce
    }

    pub fn bezier(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self::Bezier(x1, y1, x2, y2)
    }

    pub fn ease_in(inner: Self) -> Self {
        Self::In(Box::new(inner))
    }

    pub fn ease_out(inner: Self) -> Self {
        Self::Out(Box::new(inner))
    }

    pub fn ease_in_out(inner: Self) -> Self {
        Self::InOut(Box::new(inner))
    }

    /// Evaluates the easing curve for `t` (typically in `[0.0, 1.0]`).
    pub fn evaluate(&self, t: f64) -> f64 {
        match self {
            Self::Linear => t,
            Self::Quad => t * t,
            Self::Cubic => t * t * t,
            Self::Quart => t * t * t * t,
            Self::Quint => t * t * t * t * t,
            Self::Sin => 1.0 - (t * FRAC_PI_2).cos(),
            Self::Exp => {
                if t <= 0.0 {
                    0.0
                } else {
                    2.0_f64.powf(10.0 * (t - 1.0))
                }
            }
            Self::Circ => 1.0 - (1.0 - t.clamp(-1.0, 1.0).powi(2)).max(0.0).sqrt(),
            Self::Back(s) => {
                let s = *s;
                t * t * ((s + 1.0) * t - s)
            }
            Self::Elastic(bounciness) => {
                if t <= 0.0 {
                    return 0.0;
                }
                if t >= 1.0 {
                    return 1.0;
                }
                let p = (*bounciness).max(0.05) * PI;
                1.0 - (t * FRAC_PI_2).cos().powi(3) * (t * p).cos()
            }
            Self::Bounce => bounce_out(t),
            Self::Bezier(x1, y1, x2, y2) => eval_cubic_bezier(*x1, *y1, *x2, *y2, t),
            Self::In(inner) => inner.evaluate(t),
            Self::Out(inner) => 1.0 - inner.evaluate(1.0 - t),
            Self::InOut(inner) => {
                if t < 0.5 {
                    inner.evaluate(t * 2.0) * 0.5
                } else {
                    1.0 - inner.evaluate((1.0 - t) * 2.0) * 0.5
                }
            }
        }
    }
}

fn bounce_out(t: f64) -> f64 {
    if t < 1.0 / 2.75 {
        7.5625 * t * t
    } else if t < 2.0 / 2.75 {
        let u = t - 1.5 / 2.75;
        7.5625 * u * u + 0.75
    } else if t < 2.5 / 2.75 {
        let u = t - 2.25 / 2.75;
        7.5625 * u * u + 0.9375
    } else {
        let u = t - 2.625 / 2.75;
        7.5625 * u * u + 0.984375
    }
}

fn sample_bezier_axis(a1: f64, a2: f64, t: f64) -> f64 {
    let c = 3.0 * a1;
    let b = 3.0 * (a2 - a1) - c;
    let a = 1.0 - c - b;
    ((a * t + b) * t + c) * t
}

fn sample_bezier_slope(a1: f64, a2: f64, t: f64) -> f64 {
    let c = 3.0 * a1;
    let b = 3.0 * (a2 - a1) - c;
    let a = 1.0 - c - b;
    (3.0 * a * t + 2.0 * b) * t + c
}

fn eval_cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    if (x1 - y1).abs() < 1e-12 && (x2 - y2).abs() < 1e-12 {
        return x;
    }
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let mut t = x;
    for _ in 0..8 {
        let current_x = sample_bezier_axis(x1, x2, t) - x;
        if current_x.abs() < 1e-7 {
            break;
        }
        let slope = sample_bezier_slope(x1, x2, t);
        if slope.abs() < 1e-6 {
            break;
        }
        t = (t - current_x / slope).clamp(0.0, 1.0);
    }
    let err = (sample_bezier_axis(x1, x2, t) - x).abs();
    if err > 1e-6 {
        let mut lo = 0.0;
        let mut hi = 1.0;
        t = x;
        for _ in 0..24 {
            let cx = sample_bezier_axis(x1, x2, t);
            if (cx - x).abs() < 1e-7 {
                break;
            }
            if cx < x {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
    }
    sample_bezier_axis(y1, y2, t)
}

/// Piecewise numeric interpolation with independent left/right extrapolation and optional easing.
pub fn interpolate(
    input: f64,
    input_range: &[f64],
    output_range: &[f64],
    extrapolate_left: ExtrapolateMode,
    extrapolate_right: ExtrapolateMode,
    easing: Option<&Easing>,
) -> Result<f64, CompError> {
    if input_range.len() < 2 || input_range.len() != output_range.len() {
        return Err(CompError::InvalidMath(
            "inputRange and outputRange must have the same length (>= 2).".into(),
        ));
    }
    if !input.is_finite() {
        return Err(CompError::InvalidMath(
            "interpolate input must be finite.".into(),
        ));
    }
    for pair in input_range.windows(2) {
        if pair[1] < pair[0] {
            return Err(CompError::InvalidMath(
                "inputRange must be monotonically non-decreasing.".into(),
            ));
        }
    }

    let first_in = input_range[0];
    let last_in = input_range[input_range.len() - 1];
    if input < first_in {
        match extrapolate_left {
            ExtrapolateMode::Clamp => return Ok(output_range[0]),
            ExtrapolateMode::Identity => return Ok(input),
            ExtrapolateMode::Extend => {}
        }
    }
    if input > last_in {
        match extrapolate_right {
            ExtrapolateMode::Clamp => return Ok(output_range[output_range.len() - 1]),
            ExtrapolateMode::Identity => return Ok(input),
            ExtrapolateMode::Extend => {}
        }
    }

    let mut seg = 0usize;
    for (i, &edge) in input_range[..input_range.len() - 1]
        .iter()
        .enumerate()
        .skip(1)
    {
        if input >= edge {
            seg = i;
        }
    }

    let in_min = input_range[seg];
    let in_max = input_range[seg + 1];
    let out_min = output_range[seg];
    let out_max = output_range[seg + 1];

    if (in_max - in_min).abs() < 1e-12 {
        return Ok(if input <= in_min { out_min } else { out_max });
    }

    let mut progress = (input - in_min) / (in_max - in_min);
    if let Some(curve) = easing {
        if (0.0..=1.0).contains(&progress) {
            progress = curve.evaluate(progress);
        }
    }
    Ok(out_min + progress * (out_max - out_min))
}

/// Parses CSS hex (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`), `rgb()`, `rgba()`, `hsl()`, `hsla()`,
/// and standard CSS named colors into straight `[r, g, b, a]` in `0.0..=1.0`.
pub fn parse_css_color(raw: &str) -> Option<[f64; 4]> {
    let s = raw.trim().to_ascii_lowercase();
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    if let Some(inner) = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))
        .and_then(|v| v.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner
            .split([',', '/'])
            .flat_map(|seg| seg.split_whitespace())
            .filter(|seg| !seg.is_empty())
            .collect();
        if parts.len() == 3 || parts.len() == 4 {
            let r = parse_channel(parts[0])?;
            let g = parse_channel(parts[1])?;
            let b = parse_channel(parts[2])?;
            let a = if parts.len() == 4 {
                parse_alpha(parts[3])?
            } else {
                1.0
            };
            return Some([r, g, b, a]);
        }
    }
    if let Some(inner) = s
        .strip_prefix("hsla(")
        .or_else(|| s.strip_prefix("hsl("))
        .and_then(|v| v.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner
            .split([',', '/'])
            .flat_map(|seg| seg.split_whitespace())
            .filter(|seg| !seg.is_empty())
            .collect();
        if parts.len() == 3 || parts.len() == 4 {
            let h = parts[0].trim_end_matches("deg").parse::<f64>().ok()?;
            let sat = parts[1].strip_suffix('%')?.parse::<f64>().ok()? / 100.0;
            let light = parts[2].strip_suffix('%')?.parse::<f64>().ok()? / 100.0;
            let a = if parts.len() == 4 {
                parse_alpha(parts[3])?
            } else {
                1.0
            };
            let (r, g, b) = hsl_to_rgb(h, sat.clamp(0.0, 1.0), light.clamp(0.0, 1.0));
            return Some([r, g, b, a]);
        }
    }
    match s.as_str() {
        "transparent" => Some([0.0, 0.0, 0.0, 0.0]),
        "black" => Some([0.0, 0.0, 0.0, 1.0]),
        "white" => Some([1.0, 1.0, 1.0, 1.0]),
        "red" => Some([1.0, 0.0, 0.0, 1.0]),
        "green" => Some([0.0, 128.0 / 255.0, 0.0, 1.0]),
        "lime" => Some([0.0, 1.0, 0.0, 1.0]),
        "blue" => Some([0.0, 0.0, 1.0, 1.0]),
        "yellow" => Some([1.0, 1.0, 0.0, 1.0]),
        "cyan" | "aqua" => Some([0.0, 1.0, 1.0, 1.0]),
        "magenta" | "fuchsia" => Some([1.0, 0.0, 1.0, 1.0]),
        "orange" => Some([1.0, 165.0 / 255.0, 0.0, 1.0]),
        "purple" => Some([128.0 / 255.0, 0.0, 128.0 / 255.0, 1.0]),
        "gray" | "grey" => Some([128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0]),
        "silver" => Some([192.0 / 255.0, 192.0 / 255.0, 192.0 / 255.0, 1.0]),
        "navy" => Some([0.0, 0.0, 128.0 / 255.0, 1.0]),
        "teal" => Some([0.0, 128.0 / 255.0, 128.0 / 255.0, 1.0]),
        _ => None,
    }
}

fn parse_hex_color(hex: &str) -> Option<[f64; 4]> {
    let bytes = hex.as_bytes();
    match bytes.len() {
        3 | 4 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            let a = if bytes.len() == 4 {
                u8::from_str_radix(&hex[3..4], 16).ok()? * 17
            } else {
                255
            };
            Some([
                f64::from(r) / 255.0,
                f64::from(g) / 255.0,
                f64::from(b) / 255.0,
                f64::from(a) / 255.0,
            ])
        }
        6 | 8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = if bytes.len() == 8 {
                u8::from_str_radix(&hex[6..8], 16).ok()?
            } else {
                255
            };
            Some([
                f64::from(r) / 255.0,
                f64::from(g) / 255.0,
                f64::from(b) / 255.0,
                f64::from(a) / 255.0,
            ])
        }
        _ => None,
    }
}

fn parse_channel(s: &str) -> Option<f64> {
    if let Some(pct) = s.strip_suffix('%') {
        Some((pct.parse::<f64>().ok()? / 100.0).clamp(0.0, 1.0))
    } else {
        Some((s.parse::<f64>().ok()? / 255.0).clamp(0.0, 1.0))
    }
}

fn parse_alpha(s: &str) -> Option<f64> {
    if let Some(pct) = s.strip_suffix('%') {
        Some((pct.parse::<f64>().ok()? / 100.0).clamp(0.0, 1.0))
    } else {
        Some(s.parse::<f64>().ok()?.clamp(0.0, 1.0))
    }
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (f64, f64, f64) {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    (r1 + m, g1 + m, b1 + m)
}

/// Formats `[r, g, b, a]` (0..1) into deterministic `rgba(r, g, b, a)` CSS syntax.
pub fn format_rgba_css(rgba: [f64; 4]) -> String {
    let r = (rgba[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgba[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgba[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (rgba[3].clamp(0.0, 1.0) * 10000.0).round() / 10000.0;
    format!("rgba({r}, {g}, {b}, {a})")
}

/// Interpolates CSS colors across `input_range` (clamped at endpoints).
pub fn interpolate_colors(
    input: f64,
    input_range: &[f64],
    output_colors: &[String],
) -> Result<String, CompError> {
    if input_range.len() < 2 || input_range.len() != output_colors.len() {
        return Err(CompError::InvalidMath(
            "interpolateColors requires matching inputRange and outputRange lengths (>= 2).".into(),
        ));
    }
    let mut parsed = Vec::with_capacity(output_colors.len());
    for c in output_colors {
        let rgba = parse_css_color(c)
            .ok_or_else(|| CompError::InvalidMath(format!("Unsupported CSS color '{c}'.")))?;
        parsed.push(rgba);
    }

    let r_vals: Vec<f64> = parsed.iter().map(|c| c[0]).collect();
    let g_vals: Vec<f64> = parsed.iter().map(|c| c[1]).collect();
    let b_vals: Vec<f64> = parsed.iter().map(|c| c[2]).collect();
    let a_vals: Vec<f64> = parsed.iter().map(|c| c[3]).collect();

    let r = interpolate(
        input,
        input_range,
        &r_vals,
        ExtrapolateMode::Clamp,
        ExtrapolateMode::Clamp,
        None,
    )?;
    let g = interpolate(
        input,
        input_range,
        &g_vals,
        ExtrapolateMode::Clamp,
        ExtrapolateMode::Clamp,
        None,
    )?;
    let b = interpolate(
        input,
        input_range,
        &b_vals,
        ExtrapolateMode::Clamp,
        ExtrapolateMode::Clamp,
        None,
    )?;
    let a = interpolate(
        input,
        input_range,
        &a_vals,
        ExtrapolateMode::Clamp,
        ExtrapolateMode::Clamp,
        None,
    )?;

    Ok(format_rgba_css([r, g, b, a]))
}

/// Damped spring oscillator parameters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringConfig {
    pub mass: f64,
    pub damping: f64,
    pub stiffness: f64,
    pub overshoot_clamping: bool,
}

impl Default for SpringConfig {
    fn default() -> Self {
        Self {
            mass: 1.0,
            damping: 10.0,
            stiffness: 100.0,
            overshoot_clamping: false,
        }
    }
}

/// Evaluates analytical damped harmonic spring response from `0.0` toward `1.0` at time `t` seconds.
fn eval_spring_at_seconds(t: f64, cfg: SpringConfig) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    let m = cfg.mass.max(1e-6);
    let c = cfg.damping.max(0.0);
    let k = cfg.stiffness.max(1e-6);

    let omega0 = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());

    let value = if zeta < 1.0 - 1e-6 {
        // Underdamped
        let omega_d = omega0 * (1.0 - zeta * zeta).sqrt();
        let envelope = (-zeta * omega0 * t).exp();
        1.0 - envelope * ((omega_d * t).cos() + (zeta * omega0 / omega_d) * (omega_d * t).sin())
    } else if (zeta - 1.0).abs() <= 1e-6 {
        // Critically damped
        1.0 - (-omega0 * t).exp() * (1.0 + omega0 * t)
    } else {
        // Overdamped
        let s = (zeta * zeta - 1.0).sqrt();
        let r1 = -omega0 * (zeta - s);
        let r2 = -omega0 * (zeta + s);
        let c1 = r2 / (r2 - r1);
        let c2 = -r1 / (r2 - r1);
        1.0 - (c1 * (r1 * t).exp() + c2 * (r2 * t).exp())
    };

    if cfg.overshoot_clamping {
        value.clamp(0.0, 1.0)
    } else {
        value
    }
}

/// Computes deterministic spring progress (from `0.0` to `1.0`) at `frame` with `fps`, optional
/// `duration_in_frames` stretch, and `delay` frames.
pub fn spring(
    frame: f64,
    fps: f64,
    config: SpringConfig,
    duration_in_frames: Option<f64>,
    delay: f64,
) -> f64 {
    let fps = fps.max(1.0);
    let effective_frame = frame - delay;
    if effective_frame <= 0.0 {
        return 0.0;
    }
    if let Some(dur) = duration_in_frames {
        if dur <= 0.0 {
            return 1.0;
        }
        let natural_frames = measure_spring(fps, config, 0.005).max(1) as f64;
        let scaled_frame = (effective_frame / dur) * natural_frames;
        let raw = eval_spring_at_seconds(scaled_frame / fps, config);
        let end_val = eval_spring_at_seconds(natural_frames / fps, config);
        let normalized = if end_val.abs() > 1e-6 {
            raw / end_val
        } else {
            raw
        };
        if effective_frame >= dur {
            return 1.0;
        }
        return if config.overshoot_clamping {
            normalized.clamp(0.0, 1.0)
        } else {
            normalized
        };
    }
    eval_spring_at_seconds(effective_frame / fps, config)
}

/// Measures the number of frames required for `spring` to settle within `threshold` of `1.0`.
pub fn measure_spring(fps: f64, config: SpringConfig, threshold: f64) -> u64 {
    let fps = fps.max(1.0);
    let threshold = threshold.clamp(1e-5, 0.5);
    let max_frames = (fps * 30.0).ceil() as u64;
    let mut consecutive_settled = 0u32;
    let required_consecutive = 3u32;

    for f in 1..=max_frames {
        let val = eval_spring_at_seconds(f as f64 / fps, config);
        if (1.0 - val).abs() <= threshold {
            consecutive_settled += 1;
            if consecutive_settled >= required_consecutive {
                return f.saturating_sub(u64::from(required_consecutive - 1));
            }
        } else {
            consecutive_settled = 0;
        }
    }
    max_frames
}

/// Deterministic seeded PRNG returning a float in `[0.0, 1.0)` for any string or numeric seed.
pub fn random(seed: &str) -> f64 {
    // FNV-1a 64-bit hash into SplitMix64 finalizer for strong avalanche across short seeds.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in seed.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut z = h.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    // Map top 53 bits cleanly into [0, 1).
    let mantissa = z >> 11;
    (mantissa as f64) / ((1u64 << 53) as f64)
}
