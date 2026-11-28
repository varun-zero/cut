#![forbid(unsafe_code)]

//! `cut-ui` — Native Pro GUI built on `egui` + `wgpu` with strict neutral-gray + signal-orange
//! design tokens, floating rounded panels, virtualized multi-track timeline, direct-manipulation
//! program preview, `Ctrl+K` Command Palette, Premiere/CapCut/Resolve keymaps, crash-safe
//! autosave/snapshot recovery, and live human/agent co-editing over `SharedProjectSession`.

pub mod app;
pub mod autosave;
pub mod keymap;
pub mod palette;
pub mod panels;
pub mod preview;
pub mod studio;
pub mod theme;
pub mod timeline_view;
pub mod workspace;

#[cfg(test)]
mod tests;

#[cfg(feature = "native-window")]
pub use app::launch_native_editor;
pub use app::CutEditorApp;
pub use autosave::{
    AutosaveEnvelope, AutosaveError, AutosaveManager, CrashRecoveryReport, SnapshotSummary,
};
pub use keymap::{KeyAction, KeyChord, Keymap, KeymapPreset};
pub use palette::{CommandPalette, PaletteCategory, PaletteEntry};
pub use panels::{ExportQueueItem, KeyframeGraphMode, PanelStates, ScopeKind};
#[cfg(feature = "native-window")]
pub use preview::ZeroCopyGpuPreview;
pub use preview::{PreviewOverlayMode, PreviewState};
#[cfg(feature = "native-window")]
pub use studio::launch_native_studio;
pub use studio::{CutStudioApp, PublicAssetEntry, StudioRenderJob, StudioRightTab};
pub use theme::{
    accent_action_button, accent_slider, apply_cut_theme, clip_base_color, clip_border_color,
    clip_fill_color, clip_waveform_color, cut_visuals, floating_panel_frame, paint_level_meter,
    paint_playhead_pill, paint_rounded_diamond, root_canvas_frame, tab_button, ACCENT, ACCENT_DIM,
    ACCENT_HOVER, BG, CLIP_AUDIO, CLIP_COMP, CLIP_OVERLAY, CLIP_RADIUS, CLIP_VIDEO, CONTROL_RADIUS,
    GUTTER_F32, GUTTER_PX, LINE, ON_ACCENT, PANEL, PANEL_RADIUS, RAISED, RAISED_2, TEXT, TEXT_DIM,
    TEXT_MUTE,
};
pub use timeline_view::{TimelineTool, TimelineViewState, VirtualizedViewport};
pub use workspace::{
    DetachedWindowSpec, DockZone, PanelId, PanelState, SavedWorkspaceSnapshot, WorkspaceLayout,
    WorkspacePreset,
};
