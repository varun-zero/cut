#![cfg_attr(
    not(any(feature = "node-napi", feature = "python-pyo3")),
    forbid(unsafe_code)
)]

//! Native Node.js (`napi-rs`) and Python (`pyo3`) bindings for `cut-sdk`.
//!
//! Safety isolation policy:
//! - The core binding runtime (`api`) is 100% safe Rust and compiles with `#![forbid(unsafe_code)]`
//!   under default features.
//! - FFI entry points in `node` (`--features node-napi`) and `python` (`--features python-pyo3`)
//!   contain zero hand-written `unsafe` blocks; any `unsafe` FFI trampolines are strictly generated
//!   by the `#[napi]` and `#[pymodule]`/`#[pyfunction]` procedural macros inside this crate.

pub mod api;

#[cfg(feature = "node-napi")]
pub mod node;

#[cfg(feature = "python-pyo3")]
pub mod python;

#[cfg(test)]
mod tests;

pub use api::{
    dispatch_json, BindingError, BundleHandleInfo, BundleRegistry, BundleRequest,
    CompositionSummary, DistributedPlanRequest, RenderMediaRequest, RenderMediaSummary,
    RenderStillRequest, RenderStillSummary, SelectedCompositionSummary,
};
