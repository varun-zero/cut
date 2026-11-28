//! `wasm-bindgen` JavaScript exports for browser `<cut-player>`, WebGPU, and WebCodecs muxing.

use crate::compositor::WEBGPU_COMPOSITOR_WGSL;
use crate::muxer::{
    WebCodecsAudioCodec, WebCodecsAudioConfig, WebCodecsEncodedChunk, WebCodecsMp4Muxer,
    WebCodecsMuxConfig, WebCodecsVideoCodec, WebCodecsVideoConfig,
};
use crate::player::{cut_player_web_component_spec, WasmPlayerSession};
use cut_core::Timeline;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn webgpu_compositor_wgsl() -> String {
    WEBGPU_COMPOSITOR_WGSL.to_string()
}

#[wasm_bindgen]
pub fn cut_player_component_spec_json() -> String {
    cut_player_web_component_spec().to_string()
}

#[wasm_bindgen]
pub struct WasmCutPlayer {
    session: WasmPlayerSession,
}

#[wasm_bindgen]
impl WasmCutPlayer {
    #[wasm_bindgen(constructor)]
    pub fn new(name: &str, fps: u32, width: u32, height: u32) -> Self {
        let tl = Timeline::new(name, fps.max(1), width.max(2), height.max(2));
        Self {
            session: WasmPlayerSession::new(tl),
        }
    }

    pub fn from_timeline_json(timeline_json: &str) -> Result<WasmCutPlayer, JsValue> {
        let tl: Timeline = serde_json::from_str(timeline_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid timeline JSON: {e}")))?;
        Ok(Self {
            session: WasmPlayerSession::new(tl),
        })
    }

    pub fn execute_core_command(&mut self, command_json: &str) -> Result<String, JsValue> {
        let out = self
            .session
            .execute_core_command_json(command_json)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(out.to_string())
    }

    pub fn handle_player_command(&mut self, command_json: &str) -> Result<String, JsValue> {
        self.session
            .handle_json(command_json)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn undo(&mut self) -> bool {
        self.session.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.session.redo()
    }

    pub fn render_current_frame_rgba(&self) -> Vec<u8> {
        self.session.render_current_frame().rgba
    }

    pub fn render_frame_rgba(&self, frame: u32, width: u32, height: u32) -> Vec<u8> {
        self.session
            .render_frame_at(u64::from(frame), width, height)
            .rgba
    }

    pub fn webgpu_layer_uniforms_json(&self, frame: u32, width: u32, height: u32) -> String {
        let rendered = self
            .session
            .render_frame_at(u64::from(frame), width, height);
        serde_json::to_string(&rendered.webgpu_layers).unwrap_or_else(|_| "[]".to_string())
    }
}

#[wasm_bindgen]
pub struct WasmMp4Muxer {
    inner: WebCodecsMp4Muxer,
}

#[wasm_bindgen]
impl WasmMp4Muxer {
    #[wasm_bindgen(constructor)]
    pub fn new(
        video_codec: &str,
        width: u32,
        height: u32,
        fps: u32,
        audio_codec: Option<String>,
        audio_sample_rate: Option<u32>,
        audio_channels: Option<u16>,
    ) -> Result<WasmMp4Muxer, JsValue> {
        let v_codec = match video_codec.to_ascii_lowercase().as_str() {
            "vp9" | "vp09" => WebCodecsVideoCodec::Vp9,
            _ => WebCodecsVideoCodec::H264,
        };
        let audio = audio_codec.map(|ac| WebCodecsAudioConfig {
            codec: match ac.to_ascii_lowercase().as_str() {
                "opus" => WebCodecsAudioCodec::Opus,
                _ => WebCodecsAudioCodec::Aac,
            },
            sample_rate: audio_sample_rate.unwrap_or(48_000),
            channels: audio_channels.unwrap_or(2),
            decoder_config: Vec::new(),
        });
        let inner = WebCodecsMp4Muxer::new(WebCodecsMuxConfig {
            video: WebCodecsVideoConfig {
                codec: v_codec,
                width,
                height,
                fps,
                decoder_config: Vec::new(),
            },
            audio,
        })
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(Self { inner })
    }

    pub fn push_video_chunk(
        &mut self,
        is_keyframe: bool,
        timestamp_us: f64,
        duration_us: f64,
        data: &[u8],
    ) -> Result<(), JsValue> {
        self.inner
            .push_chunk(WebCodecsEncodedChunk {
                is_video: true,
                is_keyframe,
                timestamp_us: timestamp_us.max(0.0) as u64,
                duration_us: duration_us.max(0.0) as u64,
                data: data.to_vec(),
            })
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn push_audio_chunk(
        &mut self,
        is_keyframe: bool,
        timestamp_us: f64,
        duration_us: f64,
        data: &[u8],
    ) -> Result<(), JsValue> {
        self.inner
            .push_chunk(WebCodecsEncodedChunk {
                is_video: false,
                is_keyframe,
                timestamp_us: timestamp_us.max(0.0) as u64,
                duration_us: duration_us.max(0.0) as u64,
                data: data.to_vec(),
            })
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn finalize(&self) -> Result<Vec<u8>, JsValue> {
        self.inner
            .finalize()
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }
}
