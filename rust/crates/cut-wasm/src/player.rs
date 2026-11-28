//! Stateful WASM `<cut-player>` session bridging `cut-core::CommandBus`, deterministic frame
//! rendering, playback transport, events, and JSON Web Component commands.

use crate::compositor::{render_timeline_frame_rgba, WasmRenderedFrame};
use cut_core::{Command, CommandBus, Timeline};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum WasmPlayerError {
    #[error("Invalid JSON payload: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Invalid playback rate {0} (must be finite and in 0.1..=16.0).")]
    InvalidRate(f64),
    #[error("Invalid in/out frame range ({in_frame}..={out_frame}).")]
    InvalidRange { in_frame: u64, out_frame: u64 },
    #[error("Command execution error ({code}): {message}")]
    Command { code: String, message: String },
}

/// Inbound JSON commands accepted by `<cut-player>` WASM instances (wire-compatible with
/// `cut-player::PlayerWebCommand`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WasmPlayerCommand {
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

/// Outbound playback events emitted to `<cut-player>` DOM listeners.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WasmPlayerEvent {
    Play { frame: u64 },
    Pause { frame: u64 },
    Seeked { frame: u64 },
    FrameUpdate { frame: u64 },
    Ended { frame: u64 },
    LoopChanged { looping: bool },
    RateChanged { rate: f64 },
    VolumeChanged { volume: f32, muted: bool },
    RangeChanged { in_frame: u64, out_frame: u64 },
    PropsChanged,
}

/// Serializable state snapshot emitted to browser `<cut-player>` hosts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WasmPlayerSnapshot {
    pub project_name: String,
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
    pub frame_hash: String,
    pub events: Vec<WasmPlayerEvent>,
}

/// Client-side WASM player + timeline editing session.
pub struct WasmPlayerSession {
    bus: CommandBus,
    duration_override: Option<u64>,
    current_frame: u64,
    fractional_frame: f64,
    in_frame: u64,
    out_frame: u64,
    is_playing: bool,
    looping: bool,
    playback_rate: f64,
    volume: f32,
    muted: bool,
    show_controls: bool,
    input_props: Value,
    events: Vec<WasmPlayerEvent>,
}

impl WasmPlayerSession {
    #[must_use]
    pub fn new(timeline: Timeline) -> Self {
        let total = timeline
            .clips
            .iter()
            .map(cut_core::Clip::end_frame)
            .max()
            .unwrap_or(60)
            .max(1);
        Self {
            bus: CommandBus::new(timeline),
            duration_override: None,
            current_frame: 0,
            fractional_frame: 0.0,
            in_frame: 0,
            out_frame: total.saturating_sub(1),
            is_playing: false,
            looping: false,
            playback_rate: 1.0,
            volume: 1.0,
            muted: false,
            show_controls: true,
            input_props: json!({}),
            events: Vec::new(),
        }
    }

    #[must_use]
    pub fn timeline(&self) -> &Timeline {
        &self.bus.timeline
    }

    #[must_use]
    pub fn duration_in_frames(&self) -> u64 {
        if let Some(d) = self.duration_override {
            return d.max(1);
        }
        self.bus
            .timeline
            .clips
            .iter()
            .map(cut_core::Clip::end_frame)
            .max()
            .unwrap_or(60)
            .max(1)
    }

    pub fn set_duration_override(&mut self, frames: u64) {
        let d = frames.max(1);
        self.duration_override = Some(d);
        self.out_frame = self.out_frame.min(d.saturating_sub(1));
        self.in_frame = self.in_frame.min(self.out_frame);
        self.current_frame = self.current_frame.clamp(self.in_frame, self.out_frame);
    }

    /// Executes any `cut-core` atomic undoable `Command` encoded as JSON.
    pub fn execute_core_command_json(&mut self, cmd_json: &str) -> Result<Value, WasmPlayerError> {
        let cmd: Command = serde_json::from_str(cmd_json)?;
        let outcome = self.bus.execute_with_diff(&cmd, false, None).map_err(|e| {
            WasmPlayerError::Command {
                code: e.code,
                message: e.message,
            }
        })?;
        let new_dur = self.duration_in_frames();
        if self.out_frame < new_dur.saturating_sub(1) && self.duration_override.is_none() {
            self.out_frame = new_dur.saturating_sub(1);
        }
        Ok(serde_json::to_value(outcome)?)
    }

    pub fn undo(&mut self) -> bool {
        self.bus.undo().is_ok()
    }

    pub fn redo(&mut self) -> bool {
        self.bus.redo().is_ok()
    }

    /// Renders the current playhead frame into deterministic RGBA8 pixels + WebGPU uniforms.
    #[must_use]
    pub fn render_current_frame(&self) -> WasmRenderedFrame {
        let tl = &self.bus.timeline;
        render_timeline_frame_rgba(tl, self.current_frame, tl.width, tl.height)
    }

    /// Renders an arbitrary frame at explicit dimensions (for client-side WebCodecs export).
    #[must_use]
    pub fn render_frame_at(&self, frame: u64, width: u32, height: u32) -> WasmRenderedFrame {
        render_timeline_frame_rgba(&self.bus.timeline, frame, width, height)
    }

    /// Executes a typed `<cut-player>` command and returns the updated snapshot with drained events.
    pub fn execute(
        &mut self,
        cmd: WasmPlayerCommand,
    ) -> Result<WasmPlayerSnapshot, WasmPlayerError> {
        let max_frame = self.duration_in_frames().saturating_sub(1);
        match cmd {
            WasmPlayerCommand::Play => {
                if !self.is_playing {
                    self.is_playing = true;
                    self.events.push(WasmPlayerEvent::Play {
                        frame: self.current_frame,
                    });
                }
            }
            WasmPlayerCommand::Pause => {
                if self.is_playing {
                    self.is_playing = false;
                    self.events.push(WasmPlayerEvent::Pause {
                        frame: self.current_frame,
                    });
                }
            }
            WasmPlayerCommand::TogglePlay => {
                if self.is_playing {
                    self.is_playing = false;
                    self.events.push(WasmPlayerEvent::Pause {
                        frame: self.current_frame,
                    });
                } else {
                    self.is_playing = true;
                    self.events.push(WasmPlayerEvent::Play {
                        frame: self.current_frame,
                    });
                }
            }
            WasmPlayerCommand::Seek { frame } => {
                let target = frame.clamp(self.in_frame, self.out_frame.min(max_frame));
                self.current_frame = target;
                self.fractional_frame = target as f64;
                self.events.push(WasmPlayerEvent::Seeked { frame: target });
            }
            WasmPlayerCommand::Step { dt_secs } => {
                if self.is_playing && dt_secs.is_finite() && dt_secs > 0.0 {
                    let fps = f64::from(self.bus.timeline.fps.max(1));
                    let range_end = self.out_frame.min(max_frame);
                    let range_len = (range_end.saturating_sub(self.in_frame) + 1) as f64;
                    self.fractional_frame += dt_secs * fps * self.playback_rate;
                    let rel = self.fractional_frame - (self.in_frame as f64);
                    if rel >= range_len {
                        if self.looping {
                            let wrapped = rel.rem_euclid(range_len);
                            self.fractional_frame = (self.in_frame as f64) + wrapped;
                            let next = (self.fractional_frame.floor() as u64)
                                .clamp(self.in_frame, range_end);
                            if next != self.current_frame {
                                self.current_frame = next;
                                self.events
                                    .push(WasmPlayerEvent::FrameUpdate { frame: next });
                            }
                        } else {
                            self.current_frame = range_end;
                            self.fractional_frame = range_end as f64;
                            self.is_playing = false;
                            self.events
                                .push(WasmPlayerEvent::FrameUpdate { frame: range_end });
                            self.events
                                .push(WasmPlayerEvent::Ended { frame: range_end });
                        }
                    } else {
                        let next =
                            (self.fractional_frame.floor() as u64).clamp(self.in_frame, range_end);
                        if next != self.current_frame {
                            self.current_frame = next;
                            self.events
                                .push(WasmPlayerEvent::FrameUpdate { frame: next });
                        }
                    }
                }
            }
            WasmPlayerCommand::SetLoop { looping } => {
                self.looping = looping;
                self.events.push(WasmPlayerEvent::LoopChanged { looping });
            }
            WasmPlayerCommand::SetRate { rate } => {
                if !rate.is_finite() || !(0.1..=16.0).contains(&rate) {
                    return Err(WasmPlayerError::InvalidRate(rate));
                }
                self.playback_rate = rate;
                self.events.push(WasmPlayerEvent::RateChanged { rate });
            }
            WasmPlayerCommand::SetVolume { volume } => {
                let v = if volume.is_finite() {
                    volume.clamp(0.0, 2.0)
                } else {
                    1.0
                };
                self.volume = v;
                self.events.push(WasmPlayerEvent::VolumeChanged {
                    volume: self.volume,
                    muted: self.muted,
                });
            }
            WasmPlayerCommand::SetMuted { muted } => {
                self.muted = muted;
                self.events.push(WasmPlayerEvent::VolumeChanged {
                    volume: self.volume,
                    muted: self.muted,
                });
            }
            WasmPlayerCommand::SetRange {
                in_frame,
                out_frame,
            } => {
                if in_frame > out_frame || out_frame > max_frame {
                    return Err(WasmPlayerError::InvalidRange {
                        in_frame,
                        out_frame,
                    });
                }
                self.in_frame = in_frame;
                self.out_frame = out_frame;
                self.current_frame = self.current_frame.clamp(in_frame, out_frame);
                self.fractional_frame = self.current_frame as f64;
                self.events.push(WasmPlayerEvent::RangeChanged {
                    in_frame,
                    out_frame,
                });
            }
            WasmPlayerCommand::SetProps { props } => {
                self.input_props = props;
                self.events.push(WasmPlayerEvent::PropsChanged);
            }
            WasmPlayerCommand::GetSnapshot => {}
        }

        let rendered = self.render_current_frame();
        let tl = &self.bus.timeline;
        let events = std::mem::take(&mut self.events);
        Ok(WasmPlayerSnapshot {
            project_name: tl.name.clone(),
            width: tl.width,
            height: tl.height,
            fps: f64::from(tl.fps.max(1)),
            duration_in_frames: self.duration_in_frames(),
            current_frame: self.current_frame,
            in_frame: self.in_frame,
            out_frame: self.out_frame,
            is_playing: self.is_playing,
            looping: self.looping,
            playback_rate: self.playback_rate,
            volume: self.volume,
            muted: self.muted,
            show_controls: self.show_controls,
            input_props: self.input_props.clone(),
            frame_hash: format!("0x{:016x}", rendered.hash),
            events,
        })
    }

    pub fn handle_json(&mut self, raw_json: &str) -> Result<String, WasmPlayerError> {
        let cmd: WasmPlayerCommand = serde_json::from_str(raw_json)?;
        let snap = self.execute(cmd)?;
        Ok(serde_json::to_string(&snap)?)
    }
}

/// Returns the `<cut-player>` Custom Element specification matching `cut-player`.
#[must_use]
pub fn cut_player_web_component_spec() -> Value {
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
            "setInputProps",
            "exportMp4"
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
