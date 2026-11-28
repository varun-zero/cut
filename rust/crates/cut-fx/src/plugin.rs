use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use thiserror::Error;

/// Supported parameter value types in an effect plugin manifest.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EffectParamType {
    Float,
    Int,
    Bool,
    Color,
}

/// Declarative specification for one parameter exposed by a WGSL effect.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EffectParamSpec {
    pub name: String,
    pub param_type: EffectParamType,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub step: f64,
}

/// Plugin manifest describing a WGSL effect's metadata, parameters, pass count, and mask awareness.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EffectManifest {
    pub id: String,
    pub name: String,
    pub params: Vec<EffectParamSpec>,
    pub passes: u32,
    pub mask_aware: bool,
}

/// Structured WGSL validation error with 1-based line and column diagnostics from `naga`.
#[derive(Debug, Clone, Error, Serialize, Deserialize, PartialEq, Eq)]
#[error("WGSL error at line {line:?}, col {col:?}: {message}")]
pub struct ShaderCompileError {
    pub message: String,
    pub line: Option<u32>,
    pub col: Option<u32>,
}

/// Validates a WGSL shader string using `naga`'s parser and validator.
/// Returns a structured `ShaderCompileError` with 1-based `line` and `col` on any syntax or semantic failure.
pub fn validate_wgsl(source: &str) -> Result<(), ShaderCompileError> {
    let module = naga::front::wgsl::parse_str(source).map_err(|err| {
        let loc = err.location(source);
        ShaderCompileError {
            message: err.message().to_string(),
            line: loc.map(|l| l.line_number),
            col: loc.map(|l| l.line_position),
        }
    })?;

    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    );
    validator.validate(&module).map_err(|err| {
        let loc = err.spans().next().map(|(span, _)| span.location(source));
        ShaderCompileError {
            message: err.into_inner().to_string(),
            line: loc.map(|l| l.line_number),
            col: loc.map(|l| l.line_position),
        }
    })?;

    Ok(())
}

/// A validated effect entry stored in `EffectRegistry`.
#[derive(Debug, Clone)]
pub struct RegisteredEffect {
    pub manifest: EffectManifest,
    pub wgsl: String,
    pub revision: u64,
}

/// Central registry of built-in and plugin WGSL effects.
#[derive(Debug, Clone)]
pub struct EffectRegistry {
    effects: BTreeMap<String, RegisteredEffect>,
}

impl Default for EffectRegistry {
    fn default() -> Self {
        Self::with_builtins()
    }
}

impl EffectRegistry {
    pub fn empty() -> Self {
        Self {
            effects: BTreeMap::new(),
        }
    }

    /// Creates a registry populated with all 13 built-in M3a batch-1 WGSL effects, validated via `naga`.
    pub fn with_builtins() -> Self {
        let mut reg = Self::empty();
        for (manifest, wgsl) in builtin_effects() {
            reg.register(manifest, wgsl)
                .expect("built-in WGSL effect must pass naga validation");
        }
        reg
    }

    /// Registers a new effect after validating its WGSL via `naga`.
    pub fn register(
        &mut self,
        manifest: EffectManifest,
        wgsl: impl Into<String>,
    ) -> Result<(), ShaderCompileError> {
        let src = wgsl.into();
        validate_wgsl(&src)?;
        self.effects.insert(
            manifest.id.clone(),
            RegisteredEffect {
                manifest,
                wgsl: src,
                revision: 1,
            },
        );
        Ok(())
    }

    /// Validates and atomically swaps the WGSL source for an existing effect.
    /// On failure, the previously active valid shader is preserved untouched.
    pub fn reload_shader_source(
        &mut self,
        effect_id: &str,
        new_wgsl: impl Into<String>,
    ) -> Result<u64, ShaderCompileError> {
        let src = new_wgsl.into();
        validate_wgsl(&src)?;
        let entry = self
            .effects
            .get_mut(effect_id)
            .ok_or_else(|| ShaderCompileError {
                message: format!("Unknown effect '{effect_id}'"),
                line: None,
                col: None,
            })?;
        entry.wgsl = src;
        entry.revision += 1;
        Ok(entry.revision)
    }

    pub fn get(&self, effect_id: &str) -> Option<&RegisteredEffect> {
        self.effects.get(effect_id)
    }

    pub fn list_manifests(&self) -> Vec<EffectManifest> {
        self.effects.values().map(|e| e.manifest.clone()).collect()
    }

    /// Resolves parameter values for `effect_id` into up to 8 `f32` uniform slots matching manifest order.
    pub fn pack_params(&self, effect_id: &str, overrides: &BTreeMap<String, f64>) -> [f32; 8] {
        let mut packed = [0.0f32; 8];
        if let Some(entry) = self.effects.get(effect_id) {
            for (idx, spec) in entry.manifest.params.iter().take(8).enumerate() {
                let raw = overrides.get(&spec.name).copied().unwrap_or(spec.default);
                let clamped = raw.clamp(spec.min, spec.max);
                packed[idx] = clamped as f32;
            }
        }
        packed
    }
}

/// Outcome recorded by `HotReloadWatcher` when a watched `.wgsl` file changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotReloadEvent {
    Swapped {
        effect_id: String,
        revision: u64,
    },
    Rejected {
        effect_id: String,
        error: ShaderCompileError,
    },
}

/// File-system watcher using `notify` that validates changed `.wgsl` shaders with `naga`
/// and swaps on success or preserves the last known good shader on failure.
pub struct HotReloadWatcher {
    registry: Arc<RwLock<EffectRegistry>>,
    events: Arc<Mutex<Vec<HotReloadEvent>>>,
    _watcher: RecommendedWatcher,
}

impl HotReloadWatcher {
    pub fn watch_shader_file(
        registry: Arc<RwLock<EffectRegistry>>,
        effect_id: impl Into<String>,
        shader_path: &Path,
    ) -> Result<Self, notify::Error> {
        let target_id = effect_id.into();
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
                let mut guard = reg_cb.write().expect("registry lock");
                match guard.reload_shader_source(&target_id, src) {
                    Ok(revision) => HotReloadEvent::Swapped {
                        effect_id: target_id.clone(),
                        revision,
                    },
                    Err(error) => HotReloadEvent::Rejected {
                        effect_id: target_id.clone(),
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

    /// Manually triggers a reload from disk (useful for deterministic synchronous hot-reload tests).
    pub fn reload_from_disk(
        &self,
        effect_id: &str,
        shader_path: &Path,
    ) -> Result<u64, ShaderCompileError> {
        let src = std::fs::read_to_string(shader_path).map_err(|e| ShaderCompileError {
            message: format!("Failed to read shader file: {e}"),
            line: None,
            col: None,
        })?;
        let mut guard = self.registry.write().expect("registry lock");
        let res = guard.reload_shader_source(effect_id, src);
        let ev = match &res {
            Ok(rev) => HotReloadEvent::Swapped {
                effect_id: effect_id.to_string(),
                revision: *rev,
            },
            Err(err) => HotReloadEvent::Rejected {
                effect_id: effect_id.to_string(),
                error: err.clone(),
            },
        };
        if let Ok(mut list) = self.events.lock() {
            list.push(ev);
        }
        res
    }

    pub fn take_events(&self) -> Vec<HotReloadEvent> {
        let mut guard = self.events.lock().expect("events lock");
        std::mem::take(&mut *guard)
    }

    pub fn registry(&self) -> Arc<RwLock<EffectRegistry>> {
        Arc::clone(&self.registry)
    }
}

fn float_param(name: &str, min: f64, max: f64, default: f64, step: f64) -> EffectParamSpec {
    EffectParamSpec {
        name: name.to_string(),
        param_type: EffectParamType::Float,
        min,
        max,
        default,
        step,
    }
}

fn int_param(name: &str, min: f64, max: f64, default: f64) -> EffectParamSpec {
    EffectParamSpec {
        name: name.to_string(),
        param_type: EffectParamType::Int,
        min,
        max,
        default,
        step: 1.0,
    }
}

/// All 13 built-in M3a batch-1 effect manifests paired with their WGSL shaders.
pub fn builtin_effects() -> Vec<(EffectManifest, &'static str)> {
    vec![
        (
            EffectManifest {
                id: "gaussian_blur".into(),
                name: "Gaussian Blur".into(),
                params: vec![float_param("radius", 0.0, 32.0, 4.0, 0.5)],
                passes: 2,
                mask_aware: true,
            },
            include_str!("../shaders/gaussian_blur.wgsl"),
        ),
        (
            EffectManifest {
                id: "directional_blur".into(),
                name: "Directional Blur".into(),
                params: vec![
                    float_param("radius", 0.0, 32.0, 6.0, 0.5),
                    float_param("angle_deg", -360.0, 360.0, 0.0, 1.0),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/directional_blur.wgsl"),
        ),
        (
            EffectManifest {
                id: "radial_blur".into(),
                name: "Radial Blur".into(),
                params: vec![
                    float_param("strength", 0.0, 45.0, 12.0, 0.5),
                    float_param("center_x", 0.0, 1.0, 0.5, 0.01),
                    float_param("center_y", 0.0, 1.0, 0.5, 0.01),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/radial_blur.wgsl"),
        ),
        (
            EffectManifest {
                id: "zoom_blur".into(),
                name: "Zoom Blur".into(),
                params: vec![
                    float_param("strength", 0.0, 1.0, 0.35, 0.01),
                    float_param("center_x", 0.0, 1.0, 0.5, 0.01),
                    float_param("center_y", 0.0, 1.0, 0.5, 0.01),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/zoom_blur.wgsl"),
        ),
        (
            EffectManifest {
                id: "box_blur".into(),
                name: "Box Blur".into(),
                params: vec![float_param("radius", 0.0, 12.0, 3.0, 1.0)],
                passes: 2,
                mask_aware: true,
            },
            include_str!("../shaders/box_blur.wgsl"),
        ),
        (
            EffectManifest {
                id: "sharpen".into(),
                name: "Sharpen".into(),
                params: vec![
                    float_param("amount", 0.0, 4.0, 1.2, 0.05),
                    float_param("radius", 0.5, 4.0, 1.0, 0.25),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/sharpen.wgsl"),
        ),
        (
            EffectManifest {
                id: "glow".into(),
                name: "Glow (Bloom)".into(),
                params: vec![
                    float_param("threshold", 0.0, 1.0, 0.45, 0.01),
                    float_param("intensity", 0.0, 4.0, 1.25, 0.05),
                    float_param("radius", 1.0, 24.0, 6.0, 0.5),
                ],
                passes: 2,
                mask_aware: true,
            },
            include_str!("../shaders/glow.wgsl"),
        ),
        (
            EffectManifest {
                id: "vignette".into(),
                name: "Vignette".into(),
                params: vec![
                    float_param("strength", 0.0, 1.0, 0.65, 0.01),
                    float_param("radius", 0.05, 1.2, 0.45, 0.01),
                    float_param("softness", 0.05, 1.0, 0.45, 0.01),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/vignette.wgsl"),
        ),
        (
            EffectManifest {
                id: "film_grain".into(),
                name: "Film Grain".into(),
                params: vec![
                    float_param("amount", 0.0, 1.0, 0.35, 0.01),
                    float_param("size", 1.0, 8.0, 1.5, 0.25),
                    int_param("seed", 0.0, 1_000_000.0, 42.0),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/film_grain.wgsl"),
        ),
        (
            EffectManifest {
                id: "chromatic_aberration".into(),
                name: "Chromatic Aberration".into(),
                params: vec![
                    float_param("amount", 0.0, 32.0, 4.0, 0.25),
                    float_param("angle_deg", -360.0, 360.0, 0.0, 1.0),
                    float_param("radial", 0.0, 1.0, 1.0, 0.05),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/chromatic_aberration.wgsl"),
        ),
        (
            EffectManifest {
                id: "glitch".into(),
                name: "Glitch".into(),
                params: vec![
                    float_param("amount", 0.0, 1.0, 0.55, 0.01),
                    float_param("block_size", 2.0, 64.0, 8.0, 1.0),
                    int_param("seed", 0.0, 1_000_000.0, 1337.0),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/glitch.wgsl"),
        ),
        (
            EffectManifest {
                id: "pixelate".into(),
                name: "Pixelate".into(),
                params: vec![float_param("pixel_size", 1.0, 64.0, 6.0, 1.0)],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/pixelate.wgsl"),
        ),
        (
            EffectManifest {
                id: "halftone".into(),
                name: "Halftone".into(),
                params: vec![
                    float_param("dot_size", 2.0, 32.0, 6.0, 0.5),
                    float_param("angle_deg", -360.0, 360.0, 30.0, 1.0),
                    float_param("contrast", 0.2, 4.0, 1.15, 0.05),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/halftone.wgsl"),
        ),
        // --- M3b Effects Batch 2 (26 effects) ---
        (
            EffectManifest {
                id: "vhs_crt".into(),
                name: "VHS / CRT".into(),
                params: vec![
                    float_param("scanlines", 0.0, 1.0, 0.75, 0.05),
                    float_param("chroma_bleed", 0.0, 0.05, 0.012, 0.002),
                    float_param("curvature", 0.0, 0.5, 0.18, 0.02),
                    int_param("seed", 0.0, 1_000_000.0, 1985.0),
                    float_param("noise", 0.0, 1.0, 0.45, 0.05),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/vhs_crt.wgsl"),
        ),
        (
            EffectManifest {
                id: "fisheye".into(),
                name: "Fisheye".into(),
                params: vec![
                    float_param("strength", -1.0, 1.0, 0.55, 0.05),
                    float_param("zoom", 0.5, 2.0, 1.0, 0.05),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/fisheye.wgsl"),
        ),
        (
            EffectManifest {
                id: "twirl".into(),
                name: "Twirl".into(),
                params: vec![
                    float_param("angle_deg", -720.0, 720.0, 140.0, 5.0),
                    float_param("radius", 0.05, 1.0, 0.45, 0.02),
                    float_param("center_x", 0.0, 1.0, 0.5, 0.01),
                    float_param("center_y", 0.0, 1.0, 0.5, 0.01),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/twirl.wgsl"),
        ),
        (
            EffectManifest {
                id: "bulge".into(),
                name: "Bulge / Pinch".into(),
                params: vec![
                    float_param("strength", -1.0, 1.0, 0.65, 0.05),
                    float_param("radius", 0.05, 1.0, 0.45, 0.02),
                    float_param("center_x", 0.0, 1.0, 0.5, 0.01),
                    float_param("center_y", 0.0, 1.0, 0.5, 0.01),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/bulge.wgsl"),
        ),
        (
            EffectManifest {
                id: "ripple".into(),
                name: "Ripple".into(),
                params: vec![
                    float_param("amplitude", 0.0, 0.1, 0.025, 0.002),
                    float_param("frequency", 1.0, 60.0, 12.0, 0.5),
                    float_param("phase", 0.0, 62.8, 0.0, 0.1),
                    float_param("center_x", 0.0, 1.0, 0.5, 0.01),
                    float_param("center_y", 0.0, 1.0, 0.5, 0.01),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/ripple.wgsl"),
        ),
        (
            EffectManifest {
                id: "wave".into(),
                name: "Wave".into(),
                params: vec![
                    float_param("amp_x", 0.0, 0.15, 0.03, 0.002),
                    float_param("amp_y", 0.0, 0.15, 0.02, 0.002),
                    float_param("frequency", 0.5, 40.0, 6.0, 0.5),
                    float_param("phase", 0.0, 62.8, 0.0, 0.1),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/wave.wgsl"),
        ),
        (
            EffectManifest {
                id: "mirror".into(),
                name: "Mirror".into(),
                params: vec![
                    int_param("mode", 0.0, 2.0, 0.0),
                    float_param("axis", 0.1, 0.9, 0.5, 0.01),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/mirror.wgsl"),
        ),
        (
            EffectManifest {
                id: "kaleidoscope".into(),
                name: "Kaleidoscope".into(),
                params: vec![
                    int_param("segments", 2.0, 16.0, 6.0),
                    float_param("rotation_deg", -360.0, 360.0, 15.0, 1.0),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/kaleidoscope.wgsl"),
        ),
        (
            EffectManifest {
                id: "displacement_map".into(),
                name: "Displacement Map".into(),
                params: vec![
                    float_param("scale_x", -0.2, 0.2, 0.05, 0.005),
                    float_param("scale_y", -0.2, 0.2, 0.04, 0.005),
                    float_param("frequency", 1.0, 32.0, 6.0, 0.5),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/displacement_map.wgsl"),
        ),
        (
            EffectManifest {
                id: "edge_outline".into(),
                name: "Edge Outline".into(),
                params: vec![
                    float_param("strength", 0.1, 8.0, 2.5, 0.1),
                    float_param("threshold", 0.0, 0.9, 0.1, 0.02),
                    float_param("blend_orig", 0.0, 1.0, 0.35, 0.05),
                    float_param("pad", 0.0, 1.0, 0.0, 0.1),
                    float_param("color_r", 0.0, 1.0, 0.1, 0.05),
                    float_param("color_g", 0.0, 1.0, 0.95, 0.05),
                    float_param("color_b", 0.0, 1.0, 1.0, 0.05),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/edge_outline.wgsl"),
        ),
        (
            EffectManifest {
                id: "emboss".into(),
                name: "Emboss".into(),
                params: vec![
                    float_param("strength", 0.0, 4.0, 1.8, 0.1),
                    float_param("angle_deg", -360.0, 360.0, 45.0, 1.0),
                    float_param("radius", 0.5, 4.0, 1.5, 0.25),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/emboss.wgsl"),
        ),
        (
            EffectManifest {
                id: "drop_shadow".into(),
                name: "Drop Shadow".into(),
                params: vec![
                    float_param("offset_x", -40.0, 40.0, 6.0, 1.0),
                    float_param("offset_y", -40.0, 40.0, 6.0, 1.0),
                    float_param("blur_px", 0.0, 12.0, 3.0, 0.5),
                    float_param("opacity", 0.0, 1.0, 0.75, 0.05),
                    float_param("color_r", 0.0, 1.0, 0.0, 0.05),
                    float_param("color_g", 0.0, 1.0, 0.0, 0.05),
                    float_param("color_b", 0.0, 1.0, 0.0, 0.05),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/drop_shadow.wgsl"),
        ),
        (
            EffectManifest {
                id: "stroke".into(),
                name: "Outline Stroke".into(),
                params: vec![
                    float_param("width_px", 1.0, 16.0, 4.0, 0.5),
                    float_param("color_r", 0.0, 1.0, 1.0, 0.05),
                    float_param("color_g", 0.0, 1.0, 0.85, 0.05),
                    float_param("color_b", 0.0, 1.0, 0.1, 0.05),
                    float_param("opacity", 0.0, 1.0, 1.0, 0.05),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/stroke.wgsl"),
        ),
        (
            EffectManifest {
                id: "light_leaks".into(),
                name: "Light Leaks".into(),
                params: vec![
                    float_param("intensity", 0.0, 2.0, 0.85, 0.05),
                    float_param("warmth", 0.0, 1.0, 0.8, 0.05),
                    int_param("seed", 0.0, 1_000_000.0, 77.0),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/light_leaks.wgsl"),
        ),
        (
            EffectManifest {
                id: "lens_flare".into(),
                name: "Lens Flare".into(),
                params: vec![
                    float_param("pos_x", 0.0, 1.0, 0.3, 0.01),
                    float_param("pos_y", 0.0, 1.0, 0.3, 0.01),
                    float_param("intensity", 0.0, 2.0, 1.0, 0.05),
                    float_param("streak", 0.0, 2.0, 1.2, 0.05),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/lens_flare.wgsl"),
        ),
        (
            EffectManifest {
                id: "film_burn".into(),
                name: "Film Burn".into(),
                params: vec![
                    float_param("amount", 0.0, 2.0, 0.9, 0.05),
                    float_param("progress", 0.0, 1.0, 0.65, 0.02),
                    int_param("seed", 0.0, 1_000_000.0, 404.0),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/film_burn.wgsl"),
        ),
        (
            EffectManifest {
                id: "fractal_noise".into(),
                name: "Fractal Noise".into(),
                params: vec![
                    float_param("scale", 1.0, 32.0, 6.0, 0.5),
                    float_param("contrast", 0.2, 4.0, 1.4, 0.05),
                    float_param("brightness", -0.5, 0.5, 0.0, 0.02),
                    int_param("seed", 0.0, 1_000_000.0, 99.0),
                    float_param("blend_mode", 0.0, 1.0, 0.0, 0.05),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/fractal_noise.wgsl"),
        ),
        (
            EffectManifest {
                id: "gradient_gen".into(),
                name: "Gradient Generator".into(),
                params: vec![
                    int_param("mode", 0.0, 1.0, 0.0),
                    float_param("angle_deg", -360.0, 360.0, 35.0, 1.0),
                    float_param("r0", 0.0, 1.0, 0.08, 0.02),
                    float_param("g0", 0.0, 1.0, 0.22, 0.02),
                    float_param("b0", 0.0, 1.0, 0.78, 0.02),
                    float_param("r1", 0.0, 1.0, 0.96, 0.02),
                    float_param("g1", 0.0, 1.0, 0.35, 0.02),
                    float_param("b1", 0.0, 1.0, 0.18, 0.02),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/gradient_gen.wgsl"),
        ),
        (
            EffectManifest {
                id: "chroma_key".into(),
                name: "Chroma Key".into(),
                params: vec![
                    float_param("key_r", 0.0, 1.0, 0.02, 0.02),
                    float_param("key_g", 0.0, 1.0, 0.75, 0.02),
                    float_param("key_b", 0.0, 1.0, 0.02, 0.02),
                    float_param("tolerance", 0.01, 1.5, 0.35, 0.02),
                    float_param("softness", 0.01, 1.0, 0.15, 0.02),
                    float_param("spill_suppress", 0.0, 1.0, 0.7, 0.05),
                    float_param("matte_choke", -1.0, 1.0, 0.2, 0.05),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/chroma_key.wgsl"),
        ),
        (
            EffectManifest {
                id: "luma_key".into(),
                name: "Luma Key".into(),
                params: vec![
                    float_param("threshold", 0.0, 1.0, 0.25, 0.02),
                    float_param("softness", 0.01, 1.0, 0.12, 0.02),
                    int_param("invert", 0.0, 1.0, 0.0),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/luma_key.wgsl"),
        ),
        (
            EffectManifest {
                id: "difference_key".into(),
                name: "Difference Key".into(),
                params: vec![
                    float_param("ref_r", 0.0, 1.0, 0.15, 0.02),
                    float_param("ref_g", 0.0, 1.0, 0.2, 0.02),
                    float_param("ref_b", 0.0, 1.0, 0.55, 0.02),
                    float_param("threshold", 0.01, 1.5, 0.25, 0.02),
                    float_param("softness", 0.01, 1.0, 0.12, 0.02),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/difference_key.wgsl"),
        ),
        (
            EffectManifest {
                id: "color_key".into(),
                name: "Color Key".into(),
                params: vec![
                    float_param("key_r", 0.0, 1.0, 0.1, 0.02),
                    float_param("key_g", 0.0, 1.0, 0.2, 0.02),
                    float_param("key_b", 0.0, 1.0, 0.75, 0.02),
                    float_param("tolerance", 0.01, 1.0, 0.28, 0.02),
                    float_param("feather", 0.01, 1.0, 0.1, 0.02),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/color_key.wgsl"),
        ),
        (
            EffectManifest {
                id: "denoise".into(),
                name: "Bilateral Denoise".into(),
                params: vec![
                    float_param("strength", 0.0, 1.0, 0.85, 0.05),
                    float_param("sigma_color", 0.02, 1.0, 0.18, 0.02),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/denoise.wgsl"),
        ),
        (
            EffectManifest {
                id: "deflicker".into(),
                name: "Deflicker".into(),
                params: vec![
                    float_param("strength", 0.0, 1.0, 0.8, 0.05),
                    float_param("target_luma", 0.05, 0.95, 0.42, 0.02),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/deflicker.wgsl"),
        ),
        (
            EffectManifest {
                id: "deband".into(),
                name: "Deband".into(),
                params: vec![
                    float_param("threshold", 0.005, 0.25, 0.08, 0.005),
                    float_param("radius_px", 1.0, 12.0, 4.0, 0.5),
                    float_param("dither_amp", 0.0, 0.05, 0.015, 0.002),
                    int_param("seed", 0.0, 1_000_000.0, 2026.0),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/deband.wgsl"),
        ),
        (
            EffectManifest {
                id: "particles".into(),
                name: "Particles".into(),
                params: vec![
                    int_param("count", 4.0, 48.0, 24.0),
                    float_param("size", 0.005, 0.08, 0.032, 0.002),
                    float_param("speed", 0.0, 2.0, 1.0, 0.05),
                    int_param("seed", 0.0, 1_000_000.0, 5150.0),
                    float_param("emitter_x", 0.0, 1.0, 0.5, 0.01),
                    float_param("emitter_y", 0.0, 1.0, 0.78, 0.01),
                    float_param("gravity", -1.0, 1.0, 0.35, 0.05),
                    float_param("spread", 0.05, 1.0, 0.65, 0.05),
                ],
                passes: 1,
                mask_aware: true,
            },
            include_str!("../shaders/particles.wgsl"),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::COLOR_GRADE_WGSL;

    #[test]
    fn all_builtin_effects_and_color_grade_shader_validate_with_naga() {
        let reg = EffectRegistry::with_builtins();
        let manifests = reg.list_manifests();
        assert_eq!(manifests.len(), 39);
        let expected_ids = [
            "gaussian_blur",
            "directional_blur",
            "radial_blur",
            "zoom_blur",
            "box_blur",
            "sharpen",
            "glow",
            "vignette",
            "film_grain",
            "chromatic_aberration",
            "glitch",
            "pixelate",
            "halftone",
            "vhs_crt",
            "fisheye",
            "twirl",
            "bulge",
            "ripple",
            "wave",
            "mirror",
            "kaleidoscope",
            "displacement_map",
            "edge_outline",
            "emboss",
            "drop_shadow",
            "stroke",
            "light_leaks",
            "lens_flare",
            "film_burn",
            "fractal_noise",
            "gradient_gen",
            "chroma_key",
            "luma_key",
            "difference_key",
            "color_key",
            "denoise",
            "deflicker",
            "deband",
            "particles",
        ];
        for id in expected_ids {
            let entry = reg.get(id).expect("built-in effect must exist");
            validate_wgsl(&entry.wgsl).expect("built-in WGSL must validate");
            assert!(!entry.manifest.params.is_empty());
        }
        validate_wgsl(COLOR_GRADE_WGSL).expect("color_grade.wgsl must validate");
    }

    #[test]
    fn hot_reload_swaps_valid_shader_and_preserves_old_on_invalid_with_line_col() {
        let dir = std::env::temp_dir().join(format!("cut_fx_hot_reload_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shader_file = dir.join("vignette.wgsl");

        let reg = Arc::new(RwLock::new(EffectRegistry::with_builtins()));
        let original_wgsl = reg.read().unwrap().get("vignette").unwrap().wgsl.clone();
        std::fs::write(&shader_file, &original_wgsl).unwrap();

        let watcher =
            HotReloadWatcher::watch_shader_file(Arc::clone(&reg), "vignette", &shader_file)
                .expect("watcher should attach");

        // (a) Valid shader edit -> validates via naga and swaps active shader + increments revision
        let modified_valid = format!("// Hot reloaded v2\n{original_wgsl}");
        std::fs::write(&shader_file, &modified_valid).unwrap();
        let new_rev = watcher
            .reload_from_disk("vignette", &shader_file)
            .expect("valid shader edit should swap cleanly");
        assert!(new_rev >= 2);
        std::thread::sleep(std::time::Duration::from_millis(40));
        let stable_rev = {
            let guard = reg.read().unwrap();
            let active = guard.get("vignette").unwrap();
            assert!(active.wgsl.starts_with("// Hot reloaded v2"));
            assert!(active.revision >= new_rev);
            active.revision
        };

        // (b) Invalid shader edit -> naga rejects with structured line/col error AND preserves v2 shader
        let broken_wgsl = "struct Bad {\n    x: f32,\n};\n@fragment\nfn fs_effect() -> @location(0) vec4<f32> {\n    let broken: f32 = vec3<f32>(1.0);\n    return vec4<f32>(broken);\n}\n";
        std::fs::write(&shader_file, broken_wgsl).unwrap();
        let err = watcher
            .reload_from_disk("vignette", &shader_file)
            .expect_err("invalid WGSL must be rejected");
        assert!(
            err.line.is_some() && err.col.is_some(),
            "expected structured line/col in error: {err:?}"
        );
        assert!(err.line.unwrap() >= 1);
        std::thread::sleep(std::time::Duration::from_millis(40));

        {
            let guard = reg.read().unwrap();
            let active = guard.get("vignette").unwrap();
            assert!(active.wgsl.starts_with("// Hot reloaded v2"));
            assert_eq!(active.revision, stable_rev);
        }

        let events = watcher.take_events();
        assert!(events
            .iter()
            .any(|e| matches!(e, HotReloadEvent::Swapped { .. })));
        assert!(events.iter().any(|e| matches!(
            e,
            HotReloadEvent::Rejected {
                error: ShaderCompileError {
                    line: Some(_),
                    col: Some(_),
                    ..
                },
                ..
            }
        )));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
