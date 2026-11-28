#![forbid(unsafe_code)]

//! Programmatic Rust SDK for CUT (`cut-sdk`).
//!
//! Exposes deterministic bundling, composition discovery/selection, parallel streaming media
//! rendering, still image rendering, and timeline rendering:
//! - [`bundle`]
//! - [`get_compositions`]
//! - [`select_composition`]
//! - [`render_media`]
//! - [`render_still`]
//! - [`render_timeline`]

pub mod distributed;

#[cfg(test)]
mod tests;

pub use distributed::{
    compute_chunk_frames_sha256, estimate_distributed_cost, hmac_sha256_bytes,
    partition_frames_into_chunks, plan_distributed_render, render_media_distributed,
    AwsLambdaWorkerAdapter, ChunkRenderResult, ChunkSpec, CloudRunWorkerAdapter, CostEstimate,
    DistributedAdapterKind, DistributedProgress, DistributedRenderConfig, DistributedRenderOptions,
    DistributedRenderPlan, DistributedRenderReport, DistributedWorker, DistributedWorkerError,
    DockerWorkerAdapter, LocalInProcessWorker, RetryPolicy, VercelSandboxWorkerAdapter,
    WorkerInvocationSpec,
};

use cut_audio::mixer::{mix_timeline, FileAudioSource};
use cut_audio::AudioBuffer;
use cut_comp::{
    mix_composition_audio, render_compiled_frame, AssetPrefetchCache, AudioDirective, CompError,
    CompiledComposition, CompiledFrameParams, CompositionMeta, RuntimeConfig, VideoConfig,
};
use cut_core::Timeline;
use cut_gfx::FontManager;
use cut_media::{
    chapters_from_timeline_markers, encode_still_rgba, sha256_hex, stream_encode_frames,
    MediaError, RenderCache, StillImageFormat, StreamEncodeConfig, StreamEncodeReport,
    StreamProgress, VideoExportCodec,
};
use cut_render::{
    Compositor, ProceduralFrameSource, RenderBackendPreference, RenderConfig, RenderQuality,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use thiserror::Error;

/// Errors returned by `cut-sdk` operations.
#[derive(Debug, Error)]
pub enum SdkError {
    #[error("Composition engine error: {0}")]
    Comp(#[from] CompError),
    #[error("Media encode/decode error: {0}")]
    Media(#[from] MediaError),
    #[error("Audio engine error: {0}")]
    Audio(#[from] cut_audio::AudioError),
    #[error("Render compositor error: {0}")]
    Render(#[from] cut_render::RenderError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Composition '{id}' not found. Available compositions: {available}")]
    CompositionNotFound { id: String, available: String },
    #[error("Invalid SDK argument: {0}")]
    InvalidArgument(String),
}

/// Input specification for [`bundle`].
#[derive(Debug, Clone)]
pub struct BundleOptions {
    /// Entry module path (relative to `root_dir`, or key inside `virtual_files`).
    pub entry_path: String,
    /// Optional disk root directory containing source modules and `public/` assets.
    pub root_dir: Option<PathBuf>,
    /// Optional in-memory virtual source files (`path -> TSX/JS source`).
    pub virtual_files: BTreeMap<String, String>,
    /// Runtime execution configuration (timeouts, preview scale).
    pub runtime_config: RuntimeConfig,
}

impl BundleOptions {
    /// Creates bundle options pointing at an entry file on disk.
    pub fn from_entry_file(entry_file: impl AsRef<Path>) -> Result<Self, SdkError> {
        let entry = entry_file.as_ref();
        let parent = entry
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let file_name = entry
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| {
                SdkError::InvalidArgument(format!("Invalid entry path '{}'.", entry.display()))
            })?
            .to_string();
        let mut virtual_files = BTreeMap::new();
        collect_source_files(&parent, &parent, &mut virtual_files)?;
        if !virtual_files.contains_key(&file_name) && entry.exists() {
            virtual_files.insert(file_name.clone(), std::fs::read_to_string(entry)?);
        }
        Ok(Self {
            entry_path: file_name,
            root_dir: Some(parent),
            virtual_files,
            runtime_config: RuntimeConfig::default(),
        })
    }

    /// Creates bundle options from an in-memory map of virtual TSX/JS files.
    #[must_use]
    pub fn from_virtual_files(
        entry_path: impl Into<String>,
        virtual_files: BTreeMap<String, String>,
    ) -> Self {
        Self {
            entry_path: entry_path.into(),
            root_dir: None,
            virtual_files,
            runtime_config: RuntimeConfig::default(),
        }
    }
}

fn collect_source_files(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, String>,
) -> Result<(), SdkError> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "node_modules" || name_str == "target" || name_str.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_source_files(root, &path, out)?;
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            if matches!(ext, "ts" | "tsx" | "js" | "jsx" | "mjs" | "json") {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                if let Ok(content) = std::fs::read_to_string(&path) {
                    out.insert(rel, content);
                }
            }
        }
    }
    Ok(())
}

/// Transpiled, content-fingerprinted composition bundle returned by [`bundle`].
#[derive(Debug, Clone)]
pub struct BundledProject {
    pub entry_path: String,
    pub root_dir: Option<PathBuf>,
    pub compiled: CompiledComposition,
    pub fingerprint: String,
}

/// Compiles and bundles a TSX/JS composition entry into a reusable [`BundledProject`].
pub fn bundle(options: &BundleOptions) -> Result<BundledProject, SdkError> {
    let compiled = CompiledComposition::from_virtual_files(
        &options.entry_path,
        &options.virtual_files,
        options.root_dir.as_deref(),
        options.runtime_config.clone(),
    )?;

    let mut fp_material = Vec::new();
    fp_material.extend_from_slice(options.entry_path.as_bytes());
    for (k, v) in &options.virtual_files {
        fp_material.push(0);
        fp_material.extend_from_slice(k.as_bytes());
        fp_material.push(0);
        fp_material.extend_from_slice(v.as_bytes());
    }
    let fingerprint = sha256_hex(&fp_material);

    Ok(BundledProject {
        entry_path: options.entry_path.clone(),
        root_dir: options.root_dir.clone(),
        compiled,
        fingerprint,
    })
}

/// Lists all `<Composition>` and `<Still>` definitions registered in a [`BundledProject`].
pub fn get_compositions(
    project: &BundledProject,
    input_props: &Value,
) -> Result<Vec<CompositionMeta>, SdkError> {
    Ok(project.compiled.list_compositions(input_props)?)
}

/// Fully resolved composition metadata (after `defaultProps` + `inputProps` + `calculateMetadata`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectedComposition {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_in_frames: u64,
    pub props: Value,
    pub default_props: Value,
    pub schema: Option<Value>,
    pub folder: Option<String>,
    pub is_still: bool,
}

/// Selects a single composition by ID (or the first registered composition when `id` is `None`),
/// resolving its effective metadata and merged props via `calculateMetadata`.
pub fn select_composition(
    project: &BundledProject,
    composition_id: Option<&str>,
    input_props: &Value,
) -> Result<SelectedComposition, SdkError> {
    let list = get_compositions(project, input_props)?;
    let chosen = match composition_id {
        Some(target) => list
            .iter()
            .find(|c| c.id == target)
            .cloned()
            .ok_or_else(|| {
                let avail = list
                    .iter()
                    .map(|c| c.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                SdkError::CompositionNotFound {
                    id: target.to_string(),
                    available: avail,
                }
            })?,
        None => list
            .into_iter()
            .next()
            .ok_or_else(|| SdkError::CompositionNotFound {
                id: "<default>".into(),
                available: "<none>".into(),
            })?,
    };

    let merged_props = merge_props(&chosen.default_props, input_props);

    // Evaluate frame 0 to pick up any `calculateMetadata` overrides.
    let eval0 = project
        .compiled
        .evaluate_frame(Some(&chosen.id), 0, &merged_props, None)?;

    Ok(SelectedComposition {
        id: chosen.id,
        width: eval0.config.width.max(2),
        height: eval0.config.height.max(2),
        fps: eval0.config.fps.max(1.0),
        duration_in_frames: eval0.config.duration_in_frames.max(1),
        props: merged_props,
        default_props: chosen.default_props,
        schema: chosen.schema,
        folder: chosen.folder,
        is_still: chosen.is_still,
    })
}

fn merge_props(defaults: &Value, overrides: &Value) -> Value {
    match (defaults, overrides) {
        (Value::Object(d), Value::Object(o)) => {
            let mut merged = d.clone();
            for (k, v) in o {
                merged.insert(k.clone(), v.clone());
            }
            Value::Object(merged)
        }
        (_, Value::Null) => defaults.clone(),
        (_, o) => o.clone(),
    }
}

/// Options for [`render_still`].
pub struct RenderStillOptions<'a> {
    pub project: &'a BundledProject,
    pub composition: &'a SelectedComposition,
    pub frame: u64,
    pub format: StillImageFormat,
    pub output_path: &'a Path,
    pub scale: f64,
}

/// Summary returned by [`render_still`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderStillResult {
    pub output_path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub frame: u64,
    pub format: StillImageFormat,
    pub output_sha256: String,
}

/// Evaluates and renders a single composition frame to a deterministic still image file.
pub fn render_still(options: &RenderStillOptions<'_>) -> Result<RenderStillResult, SdkError> {
    let mut fonts = FontManager::new(false, None);
    let mut assets = AssetPrefetchCache::default();
    if let Some(ref root) = options.project.root_dir {
        assets = assets.with_static_root(root);
    }

    let cfg_override = VideoConfig {
        id: options.composition.id.clone(),
        width: options.composition.width,
        height: options.composition.height,
        fps: options.composition.fps,
        duration_in_frames: options.composition.duration_in_frames,
    };

    let rendered = render_compiled_frame(
        &options.project.compiled,
        &CompiledFrameParams {
            composition_id: Some(&options.composition.id),
            frame: options.frame,
            input_props: &options.composition.props,
            config_override: Some(&cfg_override),
        },
        &mut fonts,
        &mut assets,
        None,
    )?;

    let scale = if options.scale.is_finite() && options.scale > 0.0 {
        options.scale.clamp(0.05, 8.0)
    } else {
        1.0
    };
    let (out_w, out_h, final_rgba) = if (scale - 1.0).abs() > 1e-6 {
        let w = ((f64::from(rendered.image.width) * scale).round() as u32).max(2);
        let h = ((f64::from(rendered.image.height) * scale).round() as u32).max(2);
        let scaled = cut_media::scale_rgba_bilinear(
            rendered.image.width,
            rendered.image.height,
            &rendered.image.rgba,
            w,
            h,
        );
        (w, h, scaled)
    } else {
        (
            rendered.image.width,
            rendered.image.height,
            rendered.image.rgba,
        )
    };

    let sha = encode_still_rgba(
        options.format,
        out_w,
        out_h,
        &final_rgba,
        options.output_path,
    )?;

    Ok(RenderStillResult {
        output_path: options.output_path.to_path_buf(),
        width: out_w,
        height: out_h,
        frame: options.frame,
        format: options.format,
        output_sha256: sha,
    })
}

/// Options for [`render_media`].
pub struct RenderMediaOptions<'a> {
    pub project: &'a BundledProject,
    pub composition: &'a SelectedComposition,
    pub output_path: &'a Path,
    pub encode: StreamEncodeConfig,
    pub cache: Option<&'a RenderCache>,
    pub cancel: Option<&'a Arc<AtomicBool>>,
}

/// Summary returned by [`render_media`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderMediaResult {
    pub composition_id: String,
    pub report: StreamEncodeReport,
}

/// Renders a selected composition with parallel workers, deterministic audio mixdown,
/// content-addressed frame caching, cancellation, and zero-temp-file streaming encoding.
pub fn render_media<P>(
    options: &RenderMediaOptions<'_>,
    on_progress: P,
) -> Result<RenderMediaResult, SdkError>
where
    P: FnMut(StreamProgress),
{
    let mut cfg = options.encode.clone();
    if cfg.width == 0 {
        cfg.width = options.composition.width;
    }
    if cfg.height == 0 {
        cfg.height = options.composition.height;
    }
    if cfg.fps == 0 {
        cfg.fps = options.composition.fps.round().max(1.0) as u32;
    }
    if cfg.total_frames == 0 {
        cfg.total_frames = options.composition.duration_in_frames.max(1);
    }

    let props_str = serde_json::to_string(&options.composition.props).unwrap_or_default();
    cfg.scene_fingerprint = sha256_hex(
        format!(
            "{}:{}:{}",
            options.project.fingerprint, options.composition.id, props_str
        )
        .as_bytes(),
    );

    let cfg_override = VideoConfig {
        id: options.composition.id.clone(),
        width: cfg.width,
        height: cfg.height,
        fps: f64::from(cfg.fps),
        duration_in_frames: cfg.total_frames,
    };

    // Collect audio directives deterministically if audio is requested and codec carries audio.
    let audio_buffer: Option<AudioBuffer> = if !cfg.muted
        && (cfg.codec.is_audio_only()
            || matches!(
                cfg.codec,
                VideoExportCodec::H264
                    | VideoExportCodec::H265
                    | VideoExportCodec::Av1
                    | VideoExportCodec::Vp9
                    | VideoExportCodec::ProRes422
                    | VideoExportCodec::ProRes4444
                    | VideoExportCodec::DnxHr
            )) {
        let frames = cfg.resolved_frames()?;
        let mut per_frame_dirs: Vec<Vec<AudioDirective>> = Vec::with_capacity(frames.len());
        let mut any_audio = false;
        for &f in &frames {
            let eval = options.project.compiled.evaluate_frame(
                Some(&options.composition.id),
                f,
                &options.composition.props,
                Some(&cfg_override),
            )?;
            if !eval.audio_directives.is_empty() {
                any_audio = true;
            }
            per_frame_dirs.push(eval.audio_directives);
        }
        if any_audio {
            let mixed = mix_composition_audio(
                &per_frame_dirs,
                f64::from(cfg.fps),
                options.project.root_dir.as_deref(),
            )?;
            Some(mixed)
        } else {
            None
        }
    } else {
        None
    };

    let compiled = &options.project.compiled;
    let comp_id = options.composition.id.as_str();
    let props = &options.composition.props;
    let root_dir = options.project.root_dir.as_deref();

    let report = stream_encode_frames(
        &cfg,
        options.output_path,
        audio_buffer.as_ref(),
        options.cache,
        options.cancel,
        |frame_idx| {
            let mut fonts = FontManager::new(false, None);
            let mut assets = AssetPrefetchCache::default();
            if let Some(root) = root_dir {
                assets = assets.with_static_root(root);
            }
            let rendered = render_compiled_frame(
                compiled,
                &CompiledFrameParams {
                    composition_id: Some(comp_id),
                    frame: frame_idx,
                    input_props: props,
                    config_override: Some(&cfg_override),
                },
                &mut fonts,
                &mut assets,
                None,
            )
            .map_err(|e| {
                MediaError::Ffmpeg(format!(
                    "Composition render error at frame {frame_idx}: {e}"
                ))
            })?;
            Ok(rendered.image.rgba)
        },
        on_progress,
    )?;

    Ok(RenderMediaResult {
        composition_id: options.composition.id.clone(),
        report,
    })
}

/// Options for [`render_timeline`].
pub struct RenderTimelineOptions<'a> {
    pub timeline: &'a Timeline,
    pub output_path: &'a Path,
    pub encode: StreamEncodeConfig,
    pub chapters_from_markers: bool,
    pub cache: Option<&'a RenderCache>,
    pub cancel: Option<&'a Arc<AtomicBool>>,
}

/// Renders a `cut-core::Timeline` using the `cut-render` compositor, `cut-audio` multitrack mixer,
/// and zero-temp-file parallel streaming encoder.
pub fn render_timeline<P>(
    options: &RenderTimelineOptions<'_>,
    on_progress: P,
) -> Result<StreamEncodeReport, SdkError>
where
    P: FnMut(StreamProgress),
{
    let total_frames = if options.encode.total_frames > 0 {
        options.encode.total_frames
    } else {
        options
            .timeline
            .clips
            .iter()
            .map(cut_core::Clip::end_frame)
            .max()
            .unwrap_or(0)
    };
    if total_frames == 0 {
        return Err(SdkError::Media(MediaError::EmptyTimeline));
    }

    let mut cfg = options.encode.clone();
    cfg.width = if cfg.width > 0 {
        cfg.width
    } else {
        options.timeline.width
    };
    cfg.height = if cfg.height > 0 {
        cfg.height
    } else {
        options.timeline.height
    };
    cfg.fps = if cfg.fps > 0 {
        cfg.fps
    } else {
        options.timeline.fps.max(1)
    };
    cfg.total_frames = total_frames;

    if options.chapters_from_markers && !options.timeline.markers.is_empty() {
        cfg.chapters = chapters_from_timeline_markers(options.timeline, total_frames);
    }

    let tl_json = serde_json::to_string(options.timeline).unwrap_or_default();
    cfg.scene_fingerprint = sha256_hex(tl_json.as_bytes());

    let has_audio = options.timeline.tracks.iter().any(|t| {
        t.kind == cut_core::TrackKind::Audio
            && options.timeline.clips.iter().any(|c| c.track_id == t.id)
    });
    let audio_buf = if has_audio && !cfg.muted {
        let mut src = FileAudioSource::default();
        Some(mix_timeline(options.timeline, &mut src)?)
    } else {
        None
    };

    let compositor = Mutex::new(Compositor::new(RenderConfig {
        quality: RenderQuality::Full,
        backend: RenderBackendPreference::default(),
        ..RenderConfig::default()
    })?);
    let timeline = options.timeline;

    let report = stream_encode_frames(
        &cfg,
        options.output_path,
        audio_buf.as_ref(),
        options.cache,
        options.cancel,
        |frame_idx| {
            let mut guard = compositor
                .lock()
                .map_err(|_| MediaError::Ffmpeg("Compositor mutex poisoned.".into()))?;
            let mut source = ProceduralFrameSource;
            let frame = guard
                .render_frame(timeline, frame_idx, &mut source)
                .map_err(|e| {
                    MediaError::Ffmpeg(format!("Compositor error at frame {frame_idx}: {e}"))
                })?;
            Ok(frame.frame.rgba)
        },
        on_progress,
    )?;

    Ok(report)
}
