#![forbid(unsafe_code)]

//! `cut-player` — Embeddable deterministic composition player (`egui` widget + `<cut-player>`
//! Web Component JSON bridge for M10 `cut-wasm`) and turnkey `EditorStarterWidget`.

pub mod controller;
pub mod editor_starter;
pub mod web_bridge;
pub mod widget;

#[cfg(test)]
mod tests;

pub use controller::{
    PlayerConfig, PlayerController, PlayerError, PlayerEvent, RenderedFrameSnapshot,
};
pub use editor_starter::{EditorStarterConfig, EditorStarterWidget};
pub use web_bridge::{PlayerWebCommand, PlayerWebComponentBridge, PlayerWebSnapshot};
pub use widget::CutPlayerWidget;
