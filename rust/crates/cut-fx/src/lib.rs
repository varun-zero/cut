#![forbid(unsafe_code)]

pub mod color;
pub mod lut;
pub mod masks;
pub mod oracle;
pub mod plugin;
pub mod scopes;
pub mod transitions;

pub use color::{
    apply_color_curves, apply_color_wheels, apply_hsl_qualifier, apply_tone_mapping,
    auto_white_balance, bake_color_grade_lut3d, clog_to_linear, color_match,
    evaluate_color_grade_working_linear, hlg_to_linear, input_to_working_linear, linear_to_clog,
    linear_to_hlg, linear_to_logc3, linear_to_pq, linear_to_rec2020, linear_to_rec709,
    linear_to_slog3, linear_to_srgb, linear_to_vlog, logc3_to_linear, pq_to_linear,
    rec2020_to_linear, rec709_to_linear, slog3_to_linear, srgb_to_linear, vlog_to_linear,
    working_linear_to_space,
};
pub use lut::{CubeLut, CubeLutKind, LutError};
pub use masks::{evaluate_clip_masks, evaluate_mask_vertices, rasterize_single_mask};
pub use plugin::{
    builtin_effects, validate_wgsl, EffectManifest, EffectParamSpec, EffectParamType,
    EffectRegistry, HotReloadEvent, HotReloadWatcher, RegisteredEffect, ShaderCompileError,
};
pub use scopes::{
    compute_histogram, compute_rgb_parade, compute_vectorscope, compute_waveform, encode_scope_png,
    HistogramData, ParadeStats, ScopeImage, VectorscopeStats, WaveformStats,
};
pub use transitions::{
    builtin_transitions, evaluate_transition_linear_cpu, transition_shader_id,
    RegisteredTransition, TransitionHotReloadEvent, TransitionHotReloadWatcher, TransitionManifest,
    TransitionRegistry,
};

/// Built-in GPU WGSL source for single-pass 3D tetrahedral LUT color grading.
pub const COLOR_GRADE_WGSL: &str = include_str!("../shaders/color_grade.wgsl");
