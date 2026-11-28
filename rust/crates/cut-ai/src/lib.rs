#![forbid(unsafe_code)]

//! Local deterministic AI, computer vision, audio separation, model cache, and visual QA
//! primitives for CUT.

pub mod audio_ai;
pub mod lint;
pub mod models;
pub mod providers;
pub mod transcript;
pub mod vision;

#[cfg(test)]
mod tests;

use thiserror::Error;

/// Unified error type for `cut-ai` operations.
#[derive(Debug, Error)]
pub enum AiError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid input: {0}")]
    InvalidInput(String),
    #[error("AI model '{0}' not found in catalog.")]
    ModelNotFound(String),
    #[error("Checksum mismatch for model '{model_id}': expected {expected}, got {actual}.")]
    ChecksumMismatch {
        model_id: String,
        expected: String,
        actual: String,
    },
}

pub use audio_ai::{isolate_voice, separate_stems, SeparatedStems};
pub use lint::{
    lint_timeline_visuals, TimelineLintDiagnostic, VisualLintConfig, VisualLintKind,
    VisualLintReport, VisualLintSeverity,
};
pub use models::{builtin_model_catalog, AiModelKind, ModelCache, ModelSpec, ModelStatus};
pub use providers::{
    CaptionTranslateProvider, CaptionTranslateRequest, DeterministicLocalProvider,
    ImageGenProvider, ImageGenRequest, MusicGenProvider, MusicGenRequest, TtsProvider, TtsRequest,
    VideoGenProvider, VideoGenRequest,
};
pub use transcript::{
    build_delete_filler_words_command, detect_filler_word_ids, is_filler_word,
    transcribe_audio_buffer, transcript_to_caption_cues, TranscribeOptions, TranscriptResult,
    FILLER_WORDS,
};
pub use vision::{
    build_tracked_mask_commands, compute_ai_matte, compute_auto_reframe_commands,
    detect_content_scene_cuts, detect_focal_point, estimate_block_optical_flow,
    estimate_frame_translation, interpolate_frame_optical_flow, render_optical_flow_speed_ramp,
    stabilize_frame_sequence, track_planar_box_sequence, track_point_sequence, upscale_rgba,
    AiMatteConfig, AiMatteResult, FlowField, FocalPoint, PlanarTrackConfig, PointTrackConfig,
    SceneCutCandidate, StabilizationResult,
};
