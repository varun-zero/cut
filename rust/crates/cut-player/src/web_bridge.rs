//! `<cut-player>` Web Component JSON bridge protocol (consumable from JS/TS & `cut-wasm` in M10).

use crate::controller::{PlayerController, PlayerError, PlayerEvent};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Inbound JSON commands accepted by `<cut-player>` web component instances.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlayerWebCommand {
    Play,
    Pause,
    TogglePlay,
    Seek { frame: u64 },
    Step { dt_secs: f64 },
    SetLoop { looping: bool },
    SetRate { rate: f64 },
    SetVolume { volume: f32 },
    SetMuted { muted: bool },
    SetRange { in_frame: u64, out_frame: u64 },
    SetProps { props: Value },
    GetSnapshot,
}

/// Serializable playback + frame state snapshot returned to `<cut-player>` web hosts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerWebSnapshot {
    pub composition_id: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_in_frames: u64,
    pub current_frame: u64,
    pub in_frame: u64,
    pub out_frame: u64,
    pub is_playing: bool,
    pub looping: bool,
    pub playback_rate: f64,
    pub volume: f32,
    pub muted: bool,
    pub show_controls: bool,
    pub input_props: Value,
    pub frame_hash: Option<String>,
    pub events: Vec<PlayerEvent>,
}

/// Stateful JSON command/event bridge for `<cut-player>` web component wrappers.
pub struct PlayerWebComponentBridge {
    controller: PlayerController,
}

impl PlayerWebComponentBridge {
    #[must_use]
    pub fn new(controller: PlayerController) -> Self {
        Self { controller }
    }

    #[must_use]
    pub fn controller(&self) -> &PlayerController {
        &self.controller
    }

    pub fn controller_mut(&mut self) -> &mut PlayerController {
        &mut self.controller
    }

    /// Executes a typed `PlayerWebCommand` and returns the updated `PlayerWebSnapshot` including
    /// drained events and deterministic frame hash.
    pub fn execute(&mut self, cmd: PlayerWebCommand) -> Result<PlayerWebSnapshot, PlayerError> {
        match cmd {
            PlayerWebCommand::Play => self.controller.play(),
            PlayerWebCommand::Pause => self.controller.pause(),
            PlayerWebCommand::TogglePlay => self.controller.toggle_play(),
            PlayerWebCommand::Seek { frame } => self.controller.seek(frame),
            PlayerWebCommand::Step { dt_secs } => {
                self.controller.step(dt_secs);
            }
            PlayerWebCommand::SetLoop { looping } => self.controller.set_looping(looping),
            PlayerWebCommand::SetRate { rate } => self.controller.set_playback_rate(rate)?,
            PlayerWebCommand::SetVolume { volume } => self.controller.set_volume(volume),
            PlayerWebCommand::SetMuted { muted } => self.controller.set_muted(muted),
            PlayerWebCommand::SetRange {
                in_frame,
                out_frame,
            } => self.controller.set_in_out_range(in_frame, out_frame)?,
            PlayerWebCommand::SetProps { props } => self.controller.set_input_props(props),
            PlayerWebCommand::GetSnapshot => {}
        }
        let hash_hex = self
            .controller
            .render_current_frame()
            .ok()
            .map(|s| format!("0x{:016x}", s.hash));
        let meta = self.controller.meta().clone();
        let events = self.controller.drain_events();
        Ok(PlayerWebSnapshot {
            composition_id: meta.id,
            width: meta.width,
            height: meta.height,
            fps: meta.fps,
            duration_in_frames: meta.duration_in_frames,
            current_frame: self.controller.current_frame(),
            in_frame: self.controller.in_frame(),
            out_frame: self.controller.out_frame(),
            is_playing: self.controller.is_playing(),
            looping: self.controller.is_looping(),
            playback_rate: self.controller.playback_rate(),
            volume: self.controller.volume(),
            muted: self.controller.is_muted(),
            show_controls: self.controller.show_controls(),
            input_props: self.controller.input_props().clone(),
            frame_hash: hash_hex,
            events,
        })
    }

    /// Executes a raw JSON-encoded `PlayerWebCommand` string and returns a JSON `PlayerWebSnapshot`.
    pub fn handle_json(&mut self, raw_json: &str) -> Result<String, PlayerError> {
        let cmd: PlayerWebCommand = serde_json::from_str(raw_json)?;
        let snap = self.execute(cmd)?;
        Ok(serde_json::to_string(&snap)?)
    }

    /// Returns the `<cut-player>` Custom Element specification (attributes, methods, events)
    /// consumed by `cut-wasm` in M10.
    #[must_use]
    pub fn web_component_spec() -> Value {
        json!({
            "tag": "cut-player",
            "attributes": [
                "composition-id",
                "controls",
                "loop",
                "in-frame",
                "out-frame",
                "playback-rate",
                "volume",
                "muted",
                "input-props"
            ],
            "methods": [
                "play",
                "pause",
                "togglePlay",
                "seekTo",
                "setPlaybackRate",
                "setVolume",
                "setMuted",
                "setInOutRange",
                "setInputProps"
            ],
            "events": [
                "play",
                "pause",
                "seeked",
                "frameupdate",
                "ended",
                "loopchanged",
                "ratechanged",
                "volumechanged",
                "rangechanged",
                "propschanged"
            ]
        })
    }
}
