use crate::AiError;
use cut_audio::AudioBuffer;
use cut_core::{AudioChannelLayout, CaptionCue};
use cut_media::sha256_hex;
use cut_render::FrameBuffer;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Request for pluggable generative image synthesis.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ImageGenRequest {
    pub prompt: String,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub seed: u64,
}

/// Request for pluggable generative video clip synthesis.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct VideoGenRequest {
    pub prompt: String,
    pub width: u32,
    pub height: u32,
    pub num_frames: usize,
    #[serde(default)]
    pub seed: u64,
}

/// Request for pluggable text-to-speech synthesis.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TtsRequest {
    pub text: String,
    pub voice: String,
    pub sample_rate: u32,
}

/// Request for pluggable generative music/SFX synthesis.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MusicGenRequest {
    pub prompt: String,
    pub duration_secs: f64,
    pub sample_rate: u32,
    #[serde(default)]
    pub seed: u64,
}

/// Request for pluggable caption translation.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CaptionTranslateRequest {
    pub cues: Vec<CaptionCue>,
    pub target_language: String,
}

/// Pluggable trait for image generation backends (local diffusion or remote API).
pub trait ImageGenProvider: Send + Sync {
    fn provider_name(&self) -> &str;
    fn generate_image(&self, req: &ImageGenRequest) -> Result<FrameBuffer, AiError>;
}

/// Pluggable trait for video generation backends.
pub trait VideoGenProvider: Send + Sync {
    fn provider_name(&self) -> &str;
    fn generate_video(&self, req: &VideoGenRequest) -> Result<Vec<FrameBuffer>, AiError>;
}

/// Pluggable trait for text-to-speech synthesis backends.
pub trait TtsProvider: Send + Sync {
    fn provider_name(&self) -> &str;
    fn synthesize_speech(&self, req: &TtsRequest) -> Result<AudioBuffer, AiError>;
}

/// Pluggable trait for music/SFX synthesis backends.
pub trait MusicGenProvider: Send + Sync {
    fn provider_name(&self) -> &str;
    fn generate_music(&self, req: &MusicGenRequest) -> Result<AudioBuffer, AiError>;
}

/// Pluggable trait for caption/subtitle translation backends.
pub trait CaptionTranslateProvider: Send + Sync {
    fn provider_name(&self) -> &str;
    fn translate_captions(&self, req: &CaptionTranslateRequest) -> Result<Vec<CaptionCue>, AiError>;
}

/// Deterministic offline provider implementing all 5 generative/translation provider traits
/// for reproducible local workflows, golden verification, and CI tests.
#[derive(Debug, Default, Clone)]
pub struct DeterministicLocalProvider;

fn prompt_rgb_seed(prompt: &str, seed: u64) -> [u8; 3] {
    let payload = format!("{prompt}:{seed}");
    let hex = sha256_hex(payload.as_bytes());
    let b = hex.as_bytes();
    [
        b.first().copied().unwrap_or(96),
        b.get(1).copied().unwrap_or(128),
        b.get(2).copied().unwrap_or(160),
    ]
}

impl ImageGenProvider for DeterministicLocalProvider {
    fn provider_name(&self) -> &str {
        "deterministic_local"
    }

    fn generate_image(&self, req: &ImageGenRequest) -> Result<FrameBuffer, AiError> {
        if req.prompt.trim().is_empty() || req.width == 0 || req.height == 0 {
            return Err(AiError::InvalidInput(
                "ImageGenRequest requires non-empty prompt and positive dimensions.".to_string(),
            ));
        }
        let [br, bg, bb] = prompt_rgb_seed(&req.prompt, req.seed);
        let mut rgba = vec![0u8; (req.width as usize) * (req.height as usize) * 4];
        for y in 0..req.height {
            let vf = y as f32 / req.height.max(1) as f32;
            for x in 0..req.width {
                let uf = x as f32 / req.width.max(1) as f32;
                let idx = ((y * req.width + x) * 4) as usize;
                rgba[idx] = (f32::from(br) * (0.4 + 0.6 * uf)).clamp(0.0, 255.0) as u8;
                rgba[idx + 1] = (f32::from(bg) * (0.4 + 0.6 * vf)).clamp(0.0, 255.0) as u8;
                rgba[idx + 2] = bb;
                rgba[idx + 3] = 255;
            }
        }
        Ok(FrameBuffer {
            width: req.width,
            height: req.height,
            rgba,
        })
    }
}

impl VideoGenProvider for DeterministicLocalProvider {
    fn provider_name(&self) -> &str {
        "deterministic_local"
    }

    fn generate_video(&self, req: &VideoGenRequest) -> Result<Vec<FrameBuffer>, AiError> {
        if req.prompt.trim().is_empty()
            || req.width == 0
            || req.height == 0
            || req.num_frames == 0
        {
            return Err(AiError::InvalidInput(
                "VideoGenRequest requires non-empty prompt, positive dimensions, and num_frames > 0."
                    .to_string(),
            ));
        }
        let mut frames = Vec::with_capacity(req.num_frames);
        for f in 0..req.num_frames {
            frames.push(self.generate_image(&ImageGenRequest {
                prompt: req.prompt.clone(),
                width: req.width,
                height: req.height,
                seed: req.seed.wrapping_add(f as u64),
            })?);
        }
        Ok(frames)
    }
}

impl TtsProvider for DeterministicLocalProvider {
    fn provider_name(&self) -> &str {
        "deterministic_local"
    }

    fn synthesize_speech(&self, req: &TtsRequest) -> Result<AudioBuffer, AiError> {
        if req.text.trim().is_empty() || req.sample_rate == 0 {
            return Err(AiError::InvalidInput(
                "TtsRequest requires non-empty text and sample_rate > 0.".to_string(),
            ));
        }
        let word_count = req.text.split_whitespace().count().max(1);
        let duration_secs = (word_count as f64 * 0.35).clamp(0.25, 30.0);
        let num_samples = (duration_secs * f64::from(req.sample_rate)).round() as usize;
        let base_freq = if req.voice.to_ascii_lowercase().contains("low") {
            140.0
        } else {
            220.0
        };
        Ok(AudioBuffer::sine(
            base_freq,
            req.sample_rate,
            AudioChannelLayout::Stereo,
            num_samples,
            0.35,
        ))
    }
}

impl MusicGenProvider for DeterministicLocalProvider {
    fn provider_name(&self) -> &str {
        "deterministic_local"
    }

    fn generate_music(&self, req: &MusicGenRequest) -> Result<AudioBuffer, AiError> {
        if req.prompt.trim().is_empty()
            || !req.duration_secs.is_finite()
            || req.duration_secs <= 0.0
            || req.sample_rate == 0
        {
            return Err(AiError::InvalidInput(
                "MusicGenRequest requires non-empty prompt, positive duration_secs, and sample_rate > 0."
                    .to_string(),
            ));
        }
        let num_samples = (req.duration_secs * f64::from(req.sample_rate)).round() as usize;
        let root_hz = 220.0 + ((req.seed % 7) as f64) * 30.0;
        Ok(AudioBuffer::sine(
            root_hz,
            req.sample_rate,
            AudioChannelLayout::Stereo,
            num_samples,
            0.25,
        ))
    }
}

impl CaptionTranslateProvider for DeterministicLocalProvider {
    fn provider_name(&self) -> &str {
        "deterministic_local"
    }

    fn translate_captions(&self, req: &CaptionTranslateRequest) -> Result<Vec<CaptionCue>, AiError> {
        let lang = req.target_language.trim();
        if lang.is_empty() {
            return Err(AiError::InvalidInput(
                "CaptionTranslateRequest requires a non-empty target_language.".to_string(),
            ));
        }
        Ok(req
            .cues
            .iter()
            .map(|c| {
                let mut cloned = c.clone();
                cloned.text = format!("[{lang}] {}", c.text);
                cloned
            })
            .collect())
    }
}
