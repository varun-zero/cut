//! Pure-Rust stateful binding core shared by Node (`napi-rs`), Python (`pyo3`), and JSON ABI callers.

use cut_media::{StillImageFormat, StreamEncodeConfig, VideoExportCodec};
use cut_sdk::{
    bundle, get_compositions, plan_distributed_render, render_media, render_still,
    select_composition, BundleOptions, BundledProject, DistributedAdapterKind,
    DistributedRenderConfig, DistributedRenderPlan, RenderMediaOptions, RenderStillOptions,
    SdkError,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use thiserror::Error;

/// Structured binding error returned across Node/Python/JSON boundaries.
#[derive(Debug, Clone, Error, Serialize, Deserialize, PartialEq, Eq)]
#[error("{code}: {message} (hint: {fix_hint})")]
pub struct BindingError {
    pub code: String,
    pub message: String,
    pub fix_hint: String,
}

impl BindingError {
    #[must_use]
    pub fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        fix_hint: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            fix_hint: fix_hint.into(),
        }
    }

    #[must_use]
    pub fn from_sdk(err: SdkError) -> Self {
        match err {
            SdkError::CompositionNotFound { id, available } => Self::new(
                "COMPOSITION_NOT_FOUND",
                format!("Composition '{id}' not found. Available: {available}"),
                "Call getCompositions(bundleId) and pass one of the returned composition IDs.",
            ),
            SdkError::InvalidArgument(msg) => Self::new(
                "INVALID_ARGUMENT",
                msg,
                "Verify entry path, codec, frame range, or props JSON values.",
            ),
            SdkError::Comp(e) => Self::new(
                "COMPOSITION_ERROR",
                e.to_string(),
                "Fix the TSX/JS syntax or runtime error reported in the source-mapped message.",
            ),
            SdkError::Media(e) => Self::new(
                "MEDIA_ERROR",
                e.to_string(),
                "Check codec selection, output directory permissions, and frame range.",
            ),
            SdkError::Audio(e) => Self::new(
                "AUDIO_ERROR",
                e.to_string(),
                "Verify referenced audio assets exist and use a supported format.",
            ),
            SdkError::Render(e) => Self::new(
                "RENDER_ERROR",
                e.to_string(),
                "Ensure composition dimensions are >= 2x2 and GPU/software backend is available.",
            ),
            SdkError::Io(e) => Self::new(
                "IO_ERROR",
                e.to_string(),
                "Ensure the entry file and output parent directory exist and are accessible.",
            ),
        }
    }
}

/// Request payload for `bundle`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleRequest {
    /// Entry file path on disk (when `virtual_files` is empty) or virtual entry key.
    pub entry_path: String,
    /// Optional in-memory virtual files (`path -> TSX/JS source`).
    #[serde(default)]
    pub virtual_files: BTreeMap<String, String>,
}

/// Handle metadata returned by `bundle`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BundleHandleInfo {
    pub bundle_id: String,
    pub entry_path: String,
    pub fingerprint: String,
}

/// Composition metadata returned by `getCompositions` / `get_compositions`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CompositionSummary {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_in_frames: u64,
    pub default_props_json: String,
    pub schema_json: Option<String>,
    pub folder: Option<String>,
    pub is_still: bool,
}

/// Resolved composition returned by `selectComposition` / `select_composition`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SelectedCompositionSummary {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_in_frames: u64,
    pub props_json: String,
    pub default_props_json: String,
    pub schema_json: Option<String>,
    pub folder: Option<String>,
    pub is_still: bool,
}

/// Request payload for `renderStill` / `render_still`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderStillRequest {
    pub bundle_id: String,
    #[serde(default)]
    pub composition_id: Option<String>,
    #[serde(default)]
    pub input_props_json: Option<String>,
    #[serde(default)]
    pub frame: u64,
    pub output_path: String,
    #[serde(default)]
    pub image_format: Option<String>,
    #[serde(default)]
    pub scale: Option<f64>,
}

/// Result returned by `renderStill` / `render_still`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RenderStillSummary {
    pub output_path: String,
    pub width: u32,
    pub height: u32,
    pub frame: u64,
    pub format: String,
    pub output_sha256: String,
}

/// Request payload for `renderMedia` / `render_media`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderMediaRequest {
    pub bundle_id: String,
    #[serde(default)]
    pub composition_id: Option<String>,
    #[serde(default)]
    pub input_props_json: Option<String>,
    pub output_path: String,
    #[serde(default)]
    pub codec: Option<String>,
    #[serde(default)]
    pub crf: Option<u8>,
    #[serde(default)]
    pub concurrency: Option<u32>,
    #[serde(default)]
    pub scale: Option<f64>,
    #[serde(default)]
    pub muted: bool,
}

/// Result returned by `renderMedia` / `render_media`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RenderMediaSummary {
    pub composition_id: String,
    pub output_path: String,
    pub codec: String,
    pub frames_rendered: u64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub output_sha256: String,
}

/// Request payload for `planDistributedRender` / `plan_distributed_render`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistributedPlanRequest {
    pub bundle_id: String,
    #[serde(default)]
    pub composition_id: Option<String>,
    #[serde(default)]
    pub input_props_json: Option<String>,
    pub adapter: String,
    #[serde(default)]
    pub chunk_size: Option<u32>,
    #[serde(default)]
    pub max_parallel_chunks: Option<u32>,
    #[serde(default)]
    pub worker_memory_mb: Option<u32>,
    #[serde(default)]
    pub worker_vcpus: Option<f64>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub codec: Option<String>,
}

/// Thread-safe handle registry holding compiled [`BundledProject`] instances across FFI calls.
#[derive(Default)]
pub struct BundleRegistry {
    next_id: AtomicU64,
    bundles: Mutex<BTreeMap<String, Arc<BundledProject>>>,
}

impl BundleRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the process-wide default registry used by Node (`napi-rs`) and Python (`pyo3`) bindings.
    pub fn global() -> &'static Self {
        static GLOBAL: OnceLock<BundleRegistry> = OnceLock::new();
        GLOBAL.get_or_init(BundleRegistry::new)
    }

    /// Compiles and registers a composition project, returning an opaque `bundle_id`.
    pub fn bundle(&self, req: BundleRequest) -> Result<BundleHandleInfo, BindingError> {
        let opts = if req.virtual_files.is_empty() {
            BundleOptions::from_entry_file(&req.entry_path).map_err(BindingError::from_sdk)?
        } else {
            BundleOptions::from_virtual_files(req.entry_path.clone(), req.virtual_files)
        };
        let project = bundle(&opts).map_err(BindingError::from_sdk)?;
        let fingerprint = project.fingerprint.clone();
        let entry_path = project.entry_path.clone();
        let seq = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let bundle_id = format!("bundle_{seq}");
        self.bundles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(bundle_id.clone(), Arc::new(project));
        Ok(BundleHandleInfo {
            bundle_id,
            entry_path,
            fingerprint,
        })
    }

    fn get_project(&self, bundle_id: &str) -> Result<Arc<BundledProject>, BindingError> {
        self.bundles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(bundle_id)
            .cloned()
            .ok_or_else(|| {
                BindingError::new(
                    "BUNDLE_NOT_FOUND",
                    format!("Unknown bundle handle '{bundle_id}'."),
                    "Call bundle(...) first and pass the returned bundle_id.",
                )
            })
    }

    /// Lists all `<Composition>` and `<Still>` entries in the bundle.
    pub fn get_compositions(
        &self,
        bundle_id: &str,
        input_props_json: Option<&str>,
    ) -> Result<Vec<CompositionSummary>, BindingError> {
        let project = self.get_project(bundle_id)?;
        let props = parse_props_json(input_props_json)?;
        let comps = get_compositions(&project, &props).map_err(BindingError::from_sdk)?;
        Ok(comps
            .into_iter()
            .map(|c| CompositionSummary {
                id: c.id,
                width: c.width,
                height: c.height,
                fps: c.fps,
                duration_in_frames: c.duration_in_frames,
                default_props_json: serde_json::to_string(&c.default_props)
                    .unwrap_or_else(|_| "{}".to_string()),
                schema_json: c.schema.and_then(|s| serde_json::to_string(&s).ok()),
                folder: c.folder,
                is_still: c.is_still,
            })
            .collect())
    }

    /// Selects a composition by ID and evaluates `calculateMetadata` overrides.
    pub fn select_composition(
        &self,
        bundle_id: &str,
        composition_id: Option<&str>,
        input_props_json: Option<&str>,
    ) -> Result<SelectedCompositionSummary, BindingError> {
        let project = self.get_project(bundle_id)?;
        let props = parse_props_json(input_props_json)?;
        let selected =
            select_composition(&project, composition_id, &props).map_err(BindingError::from_sdk)?;
        Ok(SelectedCompositionSummary {
            id: selected.id,
            width: selected.width,
            height: selected.height,
            fps: selected.fps,
            duration_in_frames: selected.duration_in_frames,
            props_json: serde_json::to_string(&selected.props).unwrap_or_else(|_| "{}".to_string()),
            default_props_json: serde_json::to_string(&selected.default_props)
                .unwrap_or_else(|_| "{}".to_string()),
            schema_json: selected.schema.and_then(|s| serde_json::to_string(&s).ok()),
            folder: selected.folder,
            is_still: selected.is_still,
        })
    }

    /// Renders a single deterministic still image to disk.
    pub fn render_still(
        &self,
        req: RenderStillRequest,
    ) -> Result<RenderStillSummary, BindingError> {
        let project = self.get_project(&req.bundle_id)?;
        let props = parse_props_json(req.input_props_json.as_deref())?;
        let selected = select_composition(&project, req.composition_id.as_deref(), &props)
            .map_err(BindingError::from_sdk)?;
        let output_path = PathBuf::from(&req.output_path);
        let format = parse_still_format(req.image_format.as_deref(), &output_path)?;
        let res = render_still(&RenderStillOptions {
            project: &project,
            composition: &selected,
            frame: req.frame,
            format,
            output_path: &output_path,
            scale: req.scale.unwrap_or(1.0),
        })
        .map_err(BindingError::from_sdk)?;
        Ok(RenderStillSummary {
            output_path: res.output_path.to_string_lossy().to_string(),
            width: res.width,
            height: res.height,
            frame: res.frame,
            format: format.extension().to_string(),
            output_sha256: res.output_sha256,
        })
    }

    /// Renders full media using the parallel deterministic streaming encoder.
    pub fn render_media(
        &self,
        req: RenderMediaRequest,
    ) -> Result<RenderMediaSummary, BindingError> {
        let project = self.get_project(&req.bundle_id)?;
        let props = parse_props_json(req.input_props_json.as_deref())?;
        let selected = select_composition(&project, req.composition_id.as_deref(), &props)
            .map_err(BindingError::from_sdk)?;
        let output_path = PathBuf::from(&req.output_path);
        let codec = parse_video_codec(req.codec.as_deref(), &output_path)?;
        let mut encode = StreamEncodeConfig::new(
            selected.width,
            selected.height,
            selected.fps.round().max(1.0) as u32,
            selected.duration_in_frames.max(1),
            codec,
        );
        encode.crf = req.crf;
        encode.muted = req.muted;
        if let Some(conc) = req.concurrency {
            encode.concurrency = (conc as usize).max(1);
        }
        if let Some(scale) = req.scale {
            encode.scale = scale;
        }
        let res = render_media(
            &RenderMediaOptions {
                project: &project,
                composition: &selected,
                output_path: &output_path,
                encode,
                cache: None,
                cancel: None,
            },
            |_| {},
        )
        .map_err(BindingError::from_sdk)?;
        Ok(RenderMediaSummary {
            composition_id: res.composition_id,
            output_path: res
                .report
                .output_paths
                .first()
                .map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
            codec: res.report.codec.as_str().to_string(),
            frames_rendered: res.report.frames_rendered,
            width: res.report.width,
            height: res.report.height,
            fps: res.report.fps,
            output_sha256: res.report.output_sha256,
        })
    }

    /// Plans a distributed chunk-and-stitch render and computes a deterministic cost estimate.
    pub fn plan_distributed_render(
        &self,
        req: DistributedPlanRequest,
    ) -> Result<DistributedRenderPlan, BindingError> {
        let project = self.get_project(&req.bundle_id)?;
        let props = parse_props_json(req.input_props_json.as_deref())?;
        let selected = select_composition(&project, req.composition_id.as_deref(), &props)
            .map_err(BindingError::from_sdk)?;
        let adapter =
            DistributedAdapterKind::parse(&req.adapter).map_err(BindingError::from_sdk)?;
        let codec = parse_video_codec(req.codec.as_deref(), &PathBuf::from("out.mp4"))?;
        let encode = StreamEncodeConfig::new(
            selected.width,
            selected.height,
            selected.fps.round().max(1.0) as u32,
            selected.duration_in_frames.max(1),
            codec,
        );
        let mut dist_cfg = DistributedRenderConfig {
            adapter,
            ..DistributedRenderConfig::default()
        };
        if let Some(cs) = req.chunk_size {
            dist_cfg.chunk_size = (cs as usize).max(1);
        }
        if let Some(par) = req.max_parallel_chunks {
            dist_cfg.max_parallel_chunks = (par as usize).max(1);
        }
        if let Some(mem) = req.worker_memory_mb {
            dist_cfg.worker_memory_mb = mem.max(128);
        }
        if let Some(vcpus) = req.worker_vcpus {
            dist_cfg.worker_vcpus = vcpus;
        }
        if let Some(region) = req.region {
            dist_cfg.region = region;
        }
        if let Some(target) = req.target {
            dist_cfg.target = target;
        }
        plan_distributed_render(&project, &selected, &encode, &dist_cfg)
            .map_err(BindingError::from_sdk)
    }

    /// Releases a bundle handle from memory.
    #[must_use]
    pub fn drop_bundle(&self, bundle_id: &str) -> bool {
        self.bundles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(bundle_id)
            .is_some()
    }
}

/// Language-agnostic JSON dispatcher accepting both camelCase (Node) and snake_case (Python) method names.
#[must_use]
pub fn dispatch_json(registry: &BundleRegistry, method: &str, params_json: &str) -> Value {
    let parsed: Result<Value, _> = if params_json.trim().is_empty() {
        Ok(json!({}))
    } else {
        serde_json::from_str(params_json)
    };
    let params = match parsed {
        Ok(v) => v,
        Err(e) => {
            return json!({
                "ok": false,
                "error": BindingError::new(
                    "INVALID_JSON",
                    format!("Malformed params JSON: {e}"),
                    "Pass a valid JSON object matching the method parameter schema."
                )
            });
        }
    };

    let outcome: Result<Value, BindingError> = match method {
        "bundle" => serde_json::from_value::<BundleRequest>(params)
            .map_err(|e| {
                BindingError::new(
                    "INVALID_ARGUMENT",
                    format!("Invalid bundle params: {e}"),
                    "Pass { \"entry_path\": \"index.tsx\", \"virtual_files\": { ... } }.",
                )
            })
            .and_then(|r| registry.bundle(r))
            .map(|out| json!(out)),
        "getCompositions" | "get_compositions" => {
            let bundle_id = params
                .get("bundle_id")
                .or_else(|| params.get("bundleId"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let props = params
                .get("input_props_json")
                .or_else(|| params.get("inputPropsJson"))
                .and_then(Value::as_str);
            registry
                .get_compositions(bundle_id, props)
                .map(|out| json!(out))
        }
        "selectComposition" | "select_composition" => {
            let bundle_id = params
                .get("bundle_id")
                .or_else(|| params.get("bundleId"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let comp_id = params
                .get("composition_id")
                .or_else(|| params.get("compositionId"))
                .and_then(Value::as_str);
            let props = params
                .get("input_props_json")
                .or_else(|| params.get("inputPropsJson"))
                .and_then(Value::as_str);
            registry
                .select_composition(bundle_id, comp_id, props)
                .map(|out| json!(out))
        }
        "renderStill" | "render_still" => serde_json::from_value::<RenderStillRequest>(params)
            .map_err(|e| {
                BindingError::new(
                    "INVALID_ARGUMENT",
                    format!("Invalid renderStill params: {e}"),
                    "Pass { \"bundle_id\": \"...\", \"output_path\": \"still.png\", \"frame\": 0 }.",
                )
            })
            .and_then(|r| registry.render_still(r))
            .map(|out| json!(out)),
        "renderMedia" | "render_media" => serde_json::from_value::<RenderMediaRequest>(params)
            .map_err(|e| {
                BindingError::new(
                    "INVALID_ARGUMENT",
                    format!("Invalid renderMedia params: {e}"),
                    "Pass { \"bundle_id\": \"...\", \"output_path\": \"out.apng\", \"codec\": \"apng\" }.",
                )
            })
            .and_then(|r| registry.render_media(r))
            .map(|out| json!(out)),
        "planDistributedRender" | "plan_distributed_render" => {
            serde_json::from_value::<DistributedPlanRequest>(params)
                .map_err(|e| {
                    BindingError::new(
                        "INVALID_ARGUMENT",
                        format!("Invalid planDistributedRender params: {e}"),
                        "Pass { \"bundle_id\": \"...\", \"adapter\": \"aws_lambda\" }.",
                    )
                })
                .and_then(|r| registry.plan_distributed_render(r))
                .map(|out| json!(out))
        }
        "dropBundle" | "drop_bundle" => {
            let bundle_id = params
                .get("bundle_id")
                .or_else(|| params.get("bundleId"))
                .and_then(Value::as_str)
                .unwrap_or("");
            Ok(json!({ "dropped": registry.drop_bundle(bundle_id) }))
        }
        other => Err(BindingError::new(
            "UNKNOWN_METHOD",
            format!("Unknown binding method '{other}'."),
            "Supported methods: bundle, getCompositions, selectComposition, renderMedia, renderStill, planDistributedRender, dropBundle.",
        )),
    };

    match outcome {
        Ok(result) => json!({ "ok": true, "result": result }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

fn parse_props_json(raw: Option<&str>) -> Result<Value, BindingError> {
    match raw {
        None => Ok(json!({})),
        Some(s) if s.trim().is_empty() => Ok(json!({})),
        Some(s) => serde_json::from_str(s).map_err(|e| {
            BindingError::new(
                "INVALID_PROPS_JSON",
                format!("Failed to parse input_props JSON: {e}"),
                "Provide a valid JSON object string such as '{\"title\":\"Hello\"}'.",
            )
        }),
    }
}

fn parse_still_format(
    explicit: Option<&str>,
    output_path: &std::path::Path,
) -> Result<StillImageFormat, BindingError> {
    if let Some(raw) = explicit {
        return StillImageFormat::parse(raw).map_err(|e| {
            BindingError::new(
                "INVALID_IMAGE_FORMAT",
                e.to_string(),
                "Supported still formats: png, jpeg, tiff, exr, webp.",
            )
        });
    }
    let ext = output_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");
    StillImageFormat::parse(ext).or(Ok(StillImageFormat::Png))
}

fn parse_video_codec(
    explicit: Option<&str>,
    output_path: &std::path::Path,
) -> Result<VideoExportCodec, BindingError> {
    if let Some(raw) = explicit {
        return VideoExportCodec::parse(raw).map_err(|e| {
            BindingError::new(
                "INVALID_CODEC",
                e.to_string(),
                "Supported codecs: h264, h265, av1, vp9, prores422, prores4444, dnxhr, gif, apng, webp, png, jpeg, tiff, exr, wav, mp3, aac, flac, opus.",
            )
        });
    }
    Ok(VideoExportCodec::infer_from_path(output_path))
}
