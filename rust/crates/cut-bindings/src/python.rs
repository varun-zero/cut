//! Python (`pyo3`) extension module entry points for `cut_sdk`.
//!
//! Enabled via `--features python-pyo3`. All FFI `unsafe` code is confined to `#[pymodule]` and
//! `#[pyfunction]` macro expansion; no hand-written `unsafe` blocks exist in this module.

use crate::api::{
    BindingError, BundleRegistry, BundleRequest, DistributedPlanRequest, RenderMediaRequest,
    RenderStillRequest,
};
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use std::collections::BTreeMap;

fn map_py_err(err: BindingError) -> PyErr {
    PyRuntimeError::new_err(serde_json::to_string(&err).unwrap_or_else(|_| err.to_string()))
}

#[pyfunction]
#[pyo3(signature = (entry_path, virtual_files = None))]
fn bundle(
    entry_path: String,
    virtual_files: Option<BTreeMap<String, String>>,
) -> PyResult<String> {
    let info = BundleRegistry::global()
        .bundle(BundleRequest {
            entry_path,
            virtual_files: virtual_files.unwrap_or_default(),
        })
        .map_err(map_py_err)?;
    serde_json::to_string(&info).map_err(|e| PyRuntimeError::new_err(e.to_string()))
}

#[pyfunction]
#[pyo3(signature = (bundle_id, input_props_json = None))]
fn get_compositions(bundle_id: String, input_props_json: Option<String>) -> PyResult<String> {
    let list = BundleRegistry::global()
        .get_compositions(&bundle_id, input_props_json.as_deref())
        .map_err(map_py_err)?;
    serde_json::to_string(&list).map_err(|e| PyRuntimeError::new_err(e.to_string()))
}

#[pyfunction]
#[pyo3(signature = (bundle_id, composition_id = None, input_props_json = None))]
fn select_composition(
    bundle_id: String,
    composition_id: Option<String>,
    input_props_json: Option<String>,
) -> PyResult<String> {
    let selected = BundleRegistry::global()
        .select_composition(
            &bundle_id,
            composition_id.as_deref(),
            input_props_json.as_deref(),
        )
        .map_err(map_py_err)?;
    serde_json::to_string(&selected).map_err(|e| PyRuntimeError::new_err(e.to_string()))
}

#[pyfunction]
#[pyo3(signature = (bundle_id, output_path, composition_id = None, input_props_json = None, frame = 0, image_format = None, scale = None))]
fn render_still(
    bundle_id: String,
    output_path: String,
    composition_id: Option<String>,
    input_props_json: Option<String>,
    frame: u64,
    image_format: Option<String>,
    scale: Option<f64>,
) -> PyResult<String> {
    let res = BundleRegistry::global()
        .render_still(RenderStillRequest {
            bundle_id,
            composition_id,
            input_props_json,
            frame,
            output_path,
            image_format,
            scale,
        })
        .map_err(map_py_err)?;
    serde_json::to_string(&res).map_err(|e| PyRuntimeError::new_err(e.to_string()))
}

#[pyfunction]
#[pyo3(signature = (bundle_id, output_path, composition_id = None, input_props_json = None, codec = None, muted = false, options_json = None))]
fn render_media(
    bundle_id: String,
    output_path: String,
    composition_id: Option<String>,
    input_props_json: Option<String>,
    codec: Option<String>,
    muted: bool,
    options_json: Option<String>,
) -> PyResult<String> {
    let extra: serde_json::Value = match options_json {
        Some(raw) if !raw.trim().is_empty() => serde_json::from_str(&raw).map_err(|e| {
            map_py_err(BindingError::new(
                "INVALID_ARGUMENT",
                format!("Invalid options_json: {e}"),
                "Pass JSON object with optional crf, concurrency, and scale.",
            ))
        })?,
        _ => serde_json::Value::Null,
    };
    let crf = extra
        .get("crf")
        .and_then(serde_json::Value::as_u64)
        .map(|v| v.min(63) as u8);
    let concurrency = extra
        .get("concurrency")
        .and_then(serde_json::Value::as_u64)
        .map(|v| v.min(u64::from(u32::MAX)) as u32);
    let scale = extra.get("scale").and_then(serde_json::Value::as_f64);
    let res = BundleRegistry::global()
        .render_media(RenderMediaRequest {
            bundle_id,
            composition_id,
            input_props_json,
            output_path,
            codec,
            crf,
            concurrency,
            scale,
            muted,
        })
        .map_err(map_py_err)?;
    serde_json::to_string(&res).map_err(|e| PyRuntimeError::new_err(e.to_string()))
}

#[pyfunction]
fn plan_distributed_render(request_json: String) -> PyResult<String> {
    let req: DistributedPlanRequest = serde_json::from_str(&request_json).map_err(|e| {
        map_py_err(BindingError::new(
            "INVALID_ARGUMENT",
            format!("Invalid distributed plan request JSON: {e}"),
            "Pass a JSON string with bundle_id and adapter.",
        ))
    })?;
    let plan = BundleRegistry::global()
        .plan_distributed_render(req)
        .map_err(map_py_err)?;
    serde_json::to_string(&plan).map_err(|e| PyRuntimeError::new_err(e.to_string()))
}

#[pyfunction]
fn drop_bundle(bundle_id: String) -> bool {
    BundleRegistry::global().drop_bundle(&bundle_id)
}

#[pymodule]
fn cut_sdk(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(bundle, m)?)?;
    m.add_function(wrap_pyfunction!(get_compositions, m)?)?;
    m.add_function(wrap_pyfunction!(select_composition, m)?)?;
    m.add_function(wrap_pyfunction!(render_still, m)?)?;
    m.add_function(wrap_pyfunction!(render_media, m)?)?;
    m.add_function(wrap_pyfunction!(plan_distributed_render, m)?)?;
    m.add_function(wrap_pyfunction!(drop_bundle, m)?)?;
    Ok(())
}
