//! Deterministic embeddable player controller (`PlayerController`), events, and frame rendering.

use cut_comp::{
    render_compiled_frame, rgba_hash, AssetPrefetchCache, CompError, CompiledComposition,
    CompiledFrameParams, CompositionMeta, RuntimeConfig, VideoConfig,
};
use cut_gfx::FontManager;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use thiserror::Error;

/// Errors emitted by `cut-player`.
#[derive(Debug, Error)]
pub enum PlayerError {
    #[error("composition error: {0}")]
    Composition(#[from] CompError),
    #[error("invalid range: in_frame ({in_frame}) must be <= out_frame ({out_frame})")]
    InvalidRange { in_frame: u64, out_frame: u64 },
    #[error("invalid playback rate: {0}")]
    InvalidRate(f64),
    #[error("invalid json command: {0}")]
    Json(#[from] serde_json::Error),
}

/// Configuration for initializing an embeddable `PlayerController` or `CutPlayerWidget`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerConfig {
    pub initial_frame: u64,
    pub in_frame: Option<u64>,
    pub out_frame: Option<u64>,
    pub looping: bool,
    pub playback_rate: f64,
    pub volume: f32,
    pub muted: bool,
    pub show_controls: bool,
    pub input_props: Value,
    pub max_preview_dim: u32,
}

impl Default for PlayerConfig {
    fn default() -> Self {
        Self {
            initial_frame: 0,
            in_frame: None,
            out_frame: None,
            looping: true,
            playback_rate: 1.0,
            volume: 1.0,
            muted: false,
            show_controls: true,
            input_props: json!({}),
            max_preview_dim: 640,
        }
    }
}

/// Events emitted by `PlayerController` for host applications (`egui` or `<cut-player>` web bridge).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlayerEvent {
    Play,
    Pause,
    Seeked { frame: u64 },
    FrameUpdate { frame: u64 },
    Ended { frame: u64 },
    LoopChanged { looping: bool },
    RateChanged { rate: f64 },
    VolumeChanged { volume: f32, muted: bool },
    RangeChanged { in_frame: u64, out_frame: u64 },
    PropsChanged,
}

/// Rendered straight-RGBA8 frame snapshot cached by `PlayerController`.
#[derive(Debug, Clone)]
pub struct RenderedFrameSnapshot {
    pub frame: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub hash: u64,
}

/// Embeddable deterministic composition player controller.
pub struct PlayerController {
    compiled: CompiledComposition,
    composition_id: Option<String>,
    meta: CompositionMeta,
    current_frame: u64,
    in_frame: u64,
    out_frame: u64,
    is_playing: bool,
    looping: bool,
    playback_rate: f64,
    volume: f32,
    muted: bool,
    show_controls: bool,
    input_props: Value,
    max_preview_dim: u32,
    fractional_accum: f64,
    events: Vec<PlayerEvent>,
    fonts: FontManager,
    prefetch: AssetPrefetchCache,
    cached_frame: Option<RenderedFrameSnapshot>,
    cached_key: Option<String>,
}

impl PlayerController {
    /// Builds a `PlayerController` from virtual TSX/JS source files.
    pub fn from_virtual_files(
        entry_path: &str,
        virtual_files: &BTreeMap<String, String>,
        root_dir: Option<&Path>,
        composition_id: Option<&str>,
        config: PlayerConfig,
    ) -> Result<Self, PlayerError> {
        let compiled = CompiledComposition::from_virtual_files(
            entry_path,
            virtual_files,
            root_dir,
            RuntimeConfig::default(),
        )?;
        let list = compiled.list_compositions(&config.input_props)?;
        let meta = if let Some(cid) = composition_id {
            list.into_iter()
                .find(|m| m.id == cid)
                .unwrap_or_else(|| default_meta(cid))
        } else {
            list.into_iter()
                .next()
                .unwrap_or_else(|| default_meta("Main"))
        };

        let max_frame = meta.duration_in_frames.saturating_sub(1);
        let in_frame = config.in_frame.unwrap_or(0).min(max_frame);
        let out_frame = config.out_frame.unwrap_or(max_frame).min(max_frame);
        if in_frame > out_frame {
            return Err(PlayerError::InvalidRange {
                in_frame,
                out_frame,
            });
        }
        if !config.playback_rate.is_finite() || config.playback_rate <= 0.0 {
            return Err(PlayerError::InvalidRate(config.playback_rate));
        }

        let current_frame = config.initial_frame.clamp(in_frame, out_frame);
        let mut prefetch = AssetPrefetchCache::default();
        if let Some(root) = root_dir {
            prefetch = prefetch.with_static_root(root);
        }

        Ok(Self {
            compiled,
            composition_id: Some(meta.id.clone()),
            meta,
            current_frame,
            in_frame,
            out_frame,
            is_playing: false,
            looping: config.looping,
            playback_rate: config.playback_rate,
            volume: config.volume.clamp(0.0, 1.0),
            muted: config.muted,
            show_controls: config.show_controls,
            input_props: config.input_props,
            max_preview_dim: config.max_preview_dim.max(32),
            fractional_accum: 0.0,
            events: Vec::new(),
            fonts: FontManager::new(false, None),
            prefetch,
            cached_frame: None,
            cached_key: None,
        })
    }

    /// Builds a `PlayerController` directly from one of the 13 built-in templates.
    pub fn from_template(template_id: &str, config: PlayerConfig) -> Result<Self, PlayerError> {
        let tpl = cut_comp::get_template(template_id).ok_or_else(|| {
            PlayerError::Composition(CompError::CompositionNotFound {
                id: template_id.to_string(),
            })
        })?;
        Self::from_virtual_files(
            &tpl.entry_path,
            &tpl.source_files,
            None,
            Some(&tpl.composition_id),
            config,
        )
    }

    #[must_use]
    pub fn meta(&self) -> &CompositionMeta {
        &self.meta
    }

    #[must_use]
    pub fn current_frame(&self) -> u64 {
        self.current_frame
    }

    #[must_use]
    pub fn in_frame(&self) -> u64 {
        self.in_frame
    }

    #[must_use]
    pub fn out_frame(&self) -> u64 {
        self.out_frame
    }

    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.is_playing
    }

    #[must_use]
    pub fn is_looping(&self) -> bool {
        self.looping
    }

    #[must_use]
    pub fn playback_rate(&self) -> f64 {
        self.playback_rate
    }

    #[must_use]
    pub fn volume(&self) -> f32 {
        self.volume
    }

    #[must_use]
    pub fn is_muted(&self) -> bool {
        self.muted
    }

    #[must_use]
    pub fn show_controls(&self) -> bool {
        self.show_controls
    }

    pub fn set_show_controls(&mut self, show: bool) {
        self.show_controls = show;
    }

    #[must_use]
    pub fn input_props(&self) -> &Value {
        &self.input_props
    }

    pub fn play(&mut self) {
        if !self.is_playing {
            if self.current_frame >= self.out_frame {
                self.current_frame = self.in_frame;
            }
            self.is_playing = true;
            self.events.push(PlayerEvent::Play);
        }
    }

    pub fn pause(&mut self) {
        if self.is_playing {
            self.is_playing = false;
            self.events.push(PlayerEvent::Pause);
        }
    }

    pub fn toggle_play(&mut self) {
        if self.is_playing {
            self.pause();
        } else {
            self.play();
        }
    }

    pub fn seek(&mut self, frame: u64) {
        let clamped = frame.clamp(self.in_frame, self.out_frame);
        self.current_frame = clamped;
        self.fractional_accum = 0.0;
        self.events.push(PlayerEvent::Seeked { frame: clamped });
    }

    pub fn set_looping(&mut self, looping: bool) {
        if self.looping != looping {
            self.looping = looping;
            self.events.push(PlayerEvent::LoopChanged { looping });
        }
    }

    pub fn set_playback_rate(&mut self, rate: f64) -> Result<(), PlayerError> {
        if !rate.is_finite() || rate <= 0.0 || rate > 16.0 {
            return Err(PlayerError::InvalidRate(rate));
        }
        self.playback_rate = rate;
        self.events.push(PlayerEvent::RateChanged { rate });
        Ok(())
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.events.push(PlayerEvent::VolumeChanged {
            volume: self.volume,
            muted: self.muted,
        });
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.events.push(PlayerEvent::VolumeChanged {
            volume: self.volume,
            muted: self.muted,
        });
    }

    pub fn set_in_out_range(&mut self, in_frame: u64, out_frame: u64) -> Result<(), PlayerError> {
        let max_frame = self.meta.duration_in_frames.saturating_sub(1);
        let i = in_frame.min(max_frame);
        let o = out_frame.min(max_frame);
        if i > o {
            return Err(PlayerError::InvalidRange {
                in_frame: i,
                out_frame: o,
            });
        }
        self.in_frame = i;
        self.out_frame = o;
        if self.current_frame < i || self.current_frame > o {
            self.current_frame = self.current_frame.clamp(i, o);
            self.events.push(PlayerEvent::Seeked {
                frame: self.current_frame,
            });
        }
        self.events.push(PlayerEvent::RangeChanged {
            in_frame: i,
            out_frame: o,
        });
        Ok(())
    }

    pub fn set_input_props(&mut self, props: Value) {
        self.input_props = props;
        self.cached_key = None;
        self.events.push(PlayerEvent::PropsChanged);
    }

    /// Advances playback deterministically by `dt_secs` seconds.
    pub fn step(&mut self, dt_secs: f64) -> u64 {
        if !self.is_playing || !dt_secs.is_finite() || dt_secs <= 0.0 {
            return self.current_frame;
        }
        let fps = self.meta.fps.max(1.0);
        self.fractional_accum += dt_secs * fps * self.playback_rate;
        let delta = self.fractional_accum.floor() as u64;
        if delta == 0 {
            return self.current_frame;
        }
        self.fractional_accum -= delta as f64;
        let span = self
            .out_frame
            .saturating_sub(self.in_frame)
            .saturating_add(1)
            .max(1);
        let candidate = self.current_frame.saturating_add(delta);
        if candidate > self.out_frame {
            if self.looping {
                let wrapped = self.in_frame + ((candidate - self.in_frame) % span);
                self.current_frame = wrapped;
                self.events
                    .push(PlayerEvent::FrameUpdate { frame: wrapped });
            } else {
                self.current_frame = self.out_frame;
                self.is_playing = false;
                self.events.push(PlayerEvent::FrameUpdate {
                    frame: self.out_frame,
                });
                self.events.push(PlayerEvent::Ended {
                    frame: self.out_frame,
                });
            }
        } else {
            self.current_frame = candidate;
            self.events.push(PlayerEvent::FrameUpdate {
                frame: self.current_frame,
            });
        }
        self.current_frame
    }

    /// Drains all queued player events since the last drain.
    pub fn drain_events(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut self.events)
    }

    /// Renders (or returns cached) straight-RGBA8 frame for `current_frame` + `input_props`.
    pub fn render_current_frame(&mut self) -> Result<&RenderedFrameSnapshot, PlayerError> {
        let props_key = serde_json::to_string(&self.input_props).unwrap_or_default();
        let cache_key = format!(
            "{}:{}:{}:{}",
            self.meta.id, self.current_frame, self.max_preview_dim, props_key
        );
        let needs_render =
            self.cached_key.as_deref() != Some(cache_key.as_str()) || self.cached_frame.is_none();

        if needs_render {
            let max_side = self.meta.width.max(self.meta.height).max(1);
            let scale = if max_side > self.max_preview_dim {
                f64::from(self.max_preview_dim) / f64::from(max_side)
            } else {
                1.0
            };
            let pw = ((f64::from(self.meta.width) * scale).round() as u32).max(16);
            let ph = ((f64::from(self.meta.height) * scale).round() as u32).max(16);
            let cfg = VideoConfig {
                id: self.meta.id.clone(),
                width: pw,
                height: ph,
                fps: self.meta.fps,
                duration_in_frames: self.meta.duration_in_frames,
            };
            let rendered = render_compiled_frame(
                &self.compiled,
                &CompiledFrameParams {
                    composition_id: self.composition_id.as_deref(),
                    frame: self.current_frame,
                    input_props: &self.input_props,
                    config_override: Some(&cfg),
                },
                &mut self.fonts,
                &mut self.prefetch,
                None,
            )?;
            let hash = rgba_hash(&rendered.image);
            self.cached_frame = Some(RenderedFrameSnapshot {
                frame: self.current_frame,
                width: rendered.image.width,
                height: rendered.image.height,
                rgba: rendered.image.rgba,
                hash,
            });
            self.cached_key = Some(cache_key);
        }
        Ok(self
            .cached_frame
            .as_ref()
            .expect("cached frame initialized above"))
    }
}

fn default_meta(id: &str) -> CompositionMeta {
    CompositionMeta {
        id: id.to_string(),
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_in_frames: 90,
        default_props: json!({}),
        schema: None,
        folder: None,
        is_still: false,
    }
}
