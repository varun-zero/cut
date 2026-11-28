//! Keymap presets (Premiere, CapCut, Resolve) with full user rebinding and JSON persistence.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Editor action bound to a keyboard shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyAction {
    PlayPause,
    ShuttleReverse,
    ShuttleStop,
    ShuttleForward,
    StepFrameBackward,
    StepFrameForward,
    ToolSelect,
    ToolRazor,
    ToolRipple,
    ToolRoll,
    ToolSlip,
    ToolSlide,
    ToolTrackSelectForward,
    SplitAtPlayhead,
    DeleteClip,
    RippleDeleteClip,
    MarkIn,
    MarkOut,
    InsertEdit,
    OverwriteEdit,
    AddMarker,
    ToggleSnap,
    FitTimelineToView,
    ZoomIn,
    ZoomOut,
    Undo,
    Redo,
    OpenCommandPalette,
    OpenExportDialog,
    SaveSnapshot,
    ToggleBeforeAfterSplit,
    SwitchAngle1,
    SwitchAngle2,
    SwitchAngle3,
    SwitchAngle4,
}

impl KeyAction {
    pub const ALL: &'static [KeyAction] = &[
        Self::PlayPause,
        Self::ShuttleReverse,
        Self::ShuttleStop,
        Self::ShuttleForward,
        Self::StepFrameBackward,
        Self::StepFrameForward,
        Self::ToolSelect,
        Self::ToolRazor,
        Self::ToolRipple,
        Self::ToolRoll,
        Self::ToolSlip,
        Self::ToolSlide,
        Self::ToolTrackSelectForward,
        Self::SplitAtPlayhead,
        Self::DeleteClip,
        Self::RippleDeleteClip,
        Self::MarkIn,
        Self::MarkOut,
        Self::InsertEdit,
        Self::OverwriteEdit,
        Self::AddMarker,
        Self::ToggleSnap,
        Self::FitTimelineToView,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::Undo,
        Self::Redo,
        Self::OpenCommandPalette,
        Self::OpenExportDialog,
        Self::SaveSnapshot,
        Self::ToggleBeforeAfterSplit,
        Self::SwitchAngle1,
        Self::SwitchAngle2,
        Self::SwitchAngle3,
        Self::SwitchAngle4,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::PlayPause => "Play / Pause",
            Self::ShuttleReverse => "Shuttle Reverse (J)",
            Self::ShuttleStop => "Shuttle Stop (K)",
            Self::ShuttleForward => "Shuttle Forward (L)",
            Self::StepFrameBackward => "Step 1 Frame Back",
            Self::StepFrameForward => "Step 1 Frame Forward",
            Self::ToolSelect => "Selection Tool",
            Self::ToolRazor => "Razor / Blade Tool",
            Self::ToolRipple => "Ripple Edit Tool",
            Self::ToolRoll => "Rolling Edit Tool",
            Self::ToolSlip => "Slip Tool",
            Self::ToolSlide => "Slide Tool",
            Self::ToolTrackSelectForward => "Track Select Forward Tool",
            Self::SplitAtPlayhead => "Split Clip at Playhead",
            Self::DeleteClip => "Delete Selected Clip",
            Self::RippleDeleteClip => "Ripple Delete Selected Clip",
            Self::MarkIn => "Mark Source In",
            Self::MarkOut => "Mark Source Out",
            Self::InsertEdit => "Insert Edit",
            Self::OverwriteEdit => "Overwrite Edit",
            Self::AddMarker => "Add Timeline Marker",
            Self::ToggleSnap => "Toggle Magnetic Snap",
            Self::FitTimelineToView => "Fit Timeline to View",
            Self::ZoomIn => "Zoom In Timeline",
            Self::ZoomOut => "Zoom Out Timeline",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::OpenCommandPalette => "Open Command Palette",
            Self::OpenExportDialog => "Open Export Dialog",
            Self::SaveSnapshot => "Save Project Snapshot",
            Self::ToggleBeforeAfterSplit => "Toggle Before/After Color Split",
            Self::SwitchAngle1 => "Multicam Angle 1",
            Self::SwitchAngle2 => "Multicam Angle 2",
            Self::SwitchAngle3 => "Multicam Angle 3",
            Self::SwitchAngle4 => "Multicam Angle 4",
        }
    }
}

/// Platform-independent key chord representation serializable to JSON.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct KeyChord {
    pub key: String,
    #[serde(default)]
    pub ctrl_or_cmd: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
}

impl KeyChord {
    #[must_use]
    pub fn plain(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            ctrl_or_cmd: false,
            shift: false,
            alt: false,
        }
    }

    #[must_use]
    pub fn ctrl(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            ctrl_or_cmd: true,
            shift: false,
            alt: false,
        }
    }

    #[must_use]
    pub fn ctrl_shift(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            ctrl_or_cmd: true,
            shift: true,
            alt: false,
        }
    }

    #[must_use]
    pub fn shift(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            ctrl_or_cmd: false,
            shift: true,
            alt: false,
        }
    }

    /// Formats the chord for menus and the Command Palette (e.g. `Ctrl+K`, `Shift+Delete`).
    #[must_use]
    pub fn display_label(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl_or_cmd {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        parts.push(self.key.clone());
        parts.join("+")
    }

    /// Checks whether this chord matches an `egui::InputState` key press this frame.
    #[must_use]
    pub fn pressed_in_egui(&self, input: &egui::InputState) -> bool {
        let Some(egui_key) = parse_egui_key(&self.key) else {
            return false;
        };
        if !input.key_pressed(egui_key) {
            return false;
        }
        let cmd_ok = (input.modifiers.ctrl || input.modifiers.command) == self.ctrl_or_cmd;
        let shift_ok = input.modifiers.shift == self.shift;
        let alt_ok = input.modifiers.alt == self.alt;
        cmd_ok && shift_ok && alt_ok
    }
}

/// Built-in NLE keymap presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum KeymapPreset {
    #[default]
    Premiere,
    CapCut,
    Resolve,
}

impl KeymapPreset {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Premiere => "Premiere Pro",
            Self::CapCut => "CapCut",
            Self::Resolve => "DaVinci Resolve",
        }
    }
}

/// Active keymap supporting built-in presets, user rebinding, conflict resolution, and JSON export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keymap {
    pub preset: KeymapPreset,
    pub bindings: BTreeMap<KeyAction, KeyChord>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self::from_preset(KeymapPreset::Premiere)
    }
}

impl Keymap {
    #[must_use]
    pub fn from_preset(preset: KeymapPreset) -> Self {
        let mut b = BTreeMap::new();
        // Shared pro transport & edit core
        b.insert(KeyAction::PlayPause, KeyChord::plain("Space"));
        b.insert(KeyAction::ShuttleReverse, KeyChord::plain("J"));
        b.insert(KeyAction::ShuttleStop, KeyChord::plain("K"));
        b.insert(KeyAction::ShuttleForward, KeyChord::plain("L"));
        b.insert(KeyAction::StepFrameBackward, KeyChord::plain("ArrowLeft"));
        b.insert(KeyAction::StepFrameForward, KeyChord::plain("ArrowRight"));
        b.insert(KeyAction::MarkIn, KeyChord::plain("I"));
        b.insert(KeyAction::MarkOut, KeyChord::plain("O"));
        b.insert(KeyAction::AddMarker, KeyChord::plain("M"));
        b.insert(KeyAction::Undo, KeyChord::ctrl("Z"));
        b.insert(KeyAction::Redo, KeyChord::ctrl_shift("Z"));
        b.insert(KeyAction::OpenCommandPalette, KeyChord::ctrl("K"));
        b.insert(KeyAction::OpenExportDialog, KeyChord::ctrl("M"));
        b.insert(KeyAction::SaveSnapshot, KeyChord::ctrl("S"));
        b.insert(KeyAction::ToggleBeforeAfterSplit, KeyChord::shift("W"));
        b.insert(KeyAction::SwitchAngle1, KeyChord::plain("1"));
        b.insert(KeyAction::SwitchAngle2, KeyChord::plain("2"));
        b.insert(KeyAction::SwitchAngle3, KeyChord::plain("3"));
        b.insert(KeyAction::SwitchAngle4, KeyChord::plain("4"));
        b.insert(KeyAction::DeleteClip, KeyChord::plain("Backspace"));
        b.insert(KeyAction::RippleDeleteClip, KeyChord::shift("Delete"));
        b.insert(KeyAction::ZoomIn, KeyChord::plain("Equals"));
        b.insert(KeyAction::ZoomOut, KeyChord::plain("Minus"));

        match preset {
            KeymapPreset::Premiere => {
                b.insert(KeyAction::ToolSelect, KeyChord::plain("V"));
                b.insert(KeyAction::ToolRazor, KeyChord::plain("C"));
                b.insert(KeyAction::ToolRipple, KeyChord::plain("B"));
                b.insert(KeyAction::ToolRoll, KeyChord::plain("N"));
                b.insert(KeyAction::ToolSlip, KeyChord::plain("Y"));
                b.insert(KeyAction::ToolSlide, KeyChord::plain("U"));
                b.insert(KeyAction::ToolTrackSelectForward, KeyChord::plain("A"));
                b.insert(KeyAction::SplitAtPlayhead, KeyChord::ctrl("B"));
                b.insert(KeyAction::InsertEdit, KeyChord::plain("Comma"));
                b.insert(KeyAction::OverwriteEdit, KeyChord::plain("Period"));
                b.insert(KeyAction::ToggleSnap, KeyChord::plain("S"));
                b.insert(KeyAction::FitTimelineToView, KeyChord::plain("Backslash"));
            }
            KeymapPreset::CapCut => {
                b.insert(KeyAction::ToolSelect, KeyChord::plain("A"));
                b.insert(KeyAction::ToolRazor, KeyChord::plain("B"));
                b.insert(KeyAction::ToolRipple, KeyChord::plain("R"));
                b.insert(KeyAction::ToolRoll, KeyChord::plain("T"));
                b.insert(KeyAction::ToolSlip, KeyChord::plain("Y"));
                b.insert(KeyAction::ToolSlide, KeyChord::plain("U"));
                b.insert(KeyAction::ToolTrackSelectForward, KeyChord::shift("A"));
                b.insert(KeyAction::SplitAtPlayhead, KeyChord::ctrl("B"));
                b.insert(KeyAction::InsertEdit, KeyChord::plain("Q"));
                b.insert(KeyAction::OverwriteEdit, KeyChord::plain("W"));
                b.insert(KeyAction::ToggleSnap, KeyChord::plain("N"));
                b.insert(KeyAction::FitTimelineToView, KeyChord::shift("Z"));
            }
            KeymapPreset::Resolve => {
                b.insert(KeyAction::ToolSelect, KeyChord::plain("A"));
                b.insert(KeyAction::ToolRazor, KeyChord::plain("B"));
                b.insert(KeyAction::ToolRipple, KeyChord::plain("T"));
                b.insert(KeyAction::ToolRoll, KeyChord::shift("T"));
                b.insert(KeyAction::ToolSlip, KeyChord::plain("Y"));
                b.insert(KeyAction::ToolSlide, KeyChord::plain("U"));
                b.insert(KeyAction::ToolTrackSelectForward, KeyChord::shift("Y"));
                b.insert(KeyAction::SplitAtPlayhead, KeyChord::ctrl("Backslash"));
                b.insert(KeyAction::InsertEdit, KeyChord::plain("F9"));
                b.insert(KeyAction::OverwriteEdit, KeyChord::plain("F10"));
                b.insert(KeyAction::ToggleSnap, KeyChord::plain("N"));
                b.insert(KeyAction::FitTimelineToView, KeyChord::shift("Z"));
            }
        }

        Self {
            preset,
            bindings: b,
        }
    }

    /// Rebinds `action` to `chord`, clearing any conflicting binding on another action and
    /// returning the displaced action (if any).
    pub fn rebind(&mut self, action: KeyAction, chord: KeyChord) -> Option<KeyAction> {
        let displaced = self
            .bindings
            .iter()
            .find(|(a, c)| **a != action && **c == chord)
            .map(|(a, _)| *a);
        if let Some(prev) = displaced {
            self.bindings.remove(&prev);
        }
        self.bindings.insert(action, chord);
        displaced
    }

    /// Looks up the action bound to `chord`.
    #[must_use]
    pub fn resolve(&self, chord: &KeyChord) -> Option<KeyAction> {
        self.bindings
            .iter()
            .find(|(_, c)| *c == chord)
            .map(|(a, _)| *a)
    }

    /// Returns the human-readable shortcut hint for `action`, if bound.
    #[must_use]
    pub fn shortcut_label(&self, action: KeyAction) -> String {
        self.bindings
            .get(&action)
            .map(KeyChord::display_label)
            .unwrap_or_default()
    }

    /// Collects all actions triggered in the current `egui::InputState`.
    #[must_use]
    pub fn triggered_actions(&self, input: &egui::InputState) -> Vec<KeyAction> {
        let mut out = Vec::new();
        for (action, chord) in &self.bindings {
            if chord.pressed_in_egui(input) {
                out.push(*action);
            }
        }
        out
    }
}

fn parse_egui_key(name: &str) -> Option<egui::Key> {
    match name {
        "A" => Some(egui::Key::A),
        "B" => Some(egui::Key::B),
        "C" => Some(egui::Key::C),
        "D" => Some(egui::Key::D),
        "E" => Some(egui::Key::E),
        "F" => Some(egui::Key::F),
        "G" => Some(egui::Key::G),
        "H" => Some(egui::Key::H),
        "I" => Some(egui::Key::I),
        "J" => Some(egui::Key::J),
        "K" => Some(egui::Key::K),
        "L" => Some(egui::Key::L),
        "M" => Some(egui::Key::M),
        "N" => Some(egui::Key::N),
        "O" => Some(egui::Key::O),
        "P" => Some(egui::Key::P),
        "Q" => Some(egui::Key::Q),
        "R" => Some(egui::Key::R),
        "S" => Some(egui::Key::S),
        "T" => Some(egui::Key::T),
        "U" => Some(egui::Key::U),
        "V" => Some(egui::Key::V),
        "W" => Some(egui::Key::W),
        "X" => Some(egui::Key::X),
        "Y" => Some(egui::Key::Y),
        "Z" => Some(egui::Key::Z),
        "1" => Some(egui::Key::Num1),
        "2" => Some(egui::Key::Num2),
        "3" => Some(egui::Key::Num3),
        "4" => Some(egui::Key::Num4),
        "Space" => Some(egui::Key::Space),
        "ArrowLeft" => Some(egui::Key::ArrowLeft),
        "ArrowRight" => Some(egui::Key::ArrowRight),
        "Backspace" => Some(egui::Key::Backspace),
        "Delete" => Some(egui::Key::Delete),
        "Comma" => Some(egui::Key::Comma),
        "Period" => Some(egui::Key::Period),
        "Equals" => Some(egui::Key::Equals),
        "Minus" => Some(egui::Key::Minus),
        "Backslash" => Some(egui::Key::Backslash),
        "F9" => Some(egui::Key::F9),
        "F10" => Some(egui::Key::F10),
        _ => None,
    }
}
