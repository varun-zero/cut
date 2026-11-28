#![forbid(unsafe_code)]

//! Clean-room programmable TSX/JS video composition engine (`cut-comp`).
//!
//! - JS runtime: `boa_engine` (pure Rust, `#![forbid(unsafe_code)]`-compatible, zero C/FFI toolchain,
//!   `Unlicense OR MIT`).
//! - TS/TSX transpiler: `oxc` (MIT, native TypeScript + JSX transform + source-map generation).
//! - Layout engine: `taffy` (MIT, deterministic CSS Flexbox layout).

pub mod error;
pub mod hot_reload;
pub mod html_layer;
pub mod layout;
pub mod math;
pub mod render;
pub mod runtime;
pub mod scene;
pub mod scene3d;
pub mod schema;
pub mod stdlib;
pub mod templates;
pub mod transpile;

#[cfg(test)]
mod tests;

pub use error::{CompError, DeterminismWarning, SourceLocation};
pub use hot_reload::{CompositionHotReloader, HotReloadOutcome};
pub use html_layer::{render_html_layer_node, FallbackHtmlRenderer, HtmlLayerRenderer};
pub use layout::{compute_scene_layout, compute_scene_layout_with_fonts, LaidOutNode, LayoutRect};
pub use math::{
    format_rgba_css, interpolate, interpolate_colors, measure_spring, parse_css_color, random,
    spring, Easing, ExtrapolateMode, SpringConfig,
};
pub use render::{render_laid_out_scene, VideoFrameProvider};
pub use runtime::{CompiledComposition, RuntimeConfig};
pub use scene::{
    AssetPrefetchCache, AudioDirective, Camera3DProps, CanvasDrawOp, CompositionMeta, CssLength,
    FrameEvaluation, HtmlLayerNodeProps, Light3DProps, LightLeakNodeProps, MediaNodeProps,
    Mesh3DProps, NodeStyle, ParticleFieldNodeProps, PostProcessNodeProps, RichTextSpan,
    Scene3DNodeProps, SceneNode, SvgDocNodeProps, SvgPathNodeProps, TransitionNodeProps,
    VideoConfig,
};
pub use scene3d::{parse_gltf_meshes, render_scene3d, Triangle3D};
pub use schema::{
    extract_sequence_spans, validate_props_against_schema, write_back_default_props,
    write_back_sequence_timing, SequenceSpan,
};
pub use stdlib::{
    audio_buffer_to_summary, create_tiktok_style_captions, default_google_fonts_cache_dir,
    evolve_path, fill_text_box, fit_text, get_audio_data, get_bounding_box, get_length,
    get_point_at_length, get_tangent_at_length, get_video_metadata, get_waveform_portion,
    interpolate_path, load_font_deterministic, make_arrow, make_circle, make_ellipse, make_heart,
    make_pie, make_polygon, make_rect, make_star, make_triangle, measure_text,
    mix_composition_audio, noise2d, noise3d, noise4d, parse_path, parse_srt, parse_vtt,
    reverse_path, scale_path, serialize_instructions, serialize_srt, serialize_vtt, synthesize_sfx,
    translate_path, visualize_audio, warp_path, AudioDataSummary, CaptionEntry, EvolvePathResult,
    FillTextBoxState, FitTextResult, LoadedFontInfo, PathBoundingBox, PathInstruction, PathPoint,
    SfxPreset, ShapeGeometry, TextMetrics, TikTokPage, TikTokToken, VideoMetadata,
};
pub use templates::{
    builtin_templates, get_template, list_template_summaries, TemplateInfo, TemplateSummary,
};
pub use transpile::{
    compile_module_bundle, lint_source_determinism, transpile_single_module, ModuleBundle,
    SourceMapData, SourceMapToken, TranspiledModule,
};

use cut_gfx::{FontManager, RgbaBuffer};
use std::collections::BTreeMap;
use std::path::Path;

/// Full rendered composition frame with scene evaluation metadata and deterministic straight RGBA8 pixels.
#[derive(Debug, Clone)]
pub struct RenderedCompositionFrame {
    pub evaluation: FrameEvaluation,
    pub layout: LaidOutNode,
    pub image: RgbaBuffer,
}

/// High-level request to evaluate, lay out, and render a TSX/JS composition at a single frame.
pub struct CompositionRenderRequest<'a> {
    pub entry_path: &'a str,
    pub virtual_files: &'a BTreeMap<String, String>,
    pub root_dir: Option<&'a Path>,
    pub composition_id: Option<&'a str>,
    pub frame: u64,
    pub input_props: &'a serde_json::Value,
    pub config_override: Option<&'a VideoConfig>,
    pub runtime_config: RuntimeConfig,
}

/// Evaluates, lays out via `taffy`, and renders a TSX/JS composition deterministically at `frame`.
pub fn render_composition_frame(
    req: &CompositionRenderRequest<'_>,
    fonts: &mut FontManager,
    assets: &mut AssetPrefetchCache,
    video_provider: Option<&mut dyn VideoFrameProvider>,
) -> Result<RenderedCompositionFrame, CompError> {
    let compiled = CompiledComposition::from_virtual_files(
        req.entry_path,
        req.virtual_files,
        req.root_dir,
        req.runtime_config.clone(),
    )?;
    render_compiled_frame(
        &compiled,
        &CompiledFrameParams {
            composition_id: req.composition_id,
            frame: req.frame,
            input_props: req.input_props,
            config_override: req.config_override,
        },
        fonts,
        assets,
        video_provider,
    )
}

/// Evaluates, lays out, and renders a composition frame using default deterministic fonts and prefetch cache.
pub fn render_composition_frame_headless(
    req: &CompositionRenderRequest<'_>,
) -> Result<RenderedCompositionFrame, CompError> {
    let mut fonts = FontManager::new(false, None);
    let mut assets = AssetPrefetchCache::default();
    if let Some(root) = req.root_dir {
        assets = assets.with_static_root(root);
    }
    render_composition_frame(req, &mut fonts, &mut assets, None)
}

/// Parameters for evaluating and rendering a precompiled `CompiledComposition` at a single frame.
pub struct CompiledFrameParams<'a> {
    pub composition_id: Option<&'a str>,
    pub frame: u64,
    pub input_props: &'a serde_json::Value,
    pub config_override: Option<&'a VideoConfig>,
}

/// Renders an already-compiled `CompiledComposition` at the requested frame.
pub fn render_compiled_frame(
    compiled: &CompiledComposition,
    params: &CompiledFrameParams<'_>,
    fonts: &mut FontManager,
    assets: &mut AssetPrefetchCache,
    video_provider: Option<&mut dyn VideoFrameProvider>,
) -> Result<RenderedCompositionFrame, CompError> {
    let evaluation = compiled.evaluate_frame(
        params.composition_id,
        params.frame,
        params.input_props,
        params.config_override,
    )?;
    let width = evaluation.config.width.max(2);
    let height = evaluation.config.height.max(2);
    let layout = compute_scene_layout_with_fonts(&evaluation.root, width, height, fonts)?;
    let image = render_laid_out_scene(&layout, width, height, fonts, assets, video_provider)?;
    Ok(RenderedCompositionFrame {
        evaluation,
        layout,
        image,
    })
}

/// Deterministic FNV-1a 64-bit hash of an RGBA buffer for determinism verification tests.
pub fn rgba_hash(buf: &RgbaBuffer) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in buf.width.to_le_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    for b in buf.height.to_le_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    for &b in &buf.rgba {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}
