use crate::error::StructuredError;
use crate::model::{Clip, ClipKind, EffectInstance, Point2D, Transform3D};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Supported keyframe interpolation modes for clip parameters, effect parameters, and time remap.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum InterpolationMode {
    #[default]
    Linear,
    Hold,
    EaseIn,
    EaseOut,
    EaseInOut,
    Bezier {
        /// Normalized outgoing tangent control point P1 = (x1, y1), monotonic when 0 <= x1 <= 1.
        out_tangent: Point2D,
        /// Normalized incoming tangent control point P2 = (x2, y2), monotonic when 0 <= x2 <= 1.
        in_tangent: Point2D,
    },
    AutoBezier,
    Spring {
        stiffness: f64,
        damping: f64,
        mass: f64,
    },
}

impl InterpolationMode {
    pub fn validate(&self) -> Result<(), StructuredError> {
        match *self {
            Self::Linear
            | Self::Hold
            | Self::EaseIn
            | Self::EaseOut
            | Self::EaseInOut
            | Self::AutoBezier => Ok(()),
            Self::Bezier {
                out_tangent,
                in_tangent,
            } => {
                let vals = [out_tangent.x, out_tangent.y, in_tangent.x, in_tangent.y];
                if vals.iter().any(|v| !v.is_finite()) {
                    return Err(StructuredError::new(
                        "INVALID_INTERPOLATION",
                        "Bezier tangent control points must be finite numbers.",
                        "Provide finite x/y values for out_tangent and in_tangent.",
                    ));
                }
                if !(0.0..=1.0).contains(&out_tangent.x) || !(0.0..=1.0).contains(&in_tangent.x) {
                    return Err(StructuredError::new(
                        "INVALID_INTERPOLATION",
                        format!(
                            "Bezier handle x coordinates ({}, {}) must lie within [0.0, 1.0] for a single-valued curve.",
                            out_tangent.x, in_tangent.x
                        ),
                        "Keep out_tangent.x and in_tangent.x within 0.0..=1.0.",
                    ));
                }
                Ok(())
            }
            Self::Spring {
                stiffness,
                damping,
                mass,
            } => {
                if !stiffness.is_finite() || !damping.is_finite() || !mass.is_finite() {
                    return Err(StructuredError::new(
                        "INVALID_INTERPOLATION",
                        "Spring parameters must be finite numbers.",
                        "Provide finite positive stiffness, mass, and non-negative damping.",
                    ));
                }
                if stiffness <= 0.0 || mass <= 0.0 || damping < 0.0 {
                    return Err(StructuredError::new(
                        "INVALID_INTERPOLATION",
                        format!(
                            "Invalid spring parameters: stiffness={stiffness}, damping={damping}, mass={mass}."
                        ),
                        "Require stiffness > 0, mass > 0, and damping >= 0.",
                    ));
                }
                Ok(())
            }
        }
    }
}

/// A single timed keyframe on a parameter track (frame is clip-local).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Keyframe {
    pub frame: u64,
    pub value: f64,
    #[serde(default)]
    pub interpolation: InterpolationMode,
}

/// Sorted list of keyframes for one named parameter.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct KeyframeTrack {
    pub param: String,
    pub keyframes: Vec<Keyframe>,
}

/// Bezier / keyframed time-remap curve mapping clip-local timeline frame -> source frame.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TimeRemapCurve {
    pub enabled: bool,
    pub keyframes: Vec<Keyframe>,
}

/// Standard built-in animatable clip transform/playback parameters.
pub const STANDARD_CLIP_PARAMS: &[&str] = &[
    "position.x",
    "position.y",
    "position.z",
    "rotation.x",
    "rotation.y",
    "rotation.z",
    "scale.x",
    "scale.y",
    "scale.z",
    "anchor.x",
    "anchor.y",
    "skew.x",
    "skew.y",
    "opacity",
    "corner_pin.tl.x",
    "corner_pin.tl.y",
    "corner_pin.tr.x",
    "corner_pin.tr.y",
    "corner_pin.bl.x",
    "corner_pin.bl.y",
    "corner_pin.br.x",
    "corner_pin.br.y",
    "time_remap",
    "volume_db",
    "pan",
    "audio.gain_db",
    "audio.pan",
    "audio.speed",
    "audio.pitch_semitones",
];

/// Evaluates a normalized cubic Bezier easing curve with endpoints `(0,0)` and `(1,1)`
/// and interior control points `out_tangent = (x1, y1)`, `in_tangent = (x2, y2)` at `u in [0, 1]`.
pub fn evaluate_cubic_bezier_easing(out_tangent: Point2D, in_tangent: Point2D, u: f64) -> f64 {
    if u <= 0.0 {
        return 0.0;
    }
    if u >= 1.0 {
        return 1.0;
    }

    let x1 = out_tangent.x.clamp(0.0, 1.0);
    let x2 = in_tangent.x.clamp(0.0, 1.0);
    let y1 = out_tangent.y;
    let y2 = in_tangent.y;

    let sample_x = |t: f64| -> f64 {
        let omt = 1.0 - t;
        3.0 * omt * omt * t * x1 + 3.0 * omt * t * t * x2 + t * t * t
    };
    let sample_dx = |t: f64| -> f64 {
        let omt = 1.0 - t;
        3.0 * omt * omt * x1 + 6.0 * omt * t * (x2 - x1) + 3.0 * t * t * (1.0 - x2)
    };
    let sample_y = |t: f64| -> f64 {
        let omt = 1.0 - t;
        3.0 * omt * omt * t * y1 + 3.0 * omt * t * t * y2 + t * t * t
    };

    // Newton-Raphson with bracketed bisection fallback for guaranteed convergence.
    let mut lo = 0.0;
    let mut hi = 1.0;
    let mut t = u;
    for _ in 0..16 {
        let err = sample_x(t) - u;
        if err.abs() < 1e-11 {
            break;
        }
        if err < 0.0 {
            lo = t;
        } else {
            hi = t;
        }
        let dx = sample_dx(t);
        if dx.abs() > 1e-9 {
            let next = t - err / dx;
            if next > lo && next < hi {
                t = next;
                continue;
            }
        }
        t = 0.5 * (lo + hi);
    }

    sample_y(t)
}

/// Evaluates an analytical damped harmonic oscillator spring easing curve pinned exact at endpoints.
pub fn evaluate_spring_easing(stiffness: f64, damping: f64, mass: f64, u: f64) -> f64 {
    if u <= 0.0 {
        return 0.0;
    }
    if u >= 1.0 {
        return 1.0;
    }

    let k = stiffness.max(1e-6);
    let m = mass.max(1e-6);
    let c = damping.max(0.0);
    let omega0 = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());

    // Map normalized segment progress u in [0, 1] to a 1-second physical settling window.
    let t = u;
    let response = if zeta < 1.0 - 1e-6 {
        let omega_d = omega0 * (1.0 - zeta * zeta).sqrt();
        let decay = (-zeta * omega0 * t).exp();
        1.0 - decay * ((omega_d * t).cos() + (zeta * omega0 / omega_d) * (omega_d * t).sin())
    } else if (zeta - 1.0).abs() <= 1e-6 {
        let decay = (-omega0 * t).exp();
        1.0 - decay * (1.0 + omega0 * t)
    } else {
        let root = (zeta * zeta - 1.0).sqrt();
        let r1 = -omega0 * (zeta - root);
        let r2 = -omega0 * (zeta + root);
        let c1 = r2 / (r2 - r1);
        let c2 = -r1 / (r2 - r1);
        1.0 - (c1 * (r1 * t).exp() + c2 * (r2 * t).exp())
    };

    // Smoothly normalize residual tail at u = 1 so endpoint continuity is exact.
    let end_response = {
        let t1 = 1.0;
        if zeta < 1.0 - 1e-6 {
            let omega_d = omega0 * (1.0 - zeta * zeta).sqrt();
            let decay = (-zeta * omega0 * t1).exp();
            1.0 - decay * ((omega_d * t1).cos() + (zeta * omega0 / omega_d) * (omega_d * t1).sin())
        } else if (zeta - 1.0).abs() <= 1e-6 {
            let decay = (-omega0 * t1).exp();
            1.0 - decay * (1.0 + omega0 * t1)
        } else {
            let root = (zeta * zeta - 1.0).sqrt();
            let r1 = -omega0 * (zeta - root);
            let r2 = -omega0 * (zeta + root);
            let c1 = r2 / (r2 - r1);
            let c2 = -r1 / (r2 - r1);
            1.0 - (c1 * (r1 * t1).exp() + c2 * (r2 * t1).exp())
        }
    };
    response + (1.0 - end_response) * u * u * u
}

/// Computes Fritsch-Carlson monotonic cubic Hermite tangents for `AutoBezier`.
fn compute_auto_bezier_slopes(keyframes: &[Keyframe]) -> Vec<f64> {
    let n = keyframes.len();
    if n <= 1 {
        return vec![0.0; n];
    }
    let mut secants = Vec::with_capacity(n - 1);
    for i in 0..(n - 1) {
        let dt = (keyframes[i + 1].frame as f64) - (keyframes[i].frame as f64);
        let dv = keyframes[i + 1].value - keyframes[i].value;
        secants.push(if dt > 0.0 { dv / dt } else { 0.0 });
    }
    let mut slopes = vec![0.0; n];
    slopes[0] = secants[0];
    slopes[n - 1] = secants[n - 2];
    for i in 1..(n - 1) {
        if secants[i - 1] * secants[i] <= 0.0 {
            slopes[i] = 0.0;
        } else {
            slopes[i] = 0.5 * (secants[i - 1] + secants[i]);
        }
    }
    for i in 0..(n - 1) {
        let d = secants[i];
        if d.abs() < 1e-12 {
            slopes[i] = 0.0;
            slopes[i + 1] = 0.0;
        } else {
            let a = slopes[i] / d;
            let b = slopes[i + 1] / d;
            let norm2 = a * a + b * b;
            if norm2 > 9.0 {
                let tau = 3.0 / norm2.sqrt();
                slopes[i] = tau * a * d;
                slopes[i + 1] = tau * b * d;
            }
        }
    }
    slopes
}

/// Pure function evaluating a sorted keyframe list at arbitrary fractional `frame`.
pub fn evaluate_keyframes(keyframes: &[Keyframe], frame: f64) -> Option<f64> {
    if keyframes.is_empty() {
        return None;
    }
    let first = &keyframes[0];
    if frame <= first.frame as f64 {
        return Some(first.value);
    }
    let last = &keyframes[keyframes.len() - 1];
    if frame >= last.frame as f64 {
        return Some(last.value);
    }

    // Locate segment [k0, k1] containing `frame`.
    let mut idx = 0usize;
    for i in 0..(keyframes.len() - 1) {
        let f0 = keyframes[i].frame as f64;
        let f1 = keyframes[i + 1].frame as f64;
        if (frame - f0).abs() <= 1e-12 {
            return Some(keyframes[i].value);
        }
        if (frame - f1).abs() <= 1e-12 {
            return Some(keyframes[i + 1].value);
        }
        if frame > f0 && frame < f1 {
            idx = i;
            break;
        }
    }

    let k0 = &keyframes[idx];
    let k1 = &keyframes[idx + 1];
    let span = (k1.frame as f64) - (k0.frame as f64);
    if span <= 0.0 {
        return Some(k0.value);
    }
    let u = ((frame - k0.frame as f64) / span).clamp(0.0, 1.0);

    match k0.interpolation {
        InterpolationMode::Hold => Some(k0.value),
        InterpolationMode::Linear => Some(k0.value + (k1.value - k0.value) * u),
        InterpolationMode::EaseIn => {
            let e = evaluate_cubic_bezier_easing(
                Point2D { x: 0.42, y: 0.0 },
                Point2D { x: 1.0, y: 1.0 },
                u,
            );
            Some(k0.value + (k1.value - k0.value) * e)
        }
        InterpolationMode::EaseOut => {
            let e = evaluate_cubic_bezier_easing(
                Point2D { x: 0.0, y: 0.0 },
                Point2D { x: 0.58, y: 1.0 },
                u,
            );
            Some(k0.value + (k1.value - k0.value) * e)
        }
        InterpolationMode::EaseInOut => {
            let e = evaluate_cubic_bezier_easing(
                Point2D { x: 0.42, y: 0.0 },
                Point2D { x: 0.58, y: 1.0 },
                u,
            );
            Some(k0.value + (k1.value - k0.value) * e)
        }
        InterpolationMode::Bezier {
            out_tangent,
            in_tangent,
        } => {
            let e = evaluate_cubic_bezier_easing(out_tangent, in_tangent, u);
            Some(k0.value + (k1.value - k0.value) * e)
        }
        InterpolationMode::AutoBezier => {
            let slopes = compute_auto_bezier_slopes(keyframes);
            let m0 = slopes[idx] * span;
            let m1 = slopes[idx + 1] * span;
            let u2 = u * u;
            let u3 = u2 * u;
            let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
            let h10 = u3 - 2.0 * u2 + u;
            let h01 = -2.0 * u3 + 3.0 * u2;
            let h11 = u3 - u2;
            Some(h00 * k0.value + h10 * m0 + h01 * k1.value + h11 * m1)
        }
        InterpolationMode::Spring {
            stiffness,
            damping,
            mass,
        } => {
            let e = evaluate_spring_easing(stiffness, damping, mass, u);
            Some(k0.value + (k1.value - k0.value) * e)
        }
    }
}

/// Evaluates a `KeyframeTrack` at `frame`.
pub fn evaluate_track(track: &KeyframeTrack, frame: f64) -> Option<f64> {
    evaluate_keyframes(&track.keyframes, frame)
}

/// Returns true if `param` is a recognized clip transform param, `time_remap`,
/// a valid `fx.<instance_id>.<param_name>` / `fx.<instance_id>.mix` parameter on `clip`,
/// or `prop.<name>` on a `ClipKind::Composition` clip.
pub fn is_valid_clip_param(clip: &Clip, param: &str) -> bool {
    if STANDARD_CLIP_PARAMS.contains(&param) {
        return true;
    }
    if let Some(rest) = param.strip_prefix("fx.") {
        if let Some((inst_id, field)) = rest.split_once('.') {
            if !field.is_empty() && clip.effects.iter().any(|fx| fx.id == inst_id) {
                return true;
            }
        }
    }
    if clip.kind == ClipKind::Composition {
        if let Some(prop_name) = param.strip_prefix("prop.") {
            if !prop_name.is_empty() {
                return true;
            }
        }
    }
    false
}

/// Reads the un-keyframed base value of a named parameter on `clip`.
pub fn base_param_value(clip: &Clip, param: &str, frame: f64) -> Result<f64, StructuredError> {
    let cp = clip.transform.corner_pin.unwrap_or_default();
    match param {
        "position.x" => Ok(clip.transform.position.x),
        "position.y" => Ok(clip.transform.position.y),
        "position.z" => Ok(clip.transform.position.z),
        "rotation.x" => Ok(clip.transform.rotation_deg.x),
        "rotation.y" => Ok(clip.transform.rotation_deg.y),
        "rotation.z" => Ok(clip.transform.rotation_deg.z),
        "scale.x" => Ok(clip.transform.scale.x),
        "scale.y" => Ok(clip.transform.scale.y),
        "scale.z" => Ok(clip.transform.scale.z),
        "anchor.x" => Ok(clip.transform.anchor.x),
        "anchor.y" => Ok(clip.transform.anchor.y),
        "skew.x" => Ok(clip.transform.skew.x),
        "skew.y" => Ok(clip.transform.skew.y),
        "opacity" => Ok(clip.transform.opacity),
        "corner_pin.tl.x" => Ok(cp.top_left.x),
        "corner_pin.tl.y" => Ok(cp.top_left.y),
        "corner_pin.tr.x" => Ok(cp.top_right.x),
        "corner_pin.tr.y" => Ok(cp.top_right.y),
        "corner_pin.bl.x" => Ok(cp.bottom_left.x),
        "corner_pin.bl.y" => Ok(cp.bottom_left.y),
        "corner_pin.br.x" => Ok(cp.bottom_right.x),
        "corner_pin.br.y" => Ok(cp.bottom_right.y),
        "time_remap" => {
            if let Some(ref tr) = clip.time_remap {
                if tr.enabled {
                    if let Some(v) = evaluate_keyframes(&tr.keyframes, frame) {
                        return Ok(v);
                    }
                }
            }
            Ok(clip.source_in_frame as f64 + frame.max(0.0))
        }
        other => {
            if let Some(rest) = other.strip_prefix("fx.") {
                if let Some((inst_id, field)) = rest.split_once('.') {
                    if let Some(fx) = clip.effects.iter().find(|e| e.id == inst_id) {
                        if field == "mix" {
                            return Ok(fx.mix);
                        }
                        if let Some(&val) = fx.params.get(field) {
                            return Ok(val);
                        }
                        return Ok(0.0);
                    }
                }
            }
            if clip.kind == ClipKind::Composition {
                if let Some(prop_name) = other.strip_prefix("prop.") {
                    if !prop_name.is_empty() {
                        let base = clip
                            .composition
                            .as_ref()
                            .and_then(|c| c.props.get(prop_name))
                            .and_then(serde_json::Value::as_f64)
                            .unwrap_or(0.0);
                        return Ok(base);
                    }
                }
            }
            Err(StructuredError::new(
                "UNKNOWN_PARAM",
                format!("Parameter '{other}' is not a valid animatable parameter on clip '{}'.", clip.id),
                "Use a clip transform param (e.g. 'position.x', 'opacity', 'scale.x'), 'time_remap', 'fx.<effect_instance_id>.<param>', or 'prop.<name>' on composition clips.",
            ))
        }
    }
}

/// Pure function evaluating any animatable parameter on `clip` at `frame` (clip-local).
pub fn evaluate_param(clip: &Clip, param: &str, frame: f64) -> Result<f64, StructuredError> {
    if !frame.is_finite() {
        return Err(StructuredError::new(
            "INVALID_FRAME",
            "Evaluation frame must be finite.",
            "Pass a finite frame number (e.g. 0.0, 15.0, 29.5).",
        ));
    }
    if param == "time_remap" {
        if let Some(ref tr) = clip.time_remap {
            if tr.enabled {
                if let Some(v) = evaluate_keyframes(&tr.keyframes, frame) {
                    return Ok(v);
                }
            }
        }
    }
    if let Some(track) = clip.keyframes.get(param) {
        if let Some(v) = evaluate_track(track, frame) {
            return Ok(v);
        }
    }
    base_param_value(clip, param, frame)
}

/// Evaluates a clip's `Transform3D` at clip-local `frame`, applying any animated transform keyframes.
pub fn evaluate_clip_transform_at(clip: &Clip, local_frame: f64) -> Transform3D {
    let mut t = clip.transform.clone();
    let eval = |p: &str, fallback: f64| -> f64 {
        clip.keyframes
            .get(p)
            .and_then(|tr| evaluate_track(tr, local_frame))
            .unwrap_or(fallback)
    };
    t.position.x = eval("position.x", t.position.x);
    t.position.y = eval("position.y", t.position.y);
    t.position.z = eval("position.z", t.position.z);
    t.rotation_deg.x = eval("rotation.x", t.rotation_deg.x);
    t.rotation_deg.y = eval("rotation.y", t.rotation_deg.y);
    t.rotation_deg.z = eval("rotation.z", t.rotation_deg.z);
    t.scale.x = eval("scale.x", t.scale.x);
    t.scale.y = eval("scale.y", t.scale.y);
    t.scale.z = eval("scale.z", t.scale.z);
    t.anchor.x = eval("anchor.x", t.anchor.x);
    t.anchor.y = eval("anchor.y", t.anchor.y);
    t.skew.x = eval("skew.x", t.skew.x);
    t.skew.y = eval("skew.y", t.skew.y);
    t.opacity = eval("opacity", t.opacity).clamp(0.0, 1.0);

    let has_cp_kf = [
        "corner_pin.tl.x",
        "corner_pin.tl.y",
        "corner_pin.tr.x",
        "corner_pin.tr.y",
        "corner_pin.bl.x",
        "corner_pin.bl.y",
        "corner_pin.br.x",
        "corner_pin.br.y",
    ]
    .iter()
    .any(|k| clip.keyframes.contains_key(*k));

    if has_cp_kf || t.corner_pin.is_some() {
        let mut cp = t.corner_pin.unwrap_or_default();
        cp.top_left.x = eval("corner_pin.tl.x", cp.top_left.x);
        cp.top_left.y = eval("corner_pin.tl.y", cp.top_left.y);
        cp.top_right.x = eval("corner_pin.tr.x", cp.top_right.x);
        cp.top_right.y = eval("corner_pin.tr.y", cp.top_right.y);
        cp.bottom_left.x = eval("corner_pin.bl.x", cp.bottom_left.x);
        cp.bottom_left.y = eval("corner_pin.bl.y", cp.bottom_left.y);
        cp.bottom_right.x = eval("corner_pin.br.x", cp.bottom_right.x);
        cp.bottom_right.y = eval("corner_pin.br.y", cp.bottom_right.y);
        t.corner_pin = Some(cp);
    }

    t
}

/// Evaluates a clip's effect stack at clip-local `frame`, substituting animated `fx.<id>.<param>` keyframes.
pub fn evaluate_clip_effects_at(clip: &Clip, local_frame: f64) -> Vec<EffectInstance> {
    clip.effects
        .iter()
        .map(|fx| {
            let mut out = fx.clone();
            let mix_key = format!("fx.{}.mix", fx.id);
            if let Some(tr) = clip.keyframes.get(&mix_key) {
                if let Some(v) = evaluate_track(tr, local_frame) {
                    out.mix = v.clamp(0.0, 1.0);
                }
            }
            let prefix = format!("fx.{}.", fx.id);
            for (k, tr) in &clip.keyframes {
                if let Some(param_name) = k.strip_prefix(&prefix) {
                    if param_name != "mix" {
                        if let Some(v) = evaluate_track(tr, local_frame) {
                            out.params.insert(param_name.to_string(), v);
                        }
                    }
                }
            }
            out
        })
        .collect()
}

/// Evaluates time-remapped source frame for a clip at clip-local `local_frame`, if time remap is enabled.
pub fn evaluate_clip_time_remap(clip: &Clip, local_frame: f64) -> Option<f64> {
    if let Some(ref tr) = clip.time_remap {
        if tr.enabled {
            return evaluate_keyframes(&tr.keyframes, local_frame).map(|v| v.max(0.0));
        }
    }
    if let Some(track) = clip.keyframes.get("time_remap") {
        return evaluate_track(track, local_frame).map(|v| v.max(0.0));
    }
    None
}

/// Evaluates a composition clip's props JSON object at `local_frame`, merging any animated
/// `prop.<name>` keyframe tracks over the base `clip.composition.props`.
pub fn evaluate_composition_props_at(clip: &Clip, local_frame: f64) -> serde_json::Value {
    let mut out = clip
        .composition
        .as_ref()
        .map(|c| c.props.clone())
        .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new()));
    let has_prop_kf = clip.keyframes.keys().any(|k| k.starts_with("prop."));
    if !has_prop_kf {
        return out;
    }
    if !out.is_object() {
        out = serde_json::Value::Object(serde_json::Map::new());
    }
    if let Some(map) = out.as_object_mut() {
        for (key, track) in &clip.keyframes {
            if let Some(prop_name) = key.strip_prefix("prop.") {
                if !prop_name.is_empty() {
                    if let Some(val) = evaluate_track(track, local_frame) {
                        if let Some(num) = serde_json::Number::from_f64(val) {
                            map.insert(prop_name.to_string(), serde_json::Value::Number(num));
                        }
                    }
                }
            }
        }
    }
    out
}
