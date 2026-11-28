//! Collapsible, resizable, detachable panel workspace layout with saved presets,
//! multi-monitor viewport descriptors, HiDPI awareness, and sequence tab management.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// All first-class panels in the CUT native Pro GUI workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelId {
    MediaBin,
    SourceMonitor,
    ProgramPreview,
    Timeline,
    Inspector,
    KeyframeGraph,
    ColorScopes,
    EffectsBrowser,
    Captions,
    ExportQueue,
    HistorySnapshots,
}

impl PanelId {
    pub const ALL: &'static [PanelId] = &[
        Self::MediaBin,
        Self::SourceMonitor,
        Self::ProgramPreview,
        Self::Timeline,
        Self::Inspector,
        Self::KeyframeGraph,
        Self::ColorScopes,
        Self::EffectsBrowser,
        Self::Captions,
        Self::ExportQueue,
        Self::HistorySnapshots,
    ];

    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::MediaBin => "Media Bin",
            Self::SourceMonitor => "Source Monitor",
            Self::ProgramPreview => "Program",
            Self::Timeline => "Timeline",
            Self::Inspector => "Inspector",
            Self::KeyframeGraph => "Keyframe Graph",
            Self::ColorScopes => "Color & Scopes",
            Self::EffectsBrowser => "Effects & Transitions",
            Self::Captions => "Captions",
            Self::ExportQueue => "Export & Queue",
            Self::HistorySnapshots => "History & Snapshots",
        }
    }
}

/// Dock zone for a panel when not detached into a secondary floating/OS viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockZone {
    Left,
    CenterTop,
    Right,
    Bottom,
    Detached,
}

/// Geometry & multi-monitor descriptor for a detached panel window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetachedWindowSpec {
    pub pos_x: f32,
    pub pos_y: f32,
    pub width: f32,
    pub height: f32,
    pub monitor_index: usize,
    pub native_os_viewport: bool,
}

impl Default for DetachedWindowSpec {
    fn default() -> Self {
        Self {
            pos_x: 120.0,
            pos_y: 90.0,
            width: 520.0,
            height: 400.0,
            monitor_index: 0,
            native_os_viewport: false,
        }
    }
}

/// Runtime state for a single workspace panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelState {
    pub visible: bool,
    pub collapsed: bool,
    pub zone: DockZone,
    pub detached: DetachedWindowSpec,
}

/// Built-in saved workspace presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkspacePreset {
    #[default]
    Edit,
    Color,
    Audio,
    Effects,
    Compact,
}

impl WorkspacePreset {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Edit => "Edit",
            Self::Color => "Color",
            Self::Audio => "Audio",
            Self::Effects => "Effects",
            Self::Compact => "Compact",
        }
    }
}

/// Serializable full workspace layout state (dock proportions, panel visibility/collapse/detach,
/// active tabs per dock zone, HiDPI scale factor, and saved custom workspaces).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceLayout {
    pub active_preset: WorkspacePreset,
    pub left_panel_width: f32,
    pub right_panel_width: f32,
    pub bottom_panel_height: f32,
    pub active_left_tab: PanelId,
    pub active_center_tab: PanelId,
    pub active_right_tab: PanelId,
    pub active_bottom_tab: PanelId,
    pub panels: BTreeMap<PanelId, PanelState>,
    pub hidpi_pixels_per_point: f32,
    /// Open sequence tabs (`"main"` plus any nested sequence IDs).
    pub open_sequence_tabs: Vec<String>,
    pub active_sequence_tab: String,
    #[serde(default)]
    pub saved_workspaces: BTreeMap<String, SavedWorkspaceSnapshot>,
}

/// Snapshot stored inside `saved_workspaces` so users can save/recall custom layouts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedWorkspaceSnapshot {
    pub left_panel_width: f32,
    pub right_panel_width: f32,
    pub bottom_panel_height: f32,
    pub active_left_tab: PanelId,
    pub active_center_tab: PanelId,
    pub active_right_tab: PanelId,
    pub active_bottom_tab: PanelId,
    pub panels: BTreeMap<PanelId, PanelState>,
}

impl Default for WorkspaceLayout {
    fn default() -> Self {
        Self::from_preset(WorkspacePreset::Edit)
    }
}

impl WorkspaceLayout {
    #[must_use]
    pub fn from_preset(preset: WorkspacePreset) -> Self {
        let mut panels = BTreeMap::new();
        for &id in PanelId::ALL {
            let zone = match id {
                PanelId::MediaBin | PanelId::EffectsBrowser | PanelId::Captions => DockZone::Left,
                PanelId::SourceMonitor | PanelId::ProgramPreview => DockZone::CenterTop,
                PanelId::Inspector
                | PanelId::ColorScopes
                | PanelId::ExportQueue
                | PanelId::HistorySnapshots => DockZone::Right,
                PanelId::Timeline | PanelId::KeyframeGraph => DockZone::Bottom,
            };
            panels.insert(
                id,
                PanelState {
                    visible: true,
                    collapsed: false,
                    zone,
                    detached: DetachedWindowSpec::default(),
                },
            );
        }

        let (left_w, right_w, bottom_h, left_tab, right_tab, bottom_tab) = match preset {
            WorkspacePreset::Edit => (
                280.0,
                320.0,
                300.0,
                PanelId::MediaBin,
                PanelId::Inspector,
                PanelId::Timeline,
            ),
            WorkspacePreset::Color => (
                240.0,
                380.0,
                250.0,
                PanelId::MediaBin,
                PanelId::ColorScopes,
                PanelId::Timeline,
            ),
            WorkspacePreset::Audio => (
                260.0,
                320.0,
                340.0,
                PanelId::Captions,
                PanelId::Inspector,
                PanelId::Timeline,
            ),
            WorkspacePreset::Effects => (
                300.0,
                340.0,
                320.0,
                PanelId::EffectsBrowser,
                PanelId::Inspector,
                PanelId::KeyframeGraph,
            ),
            WorkspacePreset::Compact => (
                220.0,
                260.0,
                240.0,
                PanelId::MediaBin,
                PanelId::Inspector,
                PanelId::Timeline,
            ),
        };

        Self {
            active_preset: preset,
            left_panel_width: left_w,
            right_panel_width: right_w,
            bottom_panel_height: bottom_h,
            active_left_tab: left_tab,
            active_center_tab: PanelId::ProgramPreview,
            active_right_tab: right_tab,
            active_bottom_tab: bottom_tab,
            panels,
            hidpi_pixels_per_point: 1.0,
            open_sequence_tabs: vec!["main".to_string()],
            active_sequence_tab: "main".to_string(),
            saved_workspaces: BTreeMap::new(),
        }
    }

    /// Toggles collapsed state of a panel.
    pub fn toggle_collapse(&mut self, id: PanelId) {
        if let Some(p) = self.panels.get_mut(&id) {
            p.collapsed = !p.collapsed;
        }
    }

    /// Detaches a panel into a floating/multi-monitor window on `monitor_index`.
    pub fn detach_panel(&mut self, id: PanelId, monitor_index: usize, native_os_viewport: bool) {
        if let Some(p) = self.panels.get_mut(&id) {
            p.visible = true;
            p.collapsed = false;
            p.zone = DockZone::Detached;
            p.detached.monitor_index = monitor_index;
            p.detached.native_os_viewport = native_os_viewport;
        }
    }

    /// Re-docks a detached panel into `zone`.
    pub fn dock_panel(&mut self, id: PanelId, zone: DockZone) {
        if let Some(p) = self.panels.get_mut(&id) {
            p.zone = zone;
            p.visible = true;
            match zone {
                DockZone::Left => self.active_left_tab = id,
                DockZone::CenterTop => self.active_center_tab = id,
                DockZone::Right => self.active_right_tab = id,
                DockZone::Bottom => self.active_bottom_tab = id,
                DockZone::Detached => {}
            }
        }
    }

    /// Saves the current layout geometry and panel dock states under `name`.
    pub fn save_custom_workspace(&mut self, name: impl Into<String>) {
        let snapshot = SavedWorkspaceSnapshot {
            left_panel_width: self.left_panel_width,
            right_panel_width: self.right_panel_width,
            bottom_panel_height: self.bottom_panel_height,
            active_left_tab: self.active_left_tab,
            active_center_tab: self.active_center_tab,
            active_right_tab: self.active_right_tab,
            active_bottom_tab: self.active_bottom_tab,
            panels: self.panels.clone(),
        };
        self.saved_workspaces.insert(name.into(), snapshot);
    }

    /// Restores a previously saved custom workspace layout by `name`.
    pub fn load_custom_workspace(&mut self, name: &str) -> bool {
        let Some(snap) = self.saved_workspaces.get(name).cloned() else {
            return false;
        };
        self.left_panel_width = snap.left_panel_width;
        self.right_panel_width = snap.right_panel_width;
        self.bottom_panel_height = snap.bottom_panel_height;
        self.active_left_tab = snap.active_left_tab;
        self.active_center_tab = snap.active_center_tab;
        self.active_right_tab = snap.active_right_tab;
        self.active_bottom_tab = snap.active_bottom_tab;
        self.panels = snap.panels;
        true
    }

    /// Ensures a sequence tab exists and switches to it.
    pub fn open_sequence_tab(&mut self, sequence_id: impl Into<String>) {
        let id = sequence_id.into();
        if !self.open_sequence_tabs.iter().any(|s| s == &id) {
            self.open_sequence_tabs.push(id.clone());
        }
        self.active_sequence_tab = id;
    }

    /// Closes a non-main sequence tab.
    pub fn close_sequence_tab(&mut self, sequence_id: &str) {
        if sequence_id == "main" {
            return;
        }
        self.open_sequence_tabs.retain(|s| s != sequence_id);
        if self.active_sequence_tab == sequence_id {
            self.active_sequence_tab = "main".to_string();
        }
    }

    /// Lists visible docked panels belonging to `zone`.
    #[must_use]
    pub fn panels_in_zone(&self, zone: DockZone) -> Vec<PanelId> {
        self.panels
            .iter()
            .filter(|(_, state)| state.visible && state.zone == zone)
            .map(|(id, _)| *id)
            .collect()
    }

    /// Lists all visible detached panels.
    #[must_use]
    pub fn detached_panels(&self) -> Vec<PanelId> {
        self.panels_in_zone(DockZone::Detached)
    }

    /// Updates HiDPI scale factor from `egui::Context::pixels_per_point()`.
    pub fn sync_hidpi(&mut self, ctx: &egui::Context) {
        let ppp = ctx.pixels_per_point();
        if ppp.is_finite() && ppp > 0.0 {
            self.hidpi_pixels_per_point = ppp;
        }
    }
}
