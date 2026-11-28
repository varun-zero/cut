#![forbid(unsafe_code)]

//! `cut-wasm` — Client-side browser video rendering engine (`cut-core` + WebGPU WGSL +
//! pure-Rust WebCodecs fMP4 muxer + `<cut-player>` Web Component bridge).
//!
//! Compiles identically on native targets (for deterministic CI testing) and `wasm32-unknown-unknown`
//! (`--features wasm-js,webgpu`) with `#![forbid(unsafe_code)]`.

pub mod compositor;
pub mod muxer;
pub mod player;

#[cfg(feature = "wasm-js")]
pub mod wasm_api;

#[cfg(test)]
mod tests;

pub use compositor::{
    render_timeline_frame_rgba, WebGpuLayerUniform, WasmRenderedFrame, WEBGPU_COMPOSITOR_WGSL,
};
pub use muxer::{
    parse_mp4_top_level_boxes, Mp4BoxSummary, MuxerError, WebCodecsAudioCodec,
    WebCodecsAudioConfig, WebCodecsEncodedChunk, WebCodecsMp4Muxer, WebCodecsMuxConfig,
    WebCodecsVideoCodec, WebCodecsVideoConfig,
};
pub use player::{
    cut_player_web_component_spec, WasmPlayerCommand, WasmPlayerError, WasmPlayerEvent,
    WasmPlayerSession, WasmPlayerSnapshot,
};
