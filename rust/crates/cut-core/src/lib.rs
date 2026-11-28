#![forbid(unsafe_code)]

pub mod bus;
pub mod commands;
pub mod diff;
pub mod error;
pub mod events;
pub mod keyframes;
pub mod model;

#[cfg(test)]
mod error_code_tests;
#[cfg(test)]
mod tests;

pub use bus::{BatchExecutionOutcome, BranchInfo, CheckpointInfo, CommandBus, ExecutionOutcome};
pub use commands::{Command, CommandExecutor};
pub use diff::{compute_diff, TimelineDiff};
pub use error::StructuredError;
pub use events::{
    CoEditEvent, CoEditEventBus, CoEditEventKind, CoEditSubscription, EditActor,
    SharedProjectSession,
};
pub use keyframes::{
    evaluate_clip_effects_at, evaluate_clip_time_remap, evaluate_clip_transform_at,
    evaluate_composition_props_at, evaluate_cubic_bezier_easing, evaluate_keyframes,
    evaluate_param, evaluate_spring_easing, evaluate_track, is_valid_clip_param, InterpolationMode,
    Keyframe, KeyframeTrack, TimeRemapCurve, STANDARD_CLIP_PARAMS,
};
pub use model::{
    Asset, AssetMetadata, AssetProxyConfig, AudioBus, AudioChannelLayout, AudioCrossfade,
    AudioCrossfadeCurve, AudioDspEffect, AudioDspKind, AudioDspTargetKind, AudioExportFormat,
    AudioExportSpec, BlendMode, BooleanOp, CaptionCue, Clip, ClipAttributeKind, ClipAudioParams,
    ClipColorLabel, ClipKind, ClipMask, ClipSelector, ClipTranscript, ColorCurves, ColorGradeSpec,
    ColorWheels, CompositionClipData, CompositionProject, CompoundClipDef, CornerPin,
    EffectInstance, EffectPreset, EqBand, EqBandKind, FillStyle, FreezeFrame, GradientStop,
    HslQualifier, InputColorSpace, MaskKeyframe, MaskMode, MaskVertex, MotionTrack,
    MulticamClipState, Point2D, ProxyStatus, RangeMarker, ResolvedClipSegment, Sequence,
    ShapeBooleanLayer, ShapeGeometry, ShapePathOp, ShapeRevealKind, SidechainLink, StrokeStyle,
    Subclip, SvgData, TextAlign, TextAnimator, TextAnimatorPreset, TextAnimatorUnit,
    TextBackground, TextClipData, TextGradient, TextOnPath, TextShadow, TextSpan, TextSpanStyle,
    TextStroke, Timeline, ToneMapping, Track, TrackAudioSettings, TrackKind, TrackSample,
    TranscriptWord, Transform3D, Transition, TransitionAlignment, TransitionKind, TrimPath, Vec3,
    VectorShapeData,
};
