//! Node.js N-API (`napi-rs`) entry points for `@cut-video/sdk`.
//!
//! Enabled via `--features node-napi`. All FFI `unsafe` code is confined to `#[napi]` macro
//! expansion; no hand-written `unsafe` blocks exist in this module.

use crate::api::{
    BindingError, BundleRegistry, BundleRequest, DistributedPlanRequest, RenderMediaRequest,
    RenderStillRequest,
};
use napi::bindgen_prelude::{Error as NapiError, Result as NapiResult};
use napi_derive::napi;
use std::collections::BTreeMap;

fn map_err(err: BindingError) -> NapiError {
    NapiError::from_reason(serde_json::to_string(&err).unwrap_or_else(|_| err.to_string()))
}

#[napi(object)]
pub struct JsBundleOptions {
    pub entry_path: String,
    pub virtual_files_json: Option<String>,
}

#[napi(object)]
pub struct JsBundleHandle {
    pub bundle_id: String,
    pub entry_path: String,
    pub fingerprint: String,
}

#[napi(object)]
pub struct JsCompositionMeta {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_in_frames: f64,
    pub default_props_json: String,
    pub schema_json: Option<String>,
    pub folder: Option<String>,
    pub is_still: bool,
}

#[napi(object)]
pub struct JsSelectedComposition {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_in_frames: f64,
    pub props_json: String,
    pub default_props_json: String,
    pub schema_json: Option<String>,
    pub folder: Option<String>,
    pub is_still: bool,
}

#[napi(object)]
pub struct JsRenderStillOptions {
    pub bundle_id: String,
    pub composition_id: Option<String>,
    pub input_props_json: Option<String>,
    pub frame: Option<u32>,
    pub output_path: String,
    pub image_format: Option<String>,
    pub scale: Option<f64>,
}

#[napi(object)]
pub struct JsRenderStillResult {
    pub output_path: String,
    pub width: u32,
    pub height: u32,
    pub frame: f64,
    pub format: String,
    pub output_sha256: String,
}

#[napi(object)]
pub struct JsRenderMediaOptions {
    pub bundle_id: String,
    pub composition_id: Option<String>,
    pub input_props_json: Option<String>,
    pub output_path: String,
    pub codec: Option<String>,
    pub crf: Option<u32>,
    pub concurrency: Option<u32>,
    pub scale: Option<f64>,
    pub muted: Option<bool>,
}

#[napi(object)]
pub struct JsRenderMediaResult {
    pub composition_id: String,
    pub output_path: String,
    pub codec: String,
    pub frames_rendered: f64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub output_sha256: String,
}

#[napi]
pub fn bundle(options: JsBundleOptions) -> NapiResult<JsBundleHandle> {
    let virtual_files: BTreeMap<String, String> = match options.virtual_files_json {
        Some(raw) if !raw.trim().is_empty() => serde_json::from_str(&raw).map_err(|e| {
            map_err(BindingError::new(
                "INVALID_VIRTUAL_FILES",
                format!("Failed to parse virtualFilesJson: {e}"),
                "Pass a JSON object mapping relative file paths to TSX/JS source strings.",
            ))
        })?,
        _ => BTreeMap::new(),
    };
    let info = BundleRegistry::global()
        .bundle(BundleRequest {
            entry_path: options.entry_path,
            virtual_files,
        })
        .map_err(map_err)?;
    Ok(JsBundleHandle {
        bundle_id: info.bundle_id,
        entry_path: info.entry_path,
        fingerprint: info.fingerprint,
    })
}

#[napi(js_name = "getCompositions")]
pub fn get_compositions(
    bundle_id: String,
    input_props_json: Option<String>,
) -> NapiResult<Vec<JsCompositionMeta>> {
    let list = BundleRegistry::global()
        .get_compositions(&bundle_id, input_props_json.as_deref())
        .map_err(map_err)?;
    Ok(list
        .into_iter()
        .map(|c| JsCompositionMeta {
            id: c.id,
            width: c.width,
            height: c.height,
            fps: c.fps,
            duration_in_frames: c.duration_in_frames as f64,
            default_props_json: c.default_props_json,
            schema_json: c.schema_json,
            folder: c.folder,
            is_still: c.is_still,
        })
        .collect())
}

#[napi(js_name = "selectComposition")]
pub fn select_composition(
    bundle_id: String,
    composition_id: Option<String>,
    input_props_json: Option<String>,
) -> NapiResult<JsSelectedComposition> {
    let selected = BundleRegistry::global()
        .select_composition(
            &bundle_id,
            composition_id.as_deref(),
            input_props_json.as_deref(),
        )
        .map_err(map_err)?;
    Ok(JsSelectedComposition {
        id: selected.id,
        width: selected.width,
        height: selected.height,
        fps: selected.fps,
        duration_in_frames: selected.duration_in_frames as f64,
        props_json: selected.props_json,
        default_props_json: selected.default_props_json,
        schema_json: selected.schema_json,
        folder: selected.folder,
        is_still: selected.is_still,
    })
}

#[napi(js_name = "renderStill")]
pub fn render_still(options: JsRenderStillOptions) -> NapiResult<JsRenderStillResult> {
    let res = BundleRegistry::global()
        .render_still(RenderStillRequest {
            bundle_id: options.bundle_id,
            composition_id: options.composition_id,
            input_props_json: options.input_props_json,
            frame: u64::from(options.frame.unwrap_or(0)),
            output_path: options.output_path,
            image_format: options.image_format,
            scale: options.scale,
        })
        .map_err(map_err)?;
    Ok(JsRenderStillResult {
        output_path: res.output_path,
        width: res.width,
        height: res.height,
        frame: res.frame as f64,
        format: res.format,
        output_sha256: res.output_sha256,
    })
}

#[napi(js_name = "renderMedia")]
pub fn render_media(options: JsRenderMediaOptions) -> NapiResult<JsRenderMediaResult> {
    let res = BundleRegistry::global()
        .render_media(RenderMediaRequest {
            bundle_id: options.bundle_id,
            composition_id: options.composition_id,
            input_props_json: options.input_props_json,
            output_path: options.output_path,
            codec: options.codec,
            crf: options.crf.map(|v| v.min(63) as u8),
            concurrency: options.concurrency,
            scale: options.scale,
            muted: options.muted.unwrap_or(false),
        })
        .map_err(map_err)?;
    Ok(JsRenderMediaResult {
        composition_id: res.composition_id,
        output_path: res.output_path,
        codec: res.codec,
        frames_rendered: res.frames_rendered as f64,
        width: res.width,
        height: res.height,
        fps: res.fps,
        output_sha256: res.output_sha256,
    })
}

#[napi(js_name = "planDistributedRender")]
pub fn plan_distributed_render(request_json: String) -> NapiResult<String> {
    let req: DistributedPlanRequest = serde_json::from_str(&request_json).map_err(|e| {
        map_err(BindingError::new(
            "INVALID_ARGUMENT",
            format!("Invalid distributed plan request JSON: {e}"),
            "Pass a JSON object with bundle_id and adapter.",
        ))
    })?;
    let plan = BundleRegistry::global()
        .plan_distributed_render(req)
        .map_err(map_err)?;
    serde_json::to_string(&plan).map_err(|e| NapiError::from_reason(e.to_string()))
}

#[napi(js_name = "dropBundle")]
pub fn drop_bundle(bundle_id: String) -> bool {
    BundleRegistry::global().drop_bundle(&bundle_id)
}
