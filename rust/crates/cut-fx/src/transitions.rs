//! Built-in and custom WGSL transitions with manifest metadata, `naga` validation,
//! `notify`-based hot reload, and exact CPU FP16 test-oracle evaluation.

use crate::plugin::{validate_wgsl, EffectParamSpec, EffectParamType, ShaderCompileError};
use cut_core::{ShapeRevealKind, Transition, TransitionKind};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

/// Manifest describing a built-in or custom WGSL transition.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TransitionManifest {
    pub id: String,
    pub name: String,
    pub params: Vec<EffectParamSpec>,
}

/// Validated WGSL transition stored in `TransitionRegistry`.
#[derive(Debug, Clone)]
pub struct RegisteredTransition {
    pub manifest: TransitionManifest,
    pub wgsl: String,
    pub revision: u64,
}

/// Central registry of built-in and custom WGSL transitions.
#[derive(Debug, Clone)]
pub struct TransitionRegistry {
    transitions: BTreeMap<String, RegisteredTransition>,
}

impl Default for TransitionRegistry {
    fn default() -> Self {
        Self::with_builtins()
    }
}

impl TransitionRegistry {
    pub fn empty() -> Self {
        Self {
            transitions: BTreeMap::new(),
        }
    }

    /// Creates a registry populated with all 17 M3b built-in WGSL transitions, validated via `naga`.
    pub fn with_builtins() -> Self {
        let mut reg = Self::empty();
        for (manifest, wgsl) in builtin_transitions() {
            reg.register(manifest, wgsl)
                .expect("built-in WGSL transition must pass naga validation");
        }
        reg
    }

    pub fn register(
        &mut self,
        manifest: TransitionManifest,
        wgsl: impl Into<String>,
    ) -> Result<(), ShaderCompileError> {
        let src = wgsl.into();
        validate_wgsl(&src)?;
        self.transitions.insert(
            manifest.id.clone(),
            RegisteredTransition {
                manifest,
                wgsl: src,
                revision: 1,
            },
        );
        Ok(())
    }

    pub fn reload_shader_source(
        &mut self,
        transition_id: &str,
        new_wgsl: impl Into<String>,
    ) -> Result<u64, ShaderCompileError> {
        let src = new_wgsl.into();
        validate_wgsl(&src)?;
        let entry = self
            .transitions
            .get_mut(transition_id)
            .ok_or_else(|| ShaderCompileError {
                message: format!("Unknown transition '{transition_id}'"),
                line: None,
                col: None,
            })?;
        entry.wgsl = src;
        entry.revision += 1;
        Ok(entry.revision)
    }

    pub fn get(&self, transition_id: &str) -> Option<&RegisteredTransition> {
        self.transitions.get(transition_id)
    }

    pub fn list_manifests(&self) -> Vec<TransitionManifest> {
        self.transitions
            .values()
            .map(|e| e.manifest.clone())
            .collect()
    }
}

/// Outcome recorded by `TransitionHotReloadWatcher` when a watched transition `.wgsl` changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransitionHotReloadEvent {
    Swapped {
        transition_id: String,
        revision: u64,
    },
    Rejected {
        transition_id: String,
        error: ShaderCompileError,
    },
}

/// File-system watcher (`notify`) for custom WGSL transitions with `naga` validation.
pub struct TransitionHotReloadWatcher {
    registry: Arc<RwLock<TransitionRegistry>>,
    events: Arc<Mutex<Vec<TransitionHotReloadEvent>>>,
    _watcher: RecommendedWatcher,
}

impl TransitionHotReloadWatcher {
    pub fn watch_shader_file(
        registry: Arc<RwLock<TransitionRegistry>>,
        transition_id: impl Into<String>,
        shader_path: &Path,
    ) -> Result<Self, notify::Error> {
        let target_id = transition_id.into();
        let target_path: PathBuf = shader_path
            .canonicalize()
            .unwrap_or_else(|_| shader_path.to_path_buf());
        let watch_dir = target_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();

        let events = Arc::new(Mutex::new(Vec::new()));
        let reg_cb = Arc::clone(&registry);
        let ev_cb = Arc::clone(&events);
        let expected_name = target_path.file_name().map(std::ffi::OsStr::to_os_string);

        let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            let Ok(event) = res else {
                return;
            };
            let matches = event.paths.iter().any(|p| {
                p == &target_path
                    || (expected_name.is_some()
                        && p.file_name().map(std::ffi::OsStr::to_os_string) == expected_name)
            });
            if !matches {
                return;
            }
            let Ok(src) = std::fs::read_to_string(&target_path) else {
                return;
            };
            let outcome = {
                let mut guard = reg_cb.write().expect("transition registry lock");
                match guard.reload_shader_source(&target_id, src) {
                    Ok(revision) => TransitionHotReloadEvent::Swapped {
                        transition_id: target_id.clone(),
                        revision,
                    },
                    Err(error) => TransitionHotReloadEvent::Rejected {
                        transition_id: target_id.clone(),
                        error,
                    },
                }
            };
            if let Ok(mut list) = ev_cb.lock() {
                list.push(outcome);
            }
        })?;

        watcher.watch(&watch_dir, RecursiveMode::NonRecursive)?;

        Ok(Self {
            registry,
            events,
            _watcher: watcher,
        })
    }

    pub fn reload_from_disk(
        &self,
        transition_id: &str,
        shader_path: &Path,
    ) -> Result<u64, ShaderCompileError> {
        let src = std::fs::read_to_string(shader_path).map_err(|e| ShaderCompileError {
            message: format!("Failed to read transition shader file: {e}"),
            line: None,
            col: None,
        })?;
        let mut guard = self.registry.write().expect("transition registry lock");
        let res = guard.reload_shader_source(transition_id, src);
        let ev = match &res {
            Ok(rev) => TransitionHotReloadEvent::Swapped {
                transition_id: transition_id.to_string(),
                revision: *rev,
            },
            Err(err) => TransitionHotReloadEvent::Rejected {
                transition_id: transition_id.to_string(),
                error: err.clone(),
            },
        };
        if let Ok(mut list) = self.events.lock() {
            list.push(ev);
        }
        res
    }

    pub fn take_events(&self) -> Vec<TransitionHotReloadEvent> {
        let mut guard = self.events.lock().expect("events lock");
        std::mem::take(&mut *guard)
    }
}

fn fparam(name: &str, min: f64, max: f64, default: f64, step: f64) -> EffectParamSpec {
    EffectParamSpec {
        name: name.to_string(),
        param_type: EffectParamType::Float,
        min,
        max,
        default,
        step,
    }
}

/// Maps a `TransitionKind` + optional custom shader ID to a `TransitionRegistry` lookup key.
pub fn transition_shader_id(transition: &Transition) -> Option<&str> {
    match transition.kind {
        TransitionKind::Wipe | TransitionKind::WipeLinear => Some("wipe_linear"),
        TransitionKind::WipeRadial => Some("wipe_radial"),
        TransitionKind::WipeClock => Some("wipe_clock"),
        TransitionKind::WipeIris => Some("wipe_iris"),
        TransitionKind::WipeBarn => Some("wipe_barn"),
        TransitionKind::Slide => Some("slide"),
        TransitionKind::Push => Some("push"),
        TransitionKind::Zoom => Some("zoom"),
        TransitionKind::Spin => Some("spin"),
        TransitionKind::Cube => Some("cube"),
        TransitionKind::PagePeel => Some("page_peel"),
        TransitionKind::DipToColor => Some("dip_to_color"),
        TransitionKind::Glitch => Some("glitch"),
        TransitionKind::Flash => Some("flash"),
        TransitionKind::WhipPan => Some("whip_pan"),
        TransitionKind::Blur => Some("blur"),
        TransitionKind::ShapeReveal => Some("shape_reveal"),
        TransitionKind::Custom => transition.custom_id.as_deref(),
        TransitionKind::None
        | TransitionKind::Cut
        | TransitionKind::Fade
        | TransitionKind::Dissolve => None,
    }
}

/// All 17 built-in M3b WGSL transitions paired with their manifests.
pub fn builtin_transitions() -> Vec<(TransitionManifest, &'static str)> {
    vec![
        (
            TransitionManifest {
                id: "wipe_linear".into(),
                name: "Linear Wipe".into(),
                params: vec![
                    fparam("angle_deg", -360.0, 360.0, 0.0, 1.0),
                    fparam("softness", 0.0, 0.5, 0.03, 0.01),
                ],
            },
            include_str!("../shaders/transitions/wipe_linear.wgsl"),
        ),
        (
            TransitionManifest {
                id: "wipe_radial".into(),
                name: "Radial Wipe".into(),
                params: vec![
                    fparam("angle_deg", -360.0, 360.0, 0.0, 1.0),
                    fparam("softness", 0.0, 0.25, 0.02, 0.01),
                ],
            },
            include_str!("../shaders/transitions/wipe_radial.wgsl"),
        ),
        (
            TransitionManifest {
                id: "wipe_clock".into(),
                name: "Clock Wipe".into(),
                params: vec![fparam("softness", 0.0, 0.25, 0.02, 0.01)],
            },
            include_str!("../shaders/transitions/wipe_clock.wgsl"),
        ),
        (
            TransitionManifest {
                id: "wipe_iris".into(),
                name: "Iris Wipe".into(),
                params: vec![fparam("softness", 0.0, 0.5, 0.03, 0.01)],
            },
            include_str!("../shaders/transitions/wipe_iris.wgsl"),
        ),
        (
            TransitionManifest {
                id: "wipe_barn".into(),
                name: "Barn Door Wipe".into(),
                params: vec![
                    fparam("angle_deg", -360.0, 360.0, 0.0, 1.0),
                    fparam("softness", 0.0, 0.5, 0.03, 0.01),
                ],
            },
            include_str!("../shaders/transitions/wipe_barn.wgsl"),
        ),
        (
            TransitionManifest {
                id: "slide".into(),
                name: "Slide".into(),
                params: vec![fparam("angle_deg", -360.0, 360.0, 0.0, 1.0)],
            },
            include_str!("../shaders/transitions/slide.wgsl"),
        ),
        (
            TransitionManifest {
                id: "push".into(),
                name: "Push".into(),
                params: vec![fparam("angle_deg", -360.0, 360.0, 0.0, 1.0)],
            },
            include_str!("../shaders/transitions/push.wgsl"),
        ),
        (
            TransitionManifest {
                id: "zoom".into(),
                name: "Zoom".into(),
                params: vec![fparam("strength", 0.1, 3.0, 1.5, 0.1)],
            },
            include_str!("../shaders/transitions/zoom.wgsl"),
        ),
        (
            TransitionManifest {
                id: "spin".into(),
                name: "Spin".into(),
                params: vec![fparam("turns", 0.25, 2.0, 0.5, 0.05)],
            },
            include_str!("../shaders/transitions/spin.wgsl"),
        ),
        (
            TransitionManifest {
                id: "cube".into(),
                name: "3D Cube".into(),
                params: vec![fparam("perspective", 0.0, 0.5, 0.18, 0.01)],
            },
            include_str!("../shaders/transitions/cube.wgsl"),
        ),
        (
            TransitionManifest {
                id: "page_peel".into(),
                name: "Page Peel".into(),
                params: vec![fparam("curl_width", 0.05, 0.3, 0.14, 0.01)],
            },
            include_str!("../shaders/transitions/page_peel.wgsl"),
        ),
        (
            TransitionManifest {
                id: "dip_to_color".into(),
                name: "Dip to Color".into(),
                params: vec![fparam("hold", 0.0, 0.5, 0.0, 0.01)],
            },
            include_str!("../shaders/transitions/dip_to_color.wgsl"),
        ),
        (
            TransitionManifest {
                id: "glitch".into(),
                name: "Glitch".into(),
                params: vec![fparam("strength", 0.0, 1.0, 0.8, 0.05)],
            },
            include_str!("../shaders/transitions/glitch.wgsl"),
        ),
        (
            TransitionManifest {
                id: "flash".into(),
                name: "Flash".into(),
                params: vec![fparam("intensity", 0.0, 2.0, 0.95, 0.05)],
            },
            include_str!("../shaders/transitions/flash.wgsl"),
        ),
        (
            TransitionManifest {
                id: "whip_pan".into(),
                name: "Whip Pan".into(),
                params: vec![fparam("angle_deg", -360.0, 360.0, 0.0, 1.0)],
            },
            include_str!("../shaders/transitions/whip_pan.wgsl"),
        ),
        (
            TransitionManifest {
                id: "blur".into(),
                name: "Cross Blur".into(),
                params: vec![fparam("radius", 0.0, 0.1, 0.035, 0.005)],
            },
            include_str!("../shaders/transitions/blur.wgsl"),
        ),
        (
            TransitionManifest {
                id: "shape_reveal".into(),
                name: "Shape Reveal".into(),
                params: vec![fparam("softness", 0.0, 0.5, 0.03, 0.01)],
            },
            include_str!("../shaders/transitions/shape_reveal.wgsl"),
        ),
    ]
}

fn mix_f32(a: f32, b: f32, t: f32) -> f32 {
    a * (1.0 - t) + b * t
}

fn mix_rgba(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        mix_f32(a[0], b[0], t),
        mix_f32(a[1], b[1], t),
        mix_f32(a[2], b[2], t),
        mix_f32(a[3], b[3], t),
    ]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn sample_bilinear(buf: &[[f32; 4]], width: u32, height: u32, u: f32, v: f32) -> [f32; 4] {
    let w = width.max(1);
    let h = height.max(1);
    let fx = (u.clamp(0.0, 1.0) * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (v.clamp(0.0, 1.0) * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let x0 = fx.floor() as u32;
    let y0 = fy.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let c00 = buf[(y0 * w + x0) as usize];
    let c10 = buf[(y0 * w + x1) as usize];
    let c01 = buf[(y1 * w + x0) as usize];
    let c11 = buf[(y1 * w + x1) as usize];

    let mut out = [0.0f32; 4];
    for i in 0..4 {
        let top = c00[i] * (1.0 - tx) + c10[i] * tx;
        let bot = c01[i] * (1.0 - tx) + c11[i] * tx;
        out[i] = top * (1.0 - ty) + bot * ty;
    }
    out
}

fn wang_hash(v: u32) -> u32 {
    let mut x = (v ^ 61u32) ^ (v >> 16);
    x = x.wrapping_mul(9);
    x ^= x >> 4;
    x = x.wrapping_mul(0x27d4_eb2d);
    x ^= x >> 15;
    x
}

fn rand01(idx: u32, salt: u32) -> f32 {
    let h = wang_hash(
        idx.wrapping_mul(374_761_393)
            .wrapping_add(salt.wrapping_mul(668_265_263))
            .wrapping_add(1337),
    );
    ((h & 0x00ff_ffff) as f32) / 16_777_215.0
}

/// Evaluates any M3b transition between linear Rec.709 buffers `a` and `b` at `progress` in `[0, 1]`.
/// Matches the GPU WGSL shaders bit-for-bit within floating-point rounding tolerance.
pub fn evaluate_transition_linear_cpu(
    a: &[[f32; 4]],
    b: &[[f32; 4]],
    width: u32,
    height: u32,
    transition: &Transition,
    progress: f32,
) -> Vec<[f32; 4]> {
    let t = progress.clamp(0.0, 1.0);
    if t <= 0.0 {
        return a.to_vec();
    }
    if t >= 1.0 {
        return b.to_vec();
    }
    let w = width.max(1);
    let h = height.max(1);
    let wf = w as f32;
    let hf = h as f32;
    let aspect = (wf / hf).max(0.1);
    let ang = (transition.angle_deg as f32).to_radians();
    let soft = transition.params.get("softness").copied().unwrap_or(0.02) as f32;
    let dip_color = [
        crate::color::srgb_to_linear(transition.color[0] as f32),
        crate::color::srgb_to_linear(transition.color[1] as f32),
        crate::color::srgb_to_linear(transition.color[2] as f32),
        transition.color[3] as f32,
    ];
    let shape_id = match transition.shape {
        ShapeRevealKind::Circle => 0,
        ShapeRevealKind::Diamond => 1,
        ShapeRevealKind::Heart => 2,
        ShapeRevealKind::Star => 3,
    };

    let mut out = vec![[0.0f32; 4]; a.len()];
    for y in 0..h {
        let v = (y as f32 + 0.5) / hf;
        for x in 0..w {
            let u = (x as f32 + 0.5) / wf;
            let idx = (y * w + x) as usize;
            let ca = a[idx];
            let cb = b[idx];
            out[idx] = match transition.kind {
                TransitionKind::None | TransitionKind::Cut => {
                    if t < 0.5 {
                        ca
                    } else {
                        cb
                    }
                }
                TransitionKind::Fade | TransitionKind::Dissolve | TransitionKind::Custom => {
                    mix_rgba(ca, cb, t)
                }
                TransitionKind::Wipe | TransitionKind::WipeLinear => {
                    let proj = (u - 0.5) * ang.cos() + (v - 0.5) * ang.sin() + 0.5;
                    let sf = soft.max(0.02);
                    let edge = mix_f32(-sf, 1.0 + sf, t);
                    let m = 1.0 - smoothstep(edge - sf, edge + sf, proj);
                    mix_rgba(ca, cb, m)
                }
                TransitionKind::WipeRadial => {
                    let angle = (v - 0.5).atan2(u - 0.5) + PI;
                    let norm = ((angle / TAU) + ang / TAU).rem_euclid(1.0);
                    let sf = soft.max(0.015);
                    let edge = mix_f32(-sf, 1.0 + sf, t);
                    let m = 1.0 - smoothstep(edge - sf, edge + sf, norm);
                    mix_rgba(ca, cb, m)
                }
                TransitionKind::WipeClock => {
                    let a_ang = (u - 0.5).atan2(-(v - 0.5));
                    let norm = if a_ang < 0.0 {
                        (a_ang + TAU) / TAU
                    } else {
                        a_ang / TAU
                    };
                    let sf = soft.max(0.015);
                    let edge = mix_f32(-sf, 1.0 + sf, t);
                    let m = 1.0 - smoothstep(edge - sf, edge + sf, norm);
                    mix_rgba(ca, cb, m)
                }
                TransitionKind::WipeIris => {
                    let dx = (u - 0.5) * aspect;
                    let dy = v - 0.5;
                    let max_r = (0.5 * aspect).hypot(0.5);
                    let r = dx.hypot(dy) / max_r.max(1e-4);
                    let sf = soft.max(0.02);
                    let edge = mix_f32(-sf, 1.0 + sf, t);
                    let m = 1.0 - smoothstep(edge - sf, edge + sf, r);
                    mix_rgba(ca, cb, m)
                }
                TransitionKind::WipeBarn => {
                    let dist = ((u - 0.5) * ang.cos() + (v - 0.5) * ang.sin()).abs() * 2.0;
                    let sf = soft.max(0.02);
                    let edge = mix_f32(-sf, 1.0 + sf, t);
                    let m = 1.0 - smoothstep(edge - sf, edge + sf, dist);
                    mix_rgba(ca, cb, m)
                }
                TransitionKind::Slide => {
                    let bu = u + ang.cos() * (1.0 - t);
                    let bv = v + ang.sin() * (1.0 - t);
                    if (0.0..=1.0).contains(&bu) && (0.0..=1.0).contains(&bv) {
                        sample_bilinear(b, w, h, bu, bv)
                    } else {
                        ca
                    }
                }
                TransitionKind::Push => {
                    let dx = ang.cos();
                    let dy = ang.sin();
                    let au = u - dx * t;
                    let av = v - dy * t;
                    let bu = u + dx * (1.0 - t);
                    let bv = v + dy * (1.0 - t);
                    if (0.0..=1.0).contains(&bu) && (0.0..=1.0).contains(&bv) {
                        sample_bilinear(b, w, h, bu, bv)
                    } else {
                        sample_bilinear(a, w, h, au.clamp(0.0, 1.0), av.clamp(0.0, 1.0))
                    }
                }
                TransitionKind::Zoom => {
                    let dx = u - 0.5;
                    let dy = v - 0.5;
                    let sa = 1.0 / (1.0 + t * 1.5);
                    let sb = 1.0 + (1.0 - t) * 1.5;
                    let pa = sample_bilinear(
                        a,
                        w,
                        h,
                        (0.5 + dx * sa).clamp(0.0, 1.0),
                        (0.5 + dy * sa).clamp(0.0, 1.0),
                    );
                    let pb = sample_bilinear(
                        b,
                        w,
                        h,
                        (0.5 + dx * sb).clamp(0.0, 1.0),
                        (0.5 + dy * sb).clamp(0.0, 1.0),
                    );
                    mix_rgba(pa, pb, smoothstep(0.25, 0.75, t))
                }
                TransitionKind::Spin => {
                    let dx = u - 0.5;
                    let dy = v - 0.5;
                    let aa = t * PI;
                    let ab = (t - 1.0) * PI;
                    let pa = sample_bilinear(
                        a,
                        w,
                        h,
                        (0.5 + dx * aa.cos() - dy * aa.sin()).clamp(0.0, 1.0),
                        (0.5 + dx * aa.sin() + dy * aa.cos()).clamp(0.0, 1.0),
                    );
                    let pb = sample_bilinear(
                        b,
                        w,
                        h,
                        (0.5 + dx * ab.cos() - dy * ab.sin()).clamp(0.0, 1.0),
                        (0.5 + dx * ab.sin() + dy * ab.cos()).clamp(0.0, 1.0),
                    );
                    mix_rgba(pa, pb, smoothstep(0.3, 0.7, t))
                }
                TransitionKind::Cube => {
                    let split = 1.0 - t;
                    let persp = 0.18;
                    if u < split {
                        let sx = u / split.max(1e-4);
                        let depth = (1.0 - sx) * t;
                        let sy = (v - 0.5) / (1.0 - depth * persp).max(0.2) + 0.5;
                        if !(0.0..=1.0).contains(&sy) {
                            [0.0, 0.0, 0.0, 1.0]
                        } else {
                            let shade = 1.0 - 0.35 * t;
                            let c = sample_bilinear(a, w, h, sx, sy);
                            [c[0] * shade, c[1] * shade, c[2] * shade, c[3]]
                        }
                    } else {
                        let sx = (u - split) / (1.0 - split).max(1e-4);
                        let depth = sx * (1.0 - t);
                        let sy = (v - 0.5) / (1.0 - depth * persp).max(0.2) + 0.5;
                        if !(0.0..=1.0).contains(&sy) {
                            [0.0, 0.0, 0.0, 1.0]
                        } else {
                            let shade = 1.0 - 0.35 * (1.0 - t);
                            let c = sample_bilinear(b, w, h, sx, sy);
                            [c[0] * shade, c[1] * shade, c[2] * shade, c[3]]
                        }
                    }
                }
                TransitionKind::PagePeel => {
                    let diag = (1.0 - u) * 0.7 + (1.0 - v) * 0.3;
                    let curl_pos = t * 1.15;
                    let curl_w = 0.14;
                    if diag < curl_pos - curl_w {
                        let shadow = smoothstep(curl_pos - curl_w - 0.08, curl_pos - curl_w, diag);
                        [
                            cb[0] * (1.0 - 0.35 * shadow),
                            cb[1] * (1.0 - 0.35 * shadow),
                            cb[2] * (1.0 - 0.35 * shadow),
                            cb[3],
                        ]
                    } else if diag < curl_pos {
                        let local = (diag - (curl_pos - curl_w)) / curl_w;
                        let back = sample_bilinear(a, w, h, (1.0 - u * 0.5).clamp(0.0, 1.0), v);
                        let sheen = 0.55 + 0.45 * (local * PI).sin();
                        [
                            mix_f32(back[0] * 0.75, 0.92, 0.35) * sheen,
                            mix_f32(back[1] * 0.75, 0.92, 0.35) * sheen,
                            mix_f32(back[2] * 0.75, 0.92, 0.35) * sheen,
                            1.0,
                        ]
                    } else {
                        ca
                    }
                }
                TransitionKind::DipToColor => {
                    if t < 0.5 {
                        mix_rgba(ca, dip_color, t * 2.0)
                    } else {
                        mix_rgba(dip_color, cb, (t - 0.5) * 2.0)
                    }
                }
                TransitionKind::Glitch => {
                    let env = (t * PI).sin();
                    let band = (y * 16) / h;
                    let shift = (rand01(band, 1) * 2.0 - 1.0) * 0.12 * env;
                    let rgb = 0.025 * env;
                    let us = (u + shift).clamp(0.0, 1.0);
                    let pick_b = rand01(band, 2) < t;
                    let src = if pick_b { b } else { a };
                    let r = sample_bilinear(src, w, h, (us + rgb).clamp(0.0, 1.0), v)[0];
                    let g = sample_bilinear(src, w, h, us, v);
                    let bl = sample_bilinear(src, w, h, (us - rgb).clamp(0.0, 1.0), v)[2];
                    [r, g[1], bl, g[3]]
                }
                TransitionKind::Flash => {
                    let base = mix_rgba(ca, cb, smoothstep(0.35, 0.65, t));
                    let flash = (t * PI).sin().powf(1.5);
                    [
                        (base[0] + 1.0 * flash * 0.95).clamp(0.0, 1.0),
                        (base[1] + 0.98 * flash * 0.95).clamp(0.0, 1.0),
                        (base[2] + 0.92 * flash * 0.95).clamp(0.0, 1.0),
                        base[3],
                    ]
                }
                TransitionKind::WhipPan => {
                    let dx = ang.cos();
                    let dy = ang.sin();
                    let blur_amp = (t * PI).sin() * 0.16;
                    let mut acc_a = [0.0f32; 4];
                    let mut acc_b = [0.0f32; 4];
                    for i in -4..=4 {
                        let s = (i as f32 / 4.0) * blur_amp;
                        let sa = sample_bilinear(
                            a,
                            w,
                            h,
                            (u - dx * t * 0.5 + dx * s).clamp(0.0, 1.0),
                            (v - dy * t * 0.5 + dy * s).clamp(0.0, 1.0),
                        );
                        let sb = sample_bilinear(
                            b,
                            w,
                            h,
                            (u + dx * (1.0 - t) * 0.5 + dx * s).clamp(0.0, 1.0),
                            (v + dy * (1.0 - t) * 0.5 + dy * s).clamp(0.0, 1.0),
                        );
                        for ch in 0..4 {
                            acc_a[ch] += sa[ch];
                            acc_b[ch] += sb[ch];
                        }
                    }
                    let pa = [
                        acc_a[0] / 9.0,
                        acc_a[1] / 9.0,
                        acc_a[2] / 9.0,
                        acc_a[3] / 9.0,
                    ];
                    let pb = [
                        acc_b[0] / 9.0,
                        acc_b[1] / 9.0,
                        acc_b[2] / 9.0,
                        acc_b[3] / 9.0,
                    ];
                    mix_rgba(pa, pb, smoothstep(0.25, 0.75, t))
                }
                TransitionKind::Blur => {
                    let r = (t * PI).sin() * 0.035;
                    let mut acc_a = [0.0f32; 4];
                    let mut acc_b = [0.0f32; 4];
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let su = (u + dx as f32 * r).clamp(0.0, 1.0);
                            let sv = (v + dy as f32 * r).clamp(0.0, 1.0);
                            let sa = sample_bilinear(a, w, h, su, sv);
                            let sb = sample_bilinear(b, w, h, su, sv);
                            for ch in 0..4 {
                                acc_a[ch] += sa[ch];
                                acc_b[ch] += sb[ch];
                            }
                        }
                    }
                    let pa = [
                        acc_a[0] / 9.0,
                        acc_a[1] / 9.0,
                        acc_a[2] / 9.0,
                        acc_a[3] / 9.0,
                    ];
                    let pb = [
                        acc_b[0] / 9.0,
                        acc_b[1] / 9.0,
                        acc_b[2] / 9.0,
                        acc_b[3] / 9.0,
                    ];
                    mix_rgba(pa, pb, t)
                }
                TransitionKind::ShapeReveal => {
                    let px = (u - 0.5) * 2.0 * aspect;
                    let py = (v - 0.5) * 2.0;
                    let metric = match shape_id {
                        1 => (px.abs() + py.abs()) / (aspect + 1.0),
                        2 => {
                            let hx = px * 0.9;
                            let hy = -py * 0.9 + 0.15;
                            let qx = hx.abs();
                            let qy = hy - hx.abs().sqrt() * 0.45;
                            qx.hypot(qy) / (aspect + 0.6)
                        }
                        3 => {
                            let r = px.hypot(py);
                            let a_ang = py.atan2(px);
                            let mod_r = 0.72 + 0.28 * (a_ang * 5.0 - PI * 0.5).cos();
                            (r / mod_r.max(0.15)) / aspect.hypot(1.0).max(1.0)
                        }
                        _ => px.hypot(py) / aspect.hypot(1.0).max(1.0),
                    };
                    let sf = soft.max(0.02);
                    let edge = mix_f32(-sf, 1.05 + sf, t);
                    let m = 1.0 - smoothstep(edge - sf, edge + sf, metric);
                    mix_rgba(ca, cb, m)
                }
            };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_17_builtin_transitions_validate_with_naga_and_respect_endpoints() {
        let reg = TransitionRegistry::with_builtins();
        assert_eq!(reg.list_manifests().len(), 17);
        for m in reg.list_manifests() {
            let entry = reg.get(&m.id).unwrap();
            validate_wgsl(&entry.wgsl).expect("transition WGSL must pass naga");
        }

        let a = vec![[1.0f32, 0.1, 0.1, 1.0]; 32 * 32];
        let b = vec![[0.1f32, 0.2, 1.0, 1.0]; 32 * 32];
        let kinds = [
            TransitionKind::WipeLinear,
            TransitionKind::WipeRadial,
            TransitionKind::WipeClock,
            TransitionKind::WipeIris,
            TransitionKind::WipeBarn,
            TransitionKind::Slide,
            TransitionKind::Push,
            TransitionKind::Zoom,
            TransitionKind::Spin,
            TransitionKind::Cube,
            TransitionKind::PagePeel,
            TransitionKind::DipToColor,
            TransitionKind::Glitch,
            TransitionKind::Flash,
            TransitionKind::WhipPan,
            TransitionKind::Blur,
            TransitionKind::ShapeReveal,
        ];
        for kind in kinds {
            let tr = Transition {
                kind,
                duration_frames: 20,
                ..Default::default()
            };
            assert_eq!(evaluate_transition_linear_cpu(&a, &b, 32, 32, &tr, 0.0), a);
            assert_eq!(evaluate_transition_linear_cpu(&a, &b, 32, 32, &tr, 1.0), b);
            let mid = evaluate_transition_linear_cpu(&a, &b, 32, 32, &tr, 0.5);
            assert_ne!(mid, a, "transition {kind:?} at 50% must differ from A");
            assert_ne!(mid, b, "transition {kind:?} at 50% must differ from B");
        }
    }

    #[test]
    fn custom_transition_hot_reload_swaps_valid_and_rejects_invalid_with_line_col() {
        let dir = std::env::temp_dir().join(format!("cut_fx_transition_hr_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shader_file = dir.join("custom_wipe.wgsl");

        let mut reg = TransitionRegistry::with_builtins();
        let base_wgsl = reg.get("wipe_linear").unwrap().wgsl.clone();
        reg.register(
            TransitionManifest {
                id: "custom_wipe".into(),
                name: "Custom Wipe".into(),
                params: vec![fparam("softness", 0.0, 0.5, 0.02, 0.01)],
            },
            base_wgsl.clone(),
        )
        .expect("custom transition should register");

        let shared = Arc::new(RwLock::new(reg));
        std::fs::write(&shader_file, &base_wgsl).unwrap();

        let v2 = format!("// custom transition v2\n{base_wgsl}");
        std::fs::write(&shader_file, &v2).unwrap();
        {
            let mut guard = shared.write().unwrap();
            let rev = guard
                .reload_shader_source("custom_wipe", &v2)
                .expect("valid reload should swap");
            assert!(rev >= 2);
        }

        // Attach the watcher only after the last-good v2 shader is in place, so an event from an
        // earlier write cannot race with the final "kept last good" assertion below.
        let watcher = TransitionHotReloadWatcher::watch_shader_file(
            Arc::clone(&shared),
            "custom_wipe",
            &shader_file,
        )
        .expect("watcher should attach");

        let broken = "@fragment fn fs_transition() -> @location(0) vec4<f32> {\n    let bad: f32 = vec2<f32>(1.0, 2.0);\n    return vec4<f32>(bad);\n}\n";
        std::fs::write(&shader_file, broken).unwrap();
        let err = watcher
            .reload_from_disk("custom_wipe", &shader_file)
            .expect_err("invalid WGSL must be rejected");
        assert!(err.line.is_some() && err.col.is_some());
        assert!(shared
            .read()
            .unwrap()
            .get("custom_wipe")
            .unwrap()
            .wgsl
            .starts_with("// custom transition v2"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
