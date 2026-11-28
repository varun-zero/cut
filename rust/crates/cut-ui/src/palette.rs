//! `Ctrl+K` Command Palette exposing 100% of `cut-core` commands plus history/branch actions,
//! fuzzy search scoring, argument JSON editing, and direct dispatch through `SharedProjectSession`.

use cut_core::{Command, EditActor, SharedProjectSession, StructuredError};
use serde_json::{json, Value};

/// Category grouping for entries in the Command Palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCategory {
    TimelineEdit,
    TracksAndStructure,
    KeyframesAndEffects,
    ColorAndGraphics,
    Audio,
    Compositions,
    History,
}

impl PaletteCategory {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::TimelineEdit => "Timeline",
            Self::TracksAndStructure => "Structure",
            Self::KeyframesAndEffects => "FX / Keyframes",
            Self::ColorAndGraphics => "Color / Gfx",
            Self::Audio => "Audio",
            Self::Compositions => "Compositions",
            Self::History => "History",
        }
    }
}

/// Single searchable entry in the `Ctrl+K` Command Palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteEntry {
    pub command_name: String,
    pub display_title: String,
    pub category: PaletteCategory,
    pub default_args_template: String,
}

/// Interactive state of the `Ctrl+K` Command Palette.
#[derive(Debug, Clone)]
pub struct CommandPalette {
    pub open: bool,
    pub query: String,
    pub selected_index: usize,
    pub args_json: String,
    pub last_status: Option<String>,
    pub entries: Vec<PaletteEntry>,
}

impl Default for CommandPalette {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandPalette {
    /// Builds the Command Palette automatically populated from every command in `Command::ALL_NAMES`
    /// plus Undo/Redo/Checkpoint entries.
    #[must_use]
    pub fn new() -> Self {
        let mut entries = Vec::with_capacity(Command::ALL_NAMES.len() + 3);
        for &name in Command::ALL_NAMES {
            entries.push(PaletteEntry {
                command_name: name.to_string(),
                display_title: humanize_command_name(name),
                category: classify_command(name),
                default_args_template: default_template_for(name),
            });
        }
        entries.push(PaletteEntry {
            command_name: "undo".to_string(),
            display_title: "Undo Last Edit".to_string(),
            category: PaletteCategory::History,
            default_args_template: "{}".to_string(),
        });
        entries.push(PaletteEntry {
            command_name: "redo".to_string(),
            display_title: "Redo Edit".to_string(),
            category: PaletteCategory::History,
            default_args_template: "{}".to_string(),
        });
        entries.push(PaletteEntry {
            command_name: "create_checkpoint".to_string(),
            display_title: "Create Checkpoint Snapshot".to_string(),
            category: PaletteCategory::History,
            default_args_template: r#"{"label":"Manual Checkpoint"}"#.to_string(),
        });
        Self {
            open: false,
            query: String::new(),
            selected_index: 0,
            args_json: String::new(),
            last_status: None,
            entries,
        }
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.query.clear();
            self.selected_index = 0;
        }
    }

    /// Returns palette entries filtered and ranked by fuzzy match score against `self.query`.
    #[must_use]
    pub fn filtered_entries(&self) -> Vec<&PaletteEntry> {
        let q = self.query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.entries.iter().collect();
        }
        let mut scored: Vec<(i32, &PaletteEntry)> = self
            .entries
            .iter()
            .filter_map(|e| {
                let s1 = fuzzy_score(&q, &e.command_name);
                let s2 = fuzzy_score(&q, &e.display_title.to_ascii_lowercase());
                let best = s1.max(s2);
                if best > 0 {
                    Some((best, e))
                } else {
                    None
                }
            })
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.command_name.cmp(&b.1.command_name))
        });
        scored.into_iter().map(|(_, e)| e).collect()
    }

    /// Dispatches a `cut-core` command by snake_case `command_name` and JSON `arguments`
    /// through `SharedProjectSession` as `EditActor::Human`.
    pub fn dispatch_command(
        &mut self,
        session: &SharedProjectSession,
        command_name: &str,
        arguments: Value,
    ) -> Result<String, StructuredError> {
        let result = match command_name {
            "undo" => session
                .undo_as(EditActor::Human)
                .map(|_| "Undid last edit".to_string()),
            "redo" => session
                .redo_as(EditActor::Human)
                .map(|_| "Redid edit".to_string()),
            "create_checkpoint" => {
                let label = arguments
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("Checkpoint");
                session
                    .create_checkpoint(label)
                    .map(|cp| format!("Created checkpoint '{}' ({})", cp.label, cp.id))
            }
            _ => {
                let mut payload = match arguments {
                    Value::Object(map) => map,
                    Value::Null => serde_json::Map::new(),
                    _ => {
                        return Err(StructuredError::new(
                            "INVALID_PALETTE_ARGS",
                            "Command Palette arguments must be a JSON object.",
                            "Provide a JSON object matching the command's schema fields.",
                        ));
                    }
                };
                payload.insert("type".to_string(), json!(command_name));
                let cmd: Command = serde_json::from_value(Value::Object(payload)).map_err(|e| {
                    StructuredError::new(
                        "INVALID_COMMAND_ARGS",
                        format!("Failed to parse arguments for '{command_name}': {e}"),
                        "Check required fields via CommandBus::command_json_schema() or the template.",
                    )
                })?;
                session
                    .execute_as(EditActor::Human, &cmd, false, None)
                    .map(|o| o.summary)
            }
        };
        match &result {
            Ok(msg) => self.last_status = Some(msg.clone()),
            Err(err) => self.last_status = Some(format!("{}: {}", err.code, err.message)),
        }
        result
    }
}

fn fuzzy_score(needle: &str, haystack: &str) -> i32 {
    if haystack == needle {
        return 1000;
    }
    if haystack.starts_with(needle) {
        return 700 - (haystack.len() as i32 - needle.len() as i32).min(200);
    }
    if haystack.contains(needle) {
        return 450 - (haystack.len() as i32 - needle.len() as i32).min(200);
    }
    // Subsequence scoring
    let mut score = 0i32;
    let mut h_chars = haystack.chars().peekable();
    let mut consecutive = 0i32;
    for nc in needle.chars() {
        let mut matched = false;
        while let Some(hc) = h_chars.next() {
            if hc == nc {
                consecutive += 1;
                score += 10 + consecutive * 4;
                matched = true;
                break;
            }
            consecutive = 0;
        }
        if !matched {
            return 0;
        }
    }
    score
}

fn humanize_command_name(snake: &str) -> String {
    snake
        .split('_')
        .filter(|s| !s.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

fn classify_command(name: &str) -> PaletteCategory {
    if name.contains("audio")
        || name.contains("sidechain")
        || name.contains("voiceover")
        || name.contains("bus")
    {
        PaletteCategory::Audio
    } else if name.contains("composition") || name == "write_file" {
        PaletteCategory::Compositions
    } else if name.contains("color")
        || name.contains("text")
        || name.contains("shape")
        || name.contains("svg")
        || name.contains("mask")
        || name.contains("transform")
    {
        PaletteCategory::ColorAndGraphics
    } else if name.contains("keyframe")
        || name.contains("effect")
        || name.contains("transition")
        || name.contains("time_remap")
    {
        PaletteCategory::KeyframesAndEffects
    } else if name.contains("track")
        || name.contains("asset")
        || name.contains("subclip")
        || name.contains("sequence")
        || name.contains("compound")
        || name.contains("group")
        || name.contains("link")
    {
        PaletteCategory::TracksAndStructure
    } else {
        PaletteCategory::TimelineEdit
    }
}

fn default_template_for(name: &str) -> String {
    match name {
        "add_track" => r#"{"name":"V2 Overlay","kind":"overlay"}"#.to_string(),
        "add_marker" => {
            r#"{"start_frame":0,"duration_frames":1,"label":"Marker","color":"orange","notes":""}"#
                .to_string()
        }
        "set_track_height" => r#"{"track_id":"track_v1","height_px":72}"#.to_string(),
        "split_clip" => r#"{"clip_id":"clip_1","frame":30}"#.to_string(),
        "move_clip" => r#"{"clip_id":"clip_1","start_frame":30}"#.to_string(),
        "delete_clip" => r#"{"clip_id":"clip_1","ripple":false}"#.to_string(),
        _ => "{}".to_string(),
    }
}
