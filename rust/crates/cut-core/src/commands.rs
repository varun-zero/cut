use crate::error::StructuredError;
use crate::keyframes::{
    is_valid_clip_param, InterpolationMode, Keyframe, KeyframeTrack, TimeRemapCurve,
};
use crate::model::{
    Asset, AssetMetadata, AssetProxyConfig, AudioBus, AudioChannelLayout, AudioCrossfade,
    AudioCrossfadeCurve, AudioDspEffect, AudioDspKind, AudioDspTargetKind, AudioExportFormat,
    AudioExportSpec, BlendMode, CaptionCue, Clip, ClipAttributeKind, ClipAudioParams,
    ClipColorLabel, ClipKind, ClipMask, ClipTranscript, ColorGradeSpec, CompositionClipData,
    CompositionProject, CompoundClipDef, EffectInstance, EffectPreset, EqBand, FreezeFrame,
    InputColorSpace, MaskKeyframe, MaskMode, MaskVertex, MotionTrack, MulticamClipState,
    ProxyStatus, RangeMarker, Sequence, ShapeGeometry, ShapePathOp, ShapeRevealKind,
    SidechainLink, Subclip, SvgData, TextAnimator, TextClipData, Timeline, ToneMapping, Track,
    TrackAudioSettings, TrackKind, TrackSample, TranscriptWord, Transform3D, Transition,
    TransitionAlignment, TransitionKind, VectorShapeData,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    RegisterAsset {
        id: String,
        path: String,
        duration_frames: u64,
        width: u32,
        height: u32,
        fps: u32,
    },
    AddClip {
        track_id: String,
        asset_id: String,
        name: Option<String>,
        start_frame: u64,
        duration_frames: u64,
    },
    SplitClip {
        clip_id: String,
        frame: u64,
    },
    TrimClip {
        clip_id: String,
        start_frame: Option<u64>,
        duration_frames: Option<u64>,
        source_in_frame: Option<u64>,
    },
    DeleteClip {
        clip_id: String,
        ripple: bool,
    },
    SetTransition {
        clip_id: String,
        edge: String,
        kind: TransitionKind,
        duration_frames: u64,
    },
    RollTrim {
        left_clip_id: String,
        right_clip_id: String,
        delta_frames: i64,
    },
    SlipTrim {
        clip_id: String,
        delta_frames: i64,
    },
    SlideTrim {
        clip_id: String,
        delta_frames: i64,
    },
    RippleTrim {
        clip_id: String,
        edge: String,
        delta_frames: i64,
    },
    ExtendEdit {
        clip_id: String,
        edge: String,
        target_frame: u64,
    },
    InsertEdit {
        track_id: String,
        asset_id: String,
        name: Option<String>,
        source_in_frame: Option<u64>,
        source_out_frame: Option<u64>,
        target_in_frame: u64,
        target_out_frame: Option<u64>,
    },
    OverwriteEdit {
        track_id: String,
        asset_id: String,
        name: Option<String>,
        source_in_frame: Option<u64>,
        source_out_frame: Option<u64>,
        target_in_frame: u64,
        target_out_frame: Option<u64>,
    },
    LiftRange {
        track_id: String,
        start_frame: u64,
        end_frame: u64,
    },
    ExtractRange {
        track_id: String,
        start_frame: u64,
        end_frame: u64,
    },
    ReplaceEdit {
        clip_id: String,
        new_asset_id: String,
        new_source_in_frame: Option<u64>,
        new_name: Option<String>,
    },
    CloseGap {
        track_id: String,
        frame: u64,
    },
    AddTrack {
        id: Option<String>,
        name: String,
        kind: TrackKind,
    },
    DeleteTrack {
        track_id: String,
    },
    ReorderTracks {
        track_ids: Vec<String>,
    },
    SetTrackTarget {
        track_id: String,
        targeted: bool,
    },
    LinkClips {
        clip_ids: Vec<String>,
    },
    UnlinkClips {
        clip_ids: Vec<String>,
    },
    GroupClips {
        clip_ids: Vec<String>,
        group_id: Option<String>,
    },
    UngroupClips {
        group_id: String,
    },
    SetClipColorLabel {
        clip_id: String,
        color: ClipColorLabel,
    },
    CreateSubclip {
        asset_id: String,
        name: String,
        in_frame: u64,
        out_frame: u64,
    },
    AddSubclipToTimeline {
        track_id: String,
        subclip_id: String,
        start_frame: u64,
    },
    CreateNestedSequence {
        id: Option<String>,
        name: String,
        fps: u32,
        width: u32,
        height: u32,
        tracks: Vec<Track>,
        clips: Vec<Clip>,
    },
    AddNestedSequenceClip {
        track_id: String,
        sequence_id: String,
        start_frame: u64,
        duration_frames: Option<u64>,
    },
    CreateCompoundClip {
        clip_ids: Vec<String>,
        name: String,
    },
    AddMarker {
        start_frame: u64,
        duration_frames: u64,
        label: String,
        color: ClipColorLabel,
        notes: String,
    },
    UpdateMarker {
        marker_id: String,
        start_frame: Option<u64>,
        duration_frames: Option<u64>,
        label: Option<String>,
        color: Option<ClipColorLabel>,
        notes: Option<String>,
    },
    DeleteMarker {
        marker_id: String,
    },
    CopyClips {
        clip_ids: Vec<String>,
    },
    PasteClips {
        track_id: Option<String>,
        target_frame: u64,
    },
    PasteAttributes {
        source_clip_id: Option<String>,
        target_clip_ids: Vec<String>,
        attributes: Vec<ClipAttributeKind>,
    },
    SetClipParams {
        clip_id: String,
        #[serde(default)]
        reversed: Option<bool>,
        #[serde(default)]
        freeze_frame: Option<Option<FreezeFrame>>,
        #[serde(default)]
        transform: Option<Transform3D>,
        #[serde(default)]
        frame_blending: Option<bool>,
        #[serde(default)]
        blend_mode: Option<BlendMode>,
        #[serde(default)]
        motion_blur: Option<bool>,
    },
    SetKeyframe {
        clip_id: String,
        param: String,
        frame: u64,
        value: f64,
        #[serde(default)]
        interpolation: Option<InterpolationMode>,
    },
    DeleteKeyframe {
        clip_id: String,
        param: String,
        frame: u64,
    },
    MoveKeyframe {
        clip_id: String,
        param: String,
        from_frame: u64,
        to_frame: u64,
    },
    ScaleKeyframes {
        clip_id: String,
        param: String,
        time_scale: f64,
        value_scale: f64,
        #[serde(default)]
        pivot_frame: f64,
        #[serde(default)]
        pivot_value: f64,
    },
    CopyKeyframes {
        clip_id: String,
        param: String,
        #[serde(default)]
        start_frame: Option<u64>,
        #[serde(default)]
        end_frame: Option<u64>,
    },
    PasteKeyframes {
        clip_id: String,
        param: String,
        at_frame: u64,
    },
    SetKeyframeInterpolation {
        clip_id: String,
        param: String,
        frame: u64,
        interpolation: InterpolationMode,
    },
    SetTimeRemap {
        clip_id: String,
        enabled: bool,
        keyframes: Vec<Keyframe>,
    },
    ApplyEffect {
        clip_id: String,
        effect_id: String,
        #[serde(default)]
        params: BTreeMap<String, f64>,
        #[serde(default)]
        mix: Option<f64>,
        #[serde(default)]
        enabled: Option<bool>,
        #[serde(default)]
        instance_id: Option<String>,
    },
    RemoveEffect {
        clip_id: String,
        effect_instance_id: String,
    },
    ReorderEffects {
        clip_id: String,
        ordered_instance_ids: Vec<String>,
    },
    UpdateEffectParams {
        clip_id: String,
        effect_instance_id: String,
        params: BTreeMap<String, f64>,
    },
    SetEffectMix {
        clip_id: String,
        effect_instance_id: String,
        mix: f64,
    },
    SetEffectEnabled {
        clip_id: String,
        effect_instance_id: String,
        enabled: bool,
    },
    SaveEffectPreset {
        name: String,
        clip_id: String,
        effect_instance_id: String,
    },
    ApplyEffectPreset {
        clip_id: String,
        preset_name: String,
        #[serde(default)]
        instance_id: Option<String>,
    },
    CopyEffects {
        clip_id: String,
    },
    PasteEffects {
        clip_id: String,
        #[serde(default)]
        replace: Option<bool>,
    },
    SetColorGrade {
        clip_id: String,
        color_grade: Option<ColorGradeSpec>,
    },
    SetClipInputTransform {
        clip_id: String,
        input_space: InputColorSpace,
    },
    SetSequenceOutputTransform {
        #[serde(default)]
        sequence_id: Option<String>,
        output_space: InputColorSpace,
        #[serde(default)]
        tone_mapping: Option<ToneMapping>,
    },
    ConfigureTransition {
        clip_id: String,
        edge: String,
        kind: TransitionKind,
        duration_frames: u64,
        #[serde(default)]
        alignment: Option<TransitionAlignment>,
        #[serde(default)]
        angle_deg: Option<f64>,
        #[serde(default)]
        color: Option<[f64; 4]>,
        #[serde(default)]
        shape: Option<ShapeRevealKind>,
        #[serde(default)]
        custom_id: Option<String>,
        #[serde(default)]
        params: Option<BTreeMap<String, f64>>,
    },
    RemoveTransition {
        clip_id: String,
        edge: String,
    },
    SetTrackDefaultTransition {
        track_id: String,
        transition: Option<Transition>,
    },
    AddMask {
        clip_id: String,
        #[serde(default)]
        mask_id: Option<String>,
        #[serde(default)]
        name: Option<String>,
        vertices: Vec<MaskVertex>,
        #[serde(default)]
        closed: Option<bool>,
        #[serde(default)]
        feather: Option<f64>,
        #[serde(default)]
        expand: Option<f64>,
        #[serde(default)]
        invert: Option<bool>,
        #[serde(default)]
        opacity: Option<f64>,
        #[serde(default)]
        mode: Option<MaskMode>,
        #[serde(default)]
        enabled: Option<bool>,
        #[serde(default)]
        effects_only: Option<bool>,
    },
    UpdateMask {
        clip_id: String,
        mask_id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        vertices: Option<Vec<MaskVertex>>,
        #[serde(default)]
        closed: Option<bool>,
        #[serde(default)]
        feather: Option<f64>,
        #[serde(default)]
        expand: Option<f64>,
        #[serde(default)]
        invert: Option<bool>,
        #[serde(default)]
        opacity: Option<f64>,
        #[serde(default)]
        mode: Option<MaskMode>,
        #[serde(default)]
        enabled: Option<bool>,
        #[serde(default)]
        effects_only: Option<bool>,
    },
    DeleteMask {
        clip_id: String,
        mask_id: String,
    },
    ReorderMasks {
        clip_id: String,
        ordered_mask_ids: Vec<String>,
    },
    SetMaskKeyframe {
        clip_id: String,
        mask_id: String,
        frame: u64,
        vertices: Vec<MaskVertex>,
        #[serde(default)]
        closed: Option<bool>,
    },
    AddAdjustmentClip {
        track_id: String,
        #[serde(default)]
        name: Option<String>,
        start_frame: u64,
        duration_frames: u64,
    },
    AddText {
        track_id: String,
        #[serde(default)]
        name: Option<String>,
        start_frame: u64,
        duration_frames: u64,
        text: TextClipData,
    },
    UpdateTextStyle {
        clip_id: String,
        text: TextClipData,
    },
    SetTextAnimator {
        clip_id: String,
        animator: Option<TextAnimator>,
    },
    AddShape {
        track_id: String,
        #[serde(default)]
        name: Option<String>,
        start_frame: u64,
        duration_frames: u64,
        shape: VectorShapeData,
    },
    EditShapePath {
        clip_id: String,
        op: ShapePathOp,
    },
    AddSvg {
        track_id: String,
        #[serde(default)]
        name: Option<String>,
        start_frame: u64,
        duration_frames: u64,
        svg: SvgData,
    },
    SetClipAudioParams {
        clip_id: String,
        #[serde(default)]
        gain_db: Option<f64>,
        #[serde(default)]
        pan: Option<f64>,
        #[serde(default)]
        speed: Option<f64>,
        #[serde(default)]
        pitch_semitones: Option<f64>,
        #[serde(default)]
        pitch_preserve: Option<bool>,
    },
    SetTrackAudioMix {
        track_id: String,
        #[serde(default)]
        gain_db: Option<f64>,
        #[serde(default)]
        pan: Option<f64>,
        #[serde(default)]
        muted: Option<bool>,
        #[serde(default)]
        solo: Option<bool>,
        #[serde(default)]
        channel_layout: Option<AudioChannelLayout>,
    },
    CreateAudioBus {
        #[serde(default)]
        bus_id: Option<String>,
        name: String,
        #[serde(default)]
        gain_db: Option<f64>,
        #[serde(default)]
        pan: Option<f64>,
        #[serde(default)]
        channel_layout: Option<AudioChannelLayout>,
        #[serde(default)]
        output_bus_id: Option<String>,
    },
    RouteTrackToBus {
        track_id: String,
        #[serde(default)]
        bus_id: Option<String>,
    },
    AddAudioDsp {
        target_kind: AudioDspTargetKind,
        #[serde(default)]
        target_id: Option<String>,
        #[serde(default)]
        effect_id: Option<String>,
        kind: AudioDspKind,
        #[serde(default)]
        params: BTreeMap<String, f64>,
        #[serde(default)]
        eq_bands: Vec<EqBand>,
        #[serde(default)]
        mix: Option<f64>,
        #[serde(default)]
        enabled: Option<bool>,
    },
    UpdateAudioDsp {
        target_kind: AudioDspTargetKind,
        #[serde(default)]
        target_id: Option<String>,
        effect_id: String,
        #[serde(default)]
        params: Option<BTreeMap<String, f64>>,
        #[serde(default)]
        eq_bands: Option<Vec<EqBand>>,
        #[serde(default)]
        mix: Option<f64>,
        #[serde(default)]
        enabled: Option<bool>,
    },
    RemoveAudioDsp {
        target_kind: AudioDspTargetKind,
        #[serde(default)]
        target_id: Option<String>,
        effect_id: String,
    },
    AddSidechainLink {
        #[serde(default)]
        link_id: Option<String>,
        trigger_track_id: String,
        target_track_id: String,
        threshold_db: f64,
        ratio: f64,
        attack_ms: f64,
        release_ms: f64,
    },
    RemoveSidechainLink {
        link_id: String,
    },
    SetAudioCrossfade {
        clip_id: String,
        edge: String,
        curve: AudioCrossfadeCurve,
        duration_frames: u64,
        #[serde(default)]
        alignment: Option<TransitionAlignment>,
    },
    RecordVoiceover {
        track_id: String,
        #[serde(default)]
        asset_id: Option<String>,
        path: String,
        #[serde(default)]
        name: Option<String>,
        start_frame: u64,
        duration_frames: u64,
    },
    ExportAudio {
        output_path: String,
        format: AudioExportFormat,
        #[serde(default)]
        sample_rate: Option<u32>,
        #[serde(default)]
        channel_layout: Option<AudioChannelLayout>,
        #[serde(default)]
        bitrate_kbps: Option<u32>,
        #[serde(default)]
        target_lufs: Option<f64>,
    },
    AddCompositionClip {
        track_id: String,
        #[serde(default)]
        name: Option<String>,
        start_frame: u64,
        duration_frames: u64,
        composition: CompositionClipData,
    },
    UpdateCompositionProps {
        clip_id: String,
        props: serde_json::Value,
        #[serde(default)]
        composition_id: Option<String>,
    },
    CreateComposition {
        id: String,
        entry_path: String,
        #[serde(default)]
        source_files: BTreeMap<String, String>,
        #[serde(default)]
        composition_id: Option<String>,
        #[serde(default)]
        props: serde_json::Value,
        #[serde(default)]
        root_dir: Option<String>,
    },
    WriteFile {
        composition_id: String,
        path: String,
        content: String,
    },
    SetCompositionProps {
        composition_id: String,
        props: serde_json::Value,
        #[serde(default)]
        export_id: Option<String>,
    },
    EmbedCompositionOnTimeline {
        composition_id: String,
        track_id: String,
        #[serde(default)]
        name: Option<String>,
        start_frame: u64,
        duration_frames: u64,
        #[serde(default)]
        props_override: Option<serde_json::Value>,
    },
    MoveClip {
        clip_id: String,
        #[serde(default)]
        target_track_id: Option<String>,
        start_frame: u64,
    },
    SetTrackHeight {
        track_id: String,
        height_px: u16,
    },
    SetAssetMetadata {
        asset_id: String,
        #[serde(default)]
        bin: Option<String>,
        #[serde(default)]
        tags: Option<Vec<String>>,
        #[serde(default)]
        proxy_status: Option<ProxyStatus>,
    },
    CreateMulticamClip {
        track_id: String,
        name: String,
        angle_asset_ids: Vec<String>,
        #[serde(default)]
        active_angle: usize,
        start_frame: u64,
        duration_frames: u64,
    },
    SwitchMulticamAngle {
        clip_id: String,
        angle_index: usize,
        #[serde(default)]
        at_frame: Option<u64>,
    },
    SetCaptionCues {
        #[serde(default)]
        track_id: Option<String>,
        cues: Vec<CaptionCue>,
    },
    SetClipTranscript {
        clip_id: String,
        #[serde(default = "default_transcript_lang_cmd")]
        language: String,
        words: Vec<TranscriptWord>,
    },
    DeleteTranscriptWords {
        clip_id: String,
        word_ids: Vec<String>,
        #[serde(default = "default_true_cmd")]
        ripple: bool,
    },
    SetAssetProxy {
        asset_id: String,
        proxy_path: String,
        #[serde(default = "default_true_cmd")]
        use_proxy: bool,
        width: u32,
        height: u32,
        #[serde(default = "default_proxy_profile_cmd")]
        profile: String,
    },
    RelinkAsset {
        asset_id: String,
        new_path: String,
    },
    SetMotionTrack {
        id: String,
        clip_id: String,
        label: String,
        samples: Vec<TrackSample>,
    },
    ApplyTrackToClip {
        track_id: String,
        target_clip_id: String,
        #[serde(default = "default_true_cmd")]
        apply_position: bool,
        #[serde(default)]
        apply_scale: bool,
        #[serde(default)]
        apply_rotation: bool,
        #[serde(default)]
        target_mask_id: Option<String>,
    },
}

fn default_true_cmd() -> bool {
    true
}

fn default_transcript_lang_cmd() -> String {
    "en".to_string()
}

fn default_proxy_profile_cmd() -> String {
    "quarter_720p".to_string()
}

impl Command {
    pub const ALL_NAMES: &'static [&'static str] = &[
        "register_asset",
        "add_clip",
        "split_clip",
        "trim_clip",
        "delete_clip",
        "set_transition",
        "roll_trim",
        "slip_trim",
        "slide_trim",
        "ripple_trim",
        "extend_edit",
        "insert_edit",
        "overwrite_edit",
        "lift_range",
        "extract_range",
        "replace_edit",
        "close_gap",
        "add_track",
        "delete_track",
        "reorder_tracks",
        "set_track_target",
        "link_clips",
        "unlink_clips",
        "group_clips",
        "ungroup_clips",
        "set_clip_color_label",
        "create_subclip",
        "add_subclip_to_timeline",
        "create_nested_sequence",
        "add_nested_sequence_clip",
        "create_compound_clip",
        "add_marker",
        "update_marker",
        "delete_marker",
        "copy_clips",
        "paste_clips",
        "paste_attributes",
        "set_clip_params",
        "set_keyframe",
        "delete_keyframe",
        "move_keyframe",
        "scale_keyframes",
        "copy_keyframes",
        "paste_keyframes",
        "set_keyframe_interpolation",
        "set_time_remap",
        "apply_effect",
        "remove_effect",
        "reorder_effects",
        "update_effect_params",
        "set_effect_mix",
        "set_effect_enabled",
        "save_effect_preset",
        "apply_effect_preset",
        "copy_effects",
        "paste_effects",
        "set_color_grade",
        "set_clip_input_transform",
        "set_sequence_output_transform",
        "configure_transition",
        "remove_transition",
        "set_track_default_transition",
        "add_mask",
        "update_mask",
        "delete_mask",
        "reorder_masks",
        "set_mask_keyframe",
        "add_adjustment_clip",
        "add_text",
        "update_text_style",
        "set_text_animator",
        "add_shape",
        "edit_shape_path",
        "add_svg",
        "set_clip_audio_params",
        "set_track_audio_mix",
        "create_audio_bus",
        "route_track_to_bus",
        "add_audio_dsp",
        "update_audio_dsp",
        "remove_audio_dsp",
        "add_sidechain_link",
        "remove_sidechain_link",
        "set_audio_crossfade",
        "record_voiceover",
        "export_audio",
        "add_composition_clip",
        "update_composition_props",
        "create_composition",
        "write_file",
        "set_composition_props",
        "embed_composition_on_timeline",
        "move_clip",
        "set_track_height",
        "set_asset_metadata",
        "create_multicam_clip",
        "switch_multicam_angle",
        "set_caption_cues",
        "set_clip_transcript",
        "delete_transcript_words",
        "set_asset_proxy",
        "relink_asset",
        "set_motion_track",
        "apply_track_to_clip",
    ];

    pub fn name(&self) -> &'static str {
        match self {
            Command::RegisterAsset { .. } => "register_asset",
            Command::AddClip { .. } => "add_clip",
            Command::SplitClip { .. } => "split_clip",
            Command::TrimClip { .. } => "trim_clip",
            Command::DeleteClip { .. } => "delete_clip",
            Command::SetTransition { .. } => "set_transition",
            Command::RollTrim { .. } => "roll_trim",
            Command::SlipTrim { .. } => "slip_trim",
            Command::SlideTrim { .. } => "slide_trim",
            Command::RippleTrim { .. } => "ripple_trim",
            Command::ExtendEdit { .. } => "extend_edit",
            Command::InsertEdit { .. } => "insert_edit",
            Command::OverwriteEdit { .. } => "overwrite_edit",
            Command::LiftRange { .. } => "lift_range",
            Command::ExtractRange { .. } => "extract_range",
            Command::ReplaceEdit { .. } => "replace_edit",
            Command::CloseGap { .. } => "close_gap",
            Command::AddTrack { .. } => "add_track",
            Command::DeleteTrack { .. } => "delete_track",
            Command::ReorderTracks { .. } => "reorder_tracks",
            Command::SetTrackTarget { .. } => "set_track_target",
            Command::LinkClips { .. } => "link_clips",
            Command::UnlinkClips { .. } => "unlink_clips",
            Command::GroupClips { .. } => "group_clips",
            Command::UngroupClips { .. } => "ungroup_clips",
            Command::SetClipColorLabel { .. } => "set_clip_color_label",
            Command::CreateSubclip { .. } => "create_subclip",
            Command::AddSubclipToTimeline { .. } => "add_subclip_to_timeline",
            Command::CreateNestedSequence { .. } => "create_nested_sequence",
            Command::AddNestedSequenceClip { .. } => "add_nested_sequence_clip",
            Command::CreateCompoundClip { .. } => "create_compound_clip",
            Command::AddMarker { .. } => "add_marker",
            Command::UpdateMarker { .. } => "update_marker",
            Command::DeleteMarker { .. } => "delete_marker",
            Command::CopyClips { .. } => "copy_clips",
            Command::PasteClips { .. } => "paste_clips",
            Command::PasteAttributes { .. } => "paste_attributes",
            Command::SetClipParams { .. } => "set_clip_params",
            Command::SetKeyframe { .. } => "set_keyframe",
            Command::DeleteKeyframe { .. } => "delete_keyframe",
            Command::MoveKeyframe { .. } => "move_keyframe",
            Command::ScaleKeyframes { .. } => "scale_keyframes",
            Command::CopyKeyframes { .. } => "copy_keyframes",
            Command::PasteKeyframes { .. } => "paste_keyframes",
            Command::SetKeyframeInterpolation { .. } => "set_keyframe_interpolation",
            Command::SetTimeRemap { .. } => "set_time_remap",
            Command::ApplyEffect { .. } => "apply_effect",
            Command::RemoveEffect { .. } => "remove_effect",
            Command::ReorderEffects { .. } => "reorder_effects",
            Command::UpdateEffectParams { .. } => "update_effect_params",
            Command::SetEffectMix { .. } => "set_effect_mix",
            Command::SetEffectEnabled { .. } => "set_effect_enabled",
            Command::SaveEffectPreset { .. } => "save_effect_preset",
            Command::ApplyEffectPreset { .. } => "apply_effect_preset",
            Command::CopyEffects { .. } => "copy_effects",
            Command::PasteEffects { .. } => "paste_effects",
            Command::SetColorGrade { .. } => "set_color_grade",
            Command::SetClipInputTransform { .. } => "set_clip_input_transform",
            Command::SetSequenceOutputTransform { .. } => "set_sequence_output_transform",
            Command::ConfigureTransition { .. } => "configure_transition",
            Command::RemoveTransition { .. } => "remove_transition",
            Command::SetTrackDefaultTransition { .. } => "set_track_default_transition",
            Command::AddMask { .. } => "add_mask",
            Command::UpdateMask { .. } => "update_mask",
            Command::DeleteMask { .. } => "delete_mask",
            Command::ReorderMasks { .. } => "reorder_masks",
            Command::SetMaskKeyframe { .. } => "set_mask_keyframe",
            Command::AddAdjustmentClip { .. } => "add_adjustment_clip",
            Command::AddText { .. } => "add_text",
            Command::UpdateTextStyle { .. } => "update_text_style",
            Command::SetTextAnimator { .. } => "set_text_animator",
            Command::AddShape { .. } => "add_shape",
            Command::EditShapePath { .. } => "edit_shape_path",
            Command::AddSvg { .. } => "add_svg",
            Command::SetClipAudioParams { .. } => "set_clip_audio_params",
            Command::SetTrackAudioMix { .. } => "set_track_audio_mix",
            Command::CreateAudioBus { .. } => "create_audio_bus",
            Command::RouteTrackToBus { .. } => "route_track_to_bus",
            Command::AddAudioDsp { .. } => "add_audio_dsp",
            Command::UpdateAudioDsp { .. } => "update_audio_dsp",
            Command::RemoveAudioDsp { .. } => "remove_audio_dsp",
            Command::AddSidechainLink { .. } => "add_sidechain_link",
            Command::RemoveSidechainLink { .. } => "remove_sidechain_link",
            Command::SetAudioCrossfade { .. } => "set_audio_crossfade",
            Command::RecordVoiceover { .. } => "record_voiceover",
            Command::ExportAudio { .. } => "export_audio",
            Command::AddCompositionClip { .. } => "add_composition_clip",
            Command::UpdateCompositionProps { .. } => "update_composition_props",
            Command::CreateComposition { .. } => "create_composition",
            Command::WriteFile { .. } => "write_file",
            Command::SetCompositionProps { .. } => "set_composition_props",
            Command::EmbedCompositionOnTimeline { .. } => "embed_composition_on_timeline",
            Command::MoveClip { .. } => "move_clip",
            Command::SetTrackHeight { .. } => "set_track_height",
            Command::SetAssetMetadata { .. } => "set_asset_metadata",
            Command::CreateMulticamClip { .. } => "create_multicam_clip",
            Command::SwitchMulticamAngle { .. } => "switch_multicam_angle",
            Command::SetCaptionCues { .. } => "set_caption_cues",
            Command::SetClipTranscript { .. } => "set_clip_transcript",
            Command::DeleteTranscriptWords { .. } => "delete_transcript_words",
            Command::SetAssetProxy { .. } => "set_asset_proxy",
            Command::RelinkAsset { .. } => "relink_asset",
            Command::SetMotionTrack { .. } => "set_motion_track",
            Command::ApplyTrackToClip { .. } => "apply_track_to_clip",
        }
    }
}

pub trait CommandExecutor {
    fn apply(&self, timeline: &mut Timeline) -> Result<String, StructuredError>;
}

fn require_unlocked_track<'a>(
    timeline: &'a Timeline,
    track_id: &str,
) -> Result<&'a Track, StructuredError> {
    let track = timeline
        .tracks
        .iter()
        .find(|t| t.id == track_id)
        .ok_or_else(|| {
            StructuredError::new(
                "TRACK_NOT_FOUND",
                format!("Track '{track_id}' does not exist."),
                "Call get_timeline to list valid track IDs (e.g. 'track_v1').",
            )
        })?;
    if track.locked {
        return Err(StructuredError::new(
            "TRACK_LOCKED",
            format!("Track '{}' is locked.", track.name),
            "Unlock the track before mutating it.",
        ));
    }
    Ok(track)
}

fn find_clip_index(timeline: &Timeline, clip_id: &str) -> Result<usize, StructuredError> {
    timeline
        .clips
        .iter()
        .position(|c| c.id == clip_id)
        .ok_or_else(|| {
            StructuredError::new(
                "CLIP_NOT_FOUND",
                format!("Clip '{clip_id}' not found."),
                "Call get_timeline to inspect existing clip IDs.",
            )
        })
}

fn checked_add_signed(
    base: u64,
    delta: i64,
    code: &str,
    field: &str,
) -> Result<u64, StructuredError> {
    if delta >= 0 {
        base.checked_add(delta.unsigned_abs()).ok_or_else(|| {
            StructuredError::new(
                code,
                format!("Adding {delta} to {field} ({base}) overflows."),
                "Provide a smaller delta_frames value.",
            )
        })
    } else {
        base.checked_sub(delta.unsigned_abs()).ok_or_else(|| {
            StructuredError::new(
                code,
                format!("Adjusting {field} ({base}) by {delta} drops below 0."),
                "Provide a delta_frames value that keeps frames non-negative.",
            )
        })
    }
}

fn resolve_three_or_four_point(
    source_in: Option<u64>,
    source_out: Option<u64>,
    target_in: u64,
    target_out: Option<u64>,
) -> Result<(u64, u64), StructuredError> {
    match (source_in, source_out, target_out) {
        (Some(si), Some(so), None) => {
            if so < si + 2 {
                return Err(StructuredError::new(
                    "INVALID_EDIT_POINTS",
                    format!("source_out_frame ({so}) must be at least source_in_frame ({si}) + 2."),
                    "Provide source_out_frame >= source_in_frame + 2.",
                ));
            }
            Ok((si, so - si))
        }
        (Some(si), None, Some(to)) => {
            if to < target_in + 2 {
                return Err(StructuredError::new(
                    "INVALID_EDIT_POINTS",
                    format!(
                        "target_out_frame ({to}) must be at least target_in_frame ({target_in}) + 2."
                    ),
                    "Provide target_out_frame >= target_in_frame + 2.",
                ));
            }
            Ok((si, to - target_in))
        }
        (None, Some(so), Some(to)) => {
            if to < target_in + 2 {
                return Err(StructuredError::new(
                    "INVALID_EDIT_POINTS",
                    format!(
                        "target_out_frame ({to}) must be at least target_in_frame ({target_in}) + 2."
                    ),
                    "Provide target_out_frame >= target_in_frame + 2.",
                ));
            }
            let dur = to - target_in;
            if so < dur {
                return Err(StructuredError::new(
                    "INVALID_EDIT_POINTS",
                    format!("source_out_frame ({so}) is shorter than target duration ({dur})."),
                    "Increase source_out_frame or shorten target range.",
                ));
            }
            Ok((so - dur, dur))
        }
        (Some(si), Some(so), Some(to)) => {
            if so < si + 2 || to < target_in + 2 {
                return Err(StructuredError::new(
                    "INVALID_EDIT_POINTS",
                    "Both source and target ranges must be at least 2 frames long in a 4-point edit.",
                    "Ensure out_frame >= in_frame + 2 for both source and target.",
                ));
            }
            Ok((si, to - target_in))
        }
        _ => Err(StructuredError::new(
            "INVALID_EDIT_POINTS",
            "3-point or 4-point edit requires target_in_frame plus at least two of (source_in_frame, source_out_frame, target_out_frame).",
            "Pass source_in_frame + source_out_frame, or source_in_frame + target_out_frame, or all four points.",
        )),
    }
}

struct ClipSpec {
    id: String,
    track_id: String,
    asset_id: String,
    name: String,
    start_frame: u64,
    duration_frames: u64,
    source_in_frame: u64,
    source_duration_frames: Option<u64>,
}

fn new_default_clip(spec: ClipSpec) -> Clip {
    Clip {
        id: spec.id,
        track_id: spec.track_id,
        asset_id: spec.asset_id,
        kind: ClipKind::Media,
        name: spec.name,
        start_frame: spec.start_frame,
        duration_frames: spec.duration_frames,
        source_in_frame: spec.source_in_frame,
        source_duration_frames: spec.source_duration_frames,
        transition_in: Transition::default(),
        transition_out: Transition::default(),
        color_label: ClipColorLabel::None,
        link_id: None,
        group_id: None,
        nested_sequence_id: None,
        compound_id: None,
        subclip_id: None,
        reversed: false,
        freeze_frame: None,
        transform: Transform3D::default(),
        frame_blending: false,
        blend_mode: BlendMode::Normal,
        motion_blur: false,
        keyframes: BTreeMap::new(),
        time_remap: None,
        effects: Vec::new(),
        color_grade: None,
        masks: Vec::new(),
        text: None,
        shape: None,
        svg: None,
        composition: None,
        audio: ClipAudioParams::default(),
    }
}

fn carve_range_on_track(timeline: &mut Timeline, track_id: &str, start_frame: u64, end_frame: u64) {
    let mut updated = Vec::with_capacity(timeline.clips.len() + 1);
    let mut next_id = timeline.next_id;

    for clip in timeline.clips.drain(..) {
        if clip.track_id != track_id {
            updated.push(clip);
            continue;
        }
        let c_start = clip.start_frame;
        let c_end = clip.end_frame();
        if c_end <= start_frame || c_start >= end_frame {
            updated.push(clip);
        } else if c_start >= start_frame && c_end <= end_frame {
            // Fully removed
        } else if c_start < start_frame && c_end > end_frame {
            let left_dur = start_frame - c_start;
            let right_offset = end_frame - c_start;
            let right_dur = c_end - end_frame;
            let mut left = clip.clone();
            left.duration_frames = left_dur;
            left.transition_out = Transition::default();
            left.transition_in.duration_frames =
                left.transition_in.duration_frames.min(left_dur / 2);

            let right_id = format!("clip_{next_id}");
            next_id += 1;
            let mut right = clip;
            right.id = right_id;
            right.start_frame = end_frame;
            right.duration_frames = right_dur;
            right.source_in_frame = right.source_in_frame.saturating_add(right_offset);
            right.transition_in = Transition::default();
            right.transition_out.duration_frames =
                right.transition_out.duration_frames.min(right_dur / 2);

            if left.duration_frames > 0 {
                updated.push(left);
            }
            if right.duration_frames > 0 {
                updated.push(right);
            }
        } else if c_start < start_frame {
            let left_dur = start_frame - c_start;
            let mut left = clip;
            left.duration_frames = left_dur;
            left.transition_out = Transition::default();
            left.transition_in.duration_frames =
                left.transition_in.duration_frames.min(left_dur / 2);
            if left.duration_frames > 0 {
                updated.push(left);
            }
        } else {
            let trim_in = end_frame - c_start;
            let right_dur = c_end - end_frame;
            let mut right = clip;
            right.start_frame = end_frame;
            right.duration_frames = right_dur;
            right.source_in_frame = right.source_in_frame.saturating_add(trim_in);
            right.transition_in = Transition::default();
            right.transition_out.duration_frames =
                right.transition_out.duration_frames.min(right_dur / 2);
            if right.duration_frames > 0 {
                updated.push(right);
            }
        }
    }

    timeline.clips = updated;
    timeline.next_id = next_id;
}

fn asset_duration(timeline: &Timeline, asset_id: &str) -> Option<u64> {
    timeline
        .assets
        .iter()
        .find(|a| a.id == asset_id)
        .map(|a| a.duration_frames)
}

fn apply_clip_attributes(target: &mut Clip, source: &Clip, attrs: &[ClipAttributeKind]) {
    let apply_all = attrs.contains(&ClipAttributeKind::All);
    if apply_all || attrs.contains(&ClipAttributeKind::Transform) {
        target.transform = source.transform.clone();
        target.blend_mode = source.blend_mode;
        target.motion_blur = source.motion_blur;
    }
    if apply_all || attrs.contains(&ClipAttributeKind::Transitions) {
        let mut t_in = source.transition_in.clone();
        t_in.duration_frames = t_in.duration_frames.min(target.duration_frames / 2);
        target.transition_in = t_in;
        let mut t_out = source.transition_out.clone();
        t_out.duration_frames = t_out.duration_frames.min(target.duration_frames / 2);
        target.transition_out = t_out;
    }
    if apply_all || attrs.contains(&ClipAttributeKind::ColorLabel) {
        target.color_label = source.color_label;
    }
    if apply_all || attrs.contains(&ClipAttributeKind::PlaybackFlags) {
        target.reversed = source.reversed;
        target.freeze_frame = source.freeze_frame;
        target.frame_blending = source.frame_blending;
        target.time_remap = source.time_remap.clone();
    }
    if apply_all || attrs.contains(&ClipAttributeKind::Effects) {
        target.effects = source.effects.clone();
    }
    if apply_all || attrs.contains(&ClipAttributeKind::Keyframes) {
        target.keyframes = source.keyframes.clone();
    }
    if apply_all || attrs.contains(&ClipAttributeKind::ColorGrade) {
        target.color_grade = source.color_grade.clone();
    }
    if apply_all || attrs.contains(&ClipAttributeKind::Masks) {
        target.masks = source.masks.clone();
    }
}

fn validate_color_grade(spec: &ColorGradeSpec) -> Result<(), StructuredError> {
    let wheel_vals = [
        spec.wheels.lift[0],
        spec.wheels.lift[1],
        spec.wheels.lift[2],
        spec.wheels.gamma[0],
        spec.wheels.gamma[1],
        spec.wheels.gamma[2],
        spec.wheels.gain[0],
        spec.wheels.gain[1],
        spec.wheels.gain[2],
        spec.wheels.offset[0],
        spec.wheels.offset[1],
        spec.wheels.offset[2],
    ];
    if wheel_vals.iter().any(|v| !v.is_finite()) {
        return Err(StructuredError::new(
            "INVALID_PARAM",
            "Color wheel values must be finite numbers.",
            "Pass finite lift/gamma/gain/offset RGB floats.",
        ));
    }
    if spec.wheels.gamma.iter().any(|&g| g <= 0.0) {
        return Err(StructuredError::new(
            "INVALID_PARAM",
            "Color wheel gamma components must be > 0.",
            "Pass positive gamma values (default 1.0).",
        ));
    }
    for curve in [
        &spec.curves.rgb,
        &spec.curves.red,
        &spec.curves.green,
        &spec.curves.blue,
        &spec.curves.luma,
        &spec.curves.hue_vs_sat,
        &spec.curves.hue_vs_hue,
    ] {
        if curve.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return Err(StructuredError::new(
                "INVALID_PARAM",
                "Color curve control points must be finite.",
                "Provide finite x and y coordinates for all curve points.",
            ));
        }
    }
    if let Some(q) = spec.qualifier {
        let qvals = [
            q.hue_center,
            q.hue_width,
            q.sat_min,
            q.sat_max,
            q.luma_min,
            q.luma_max,
            q.softness,
            q.hue_shift,
            q.sat_scale,
            q.luma_offset,
        ];
        if qvals.iter().any(|v| !v.is_finite()) || q.hue_width <= 0.0 || q.softness < 0.0 {
            return Err(StructuredError::new(
                "INVALID_PARAM",
                "HSL qualifier contains invalid or non-finite parameters.",
                "Ensure all qualifier fields are finite, hue_width > 0, and softness >= 0.",
            ));
        }
    }
    Ok(())
}

impl CommandExecutor for Command {
    fn apply(&self, timeline: &mut Timeline) -> Result<String, StructuredError> {
        match self {
            Command::RegisterAsset {
                id,
                path,
                duration_frames,
                width,
                height,
                fps,
            } => {
                if id.trim().is_empty() || path.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_ASSET",
                        "Asset id and path must be non-empty.",
                        "Provide non-empty id and path strings.",
                    ));
                }
                if *duration_frames == 0 || *width == 0 || *height == 0 || *fps == 0 {
                    return Err(StructuredError::new(
                        "INVALID_ASSET",
                        "Asset duration_frames, width, height, and fps must be > 0.",
                        "Pass positive integers for duration_frames, width, height, and fps.",
                    ));
                }
                timeline.assets.retain(|a| a.id != *id);
                timeline.assets.push(Asset {
                    id: id.clone(),
                    path: path.clone(),
                    duration_frames: *duration_frames,
                    width: *width,
                    height: *height,
                    fps: *fps,
                });
                Ok(format!("Registered asset '{id}'"))
            }
            Command::AddClip {
                track_id,
                asset_id,
                name,
                start_frame,
                duration_frames,
            } => {
                require_unlocked_track(timeline, track_id)?;
                if *duration_frames < 2 {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        "Clip duration must be at least 2 frames.",
                        "Provide duration_frames >= 2.",
                    ));
                }
                let end = start_frame.saturating_add(*duration_frames);
                if timeline.track_has_overlap(track_id, *start_frame, end, &[]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!("Clip [{start_frame}, {end}) overlaps an existing clip on '{track_id}'."),
                        "Move start_frame outside existing clip ranges or use overwrite_edit/insert_edit.",
                    ));
                }
                let default_tr = timeline
                    .tracks
                    .iter()
                    .find(|t| t.id == *track_id)
                    .and_then(|t| t.default_transition.clone());
                let src_dur = asset_duration(timeline, asset_id);
                let id = timeline.alloc_id("clip");
                let mut clip = new_default_clip(ClipSpec {
                    id: id.clone(),
                    track_id: track_id.clone(),
                    asset_id: asset_id.clone(),
                    name: name.clone().unwrap_or_else(|| asset_id.clone()),
                    start_frame: *start_frame,
                    duration_frames: *duration_frames,
                    source_in_frame: 0,
                    source_duration_frames: src_dur,
                });
                if let Some(mut tr) = default_tr {
                    tr.duration_frames = tr.duration_frames.min(clip.duration_frames / 2);
                    clip.transition_in = tr;
                }
                timeline.clips.push(clip);
                Ok(format!("Added clip '{id}' at frame {start_frame}"))
            }
            Command::SplitClip { clip_id, frame } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let clip = timeline.clips[idx].clone();
                if *frame <= clip.start_frame || *frame >= clip.end_frame() {
                    return Err(StructuredError::new(
                        "SPLIT_OUT_OF_BOUNDS",
                        format!(
                            "Frame {frame} is outside clip '{clip_id}' range [{}, {}].",
                            clip.start_frame,
                            clip.end_frame()
                        ),
                        format!(
                            "Pass a frame strictly between {} and {}.",
                            clip.start_frame + 1,
                            clip.end_frame().saturating_sub(1)
                        ),
                    ));
                }
                let left_dur = frame - clip.start_frame;
                let right_dur = clip.duration_frames - left_dur;
                let right_id = timeline.alloc_id("clip");
                timeline.clips[idx].duration_frames = left_dur;
                timeline.clips[idx].transition_out = Transition::default();
                let mut right = clip;
                right.id = right_id.clone();
                right.start_frame = *frame;
                right.duration_frames = right_dur;
                right.source_in_frame = right.source_in_frame.saturating_add(left_dur);
                right.transition_in = Transition::default();
                timeline.clips.insert(idx + 1, right);
                Ok(format!(
                    "Split '{clip_id}' at frame {frame} -> '{right_id}'"
                ))
            }
            Command::TrimClip {
                clip_id,
                start_frame,
                duration_frames,
                source_in_frame,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;

                let new_start = start_frame.unwrap_or(timeline.clips[idx].start_frame);
                let new_dur = duration_frames.unwrap_or(timeline.clips[idx].duration_frames);
                if new_dur < 2 {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        "Trimmed duration must be >= 2 frames.",
                        "Provide duration_frames >= 2.",
                    ));
                }
                let new_end = new_start.saturating_add(new_dur);
                if timeline.track_has_overlap(&track_id, new_start, new_end, &[clip_id.as_str()]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "Trimmed range [{new_start}, {new_end}) overlaps another clip on '{track_id}'."
                        ),
                        "Use roll_trim, ripple_trim, or choose a non-overlapping range.",
                    ));
                }
                let clip = &mut timeline.clips[idx];
                clip.start_frame = new_start;
                clip.duration_frames = new_dur;
                if let Some(in_f) = source_in_frame {
                    clip.source_in_frame = *in_f;
                }
                clip.transition_in.duration_frames =
                    clip.transition_in.duration_frames.min(new_dur / 2);
                clip.transition_out.duration_frames =
                    clip.transition_out.duration_frames.min(new_dur / 2);
                Ok(format!("Trimmed clip '{clip_id}'"))
            }
            Command::DeleteClip { clip_id, ripple } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let removed = timeline.clips.remove(idx);
                if *ripple {
                    for c in &mut timeline.clips {
                        if c.track_id == removed.track_id && c.start_frame >= removed.end_frame() {
                            c.start_frame = c.start_frame.saturating_sub(removed.duration_frames);
                        }
                    }
                }
                Ok(format!("Deleted clip '{clip_id}' (ripple={ripple})"))
            }
            Command::SetTransition {
                clip_id,
                edge,
                kind,
                duration_frames,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let clip = &mut timeline.clips[idx];
                let tr =
                    Transition::simple(*kind, (*duration_frames).min(clip.duration_frames / 2));
                match edge.as_str() {
                    "in" => clip.transition_in = tr,
                    "out" => clip.transition_out = tr,
                    _ => {
                        return Err(StructuredError::new(
                            "INVALID_EDGE",
                            format!("Invalid transition edge '{edge}'."),
                            "Pass edge='in' or edge='out'.",
                        ));
                    }
                }
                Ok(format!("Set {edge} transition on '{clip_id}'"))
            }
            Command::RollTrim {
                left_clip_id,
                right_clip_id,
                delta_frames,
            } => {
                let left_idx = find_clip_index(timeline, left_clip_id)?;
                let right_idx = find_clip_index(timeline, right_clip_id)?;
                if left_idx == right_idx {
                    return Err(StructuredError::new(
                        "CLIPS_NOT_ADJACENT",
                        "left_clip_id and right_clip_id must be distinct adjacent clips.",
                        "Pass two different adjacent clip IDs on the same track.",
                    ));
                }
                let track_id = timeline.clips[left_idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if timeline.clips[right_idx].track_id != track_id
                    || timeline.clips[left_idx].end_frame() != timeline.clips[right_idx].start_frame
                {
                    return Err(StructuredError::new(
                        "CLIPS_NOT_ADJACENT",
                        format!(
                            "Clips '{left_clip_id}' and '{right_clip_id}' are not adjacent on the same track."
                        ),
                        "Ensure left.start_frame + left.duration_frames == right.start_frame on the same track.",
                    ));
                }
                let new_left_dur = checked_add_signed(
                    timeline.clips[left_idx].duration_frames,
                    *delta_frames,
                    "ROLL_OUT_OF_BOUNDS",
                    "left_clip.duration_frames",
                )?;
                let new_right_dur = checked_add_signed(
                    timeline.clips[right_idx].duration_frames,
                    -*delta_frames,
                    "ROLL_OUT_OF_BOUNDS",
                    "right_clip.duration_frames",
                )?;
                if new_left_dur < 2 || new_right_dur < 2 {
                    return Err(StructuredError::new(
                        "ROLL_OUT_OF_BOUNDS",
                        "Roll trim would reduce one of the clips below 2 frames.",
                        "Reduce |delta_frames| so both clips retain at least 2 frames.",
                    ));
                }
                let new_right_start = checked_add_signed(
                    timeline.clips[right_idx].start_frame,
                    *delta_frames,
                    "ROLL_OUT_OF_BOUNDS",
                    "right_clip.start_frame",
                )?;
                let new_right_src_in = checked_add_signed(
                    timeline.clips[right_idx].source_in_frame,
                    *delta_frames,
                    "ROLL_OUT_OF_BOUNDS",
                    "right_clip.source_in_frame",
                )?;
                if let Some(src_dur) = timeline.clips[left_idx].source_duration_frames {
                    if timeline.clips[left_idx].source_in_frame + new_left_dur > src_dur {
                        return Err(StructuredError::new(
                            "ROLL_OUT_OF_BOUNDS",
                            "Left clip does not have enough source media handle for this roll.",
                            "Reduce delta_frames to stay within left clip source duration.",
                        ));
                    }
                }
                timeline.clips[left_idx].duration_frames = new_left_dur;
                timeline.clips[right_idx].start_frame = new_right_start;
                timeline.clips[right_idx].duration_frames = new_right_dur;
                timeline.clips[right_idx].source_in_frame = new_right_src_in;
                Ok(format!(
                    "Rolled edit point between '{left_clip_id}' and '{right_clip_id}' by {delta_frames}f"
                ))
            }
            Command::SlipTrim {
                clip_id,
                delta_frames,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let new_src_in = checked_add_signed(
                    timeline.clips[idx].source_in_frame,
                    *delta_frames,
                    "SLIP_OUT_OF_BOUNDS",
                    "source_in_frame",
                )?;
                if let Some(src_dur) = timeline.clips[idx].source_duration_frames {
                    if new_src_in + timeline.clips[idx].duration_frames > src_dur {
                        return Err(StructuredError::new(
                            "SLIP_OUT_OF_BOUNDS",
                            format!(
                                "Slipping source_in to {new_src_in} exceeds source duration ({src_dur})."
                            ),
                            "Pass a delta_frames keeping source_in_frame + duration_frames <= source_duration_frames.",
                        ));
                    }
                }
                timeline.clips[idx].source_in_frame = new_src_in;
                Ok(format!(
                    "Slipped '{clip_id}' source_in_frame to {new_src_in}"
                ))
            }
            Command::SlideTrim {
                clip_id,
                delta_frames,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let old_start = timeline.clips[idx].start_frame;
                let old_end = timeline.clips[idx].end_frame();
                let dur = timeline.clips[idx].duration_frames;

                let new_start = checked_add_signed(
                    old_start,
                    *delta_frames,
                    "SLIDE_OUT_OF_BOUNDS",
                    "clip.start_frame",
                )?;
                let new_end = new_start.saturating_add(dur);

                let prev_idx = timeline
                    .clips
                    .iter()
                    .position(|c| c.track_id == track_id && c.end_frame() == old_start);
                let next_idx = timeline
                    .clips
                    .iter()
                    .position(|c| c.track_id == track_id && c.start_frame == old_end);

                let mut ignore_ids: Vec<&str> = vec![timeline.clips[idx].id.as_str()];
                let new_prev_dur = if let Some(pi) = prev_idx {
                    ignore_ids.push(timeline.clips[pi].id.as_str());
                    let d = checked_add_signed(
                        timeline.clips[pi].duration_frames,
                        *delta_frames,
                        "SLIDE_OUT_OF_BOUNDS",
                        "prev_clip.duration_frames",
                    )?;
                    if d < 2 {
                        return Err(StructuredError::new(
                            "SLIDE_OUT_OF_BOUNDS",
                            "Slide trim would reduce preceding clip below 2 frames.",
                            "Reduce negative delta_frames so preceding clip keeps >= 2 frames.",
                        ));
                    }
                    Some(d)
                } else {
                    None
                };

                let next_update = if let Some(ni) = next_idx {
                    ignore_ids.push(timeline.clips[ni].id.as_str());
                    let nd = checked_add_signed(
                        timeline.clips[ni].duration_frames,
                        -*delta_frames,
                        "SLIDE_OUT_OF_BOUNDS",
                        "next_clip.duration_frames",
                    )?;
                    if nd < 2 {
                        return Err(StructuredError::new(
                            "SLIDE_OUT_OF_BOUNDS",
                            "Slide trim would reduce following clip below 2 frames.",
                            "Reduce positive delta_frames so following clip keeps >= 2 frames.",
                        ));
                    }
                    let ns = checked_add_signed(
                        timeline.clips[ni].start_frame,
                        *delta_frames,
                        "SLIDE_OUT_OF_BOUNDS",
                        "next_clip.start_frame",
                    )?;
                    let nsi = checked_add_signed(
                        timeline.clips[ni].source_in_frame,
                        *delta_frames,
                        "SLIDE_OUT_OF_BOUNDS",
                        "next_clip.source_in_frame",
                    )?;
                    Some((ns, nd, nsi))
                } else {
                    None
                };

                if timeline.track_has_overlap(&track_id, new_start, new_end, &ignore_ids) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!("Sliding '{clip_id}' to [{new_start}, {new_end}) collides with another clip."),
                        "Reduce |delta_frames| to stay clear of non-adjacent clips.",
                    ));
                }

                timeline.clips[idx].start_frame = new_start;
                if let (Some(pi), Some(pd)) = (prev_idx, new_prev_dur) {
                    timeline.clips[pi].duration_frames = pd;
                }
                if let (Some(ni), Some((ns, nd, nsi))) = (next_idx, next_update) {
                    timeline.clips[ni].start_frame = ns;
                    timeline.clips[ni].duration_frames = nd;
                    timeline.clips[ni].source_in_frame = nsi;
                }
                Ok(format!("Slid '{clip_id}' by {delta_frames}f"))
            }
            Command::RippleTrim {
                clip_id,
                edge,
                delta_frames,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let old_end = timeline.clips[idx].end_frame();
                let old_dur = timeline.clips[idx].duration_frames;
                let old_src_in = timeline.clips[idx].source_in_frame;

                let (new_dur, new_src_in, ripple_shift) = match edge.as_str() {
                    "out" => {
                        let nd = checked_add_signed(
                            old_dur,
                            *delta_frames,
                            "RIPPLE_OUT_OF_BOUNDS",
                            "duration_frames",
                        )?;
                        if nd < 2 {
                            return Err(StructuredError::new(
                                "INVALID_DURATION",
                                "Ripple trim must leave clip duration >= 2 frames.",
                                "Pass delta_frames keeping duration_frames >= 2.",
                            ));
                        }
                        (nd, old_src_in, *delta_frames)
                    }
                    "in" => {
                        let nd = checked_add_signed(
                            old_dur,
                            -*delta_frames,
                            "RIPPLE_OUT_OF_BOUNDS",
                            "duration_frames",
                        )?;
                        if nd < 2 {
                            return Err(StructuredError::new(
                                "INVALID_DURATION",
                                "Ripple trim must leave clip duration >= 2 frames.",
                                "Pass delta_frames keeping duration_frames >= 2.",
                            ));
                        }
                        let nsi = checked_add_signed(
                            old_src_in,
                            *delta_frames,
                            "RIPPLE_OUT_OF_BOUNDS",
                            "source_in_frame",
                        )?;
                        (nd, nsi, -*delta_frames)
                    }
                    _ => {
                        return Err(StructuredError::new(
                            "INVALID_EDGE",
                            format!("Invalid ripple trim edge '{edge}'."),
                            "Pass edge='in' or edge='out'.",
                        ));
                    }
                };

                timeline.clips[idx].duration_frames = new_dur;
                timeline.clips[idx].source_in_frame = new_src_in;
                for (i, c) in timeline.clips.iter_mut().enumerate() {
                    if i != idx && c.track_id == track_id && c.start_frame >= old_end {
                        c.start_frame = checked_add_signed(
                            c.start_frame,
                            ripple_shift,
                            "RIPPLE_OUT_OF_BOUNDS",
                            "downstream.start_frame",
                        )?;
                    }
                }
                Ok(format!(
                    "Ripple-trimmed '{clip_id}' ({edge}) by {delta_frames}f"
                ))
            }
            Command::ExtendEdit {
                clip_id,
                edge,
                target_frame,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let old_start = timeline.clips[idx].start_frame;
                let old_end = timeline.clips[idx].end_frame();
                let old_src_in = timeline.clips[idx].source_in_frame;

                let (new_start, new_dur, new_src_in) = match edge.as_str() {
                    "out" => {
                        if *target_frame < old_start + 2 {
                            return Err(StructuredError::new(
                                "EXTEND_OUT_OF_BOUNDS",
                                format!(
                                    "target_frame ({target_frame}) must be >= start_frame + 2."
                                ),
                                "Pass a target_frame after start_frame + 1.",
                            ));
                        }
                        (old_start, *target_frame - old_start, old_src_in)
                    }
                    "in" => {
                        if *target_frame + 2 > old_end {
                            return Err(StructuredError::new(
                                "EXTEND_OUT_OF_BOUNDS",
                                format!("target_frame ({target_frame}) must leave >= 2 frames before clip end ({old_end})."),
                                "Pass a target_frame <= clip_end - 2.",
                            ));
                        }
                        let delta = i64::try_from(*target_frame).unwrap_or(i64::MAX)
                            - i64::try_from(old_start).unwrap_or(i64::MAX);
                        let nsi = checked_add_signed(
                            old_src_in,
                            delta,
                            "EXTEND_OUT_OF_BOUNDS",
                            "source_in_frame",
                        )?;
                        (*target_frame, old_end - *target_frame, nsi)
                    }
                    _ => {
                        return Err(StructuredError::new(
                            "INVALID_EDGE",
                            format!("Invalid extend_edit edge '{edge}'."),
                            "Pass edge='in' or edge='out'.",
                        ));
                    }
                };

                if timeline.track_has_overlap(
                    &track_id,
                    new_start,
                    new_start + new_dur,
                    &[clip_id.as_str()],
                ) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "Extending '{clip_id}' to target_frame {target_frame} overlaps another clip."
                        ),
                        "Choose a target_frame within the open gap or use roll_trim.",
                    ));
                }
                let clip = &mut timeline.clips[idx];
                clip.start_frame = new_start;
                clip.duration_frames = new_dur;
                clip.source_in_frame = new_src_in;
                Ok(format!(
                    "Extended '{clip_id}' ({edge}) to frame {target_frame}"
                ))
            }
            Command::InsertEdit {
                track_id,
                asset_id,
                name,
                source_in_frame,
                source_out_frame,
                target_in_frame,
                target_out_frame,
            } => {
                require_unlocked_track(timeline, track_id)?;
                let (src_in, dur) = resolve_three_or_four_point(
                    *source_in_frame,
                    *source_out_frame,
                    *target_in_frame,
                    *target_out_frame,
                )?;
                // Split any clip strictly straddling target_in_frame
                if let Some(straddle_idx) = timeline.clips.iter().position(|c| {
                    c.track_id == *track_id
                        && c.start_frame < *target_in_frame
                        && c.end_frame() > *target_in_frame
                }) {
                    let clip = timeline.clips[straddle_idx].clone();
                    let left_dur = *target_in_frame - clip.start_frame;
                    let right_dur = clip.duration_frames - left_dur;
                    let right_id = timeline.alloc_id("clip");
                    timeline.clips[straddle_idx].duration_frames = left_dur;
                    let mut right = clip;
                    right.id = right_id;
                    right.start_frame = *target_in_frame;
                    right.duration_frames = right_dur;
                    right.source_in_frame = right.source_in_frame.saturating_add(left_dur);
                    timeline.clips.insert(straddle_idx + 1, right);
                }
                // Ripple clips at or after target_in_frame right by dur
                for c in &mut timeline.clips {
                    if c.track_id == *track_id && c.start_frame >= *target_in_frame {
                        c.start_frame = c.start_frame.saturating_add(dur);
                    }
                }
                let src_dur = asset_duration(timeline, asset_id);
                let id = timeline.alloc_id("clip");
                timeline.clips.push(new_default_clip(ClipSpec {
                    id: id.clone(),
                    track_id: track_id.clone(),
                    asset_id: asset_id.clone(),
                    name: name.clone().unwrap_or_else(|| asset_id.clone()),
                    start_frame: *target_in_frame,
                    duration_frames: dur,
                    source_in_frame: src_in,
                    source_duration_frames: src_dur,
                }));
                Ok(format!(
                    "Inserted clip '{id}' ({dur}f) at frame {target_in_frame}"
                ))
            }
            Command::OverwriteEdit {
                track_id,
                asset_id,
                name,
                source_in_frame,
                source_out_frame,
                target_in_frame,
                target_out_frame,
            } => {
                require_unlocked_track(timeline, track_id)?;
                let (src_in, dur) = resolve_three_or_four_point(
                    *source_in_frame,
                    *source_out_frame,
                    *target_in_frame,
                    *target_out_frame,
                )?;
                let target_end = target_in_frame.saturating_add(dur);
                carve_range_on_track(timeline, track_id, *target_in_frame, target_end);
                let src_dur = asset_duration(timeline, asset_id);
                let id = timeline.alloc_id("clip");
                timeline.clips.push(new_default_clip(ClipSpec {
                    id: id.clone(),
                    track_id: track_id.clone(),
                    asset_id: asset_id.clone(),
                    name: name.clone().unwrap_or_else(|| asset_id.clone()),
                    start_frame: *target_in_frame,
                    duration_frames: dur,
                    source_in_frame: src_in,
                    source_duration_frames: src_dur,
                }));
                Ok(format!(
                    "Overwrote [{target_in_frame}, {target_end}) with clip '{id}'"
                ))
            }
            Command::LiftRange {
                track_id,
                start_frame,
                end_frame,
            } => {
                require_unlocked_track(timeline, track_id)?;
                if *end_frame <= *start_frame {
                    return Err(StructuredError::new(
                        "INVALID_RANGE",
                        format!("end_frame ({end_frame}) must be greater than start_frame ({start_frame})."),
                        "Provide end_frame > start_frame.",
                    ));
                }
                carve_range_on_track(timeline, track_id, *start_frame, *end_frame);
                Ok(format!(
                    "Lifted range [{start_frame}, {end_frame}) on '{track_id}'"
                ))
            }
            Command::ExtractRange {
                track_id,
                start_frame,
                end_frame,
            } => {
                require_unlocked_track(timeline, track_id)?;
                if *end_frame <= *start_frame {
                    return Err(StructuredError::new(
                        "INVALID_RANGE",
                        format!("end_frame ({end_frame}) must be greater than start_frame ({start_frame})."),
                        "Provide end_frame > start_frame.",
                    ));
                }
                let span = *end_frame - *start_frame;
                carve_range_on_track(timeline, track_id, *start_frame, *end_frame);
                for c in &mut timeline.clips {
                    if c.track_id == *track_id && c.start_frame >= *end_frame {
                        c.start_frame = c.start_frame.saturating_sub(span);
                    }
                }
                Ok(format!(
                    "Extracted range [{start_frame}, {end_frame}) on '{track_id}'"
                ))
            }
            Command::ReplaceEdit {
                clip_id,
                new_asset_id,
                new_source_in_frame,
                new_name,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if new_asset_id.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_ASSET",
                        "new_asset_id must be non-empty.",
                        "Pass a valid asset_id to replace the clip source.",
                    ));
                }
                let src_dur = asset_duration(timeline, new_asset_id);
                let clip = &mut timeline.clips[idx];
                clip.asset_id = new_asset_id.clone();
                clip.source_duration_frames = src_dur;
                if let Some(in_f) = new_source_in_frame {
                    clip.source_in_frame = *in_f;
                }
                if let Some(n) = new_name {
                    clip.name = n.clone();
                }
                Ok(format!("Replaced clip '{clip_id}' with '{new_asset_id}'"))
            }
            Command::CloseGap { track_id, frame } => {
                require_unlocked_track(timeline, track_id)?;
                let mut ranges: Vec<(u64, u64)> = timeline
                    .clips
                    .iter()
                    .filter(|c| c.track_id == *track_id)
                    .map(|c| (c.start_frame, c.end_frame()))
                    .collect();
                ranges.sort_unstable();

                let mut prev_end = 0u64;
                let mut found_gap: Option<(u64, u64)> = None;
                for (s, e) in ranges {
                    if s > prev_end && *frame >= prev_end && *frame < s {
                        found_gap = Some((prev_end, s));
                        break;
                    }
                    prev_end = prev_end.max(e);
                }

                let (gap_start, gap_end) = found_gap.ok_or_else(|| {
                    StructuredError::new(
                        "NO_GAP_AT_FRAME",
                        format!("No closable gap found at frame {frame} on track '{track_id}'."),
                        "Pass a frame strictly inside an empty gap before a downstream clip.",
                    )
                })?;
                let shift = gap_end - gap_start;
                for c in &mut timeline.clips {
                    if c.track_id == *track_id && c.start_frame >= gap_end {
                        c.start_frame = c.start_frame.saturating_sub(shift);
                    }
                }
                Ok(format!(
                    "Closed {shift}f gap [{gap_start}, {gap_end}) on '{track_id}'"
                ))
            }
            Command::AddTrack { id, name, kind } => {
                if name.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_NAME",
                        "Track name cannot be empty.",
                        "Provide a non-empty track name.",
                    ));
                }
                let track_id = match id {
                    Some(custom) => {
                        if timeline.tracks.iter().any(|t| t.id == *custom) {
                            return Err(StructuredError::new(
                                "DUPLICATE_TRACK_ID",
                                format!("Track id '{custom}' already exists."),
                                "Pass a unique track id or omit id to auto-generate one.",
                            ));
                        }
                        custom.clone()
                    }
                    None => timeline.alloc_id("track"),
                };
                timeline.tracks.push(Track {
                    id: track_id.clone(),
                    name: name.clone(),
                    kind: *kind,
                    muted: false,
                    solo: false,
                    locked: false,
                    targeted: true,
                    default_transition: None,
                    audio: TrackAudioSettings::default(),
                });
                Ok(format!("Added track '{track_id}' ({name})"))
            }
            Command::DeleteTrack { track_id } => {
                require_unlocked_track(timeline, track_id)?;
                if timeline.tracks.len() <= 1 {
                    return Err(StructuredError::new(
                        "CANNOT_DELETE_LAST_TRACK",
                        "Cannot delete the final remaining track.",
                        "Add another track before deleting this one.",
                    ));
                }
                timeline.tracks.retain(|t| t.id != *track_id);
                timeline.clips.retain(|c| c.track_id != *track_id);
                Ok(format!("Deleted track '{track_id}'"))
            }
            Command::ReorderTracks { track_ids } => {
                let existing: BTreeSet<&str> =
                    timeline.tracks.iter().map(|t| t.id.as_str()).collect();
                let incoming: BTreeSet<&str> = track_ids.iter().map(String::as_str).collect();
                if track_ids.len() != timeline.tracks.len() || existing != incoming {
                    return Err(StructuredError::new(
                        "INVALID_TRACK_ORDER",
                        "track_ids must be an exact permutation of all existing track IDs.",
                        "Call get_timeline and pass every existing track id exactly once.",
                    ));
                }
                let mut reordered = Vec::with_capacity(timeline.tracks.len());
                for tid in track_ids {
                    if let Some(pos) = timeline.tracks.iter().position(|t| t.id == *tid) {
                        reordered.push(timeline.tracks.remove(pos));
                    }
                }
                timeline.tracks = reordered;
                Ok("Reordered tracks".to_string())
            }
            Command::SetTrackTarget { track_id, targeted } => {
                let track = timeline
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == *track_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "TRACK_NOT_FOUND",
                            format!("Track '{track_id}' does not exist."),
                            "Call get_timeline to inspect track IDs.",
                        )
                    })?;
                track.targeted = *targeted;
                Ok(format!("Set track '{track_id}' targeted={targeted}"))
            }
            Command::LinkClips { clip_ids } => {
                let unique: BTreeSet<&str> = clip_ids.iter().map(String::as_str).collect();
                if unique.len() < 2 {
                    return Err(StructuredError::new(
                        "INSUFFICIENT_CLIPS",
                        "Linking requires at least 2 distinct clip IDs.",
                        "Pass at least two distinct clip_ids to link.",
                    ));
                }
                for cid in &unique {
                    find_clip_index(timeline, cid)?;
                }
                let link_id = timeline.alloc_id("link");
                for c in &mut timeline.clips {
                    if unique.contains(c.id.as_str()) {
                        c.link_id = Some(link_id.clone());
                    }
                }
                Ok(format!("Linked {} clips under '{link_id}'", unique.len()))
            }
            Command::UnlinkClips { clip_ids } => {
                if clip_ids.is_empty() {
                    return Err(StructuredError::new(
                        "INSUFFICIENT_CLIPS",
                        "Unlinking requires at least 1 clip ID.",
                        "Pass one or more clip_ids to unlink.",
                    ));
                }
                for cid in clip_ids {
                    find_clip_index(timeline, cid)?;
                }
                let set: BTreeSet<&str> = clip_ids.iter().map(String::as_str).collect();
                for c in &mut timeline.clips {
                    if set.contains(c.id.as_str()) {
                        c.link_id = None;
                    }
                }
                Ok(format!("Unlinked {} clip(s)", set.len()))
            }
            Command::GroupClips { clip_ids, group_id } => {
                let unique: BTreeSet<&str> = clip_ids.iter().map(String::as_str).collect();
                if unique.len() < 2 {
                    return Err(StructuredError::new(
                        "INSUFFICIENT_CLIPS",
                        "Grouping requires at least 2 distinct clip IDs.",
                        "Pass at least two distinct clip_ids to group.",
                    ));
                }
                for cid in &unique {
                    find_clip_index(timeline, cid)?;
                }
                let gid = group_id
                    .clone()
                    .unwrap_or_else(|| timeline.alloc_id("group"));
                for c in &mut timeline.clips {
                    if unique.contains(c.id.as_str()) {
                        c.group_id = Some(gid.clone());
                    }
                }
                Ok(format!("Grouped {} clips as '{gid}'", unique.len()))
            }
            Command::UngroupClips { group_id } => {
                let count = timeline
                    .clips
                    .iter()
                    .filter(|c| c.group_id.as_deref() == Some(group_id.as_str()))
                    .count();
                if count == 0 {
                    return Err(StructuredError::new(
                        "GROUP_NOT_FOUND",
                        format!("No clips belong to group '{group_id}'."),
                        "Pass an active group_id from get_timeline or select_clips.",
                    ));
                }
                for c in &mut timeline.clips {
                    if c.group_id.as_deref() == Some(group_id.as_str()) {
                        c.group_id = None;
                    }
                }
                Ok(format!("Ungrouped {count} clips from '{group_id}'"))
            }
            Command::SetClipColorLabel { clip_id, color } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                timeline.clips[idx].color_label = *color;
                Ok(format!("Set color label on '{clip_id}' to {color:?}"))
            }
            Command::CreateSubclip {
                asset_id,
                name,
                in_frame,
                out_frame,
            } => {
                if name.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_NAME",
                        "Subclip name cannot be empty.",
                        "Provide a non-empty name for the subclip.",
                    ));
                }
                if *out_frame < *in_frame + 2 {
                    return Err(StructuredError::new(
                        "INVALID_RANGE",
                        format!("out_frame ({out_frame}) must be >= in_frame ({in_frame}) + 2."),
                        "Provide out_frame >= in_frame + 2.",
                    ));
                }
                if let Some(asset_dur) = asset_duration(timeline, asset_id) {
                    if *out_frame > asset_dur {
                        return Err(StructuredError::new(
                            "SUBCLIP_OUT_OF_BOUNDS",
                            format!(
                                "out_frame ({out_frame}) exceeds registered asset '{asset_id}' duration ({asset_dur})."
                            ),
                            "Clamp out_frame to <= asset.duration_frames.",
                        ));
                    }
                }
                let id = timeline.alloc_id("subclip");
                timeline.subclips.push(Subclip {
                    id: id.clone(),
                    asset_id: asset_id.clone(),
                    name: name.clone(),
                    in_frame: *in_frame,
                    out_frame: *out_frame,
                });
                Ok(format!("Created subclip '{id}' ({name})"))
            }
            Command::AddSubclipToTimeline {
                track_id,
                subclip_id,
                start_frame,
            } => {
                require_unlocked_track(timeline, track_id)?;
                let sub = timeline
                    .subclips
                    .iter()
                    .find(|s| s.id == *subclip_id)
                    .cloned()
                    .ok_or_else(|| {
                        StructuredError::new(
                            "SUBCLIP_NOT_FOUND",
                            format!("Subclip '{subclip_id}' not found."),
                            "Create the subclip with create_subclip first.",
                        )
                    })?;
                let dur = sub.duration_frames();
                let end = start_frame.saturating_add(dur);
                if timeline.track_has_overlap(track_id, *start_frame, end, &[]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!("Subclip [{start_frame}, {end}) overlaps an existing clip on '{track_id}'."),
                        "Choose a non-overlapping start_frame.",
                    ));
                }
                let id = timeline.alloc_id("clip");
                let mut clip = new_default_clip(ClipSpec {
                    id: id.clone(),
                    track_id: track_id.clone(),
                    asset_id: sub.asset_id,
                    name: sub.name,
                    start_frame: *start_frame,
                    duration_frames: dur,
                    source_in_frame: 0,
                    source_duration_frames: Some(dur),
                });
                clip.kind = ClipKind::Subclip;
                clip.subclip_id = Some(sub.id);
                timeline.clips.push(clip);
                Ok(format!(
                    "Added subclip '{subclip_id}' as '{id}' at frame {start_frame}"
                ))
            }
            Command::CreateNestedSequence {
                id,
                name,
                fps,
                width,
                height,
                tracks,
                clips,
            } => {
                if name.trim().is_empty() || *fps == 0 || *width == 0 || *height == 0 {
                    return Err(StructuredError::new(
                        "INVALID_SEQUENCE",
                        "Nested sequence requires non-empty name and positive fps/width/height.",
                        "Provide non-empty name and positive fps, width, height.",
                    ));
                }
                let seq_id = match id {
                    Some(custom) => {
                        if timeline.nested_sequences.iter().any(|s| s.id == *custom) {
                            return Err(StructuredError::new(
                                "DUPLICATE_SEQUENCE_ID",
                                format!("Nested sequence '{custom}' already exists."),
                                "Pass a unique sequence id or omit id to auto-generate.",
                            ));
                        }
                        custom.clone()
                    }
                    None => timeline.alloc_id("seq"),
                };
                timeline.nested_sequences.push(Sequence {
                    id: seq_id.clone(),
                    name: name.clone(),
                    fps: *fps,
                    width: *width,
                    height: *height,
                    tracks: tracks.clone(),
                    clips: clips.clone(),
                    output_color_space: InputColorSpace::Srgb,
                    output_tone_mapping: ToneMapping::None,
                });
                Ok(format!("Created nested sequence '{seq_id}' ({name})"))
            }
            Command::AddNestedSequenceClip {
                track_id,
                sequence_id,
                start_frame,
                duration_frames,
            } => {
                require_unlocked_track(timeline, track_id)?;
                let seq = timeline
                    .nested_sequences
                    .iter()
                    .find(|s| s.id == *sequence_id)
                    .cloned()
                    .ok_or_else(|| {
                        StructuredError::new(
                            "SEQUENCE_NOT_FOUND",
                            format!("Nested sequence '{sequence_id}' not found."),
                            "Create the nested sequence with create_nested_sequence first.",
                        )
                    })?;
                let dur = duration_frames.unwrap_or_else(|| seq.duration_frames());
                if dur < 2 {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        "Nested sequence clip duration must be >= 2 frames.",
                        "Add clips to the nested sequence or pass duration_frames >= 2.",
                    ));
                }
                let end = start_frame.saturating_add(dur);
                if timeline.track_has_overlap(track_id, *start_frame, end, &[]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "Nested sequence clip [{start_frame}, {end}) overlaps on '{track_id}'."
                        ),
                        "Choose a non-overlapping start_frame.",
                    ));
                }
                let id = timeline.alloc_id("clip");
                let mut clip = new_default_clip(ClipSpec {
                    id: id.clone(),
                    track_id: track_id.clone(),
                    asset_id: sequence_id.clone(),
                    name: seq.name,
                    start_frame: *start_frame,
                    duration_frames: dur,
                    source_in_frame: 0,
                    source_duration_frames: Some(dur),
                });
                clip.kind = ClipKind::NestedSequence;
                clip.nested_sequence_id = Some(seq.id);
                timeline.clips.push(clip);
                Ok(format!(
                    "Added nested sequence '{sequence_id}' as '{id}' at frame {start_frame}"
                ))
            }
            Command::CreateCompoundClip { clip_ids, name } => {
                if name.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_NAME",
                        "Compound clip name cannot be empty.",
                        "Provide a non-empty name.",
                    ));
                }
                let unique: BTreeSet<&str> = clip_ids.iter().map(String::as_str).collect();
                if unique.len() < 2 {
                    return Err(StructuredError::new(
                        "INSUFFICIENT_CLIPS",
                        "Compound clip requires at least 2 distinct clips.",
                        "Pass at least two clip_ids to bundle into a compound clip.",
                    ));
                }
                let mut selected = Vec::with_capacity(unique.len());
                for cid in &unique {
                    let idx = find_clip_index(timeline, cid)?;
                    let c = timeline.clips[idx].clone();
                    require_unlocked_track(timeline, &c.track_id)?;
                    selected.push(c);
                }
                selected.sort_by_key(|c| (c.start_frame, c.id.clone()));
                let min_start = selected.iter().map(|c| c.start_frame).min().unwrap_or(0);
                let max_end = selected.iter().map(Clip::end_frame).max().unwrap_or(0);
                let span = max_end.saturating_sub(min_start);
                let primary_track = selected[0].track_id.clone();

                let ignore_refs: Vec<&str> = unique.iter().copied().collect();
                if timeline.track_has_overlap(&primary_track, min_start, max_end, &ignore_refs) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "Compound clip span [{min_start}, {max_end}) overlaps an unselected clip on '{primary_track}'."
                        ),
                        "Include overlapping clips on the primary track or move them first.",
                    ));
                }

                let normalized_inner: Vec<Clip> = selected
                    .into_iter()
                    .map(|mut c| {
                        c.start_frame = c.start_frame.saturating_sub(min_start);
                        c
                    })
                    .collect();

                let compound_id = timeline.alloc_id("compound");
                timeline.compound_clips.push(CompoundClipDef {
                    id: compound_id.clone(),
                    name: name.clone(),
                    clips: normalized_inner,
                    duration_frames: span,
                });

                timeline.clips.retain(|c| !unique.contains(c.id.as_str()));
                let clip_id = timeline.alloc_id("clip");
                let mut comp_clip = new_default_clip(ClipSpec {
                    id: clip_id.clone(),
                    track_id: primary_track,
                    asset_id: compound_id.clone(),
                    name: name.clone(),
                    start_frame: min_start,
                    duration_frames: span,
                    source_in_frame: 0,
                    source_duration_frames: Some(span),
                });
                comp_clip.kind = ClipKind::Compound;
                comp_clip.compound_id = Some(compound_id.clone());
                timeline.clips.push(comp_clip);
                Ok(format!(
                    "Created compound clip '{compound_id}' as '{clip_id}' ({span}f)"
                ))
            }
            Command::AddMarker {
                start_frame,
                duration_frames,
                label,
                color,
                notes,
            } => {
                if label.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_NAME",
                        "Marker label cannot be empty.",
                        "Provide a non-empty label for the range marker.",
                    ));
                }
                let id = timeline.alloc_id("marker");
                timeline.markers.push(RangeMarker {
                    id: id.clone(),
                    start_frame: *start_frame,
                    duration_frames: *duration_frames,
                    label: label.clone(),
                    color: *color,
                    notes: notes.clone(),
                });
                Ok(format!("Added marker '{id}' at frame {start_frame}"))
            }
            Command::UpdateMarker {
                marker_id,
                start_frame,
                duration_frames,
                label,
                color,
                notes,
            } => {
                let marker = timeline
                    .markers
                    .iter_mut()
                    .find(|m| m.id == *marker_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "MARKER_NOT_FOUND",
                            format!("Marker '{marker_id}' not found."),
                            "Call get_timeline to inspect existing marker IDs.",
                        )
                    })?;
                if let Some(s) = start_frame {
                    marker.start_frame = *s;
                }
                if let Some(d) = duration_frames {
                    marker.duration_frames = *d;
                }
                if let Some(l) = label {
                    if l.trim().is_empty() {
                        return Err(StructuredError::new(
                            "INVALID_NAME",
                            "Marker label cannot be empty.",
                            "Provide a non-empty marker label.",
                        ));
                    }
                    marker.label = l.clone();
                }
                if let Some(c) = color {
                    marker.color = *c;
                }
                if let Some(n) = notes {
                    marker.notes = n.clone();
                }
                Ok(format!("Updated marker '{marker_id}'"))
            }
            Command::DeleteMarker { marker_id } => {
                let before = timeline.markers.len();
                timeline.markers.retain(|m| m.id != *marker_id);
                if timeline.markers.len() == before {
                    return Err(StructuredError::new(
                        "MARKER_NOT_FOUND",
                        format!("Marker '{marker_id}' not found."),
                        "Call get_timeline to inspect existing marker IDs.",
                    ));
                }
                Ok(format!("Deleted marker '{marker_id}'"))
            }
            Command::CopyClips { clip_ids } => {
                if clip_ids.is_empty() {
                    return Err(StructuredError::new(
                        "INSUFFICIENT_CLIPS",
                        "Copy requires at least 1 clip ID.",
                        "Pass one or more clip_ids to copy.",
                    ));
                }
                let mut copied = Vec::with_capacity(clip_ids.len());
                for cid in clip_ids {
                    let idx = find_clip_index(timeline, cid)?;
                    copied.push(timeline.clips[idx].clone());
                }
                copied.sort_by_key(|c| (c.start_frame, c.id.clone()));
                timeline.clipboard = copied;
                Ok(format!(
                    "Copied {} clip(s) to clipboard",
                    timeline.clipboard.len()
                ))
            }
            Command::PasteClips {
                track_id,
                target_frame,
            } => {
                if timeline.clipboard.is_empty() {
                    return Err(StructuredError::new(
                        "CLIPBOARD_EMPTY",
                        "Clipboard is empty; nothing to paste.",
                        "Run copy_clips before calling paste_clips.",
                    ));
                }
                let anchor = timeline
                    .clipboard
                    .iter()
                    .map(|c| c.start_frame)
                    .min()
                    .unwrap_or(0);
                let mut planned = Vec::with_capacity(timeline.clipboard.len());
                for item in &timeline.clipboard {
                    let dest_track = track_id.clone().unwrap_or_else(|| item.track_id.clone());
                    require_unlocked_track(timeline, &dest_track)?;
                    let offset = item.start_frame.saturating_sub(anchor);
                    let dest_start = target_frame.saturating_add(offset);
                    let dest_end = dest_start.saturating_add(item.duration_frames);
                    if timeline.track_has_overlap(&dest_track, dest_start, dest_end, &[]) {
                        return Err(StructuredError::new(
                            "CLIP_OVERLAP",
                            format!(
                                "Pasted clip [{dest_start}, {dest_end}) overlaps existing clip on '{dest_track}'."
                            ),
                            "Choose an open target_frame or a different track_id.",
                        ));
                    }
                    // Also check overlap against other clips in this paste batch
                    if planned.iter().any(|p: &Clip| {
                        p.track_id == dest_track
                            && dest_start < p.end_frame()
                            && dest_end > p.start_frame
                    }) {
                        return Err(StructuredError::new(
                            "CLIP_OVERLAP",
                            format!(
                                "Pasted clips collide with each other on track '{dest_track}'."
                            ),
                            "Omit track_id to preserve original multi-track placement.",
                        ));
                    }
                    let mut clone = item.clone();
                    clone.track_id = dest_track;
                    clone.start_frame = dest_start;
                    clone.link_id = None;
                    clone.group_id = None;
                    planned.push(clone);
                }
                let count = planned.len();
                for mut c in planned {
                    c.id = timeline.alloc_id("clip");
                    timeline.clips.push(c);
                }
                Ok(format!("Pasted {count} clip(s) at frame {target_frame}"))
            }
            Command::PasteAttributes {
                source_clip_id,
                target_clip_ids,
                attributes,
            } => {
                if target_clip_ids.is_empty() {
                    return Err(StructuredError::new(
                        "INSUFFICIENT_CLIPS",
                        "paste_attributes requires at least 1 target_clip_id.",
                        "Pass one or more target_clip_ids.",
                    ));
                }
                if attributes.is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "attributes list cannot be empty.",
                        "Pass at least one attribute kind (e.g. 'transform', 'transitions', 'color_label', 'playback_flags', 'all').",
                    ));
                }
                let source = match source_clip_id {
                    Some(sid) => {
                        let sidx = find_clip_index(timeline, sid)?;
                        timeline.clips[sidx].clone()
                    }
                    None => timeline.clipboard.first().cloned().ok_or_else(|| {
                        StructuredError::new(
                            "CLIPBOARD_EMPTY",
                            "No source_clip_id given and clipboard is empty.",
                            "Provide source_clip_id or run copy_clips first.",
                        )
                    })?,
                };
                let mut target_indices = Vec::with_capacity(target_clip_ids.len());
                for tid in target_clip_ids {
                    let idx = find_clip_index(timeline, tid)?;
                    let trk = timeline.clips[idx].track_id.clone();
                    require_unlocked_track(timeline, &trk)?;
                    target_indices.push(idx);
                }
                for idx in target_indices {
                    apply_clip_attributes(&mut timeline.clips[idx], &source, attributes);
                }
                Ok(format!(
                    "Pasted attributes onto {} clip(s)",
                    target_clip_ids.len()
                ))
            }
            Command::SetClipParams {
                clip_id,
                reversed,
                freeze_frame,
                transform,
                frame_blending,
                blend_mode,
                motion_blur,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if let Some(ref tf) = transform {
                    tf.validate()?;
                }
                if let Some(Some(ff)) = freeze_frame {
                    if ff.hold_frames == 0 {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            "freeze_frame.hold_frames must be >= 1.",
                            "Provide hold_frames >= 1 or set freeze_frame to null.",
                        ));
                    }
                }
                let clip = &mut timeline.clips[idx];
                if let Some(rev) = reversed {
                    clip.reversed = *rev;
                }
                if let Some(ff) = freeze_frame {
                    clip.freeze_frame = *ff;
                }
                if let Some(tf) = transform {
                    clip.transform = tf.clone();
                }
                if let Some(fb) = frame_blending {
                    clip.frame_blending = *fb;
                }
                if let Some(bm) = blend_mode {
                    clip.blend_mode = *bm;
                }
                if let Some(mb) = motion_blur {
                    clip.motion_blur = *mb;
                }
                Ok(format!("Updated parameters on clip '{clip_id}'"))
            }
            Command::SetKeyframe {
                clip_id,
                param,
                frame,
                value,
                interpolation,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if !is_valid_clip_param(&timeline.clips[idx], param) {
                    return Err(StructuredError::new(
                        "UNKNOWN_PARAM",
                        format!("Parameter '{param}' is not a valid animatable parameter on clip '{clip_id}'."),
                        "Pass a clip transform param (e.g. 'opacity', 'position.x'), 'time_remap', or 'fx.<instance_id>.<param>'.",
                    ));
                }
                if !value.is_finite() {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "Keyframe value must be a finite number.",
                        "Pass a finite floating-point keyframe value.",
                    ));
                }
                let interp = interpolation.unwrap_or_default();
                interp.validate()?;

                let track = timeline.clips[idx]
                    .keyframes
                    .entry(param.clone())
                    .or_insert_with(|| KeyframeTrack {
                        param: param.clone(),
                        keyframes: Vec::new(),
                    });
                if let Some(existing) = track.keyframes.iter_mut().find(|k| k.frame == *frame) {
                    existing.value = *value;
                    if interpolation.is_some() {
                        existing.interpolation = interp;
                    }
                } else {
                    track.keyframes.push(Keyframe {
                        frame: *frame,
                        value: *value,
                        interpolation: interp,
                    });
                    track.keyframes.sort_by_key(|k| k.frame);
                }
                Ok(format!(
                    "Set keyframe on '{clip_id}.{param}' at frame {frame} = {value}"
                ))
            }
            Command::DeleteKeyframe {
                clip_id,
                param,
                frame,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let removed = timeline.clips[idx].keyframes.get_mut(param).and_then(|tr| {
                    tr.keyframes
                        .iter()
                        .position(|k| k.frame == *frame)
                        .map(|pos| tr.keyframes.remove(pos))
                });
                if removed.is_none() {
                    return Err(StructuredError::new(
                        "KEYFRAME_NOT_FOUND",
                        format!("No keyframe found on '{clip_id}.{param}' at frame {frame}."),
                        "Call get_keyframes to inspect existing keyframe frames.",
                    ));
                }
                if timeline.clips[idx]
                    .keyframes
                    .get(param)
                    .is_some_and(|tr| tr.keyframes.is_empty())
                {
                    timeline.clips[idx].keyframes.remove(param);
                }
                Ok(format!(
                    "Deleted keyframe on '{clip_id}.{param}' at frame {frame}"
                ))
            }
            Command::MoveKeyframe {
                clip_id,
                param,
                from_frame,
                to_frame,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let track = timeline.clips[idx]
                    .keyframes
                    .get_mut(param)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "KEYFRAME_NOT_FOUND",
                            format!("No keyframe track '{param}' on clip '{clip_id}'."),
                            "Add a keyframe with set_keyframe before moving it.",
                        )
                    })?;
                let pos = track
                    .keyframes
                    .iter()
                    .position(|k| k.frame == *from_frame)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "KEYFRAME_NOT_FOUND",
                            format!("No keyframe at frame {from_frame} on '{clip_id}.{param}'."),
                            "Call get_keyframes to list valid keyframe frames.",
                        )
                    })?;
                if *from_frame != *to_frame && track.keyframes.iter().any(|k| k.frame == *to_frame)
                {
                    return Err(StructuredError::new(
                        "KEYFRAME_COLLISION",
                        format!("Keyframe already exists at destination frame {to_frame} on '{clip_id}.{param}'."),
                        "Delete or move the destination keyframe first, or choose a free frame.",
                    ));
                }
                track.keyframes[pos].frame = *to_frame;
                track.keyframes.sort_by_key(|k| k.frame);
                Ok(format!(
                    "Moved keyframe on '{clip_id}.{param}' from frame {from_frame} to {to_frame}"
                ))
            }
            Command::ScaleKeyframes {
                clip_id,
                param,
                time_scale,
                value_scale,
                pivot_frame,
                pivot_value,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if !time_scale.is_finite()
                    || !value_scale.is_finite()
                    || !pivot_frame.is_finite()
                    || !pivot_value.is_finite()
                    || *time_scale <= 0.0
                {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "ScaleKeyframes requires finite scales/pivots and time_scale > 0.",
                        "Pass time_scale > 0.0 and finite value_scale/pivot values.",
                    ));
                }
                let track = timeline.clips[idx]
                    .keyframes
                    .get_mut(param)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "KEYFRAME_TRACK_NOT_FOUND",
                            format!("No keyframe track '{param}' on clip '{clip_id}'."),
                            "Create keyframes on this parameter before scaling.",
                        )
                    })?;
                let mut scaled: Vec<Keyframe> = Vec::with_capacity(track.keyframes.len());
                for kf in &track.keyframes {
                    let new_f = ((*pivot_frame + ((kf.frame as f64) - *pivot_frame) * *time_scale)
                        .round()
                        .max(0.0)) as u64;
                    let new_v = *pivot_value + (kf.value - *pivot_value) * *value_scale;
                    if let Some(existing) = scaled.iter_mut().find(|k| k.frame == new_f) {
                        existing.value = new_v;
                        existing.interpolation = kf.interpolation;
                    } else {
                        scaled.push(Keyframe {
                            frame: new_f,
                            value: new_v,
                            interpolation: kf.interpolation,
                        });
                    }
                }
                scaled.sort_by_key(|k| k.frame);
                track.keyframes = scaled;
                Ok(format!(
                    "Scaled keyframes on '{clip_id}.{param}' (time_scale={time_scale}, value_scale={value_scale})"
                ))
            }
            Command::CopyKeyframes {
                clip_id,
                param,
                start_frame,
                end_frame,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track = timeline.clips[idx].keyframes.get(param).ok_or_else(|| {
                    StructuredError::new(
                        "KEYFRAME_TRACK_NOT_FOUND",
                        format!("No keyframe track '{param}' on clip '{clip_id}'."),
                        "Call get_keyframes to inspect populated keyframe tracks.",
                    )
                })?;
                let copied: Vec<Keyframe> = track
                    .keyframes
                    .iter()
                    .filter(|k| {
                        start_frame.is_none_or(|s| k.frame >= s)
                            && end_frame.is_none_or(|e| k.frame <= e)
                    })
                    .cloned()
                    .collect();
                if copied.is_empty() {
                    return Err(StructuredError::new(
                        "KEYFRAME_NOT_FOUND",
                        format!("No keyframes matched the requested range on '{clip_id}.{param}'."),
                        "Widen [start_frame, end_frame] or omit bounds to copy all keyframes.",
                    ));
                }
                let count = copied.len();
                timeline.keyframe_clipboard = copied;
                Ok(format!(
                    "Copied {count} keyframe(s) from '{clip_id}.{param}'"
                ))
            }
            Command::PasteKeyframes {
                clip_id,
                param,
                at_frame,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if !is_valid_clip_param(&timeline.clips[idx], param) {
                    return Err(StructuredError::new(
                        "UNKNOWN_PARAM",
                        format!("Parameter '{param}' is not valid on clip '{clip_id}'."),
                        "Pass a valid clip transform param, 'time_remap', or 'fx.<instance_id>.<param>'.",
                    ));
                }
                if timeline.keyframe_clipboard.is_empty() {
                    return Err(StructuredError::new(
                        "KEYFRAME_CLIPBOARD_EMPTY",
                        "Keyframe clipboard is empty.",
                        "Call copy_keyframes before calling paste_keyframes.",
                    ));
                }
                let anchor = timeline
                    .keyframe_clipboard
                    .iter()
                    .map(|k| k.frame)
                    .min()
                    .unwrap_or(0);
                let clipboard_clone = timeline.keyframe_clipboard.clone();
                let count = clipboard_clone.len();
                let track = timeline.clips[idx]
                    .keyframes
                    .entry(param.clone())
                    .or_insert_with(|| KeyframeTrack {
                        param: param.clone(),
                        keyframes: Vec::new(),
                    });
                for kf in clipboard_clone {
                    let target_f = at_frame.saturating_add(kf.frame.saturating_sub(anchor));
                    if let Some(existing) = track.keyframes.iter_mut().find(|k| k.frame == target_f)
                    {
                        existing.value = kf.value;
                        existing.interpolation = kf.interpolation;
                    } else {
                        track.keyframes.push(Keyframe {
                            frame: target_f,
                            value: kf.value,
                            interpolation: kf.interpolation,
                        });
                    }
                }
                track.keyframes.sort_by_key(|k| k.frame);
                Ok(format!(
                    "Pasted {count} keyframe(s) onto '{clip_id}.{param}' at frame {at_frame}"
                ))
            }
            Command::SetKeyframeInterpolation {
                clip_id,
                param,
                frame,
                interpolation,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                interpolation.validate()?;
                let kf = timeline.clips[idx]
                    .keyframes
                    .get_mut(param)
                    .and_then(|tr| tr.keyframes.iter_mut().find(|k| k.frame == *frame))
                    .ok_or_else(|| {
                        StructuredError::new(
                            "KEYFRAME_NOT_FOUND",
                            format!("No keyframe at frame {frame} on '{clip_id}.{param}'."),
                            "Add the keyframe with set_keyframe before setting its interpolation.",
                        )
                    })?;
                kf.interpolation = *interpolation;
                Ok(format!(
                    "Set interpolation on '{clip_id}.{param}' at frame {frame}"
                ))
            }
            Command::SetTimeRemap {
                clip_id,
                enabled,
                keyframes,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if *enabled && keyframes.len() < 2 {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "Enabled time_remap requires at least 2 keyframes.",
                        "Provide at least two (frame, value) keyframes or set enabled=false.",
                    ));
                }
                let mut seen_frames = BTreeSet::new();
                for kf in keyframes {
                    if !kf.value.is_finite() || kf.value < 0.0 {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            format!(
                                "Time remap source frame value {} must be finite and >= 0.",
                                kf.value
                            ),
                            "Pass non-negative finite source frame values.",
                        ));
                    }
                    kf.interpolation.validate()?;
                    if !seen_frames.insert(kf.frame) {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            format!("Duplicate time remap keyframe at frame {}.", kf.frame),
                            "Ensure every time_remap keyframe has a unique frame index.",
                        ));
                    }
                }
                let mut sorted = keyframes.clone();
                sorted.sort_by_key(|k| k.frame);
                timeline.clips[idx].time_remap = Some(TimeRemapCurve {
                    enabled: *enabled,
                    keyframes: sorted,
                });
                Ok(format!(
                    "Updated time remap on clip '{clip_id}' (enabled={enabled}, keyframes={})",
                    keyframes.len()
                ))
            }
            Command::ApplyEffect {
                clip_id,
                effect_id,
                params,
                mix,
                enabled,
                instance_id,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if effect_id.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_EFFECT_ID",
                        "effect_id cannot be empty.",
                        "Pass a valid effect id (e.g. 'gaussian_blur', 'vignette', 'film_grain').",
                    ));
                }
                let mix_val = mix.unwrap_or(1.0);
                if !mix_val.is_finite() || !(0.0..=1.0).contains(&mix_val) {
                    return Err(StructuredError::new(
                        "INVALID_MIX",
                        format!("Effect mix {mix_val} must be finite and within [0.0, 1.0]."),
                        "Pass mix in the range 0.0..=1.0.",
                    ));
                }
                if params.values().any(|v| !v.is_finite()) {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "Effect parameter values must be finite numbers.",
                        "Pass finite numeric values in params.",
                    ));
                }
                let inst_id = match instance_id {
                    Some(custom) => {
                        if custom.trim().is_empty()
                            || timeline.clips[idx].effects.iter().any(|e| e.id == *custom)
                        {
                            return Err(StructuredError::new(
                                "DUPLICATE_EFFECT_INSTANCE_ID",
                                format!("Effect instance id '{custom}' is empty or already exists on clip '{clip_id}'."),
                                "Provide a unique non-empty instance_id or omit it to auto-generate one.",
                            ));
                        }
                        custom.clone()
                    }
                    None => timeline.alloc_id("fx"),
                };
                timeline.clips[idx].effects.push(EffectInstance {
                    id: inst_id.clone(),
                    effect_id: effect_id.clone(),
                    enabled: enabled.unwrap_or(true),
                    mix: mix_val,
                    params: params.clone(),
                });
                Ok(format!(
                    "Applied effect '{effect_id}' as '{inst_id}' on clip '{clip_id}'"
                ))
            }
            Command::RemoveEffect {
                clip_id,
                effect_instance_id,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let pos = timeline.clips[idx]
                    .effects
                    .iter()
                    .position(|e| e.id == *effect_instance_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "EFFECT_NOT_FOUND",
                            format!("Effect instance '{effect_instance_id}' not found on clip '{clip_id}'."),
                            "Call get_clip to inspect active effect instance IDs.",
                        )
                    })?;
                timeline.clips[idx].effects.remove(pos);
                let kf_prefix = format!("fx.{effect_instance_id}.");
                timeline.clips[idx]
                    .keyframes
                    .retain(|k, _| !k.starts_with(&kf_prefix));
                Ok(format!(
                    "Removed effect '{effect_instance_id}' from clip '{clip_id}'"
                ))
            }
            Command::ReorderEffects {
                clip_id,
                ordered_instance_ids,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let existing: BTreeSet<&str> = timeline.clips[idx]
                    .effects
                    .iter()
                    .map(|e| e.id.as_str())
                    .collect();
                let incoming: BTreeSet<&str> =
                    ordered_instance_ids.iter().map(String::as_str).collect();
                if ordered_instance_ids.len() != timeline.clips[idx].effects.len()
                    || existing != incoming
                {
                    return Err(StructuredError::new(
                        "INVALID_EFFECT_ORDER",
                        "ordered_instance_ids must be an exact permutation of all effect instances on the clip.",
                        "Call get_clip and pass every effect instance id on the clip exactly once.",
                    ));
                }
                let mut reordered = Vec::with_capacity(ordered_instance_ids.len());
                for id in ordered_instance_ids {
                    if let Some(pos) = timeline.clips[idx].effects.iter().position(|e| e.id == *id)
                    {
                        reordered.push(timeline.clips[idx].effects.remove(pos));
                    }
                }
                timeline.clips[idx].effects = reordered;
                Ok(format!("Reordered effects on clip '{clip_id}'"))
            }
            Command::UpdateEffectParams {
                clip_id,
                effect_instance_id,
                params,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if params.is_empty() || params.values().any(|v| !v.is_finite()) {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "UpdateEffectParams requires at least one finite parameter update.",
                        "Pass a non-empty map of finite numeric effect parameters.",
                    ));
                }
                let fx = timeline.clips[idx]
                    .effects
                    .iter_mut()
                    .find(|e| e.id == *effect_instance_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "EFFECT_NOT_FOUND",
                            format!("Effect instance '{effect_instance_id}' not found on clip '{clip_id}'."),
                            "Call get_clip to inspect active effect instance IDs.",
                        )
                    })?;
                for (k, v) in params {
                    fx.params.insert(k.clone(), *v);
                }
                Ok(format!(
                    "Updated {} param(s) on effect '{effect_instance_id}'",
                    params.len()
                ))
            }
            Command::SetEffectMix {
                clip_id,
                effect_instance_id,
                mix,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if !mix.is_finite() || !(0.0..=1.0).contains(mix) {
                    return Err(StructuredError::new(
                        "INVALID_MIX",
                        format!("Effect mix {mix} is outside [0.0, 1.0]."),
                        "Pass a finite mix value in 0.0..=1.0.",
                    ));
                }
                let fx = timeline.clips[idx]
                    .effects
                    .iter_mut()
                    .find(|e| e.id == *effect_instance_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "EFFECT_NOT_FOUND",
                            format!("Effect instance '{effect_instance_id}' not found on clip '{clip_id}'."),
                            "Call get_clip to inspect active effect instance IDs.",
                        )
                    })?;
                fx.mix = *mix;
                Ok(format!("Set mix={mix} on effect '{effect_instance_id}'"))
            }
            Command::SetEffectEnabled {
                clip_id,
                effect_instance_id,
                enabled,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let fx = timeline.clips[idx]
                    .effects
                    .iter_mut()
                    .find(|e| e.id == *effect_instance_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "EFFECT_NOT_FOUND",
                            format!("Effect instance '{effect_instance_id}' not found on clip '{clip_id}'."),
                            "Call get_clip to inspect active effect instance IDs.",
                        )
                    })?;
                fx.enabled = *enabled;
                Ok(format!(
                    "Set enabled={enabled} on effect '{effect_instance_id}'"
                ))
            }
            Command::SaveEffectPreset {
                name,
                clip_id,
                effect_instance_id,
            } => {
                if name.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_NAME",
                        "Preset name cannot be empty.",
                        "Provide a non-empty preset name.",
                    ));
                }
                let idx = find_clip_index(timeline, clip_id)?;
                let fx = timeline.clips[idx]
                    .effects
                    .iter()
                    .find(|e| e.id == *effect_instance_id)
                    .cloned()
                    .ok_or_else(|| {
                        StructuredError::new(
                            "EFFECT_NOT_FOUND",
                            format!("Effect instance '{effect_instance_id}' not found on clip '{clip_id}'."),
                            "Apply an effect before saving it as a preset.",
                        )
                    })?;
                timeline.effect_presets.insert(
                    name.clone(),
                    EffectPreset {
                        name: name.clone(),
                        effect_id: fx.effect_id,
                        mix: fx.mix,
                        params: fx.params,
                    },
                );
                Ok(format!("Saved effect preset '{name}'"))
            }
            Command::ApplyEffectPreset {
                clip_id,
                preset_name,
                instance_id,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let preset = timeline
                    .effect_presets
                    .get(preset_name)
                    .cloned()
                    .ok_or_else(|| {
                        StructuredError::new(
                            "PRESET_NOT_FOUND",
                            format!("Effect preset '{preset_name}' not found."),
                            "Save a preset with save_effect_preset first.",
                        )
                    })?;
                let inst_id = match instance_id {
                    Some(custom) => {
                        if custom.trim().is_empty()
                            || timeline.clips[idx].effects.iter().any(|e| e.id == *custom)
                        {
                            return Err(StructuredError::new(
                                "DUPLICATE_EFFECT_INSTANCE_ID",
                                format!("Effect instance id '{custom}' is empty or already exists on clip '{clip_id}'."),
                                "Pass a unique non-empty instance_id or omit it.",
                            ));
                        }
                        custom.clone()
                    }
                    None => timeline.alloc_id("fx"),
                };
                timeline.clips[idx].effects.push(EffectInstance {
                    id: inst_id.clone(),
                    effect_id: preset.effect_id,
                    enabled: true,
                    mix: preset.mix,
                    params: preset.params,
                });
                Ok(format!(
                    "Applied preset '{preset_name}' as '{inst_id}' on clip '{clip_id}'"
                ))
            }
            Command::CopyEffects { clip_id } => {
                let idx = find_clip_index(timeline, clip_id)?;
                if timeline.clips[idx].effects.is_empty() {
                    return Err(StructuredError::new(
                        "NO_EFFECTS_ON_CLIP",
                        format!("Clip '{clip_id}' has no effects to copy."),
                        "Apply at least one effect to the clip before calling copy_effects.",
                    ));
                }
                let copied = timeline.clips[idx].effects.clone();
                let count = copied.len();
                timeline.effect_clipboard = copied;
                Ok(format!("Copied {count} effect(s) from clip '{clip_id}'"))
            }
            Command::PasteEffects { clip_id, replace } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if timeline.effect_clipboard.is_empty() {
                    return Err(StructuredError::new(
                        "EFFECT_CLIPBOARD_EMPTY",
                        "Effect clipboard is empty.",
                        "Call copy_effects before calling paste_effects.",
                    ));
                }
                let src = timeline.effect_clipboard.clone();
                let count = src.len();
                if replace.unwrap_or(false) {
                    timeline.clips[idx].effects.clear();
                }
                for mut fx in src {
                    fx.id = timeline.alloc_id("fx");
                    timeline.clips[idx].effects.push(fx);
                }
                Ok(format!("Pasted {count} effect(s) onto clip '{clip_id}'"))
            }
            Command::SetColorGrade {
                clip_id,
                color_grade,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if let Some(ref spec) = color_grade {
                    validate_color_grade(spec)?;
                }
                timeline.clips[idx].color_grade = color_grade.clone();
                Ok(format!("Updated color grade on clip '{clip_id}'"))
            }
            Command::SetClipInputTransform {
                clip_id,
                input_space,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let grade = timeline.clips[idx]
                    .color_grade
                    .get_or_insert_with(ColorGradeSpec::default);
                grade.input_space = *input_space;
                Ok(format!(
                    "Set input color space on clip '{clip_id}' to {input_space:?}"
                ))
            }
            Command::SetSequenceOutputTransform {
                sequence_id,
                output_space,
                tone_mapping,
            } => {
                if let Some(seq_id) = sequence_id {
                    let seq = timeline
                        .nested_sequences
                        .iter_mut()
                        .find(|s| s.id == *seq_id)
                        .ok_or_else(|| {
                            StructuredError::new(
                                "SEQUENCE_NOT_FOUND",
                                format!("Sequence '{seq_id}' not found."),
                                "Create the nested sequence first or omit sequence_id to target the main timeline.",
                            )
                        })?;
                    seq.output_color_space = *output_space;
                    if let Some(tm) = tone_mapping {
                        seq.output_tone_mapping = *tm;
                    }
                    Ok(format!(
                        "Set output transform on sequence '{seq_id}' to {output_space:?}"
                    ))
                } else {
                    timeline.output_color_space = *output_space;
                    if let Some(tm) = tone_mapping {
                        timeline.output_tone_mapping = *tm;
                    }
                    Ok(format!(
                        "Set output transform on main timeline to {output_space:?}"
                    ))
                }
            }
            Command::ConfigureTransition {
                clip_id,
                edge,
                kind,
                duration_frames,
                alignment,
                angle_deg,
                color,
                shape,
                custom_id,
                params,
            } => {
                if edge != "in" && edge != "out" {
                    return Err(StructuredError::new(
                        "INVALID_EDGE",
                        format!("Invalid transition edge '{edge}'."),
                        "Pass edge='in' or edge='out'.",
                    ));
                }
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;

                let align = alignment.unwrap_or(if edge == "in" {
                    TransitionAlignment::Start
                } else {
                    TransitionAlignment::End
                });
                let angle = angle_deg.unwrap_or(0.0);
                let dip_color = color.unwrap_or([0.0, 0.0, 0.0, 1.0]);
                let shape_kind = shape.unwrap_or(ShapeRevealKind::Circle);
                let param_map = params.clone().unwrap_or_default();

                if !angle.is_finite()
                    || dip_color
                        .iter()
                        .any(|c| !c.is_finite() || !(0.0..=1.0).contains(c))
                    || param_map.values().any(|v| !v.is_finite())
                {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "Transition parameters contain non-finite or out-of-range values.",
                        "Provide finite angle_deg, color channels in [0, 1], and finite params.",
                    ));
                }
                if *kind == TransitionKind::Custom
                    && custom_id.as_deref().is_none_or(|s| s.trim().is_empty())
                {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "Custom transition requires a non-empty custom_id.",
                        "Pass custom_id matching a registered WGSL transition plugin.",
                    ));
                }

                let clip_dur = timeline.clips[idx].duration_frames;
                let source_in = timeline.clips[idx].source_in_frame;
                let media_dur = timeline.clips[idx]
                    .source_duration_frames
                    .or_else(|| asset_duration(timeline, &timeline.clips[idx].asset_id));

                if *kind != TransitionKind::None && *kind != TransitionKind::Cut {
                    if *duration_frames == 0 || *duration_frames > clip_dur {
                        return Err(StructuredError::new(
                            "INVALID_DURATION",
                            format!(
                                "Transition duration {duration_frames} must be in 1..={clip_dur}."
                            ),
                            "Choose a transition duration strictly positive and <= clip duration.",
                        ));
                    }
                    // Enforce media handle limits based on transition alignment and edge.
                    let required_head = if edge == "in" {
                        match align {
                            TransitionAlignment::Start => 0,
                            TransitionAlignment::Center => *duration_frames / 2,
                            TransitionAlignment::End => *duration_frames,
                        }
                    } else {
                        0
                    };
                    let required_tail = if edge == "out" {
                        match align {
                            TransitionAlignment::End => 0,
                            TransitionAlignment::Center => *duration_frames / 2,
                            TransitionAlignment::Start => *duration_frames,
                        }
                    } else {
                        0
                    };
                    if required_head > 0 && source_in < required_head {
                        return Err(StructuredError::new(
                            "INSUFFICIENT_MEDIA_HANDLE",
                            format!(
                                "Clip '{clip_id}' has only {source_in} head handle frames, but {align:?} alignment needs {required_head}."
                            ),
                            "Slip/trim the clip in-point later, shorten duration_frames, or use alignment='start'.",
                        ));
                    }
                    if required_tail > 0 {
                        if let Some(total_media) = media_dur {
                            let used_end = source_in.saturating_add(clip_dur);
                            let avail_tail = total_media.saturating_sub(used_end);
                            if avail_tail < required_tail {
                                return Err(StructuredError::new(
                                    "INSUFFICIENT_MEDIA_HANDLE",
                                    format!(
                                        "Clip '{clip_id}' has only {avail_tail} tail handle frames, but {align:?} alignment needs {required_tail}."
                                    ),
                                    "Trim the clip out-point earlier, shorten duration_frames, or use alignment='end'.",
                                ));
                            }
                        }
                    }
                }

                let tr = Transition {
                    kind: *kind,
                    duration_frames: *duration_frames,
                    alignment: align,
                    angle_deg: angle,
                    color: dip_color,
                    shape: shape_kind,
                    custom_id: custom_id.clone(),
                    params: param_map,
                };
                if edge == "in" {
                    timeline.clips[idx].transition_in = tr;
                } else {
                    timeline.clips[idx].transition_out = tr;
                }
                Ok(format!(
                    "Configured {edge} transition ({kind:?}, align={align:?}, dur={duration_frames}) on '{clip_id}'"
                ))
            }
            Command::RemoveTransition { clip_id, edge } => {
                if edge != "in" && edge != "out" {
                    return Err(StructuredError::new(
                        "INVALID_EDGE",
                        format!("Invalid transition edge '{edge}'."),
                        "Pass edge='in' or edge='out'.",
                    ));
                }
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if edge == "in" {
                    timeline.clips[idx].transition_in = Transition::default();
                } else {
                    timeline.clips[idx].transition_out = Transition::default();
                }
                Ok(format!("Removed {edge} transition on '{clip_id}'"))
            }
            Command::SetTrackDefaultTransition {
                track_id,
                transition,
            } => {
                require_unlocked_track(timeline, track_id)?;
                if let Some(ref tr) = transition {
                    if !tr.angle_deg.is_finite()
                        || tr
                            .color
                            .iter()
                            .any(|c| !c.is_finite() || !(0.0..=1.0).contains(c))
                        || tr.params.values().any(|v| !v.is_finite())
                    {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            "Default transition contains non-finite or out-of-range values.",
                            "Provide finite numeric fields and color channels in [0, 1].",
                        ));
                    }
                    if tr.kind != TransitionKind::None
                        && tr.kind != TransitionKind::Cut
                        && tr.duration_frames == 0
                    {
                        return Err(StructuredError::new(
                            "INVALID_DURATION",
                            "Default transition duration_frames must be > 0.",
                            "Set duration_frames >= 1 or kind='none'.",
                        ));
                    }
                }
                let track = timeline
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == *track_id)
                    .expect("track existence validated above");
                track.default_transition = transition.clone();
                Ok(format!("Updated default transition on track '{track_id}'"))
            }
            Command::AddMask {
                clip_id,
                mask_id,
                name,
                vertices,
                closed,
                feather,
                expand,
                invert,
                opacity,
                mode,
                enabled,
                effects_only,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                validate_mask_vertices(vertices)?;
                let feather_val = feather.unwrap_or(0.0);
                let expand_val = expand.unwrap_or(0.0);
                let opacity_val = opacity.unwrap_or(1.0);
                validate_mask_scalars(feather_val, expand_val, opacity_val)?;

                let id = match mask_id {
                    Some(custom) => {
                        if custom.trim().is_empty()
                            || timeline.clips[idx].masks.iter().any(|m| m.id == *custom)
                        {
                            return Err(StructuredError::new(
                                "DUPLICATE_MASK_ID",
                                format!(
                                    "Mask id '{custom}' is empty or already exists on clip '{clip_id}'."
                                ),
                                "Pass a unique non-empty mask_id or omit it.",
                            ));
                        }
                        custom.clone()
                    }
                    None => timeline.alloc_id("mask"),
                };
                let mask_name = name.clone().unwrap_or_else(|| id.clone());
                timeline.clips[idx].masks.push(ClipMask {
                    id: id.clone(),
                    name: mask_name,
                    vertices: vertices.clone(),
                    closed: closed.unwrap_or(true),
                    feather: feather_val,
                    expand: expand_val,
                    invert: invert.unwrap_or(false),
                    opacity: opacity_val,
                    mode: mode.unwrap_or(MaskMode::Add),
                    enabled: enabled.unwrap_or(true),
                    effects_only: effects_only.unwrap_or(false),
                    path_keyframes: Vec::new(),
                });
                Ok(format!("Added mask '{id}' to clip '{clip_id}'"))
            }
            Command::UpdateMask {
                clip_id,
                mask_id,
                name,
                vertices,
                closed,
                feather,
                expand,
                invert,
                opacity,
                mode,
                enabled,
                effects_only,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if let Some(ref verts) = vertices {
                    validate_mask_vertices(verts)?;
                }
                let mask = timeline.clips[idx]
                    .masks
                    .iter_mut()
                    .find(|m| m.id == *mask_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "MASK_NOT_FOUND",
                            format!("Mask '{mask_id}' not found on clip '{clip_id}'."),
                            "Call get_clip to inspect active mask IDs.",
                        )
                    })?;
                let next_feather = feather.unwrap_or(mask.feather);
                let next_expand = expand.unwrap_or(mask.expand);
                let next_opacity = opacity.unwrap_or(mask.opacity);
                validate_mask_scalars(next_feather, next_expand, next_opacity)?;

                if let Some(n) = name {
                    if n.trim().is_empty() {
                        return Err(StructuredError::new(
                            "INVALID_NAME",
                            "Mask name cannot be empty.",
                            "Provide a non-empty mask name.",
                        ));
                    }
                    mask.name = n.clone();
                }
                if let Some(verts) = vertices {
                    mask.vertices = verts.clone();
                }
                if let Some(c) = closed {
                    mask.closed = *c;
                }
                mask.feather = next_feather;
                mask.expand = next_expand;
                if let Some(inv) = invert {
                    mask.invert = *inv;
                }
                mask.opacity = next_opacity;
                if let Some(m) = mode {
                    mask.mode = *m;
                }
                if let Some(en) = enabled {
                    mask.enabled = *en;
                }
                if let Some(eo) = effects_only {
                    mask.effects_only = *eo;
                }
                Ok(format!("Updated mask '{mask_id}' on clip '{clip_id}'"))
            }
            Command::DeleteMask { clip_id, mask_id } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let pos = timeline.clips[idx]
                    .masks
                    .iter()
                    .position(|m| m.id == *mask_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "MASK_NOT_FOUND",
                            format!("Mask '{mask_id}' not found on clip '{clip_id}'."),
                            "Call get_clip to inspect active mask IDs.",
                        )
                    })?;
                timeline.clips[idx].masks.remove(pos);
                Ok(format!("Deleted mask '{mask_id}' from clip '{clip_id}'"))
            }
            Command::ReorderMasks {
                clip_id,
                ordered_mask_ids,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let existing: BTreeSet<&str> = timeline.clips[idx]
                    .masks
                    .iter()
                    .map(|m| m.id.as_str())
                    .collect();
                let requested: BTreeSet<&str> =
                    ordered_mask_ids.iter().map(String::as_str).collect();
                if existing.len() != ordered_mask_ids.len() || existing != requested {
                    return Err(StructuredError::new(
                        "INVALID_MASK_ORDER",
                        "ordered_mask_ids must be an exact permutation of all masks on the clip.",
                        "Include every existing mask ID on the clip exactly once.",
                    ));
                }
                let mut map: BTreeMap<String, ClipMask> = timeline.clips[idx]
                    .masks
                    .drain(..)
                    .map(|m| (m.id.clone(), m))
                    .collect();
                for id in ordered_mask_ids {
                    if let Some(m) = map.remove(id) {
                        timeline.clips[idx].masks.push(m);
                    }
                }
                Ok(format!("Reordered masks on clip '{clip_id}'"))
            }
            Command::SetMaskKeyframe {
                clip_id,
                mask_id,
                frame,
                vertices,
                closed,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                validate_mask_vertices(vertices)?;
                let mask = timeline.clips[idx]
                    .masks
                    .iter_mut()
                    .find(|m| m.id == *mask_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "MASK_NOT_FOUND",
                            format!("Mask '{mask_id}' not found on clip '{clip_id}'."),
                            "Call get_clip to inspect active mask IDs.",
                        )
                    })?;
                let kf = MaskKeyframe {
                    frame: *frame,
                    vertices: vertices.clone(),
                    closed: closed.unwrap_or(mask.closed),
                };
                if let Some(existing) = mask.path_keyframes.iter_mut().find(|k| k.frame == *frame) {
                    *existing = kf;
                } else {
                    mask.path_keyframes.push(kf);
                    mask.path_keyframes.sort_by_key(|k| k.frame);
                }
                Ok(format!(
                    "Set mask keyframe at frame {frame} on mask '{mask_id}' of clip '{clip_id}'"
                ))
            }
            Command::AddAdjustmentClip {
                track_id,
                name,
                start_frame,
                duration_frames,
            } => {
                require_unlocked_track(timeline, track_id)?;
                if *duration_frames == 0 {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        "Adjustment clip duration_frames must be > 0.",
                        "Pass duration_frames >= 1.",
                    ));
                }
                let end_frame = start_frame.saturating_add(*duration_frames);
                if timeline.track_has_overlap(track_id, *start_frame, end_frame, &[]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "Adjustment clip range [{start_frame}, {end_frame}) overlaps an existing clip on '{track_id}'."
                        ),
                        "Choose a non-overlapping start_frame or add a new track.",
                    ));
                }
                let id = timeline.alloc_id("clip");
                let mut clip = new_default_clip(ClipSpec {
                    id: id.clone(),
                    track_id: track_id.clone(),
                    asset_id: "__adjustment__".to_string(),
                    name: name
                        .clone()
                        .unwrap_or_else(|| "Adjustment Layer".to_string()),
                    start_frame: *start_frame,
                    duration_frames: *duration_frames,
                    source_in_frame: 0,
                    source_duration_frames: None,
                });
                clip.kind = ClipKind::Adjustment;
                timeline.clips.push(clip);
                Ok(format!("Added adjustment clip '{id}' on '{track_id}'"))
            }
            Command::AddText {
                track_id,
                name,
                start_frame,
                duration_frames,
                text,
            } => {
                require_unlocked_track(timeline, track_id)?;
                if *duration_frames == 0 {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        "Text clip duration_frames must be > 0.",
                        "Pass duration_frames >= 1.",
                    ));
                }
                validate_text_clip_data(text)?;
                let end_frame = start_frame.saturating_add(*duration_frames);
                if timeline.track_has_overlap(track_id, *start_frame, end_frame, &[]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "Text clip range [{start_frame}, {end_frame}) overlaps an existing clip on '{track_id}'."
                        ),
                        "Choose a non-overlapping start_frame or add a new overlay track.",
                    ));
                }
                let id = timeline.alloc_id("clip");
                let mut clip = new_default_clip(ClipSpec {
                    id: id.clone(),
                    track_id: track_id.clone(),
                    asset_id: "__text__".to_string(),
                    name: name.clone().unwrap_or_else(|| "Text".to_string()),
                    start_frame: *start_frame,
                    duration_frames: *duration_frames,
                    source_in_frame: 0,
                    source_duration_frames: None,
                });
                clip.kind = ClipKind::Text;
                clip.text = Some(text.clone());
                timeline.clips.push(clip);
                Ok(format!("Added text clip '{id}' on '{track_id}'"))
            }
            Command::UpdateTextStyle { clip_id, text } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if timeline.clips[idx].kind != ClipKind::Text {
                    return Err(StructuredError::new(
                        "NOT_A_TEXT_CLIP",
                        format!("Clip '{clip_id}' is not a text clip."),
                        "Target a clip created with add_text.",
                    ));
                }
                validate_text_clip_data(text)?;
                timeline.clips[idx].text = Some(text.clone());
                Ok(format!("Updated text style on clip '{clip_id}'"))
            }
            Command::SetTextAnimator { clip_id, animator } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if timeline.clips[idx].kind != ClipKind::Text {
                    return Err(StructuredError::new(
                        "NOT_A_TEXT_CLIP",
                        format!("Clip '{clip_id}' is not a text clip."),
                        "Target a clip created with add_text.",
                    ));
                }
                if let Some(ref anim) = animator {
                    validate_text_animator(anim)?;
                }
                let text = timeline.clips[idx]
                    .text
                    .get_or_insert_with(TextClipData::default);
                text.animator = *animator;
                Ok(format!("Updated text animator on clip '{clip_id}'"))
            }
            Command::AddShape {
                track_id,
                name,
                start_frame,
                duration_frames,
                shape,
            } => {
                require_unlocked_track(timeline, track_id)?;
                if *duration_frames == 0 {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        "Shape clip duration_frames must be > 0.",
                        "Pass duration_frames >= 1.",
                    ));
                }
                validate_shape_data(shape)?;
                let end_frame = start_frame.saturating_add(*duration_frames);
                if timeline.track_has_overlap(track_id, *start_frame, end_frame, &[]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "Shape clip range [{start_frame}, {end_frame}) overlaps an existing clip on '{track_id}'."
                        ),
                        "Choose a non-overlapping start_frame or add a new overlay track.",
                    ));
                }
                let id = timeline.alloc_id("clip");
                let mut clip = new_default_clip(ClipSpec {
                    id: id.clone(),
                    track_id: track_id.clone(),
                    asset_id: "__shape__".to_string(),
                    name: name.clone().unwrap_or_else(|| "Vector Shape".to_string()),
                    start_frame: *start_frame,
                    duration_frames: *duration_frames,
                    source_in_frame: 0,
                    source_duration_frames: None,
                });
                clip.kind = ClipKind::Shape;
                clip.shape = Some(shape.clone());
                timeline.clips.push(clip);
                Ok(format!("Added shape clip '{id}' on '{track_id}'"))
            }
            Command::EditShapePath { clip_id, op } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if timeline.clips[idx].kind != ClipKind::Shape {
                    return Err(StructuredError::new(
                        "NOT_A_SHAPE_CLIP",
                        format!("Clip '{clip_id}' is not a shape clip."),
                        "Target a clip created with add_shape.",
                    ));
                }
                let shape = timeline.clips[idx].shape.as_mut().ok_or_else(|| {
                    StructuredError::new(
                        "NOT_A_SHAPE_CLIP",
                        format!("Clip '{clip_id}' has no vector shape data."),
                        "Recreate the clip using add_shape.",
                    )
                })?;
                let ShapeGeometry::Path { vertices, closed } = &mut shape.geometry else {
                    return Err(StructuredError::new(
                        "NOT_A_PATH_SHAPE",
                        format!("Shape clip '{clip_id}' geometry is not a bezier path."),
                        "Use edit_shape_path only on shapes with geometry.kind='path'.",
                    ));
                };
                match op {
                    ShapePathOp::InsertVertex { index, vertex } => {
                        validate_single_vertex(vertex)?;
                        if *index > vertices.len() {
                            return Err(StructuredError::new(
                                "INDEX_OUT_OF_BOUNDS",
                                format!(
                                    "Insert index {index} exceeds path vertex count {}.",
                                    vertices.len()
                                ),
                                "Pass index <= current vertex count.",
                            ));
                        }
                        vertices.insert(*index, *vertex);
                    }
                    ShapePathOp::MoveVertex {
                        index,
                        position,
                        in_handle,
                        out_handle,
                    } => {
                        if !position.x.is_finite()
                            || !position.y.is_finite()
                            || in_handle.is_some_and(|p| !p.x.is_finite() || !p.y.is_finite())
                            || out_handle.is_some_and(|p| !p.x.is_finite() || !p.y.is_finite())
                        {
                            return Err(StructuredError::new(
                                "INVALID_PARAM",
                                "Vertex coordinates must be finite.",
                                "Pass finite x/y coordinates.",
                            ));
                        }
                        let v = vertices.get_mut(*index).ok_or_else(|| {
                            StructuredError::new(
                                "INDEX_OUT_OF_BOUNDS",
                                format!("Vertex index {index} does not exist."),
                                "Pass an index < current vertex count.",
                            )
                        })?;
                        v.position = *position;
                        if let Some(ih) = in_handle {
                            v.in_handle = *ih;
                        }
                        if let Some(oh) = out_handle {
                            v.out_handle = *oh;
                        }
                    }
                    ShapePathOp::DeleteVertex { index } => {
                        if vertices.len() <= 2 {
                            return Err(StructuredError::new(
                                "INVALID_PATH",
                                "Cannot delete vertex when path has 2 or fewer vertices.",
                                "Keep at least 2 vertices in a bezier path.",
                            ));
                        }
                        if *index >= vertices.len() {
                            return Err(StructuredError::new(
                                "INDEX_OUT_OF_BOUNDS",
                                format!("Vertex index {index} does not exist."),
                                "Pass an index < current vertex count.",
                            ));
                        }
                        vertices.remove(*index);
                    }
                    ShapePathOp::SetClosed { closed: next } => {
                        *closed = *next;
                    }
                }
                Ok(format!("Edited bezier path on shape clip '{clip_id}'"))
            }
            Command::AddSvg {
                track_id,
                name,
                start_frame,
                duration_frames,
                svg,
            } => {
                require_unlocked_track(timeline, track_id)?;
                if *duration_frames == 0 {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        "SVG clip duration_frames must be > 0.",
                        "Pass duration_frames >= 1.",
                    ));
                }
                if svg.xml.trim().is_empty() || !svg.xml.contains("<svg") {
                    return Err(StructuredError::new(
                        "INVALID_SVG",
                        "SVG xml must be non-empty and contain a root <svg> element.",
                        "Provide valid SVG markup starting with <svg ...>.",
                    ));
                }
                let end_frame = start_frame.saturating_add(*duration_frames);
                if timeline.track_has_overlap(track_id, *start_frame, end_frame, &[]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "SVG clip range [{start_frame}, {end_frame}) overlaps an existing clip on '{track_id}'."
                        ),
                        "Choose a non-overlapping start_frame or add a new overlay track.",
                    ));
                }
                let id = timeline.alloc_id("clip");
                let mut clip = new_default_clip(ClipSpec {
                    id: id.clone(),
                    track_id: track_id.clone(),
                    asset_id: "__svg__".to_string(),
                    name: name.clone().unwrap_or_else(|| "SVG Graphic".to_string()),
                    start_frame: *start_frame,
                    duration_frames: *duration_frames,
                    source_in_frame: 0,
                    source_duration_frames: None,
                });
                clip.kind = ClipKind::Svg;
                clip.svg = Some(svg.clone());
                timeline.clips.push(clip);
                Ok(format!("Added SVG clip '{id}' on '{track_id}'"))
            }
            Command::SetClipAudioParams {
                clip_id,
                gain_db,
                pan,
                speed,
                pitch_semitones,
                pitch_preserve,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if let Some(g) = gain_db {
                    if !g.is_finite() || !(-96.0..=36.0).contains(g) {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            format!("Audio gain_db {g} is outside [-96.0, 36.0]."),
                            "Pass finite gain_db within [-96.0, 36.0].",
                        ));
                    }
                }
                if let Some(p) = pan {
                    if !p.is_finite() || !(-1.0..=1.0).contains(p) {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            format!("Audio pan {p} is outside [-1.0, 1.0]."),
                            "Pass finite pan within [-1.0, 1.0].",
                        ));
                    }
                }
                if let Some(s) = speed {
                    if !s.is_finite() || !(0.1..=8.0).contains(s) {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            format!("Audio speed {s} is outside [0.1, 8.0]."),
                            "Pass finite speed within [0.1, 8.0].",
                        ));
                    }
                }
                if let Some(semi) = pitch_semitones {
                    if !semi.is_finite() || !(-24.0..=24.0).contains(semi) {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            format!("pitch_semitones {semi} is outside [-24.0, 24.0]."),
                            "Pass finite pitch_semitones within [-24.0, 24.0].",
                        ));
                    }
                }
                let clip = &mut timeline.clips[idx];
                if let Some(g) = gain_db {
                    clip.audio.gain_db = *g;
                }
                if let Some(p) = pan {
                    clip.audio.pan = *p;
                }
                if let Some(s) = speed {
                    clip.audio.speed = *s;
                }
                if let Some(semi) = pitch_semitones {
                    clip.audio.pitch_semitones = *semi;
                }
                if let Some(pp) = pitch_preserve {
                    clip.audio.pitch_preserve = *pp;
                }
                Ok(format!("Updated audio params for clip '{clip_id}'"))
            }
            Command::SetTrackAudioMix {
                track_id,
                gain_db,
                pan,
                muted,
                solo,
                channel_layout,
            } => {
                require_unlocked_track(timeline, track_id)?;
                if let Some(g) = gain_db {
                    if !g.is_finite() || !(-96.0..=36.0).contains(g) {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            format!("Track gain_db {g} is outside [-96.0, 36.0]."),
                            "Pass finite gain_db within [-96.0, 36.0].",
                        ));
                    }
                }
                if let Some(p) = pan {
                    if !p.is_finite() || !(-1.0..=1.0).contains(p) {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            format!("Track pan {p} is outside [-1.0, 1.0]."),
                            "Pass finite pan within [-1.0, 1.0].",
                        ));
                    }
                }
                let track = timeline
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == *track_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "TRACK_NOT_FOUND",
                            format!("Track '{track_id}' does not exist."),
                            "Pass an existing track_id.",
                        )
                    })?;
                if let Some(g) = gain_db {
                    track.audio.gain_db = *g;
                }
                if let Some(p) = pan {
                    track.audio.pan = *p;
                }
                if let Some(m) = muted {
                    track.muted = *m;
                }
                if let Some(s) = solo {
                    track.solo = *s;
                }
                if let Some(layout) = channel_layout {
                    track.audio.channel_layout = *layout;
                }
                Ok(format!("Updated audio mix settings for track '{track_id}'"))
            }
            Command::CreateAudioBus {
                bus_id,
                name,
                gain_db,
                pan,
                channel_layout,
                output_bus_id,
            } => {
                if name.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_NAME",
                        "Audio bus name cannot be empty.",
                        "Provide a non-empty bus name.",
                    ));
                }
                let gain = gain_db.unwrap_or(0.0);
                let pan_val = pan.unwrap_or(0.0);
                if !gain.is_finite() || !(-96.0..=36.0).contains(&gain) {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        format!("Bus gain_db {gain} is outside [-96.0, 36.0]."),
                        "Pass finite gain_db within [-96.0, 36.0].",
                    ));
                }
                if !pan_val.is_finite() || !(-1.0..=1.0).contains(&pan_val) {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        format!("Bus pan {pan_val} is outside [-1.0, 1.0]."),
                        "Pass finite pan within [-1.0, 1.0].",
                    ));
                }
                let id = match bus_id {
                    Some(custom) => {
                        if custom.trim().is_empty() || custom == "master" {
                            return Err(StructuredError::new(
                                "INVALID_PARAM",
                                format!("Invalid bus_id '{custom}'."),
                                "Provide a non-empty bus_id other than reserved 'master'.",
                            ));
                        }
                        if timeline.audio_buses.iter().any(|b| b.id == *custom) {
                            return Err(StructuredError::new(
                                "DUPLICATE_BUS_ID",
                                format!("Audio bus '{custom}' already exists."),
                                "Pass a unique bus_id or omit bus_id to auto-generate one.",
                            ));
                        }
                        custom.clone()
                    }
                    None => timeline.alloc_id("bus"),
                };
                if let Some(ref out_bus) = output_bus_id {
                    if *out_bus == id {
                        return Err(StructuredError::new(
                            "BUS_CYCLE",
                            format!("Audio bus '{id}' cannot route to itself."),
                            "Route output_bus_id to another existing bus or omit for master.",
                        ));
                    }
                    if !timeline.audio_buses.iter().any(|b| b.id == *out_bus) {
                        return Err(StructuredError::new(
                            "BUS_NOT_FOUND",
                            format!("Output audio bus '{out_bus}' does not exist."),
                            "Create the target output bus first or omit output_bus_id for master.",
                        ));
                    }
                }
                timeline.audio_buses.push(AudioBus {
                    id: id.clone(),
                    name: name.clone(),
                    gain_db: gain,
                    pan: pan_val,
                    muted: false,
                    solo: false,
                    channel_layout: channel_layout.unwrap_or_default(),
                    output_bus_id: output_bus_id.clone(),
                    dsp_chain: Vec::new(),
                });
                Ok(format!("Created audio bus '{id}' ({name})"))
            }
            Command::RouteTrackToBus { track_id, bus_id } => {
                require_unlocked_track(timeline, track_id)?;
                if let Some(ref bid) = bus_id {
                    if !timeline.audio_buses.iter().any(|b| b.id == *bid) {
                        return Err(StructuredError::new(
                            "BUS_NOT_FOUND",
                            format!("Audio bus '{bid}' does not exist."),
                            "Create the bus with create_audio_bus before routing a track to it.",
                        ));
                    }
                }
                let track = timeline
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == *track_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "TRACK_NOT_FOUND",
                            format!("Track '{track_id}' does not exist."),
                            "Pass an existing track_id.",
                        )
                    })?;
                track.audio.bus_id = bus_id.clone();
                Ok(format!(
                    "Routed track '{track_id}' to bus '{}'",
                    bus_id.as_deref().unwrap_or("master")
                ))
            }
            Command::AddAudioDsp {
                target_kind,
                target_id,
                effect_id,
                kind,
                params,
                eq_bands,
                mix,
                enabled,
            } => {
                let mix_val = mix.unwrap_or(1.0);
                validate_audio_dsp_params(mix_val, params, eq_bands)?;
                let id = match effect_id {
                    Some(custom) if !custom.trim().is_empty() => custom.clone(),
                    Some(_) => {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            "DSP effect_id cannot be empty.",
                            "Provide a non-empty effect_id or omit it to auto-generate one.",
                        ));
                    }
                    None => timeline.alloc_id("adsp"),
                };
                let chain =
                    resolve_audio_dsp_chain_mut(timeline, *target_kind, target_id.as_deref())?;
                if chain.iter().any(|e| e.id == id) {
                    return Err(StructuredError::new(
                        "DUPLICATE_EFFECT_ID",
                        format!("Audio DSP effect '{id}' already exists on target."),
                        "Choose a unique effect_id or omit it.",
                    ));
                }
                chain.push(AudioDspEffect {
                    id: id.clone(),
                    kind: *kind,
                    enabled: enabled.unwrap_or(true),
                    mix: mix_val,
                    params: params.clone(),
                    eq_bands: eq_bands.clone(),
                });
                Ok(format!(
                    "Added audio DSP '{id}' ({kind:?}) to {target_kind:?}"
                ))
            }
            Command::UpdateAudioDsp {
                target_kind,
                target_id,
                effect_id,
                params,
                eq_bands,
                mix,
                enabled,
            } => {
                if let Some(m) = mix {
                    if !m.is_finite() || !(0.0..=1.0).contains(m) {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            format!("Audio DSP mix {m} is outside [0.0, 1.0]."),
                            "Pass finite mix within [0.0, 1.0].",
                        ));
                    }
                }
                if let Some(ref p) = params {
                    validate_audio_dsp_params(1.0, p, &[])?;
                }
                if let Some(ref bands) = eq_bands {
                    validate_audio_dsp_params(1.0, &BTreeMap::new(), bands)?;
                }
                let chain =
                    resolve_audio_dsp_chain_mut(timeline, *target_kind, target_id.as_deref())?;
                let eff = chain
                    .iter_mut()
                    .find(|e| e.id == *effect_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "EFFECT_NOT_FOUND",
                            format!("Audio DSP effect '{effect_id}' not found on target."),
                            "Pass an existing effect_id from the target's dsp_chain.",
                        )
                    })?;
                if let Some(p) = params {
                    for (k, v) in p {
                        eff.params.insert(k.clone(), *v);
                    }
                }
                if let Some(bands) = eq_bands {
                    eff.eq_bands = bands.clone();
                }
                if let Some(m) = mix {
                    eff.mix = *m;
                }
                if let Some(en) = enabled {
                    eff.enabled = *en;
                }
                Ok(format!(
                    "Updated audio DSP '{effect_id}' on {target_kind:?}"
                ))
            }
            Command::RemoveAudioDsp {
                target_kind,
                target_id,
                effect_id,
            } => {
                let chain =
                    resolve_audio_dsp_chain_mut(timeline, *target_kind, target_id.as_deref())?;
                let before = chain.len();
                chain.retain(|e| e.id != *effect_id);
                if chain.len() == before {
                    return Err(StructuredError::new(
                        "EFFECT_NOT_FOUND",
                        format!("Audio DSP effect '{effect_id}' not found on target."),
                        "Pass an existing effect_id from the target's dsp_chain.",
                    ));
                }
                Ok(format!(
                    "Removed audio DSP '{effect_id}' from {target_kind:?}"
                ))
            }
            Command::AddSidechainLink {
                link_id,
                trigger_track_id,
                target_track_id,
                threshold_db,
                ratio,
                attack_ms,
                release_ms,
            } => {
                if trigger_track_id == target_track_id {
                    return Err(StructuredError::new(
                        "INVALID_SIDECHAIN",
                        "Sidechain trigger_track_id and target_track_id must be distinct tracks.",
                        "Select a separate trigger track (e.g. dialogue) and target track (e.g. music).",
                    ));
                }
                if !timeline.tracks.iter().any(|t| t.id == *trigger_track_id) {
                    return Err(StructuredError::new(
                        "TRACK_NOT_FOUND",
                        format!("Trigger track '{trigger_track_id}' does not exist."),
                        "Pass an existing trigger_track_id.",
                    ));
                }
                require_unlocked_track(timeline, target_track_id)?;
                if !threshold_db.is_finite()
                    || !(-96.0..=0.0).contains(threshold_db)
                    || !ratio.is_finite()
                    || !(1.0..=100.0).contains(ratio)
                    || !attack_ms.is_finite()
                    || !(0.1..=2000.0).contains(attack_ms)
                    || !release_ms.is_finite()
                    || !(1.0..=5000.0).contains(release_ms)
                {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "Sidechain parameters out of range.",
                        "Require threshold_db in [-96, 0], ratio in [1, 100], attack_ms in [0.1, 2000], release_ms in [1, 5000].",
                    ));
                }
                let id = match link_id {
                    Some(custom) => {
                        if custom.trim().is_empty() {
                            return Err(StructuredError::new(
                                "INVALID_PARAM",
                                "Sidechain link_id cannot be empty.",
                                "Pass a non-empty link_id or omit it.",
                            ));
                        }
                        if timeline.sidechain_links.iter().any(|l| l.id == *custom) {
                            return Err(StructuredError::new(
                                "DUPLICATE_SIDECHAIN_ID",
                                format!("Sidechain link '{custom}' already exists."),
                                "Pass a unique link_id or omit link_id.",
                            ));
                        }
                        custom.clone()
                    }
                    None => timeline.alloc_id("sc"),
                };
                timeline.sidechain_links.push(SidechainLink {
                    id: id.clone(),
                    trigger_track_id: trigger_track_id.clone(),
                    target_track_id: target_track_id.clone(),
                    threshold_db: *threshold_db,
                    ratio: *ratio,
                    attack_ms: *attack_ms,
                    release_ms: *release_ms,
                    enabled: true,
                });
                Ok(format!(
                    "Added sidechain link '{id}' ({trigger_track_id} -> {target_track_id})"
                ))
            }
            Command::RemoveSidechainLink { link_id } => {
                let before = timeline.sidechain_links.len();
                timeline.sidechain_links.retain(|l| l.id != *link_id);
                if timeline.sidechain_links.len() == before {
                    return Err(StructuredError::new(
                        "SIDECHAIN_NOT_FOUND",
                        format!("Sidechain link '{link_id}' does not exist."),
                        "Pass an existing sidechain link_id.",
                    ));
                }
                Ok(format!("Removed sidechain link '{link_id}'"))
            }
            Command::SetAudioCrossfade {
                clip_id,
                edge,
                curve,
                duration_frames,
                alignment,
            } => {
                if edge != "in" && edge != "out" {
                    return Err(StructuredError::new(
                        "INVALID_EDGE",
                        format!("Invalid crossfade edge '{edge}'."),
                        "Pass edge='in' or edge='out'.",
                    ));
                }
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let clip_dur = timeline.clips[idx].duration_frames;
                if *duration_frames > clip_dur {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        format!("Crossfade duration {duration_frames} exceeds clip duration {clip_dur}."),
                        format!("Pass duration_frames <= {clip_dur} (or 0 to clear)."),
                    ));
                }
                let cf = if *duration_frames == 0 {
                    None
                } else {
                    Some(AudioCrossfade {
                        curve: *curve,
                        duration_frames: *duration_frames,
                        alignment: alignment.unwrap_or_default(),
                    })
                };
                if edge == "in" {
                    timeline.clips[idx].audio.crossfade_in = cf;
                } else {
                    timeline.clips[idx].audio.crossfade_out = cf;
                }
                Ok(format!(
                    "Set audio crossfade ({curve:?}, {duration_frames}f) on clip '{clip_id}' {edge}"
                ))
            }
            Command::RecordVoiceover {
                track_id,
                asset_id,
                path,
                name,
                start_frame,
                duration_frames,
            } => {
                require_unlocked_track(timeline, track_id)?;
                if path.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "Voiceover recording path cannot be empty.",
                        "Provide a non-empty file path for the captured WAV asset.",
                    ));
                }
                if *duration_frames == 0 {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        "Voiceover duration_frames must be >= 1.",
                        "Record at least 1 frame of audio.",
                    ));
                }
                let end_frame = start_frame.saturating_add(*duration_frames);
                if timeline.track_has_overlap(track_id, *start_frame, end_frame, &[]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!("Voiceover [{start_frame}, {end_frame}) overlaps an existing clip on '{track_id}'."),
                        "Choose a non-overlapping start_frame or a separate audio track.",
                    ));
                }
                let aid = match asset_id {
                    Some(custom) => {
                        if custom.trim().is_empty() {
                            return Err(StructuredError::new(
                                "INVALID_PARAM",
                                "Voiceover asset_id cannot be empty.",
                                "Pass a unique asset_id or omit it.",
                            ));
                        }
                        if timeline.assets.iter().any(|a| a.id == *custom) {
                            return Err(StructuredError::new(
                                "DUPLICATE_ASSET_ID",
                                format!("Asset '{custom}' already exists."),
                                "Pass a unique asset_id or omit it to auto-generate one.",
                            ));
                        }
                        custom.clone()
                    }
                    None => timeline.alloc_id("vo_asset"),
                };
                let fps = timeline.fps;
                timeline.assets.push(Asset {
                    id: aid.clone(),
                    path: path.clone(),
                    duration_frames: *duration_frames,
                    width: 0,
                    height: 0,
                    fps,
                });
                let clip_id = timeline.alloc_id("clip");
                let clip_name = name
                    .clone()
                    .unwrap_or_else(|| format!("Voiceover {clip_id}"));
                let clip = new_default_clip(ClipSpec {
                    id: clip_id.clone(),
                    track_id: track_id.clone(),
                    asset_id: aid.clone(),
                    name: clip_name,
                    start_frame: *start_frame,
                    duration_frames: *duration_frames,
                    source_in_frame: 0,
                    source_duration_frames: Some(*duration_frames),
                });
                timeline.clips.push(clip);
                Ok(format!(
                    "Recorded voiceover asset '{aid}' and clip '{clip_id}' on '{track_id}' [{start_frame}, {end_frame})"
                ))
            }
            Command::ExportAudio {
                output_path,
                format,
                sample_rate,
                channel_layout,
                bitrate_kbps,
                target_lufs,
            } => {
                if output_path.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "Audio export output_path cannot be empty.",
                        "Provide a non-empty output file path (e.g. 'mix.wav').",
                    ));
                }
                let sr = sample_rate.unwrap_or(timeline.audio_sample_rate);
                if !matches!(
                    sr,
                    8_000 | 16_000 | 22_050 | 24_000 | 32_000 | 44_100 | 48_000 | 96_000
                ) {
                    return Err(StructuredError::new(
                        "INVALID_SAMPLE_RATE",
                        format!("Unsupported audio sample_rate {sr} Hz."),
                        "Use one of 8000, 16000, 22050, 24000, 32000, 44100, 48000, or 96000.",
                    ));
                }
                if let Some(br) = bitrate_kbps {
                    if !(32..=512).contains(br) {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            format!("Audio bitrate_kbps {br} is outside [32, 512]."),
                            "Pass bitrate_kbps in 32..=512.",
                        ));
                    }
                }
                if let Some(lufs) = target_lufs {
                    if !lufs.is_finite() || !(-40.0..=-1.0).contains(lufs) {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            format!("target_lufs {lufs} is outside [-40.0, -1.0]."),
                            "Pass finite target_lufs within [-40.0, -1.0] (e.g. -14.0 or -23.0).",
                        ));
                    }
                }
                let id = timeline.alloc_id("aexp");
                timeline.audio_export_jobs.push(AudioExportSpec {
                    id: id.clone(),
                    output_path: output_path.clone(),
                    format: *format,
                    sample_rate: sr,
                    channel_layout: channel_layout.unwrap_or(timeline.audio_channel_layout),
                    bitrate_kbps: *bitrate_kbps,
                    target_lufs: *target_lufs,
                });
                Ok(format!(
                    "Queued audio export '{id}' ({format:?}, {sr} Hz) -> {output_path}"
                ))
            }
            Command::AddCompositionClip {
                track_id,
                name,
                start_frame,
                duration_frames,
                composition,
            } => {
                let track = require_unlocked_track(timeline, track_id)?;
                if track.kind == TrackKind::Audio {
                    return Err(StructuredError::new(
                        "INVALID_TRACK_KIND",
                        format!("Cannot place a composition clip on audio track '{track_id}'."),
                        "Target a video, overlay, or comp track.",
                    ));
                }
                if *duration_frames < 2 {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        "Composition clip duration must be at least 2 frames.",
                        "Provide duration_frames >= 2.",
                    ));
                }
                if composition.entry_path.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_COMPOSITION",
                        "Composition entry_path cannot be empty.",
                        "Provide a non-empty entry_path (e.g. 'entry.tsx').",
                    ));
                }
                if composition.source_files.is_empty() && composition.root_dir.is_none() {
                    return Err(StructuredError::new(
                        "INVALID_COMPOSITION",
                        "Composition requires source_files or root_dir.",
                        "Provide at least one entry source in source_files or specify root_dir.",
                    ));
                }
                let end_frame = start_frame.saturating_add(*duration_frames);
                if timeline.track_has_overlap(track_id, *start_frame, end_frame, &[]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "Composition clip range [{start_frame}, {end_frame}) overlaps an existing clip on '{track_id}'."
                        ),
                        "Choose a non-overlapping start_frame or add a new overlay/comp track.",
                    ));
                }
                let id = timeline.alloc_id("clip");
                let mut clip = new_default_clip(ClipSpec {
                    id: id.clone(),
                    track_id: track_id.clone(),
                    asset_id: "__composition__".to_string(),
                    name: name
                        .clone()
                        .unwrap_or_else(|| composition.entry_path.clone()),
                    start_frame: *start_frame,
                    duration_frames: *duration_frames,
                    source_in_frame: 0,
                    source_duration_frames: None,
                });
                clip.kind = ClipKind::Composition;
                clip.composition = Some(composition.clone());
                timeline.clips.push(clip);
                Ok(format!(
                    "Added composition clip '{id}' ({}) on '{track_id}'",
                    composition.entry_path
                ))
            }
            Command::UpdateCompositionProps {
                clip_id,
                props,
                composition_id,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                if timeline.clips[idx].kind != ClipKind::Composition {
                    return Err(StructuredError::new(
                        "INVALID_CLIP_KIND",
                        format!("Clip '{clip_id}' is not a composition clip."),
                        "Pass a clip created via add_composition_clip.",
                    ));
                }
                let Some(ref mut comp) = timeline.clips[idx].composition else {
                    return Err(StructuredError::new(
                        "INVALID_COMPOSITION",
                        format!("Clip '{clip_id}' has no composition payload."),
                        "Recreate the clip via add_composition_clip.",
                    ));
                };
                comp.props = props.clone();
                if let Some(cid) = composition_id {
                    comp.composition_id = Some(cid.clone());
                }
                Ok(format!("Updated composition props on clip '{clip_id}'"))
            }
            Command::CreateComposition {
                id,
                entry_path,
                source_files,
                composition_id,
                props,
                root_dir,
            } => {
                if id.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_COMPOSITION",
                        "Composition project id cannot be empty.",
                        "Provide a unique non-empty composition id (e.g. 'comp_hero').",
                    ));
                }
                if entry_path.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_COMPOSITION",
                        "Composition entry_path cannot be empty.",
                        "Provide a non-empty entry_path (e.g. 'entry.tsx').",
                    ));
                }
                if source_files.is_empty() && root_dir.is_none() {
                    return Err(StructuredError::new(
                        "INVALID_COMPOSITION",
                        "Composition requires at least one source file or root_dir.",
                        "Provide source_files containing entry_path or set root_dir.",
                    ));
                }
                if timeline.compositions.contains_key(id) {
                    return Err(StructuredError::new(
                        "DUPLICATE_COMPOSITION",
                        format!("Composition '{id}' already exists."),
                        "Choose a distinct composition id or modify it with write_file / set_composition_props.",
                    ));
                }
                let normalized_props = if props.is_null() {
                    serde_json::json!({})
                } else {
                    props.clone()
                };
                timeline.compositions.insert(
                    id.clone(),
                    CompositionProject {
                        id: id.clone(),
                        entry_path: entry_path.clone(),
                        source_files: source_files.clone(),
                        composition_id: composition_id.clone(),
                        props: normalized_props,
                        root_dir: root_dir.clone(),
                    },
                );
                Ok(format!("Created composition '{id}' ({entry_path})"))
            }
            Command::WriteFile {
                composition_id,
                path,
                content,
            } => {
                let trimmed = path.trim();
                if trimmed.is_empty()
                    || trimmed.contains("..")
                    || trimmed.starts_with('/')
                    || trimmed.starts_with('\\')
                {
                    return Err(StructuredError::new(
                        "INVALID_PATH",
                        format!("Invalid composition virtual file path '{path}'."),
                        "Use a relative path inside the composition workspace without '..' (e.g. 'src/Title.tsx').",
                    ));
                }
                let Some(project) = timeline.compositions.get_mut(composition_id) else {
                    return Err(StructuredError::new(
                        "COMPOSITION_NOT_FOUND",
                        format!("Composition '{composition_id}' does not exist."),
                        "Call create_composition first or pass an existing composition_id from list_compositions.",
                    ));
                };
                project
                    .source_files
                    .insert(trimmed.to_string(), content.clone());
                // Also propagate updated source file into any embedded timeline clips referencing this composition id.
                let comp_asset_tag = format!("__comp:{composition_id}__");
                for clip in &mut timeline.clips {
                    if clip.kind == ClipKind::Composition && clip.asset_id == comp_asset_tag {
                        if let Some(ref mut comp_data) = clip.composition {
                            comp_data
                                .source_files
                                .insert(trimmed.to_string(), content.clone());
                        }
                    }
                }
                Ok(format!(
                    "Wrote '{}' ({} bytes) in composition '{composition_id}'",
                    trimmed,
                    content.len()
                ))
            }
            Command::SetCompositionProps {
                composition_id,
                props,
                export_id,
            } => {
                if !props.is_object() {
                    return Err(StructuredError::new(
                        "INVALID_PROPS",
                        "Composition props must be a JSON object.",
                        "Pass a JSON object such as { \"title\": \"Hello\" }.",
                    ));
                }
                let Some(project) = timeline.compositions.get_mut(composition_id) else {
                    return Err(StructuredError::new(
                        "COMPOSITION_NOT_FOUND",
                        format!("Composition '{composition_id}' does not exist."),
                        "Call create_composition first or pass an existing composition_id from list_compositions.",
                    ));
                };
                project.props = props.clone();
                if let Some(eid) = export_id {
                    project.composition_id = Some(eid.clone());
                }
                let comp_asset_tag = format!("__comp:{composition_id}__");
                for clip in &mut timeline.clips {
                    if clip.kind == ClipKind::Composition && clip.asset_id == comp_asset_tag {
                        if let Some(ref mut comp_data) = clip.composition {
                            comp_data.props = props.clone();
                            if let Some(eid) = export_id {
                                comp_data.composition_id = Some(eid.clone());
                            }
                        }
                    }
                }
                Ok(format!("Updated props on composition '{composition_id}'"))
            }
            Command::EmbedCompositionOnTimeline {
                composition_id,
                track_id,
                name,
                start_frame,
                duration_frames,
                props_override,
            } => {
                let project = timeline
                    .compositions
                    .get(composition_id)
                    .cloned()
                    .ok_or_else(|| {
                        StructuredError::new(
                            "COMPOSITION_NOT_FOUND",
                            format!("Composition '{composition_id}' does not exist."),
                            "Call create_composition first or pass an existing composition_id from list_compositions.",
                        )
                    })?;
                let track = require_unlocked_track(timeline, track_id)?;
                if track.kind == TrackKind::Audio {
                    return Err(StructuredError::new(
                        "INVALID_TRACK_KIND",
                        format!("Cannot embed a composition on audio track '{track_id}'."),
                        "Target a video, overlay, or comp track.",
                    ));
                }
                if *duration_frames < 2 {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        "Embedded composition duration must be at least 2 frames.",
                        "Provide duration_frames >= 2.",
                    ));
                }
                let end_frame = start_frame.saturating_add(*duration_frames);
                if timeline.track_has_overlap(track_id, *start_frame, end_frame, &[]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "Embedded composition range [{start_frame}, {end_frame}) overlaps an existing clip on '{track_id}'."
                        ),
                        "Choose a non-overlapping start_frame or add a new comp/overlay track.",
                    ));
                }
                let clip_id = timeline.alloc_id("clip");
                let mut clip = new_default_clip(ClipSpec {
                    id: clip_id.clone(),
                    track_id: track_id.clone(),
                    asset_id: format!("__comp:{composition_id}__"),
                    name: name.clone().unwrap_or_else(|| project.id.clone()),
                    start_frame: *start_frame,
                    duration_frames: *duration_frames,
                    source_in_frame: 0,
                    source_duration_frames: None,
                });
                clip.kind = ClipKind::Composition;
                clip.composition = Some(CompositionClipData {
                    entry_path: project.entry_path,
                    source_files: project.source_files,
                    composition_id: project.composition_id,
                    props: props_override.clone().unwrap_or(project.props),
                    root_dir: project.root_dir,
                });
                timeline.clips.push(clip);
                Ok(format!(
                    "Embedded composition '{composition_id}' as clip '{clip_id}' on '{track_id}'"
                ))
            }
            Command::MoveClip {
                clip_id,
                target_track_id,
                start_frame,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let current_track = timeline.clips[idx].track_id.clone();
                let duration = timeline.clips[idx].duration_frames;
                require_unlocked_track(timeline, &current_track)?;
                let dest_track = target_track_id
                    .as_deref()
                    .unwrap_or(current_track.as_str())
                    .to_string();
                require_unlocked_track(timeline, &dest_track)?;
                let end_frame = start_frame.saturating_add(duration);
                if timeline.track_has_overlap(&dest_track, *start_frame, end_frame, &[clip_id]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "Moving clip '{clip_id}' to [{start_frame}, {end_frame}) overlaps an existing clip on '{dest_track}'."
                        ),
                        "Choose a non-overlapping start_frame or target_track_id.",
                    ));
                }
                timeline.clips[idx].track_id = dest_track.clone();
                timeline.clips[idx].start_frame = *start_frame;
                Ok(format!(
                    "Moved clip '{clip_id}' to track '{dest_track}' at frame {start_frame}"
                ))
            }
            Command::SetTrackHeight {
                track_id,
                height_px,
            } => {
                if !timeline.tracks.iter().any(|t| t.id == *track_id) {
                    return Err(StructuredError::new(
                        "TRACK_NOT_FOUND",
                        format!("Track '{track_id}' does not exist."),
                        "Call get_timeline to list valid track IDs.",
                    ));
                }
                if !(24..=240).contains(height_px) {
                    return Err(StructuredError::new(
                        "INVALID_TRACK_HEIGHT",
                        format!("Track height {height_px}px is outside valid range [24, 240]."),
                        "Pass height_px between 24 and 240.",
                    ));
                }
                timeline
                    .track_heights
                    .insert(track_id.clone(), *height_px);
                Ok(format!("Set track '{track_id}' height to {height_px}px"))
            }
            Command::SetAssetMetadata {
                asset_id,
                bin,
                tags,
                proxy_status,
            } => {
                if !timeline.assets.iter().any(|a| a.id == *asset_id) {
                    return Err(StructuredError::new(
                        "ASSET_NOT_FOUND",
                        format!("Asset '{asset_id}' not found."),
                        "Register the asset with register_asset before setting metadata.",
                    ));
                }
                if let Some(ref tag_list) = tags {
                    if tag_list.iter().any(|t| t.trim().is_empty()) {
                        return Err(StructuredError::new(
                            "INVALID_PARAM",
                            "Asset tags cannot contain empty strings.",
                            "Provide non-empty tag labels.",
                        ));
                    }
                }
                let entry = timeline
                    .asset_metadata
                    .entry(asset_id.clone())
                    .or_insert_with(AssetMetadata::default);
                if let Some(ref b) = bin {
                    entry.bin = b.trim().to_string();
                }
                if let Some(ref t) = tags {
                    entry.tags = t.iter().map(|s| s.trim().to_string()).collect();
                }
                if let Some(ps) = proxy_status {
                    entry.proxy_status = *ps;
                }
                Ok(format!("Updated metadata for asset '{asset_id}'"))
            }
            Command::CreateMulticamClip {
                track_id,
                name,
                angle_asset_ids,
                active_angle,
                start_frame,
                duration_frames,
            } => {
                require_unlocked_track(timeline, track_id)?;
                if name.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_NAME",
                        "Multicam clip name cannot be empty.",
                        "Provide a non-empty multicam clip name.",
                    ));
                }
                if angle_asset_ids.len() < 2 {
                    return Err(StructuredError::new(
                        "INVALID_MULTICAM",
                        "Multicam clip requires at least 2 camera angle assets.",
                        "Pass at least 2 registered asset IDs in angle_asset_ids.",
                    ));
                }
                for aid in angle_asset_ids {
                    if !timeline.assets.iter().any(|a| a.id == *aid) {
                        return Err(StructuredError::new(
                            "ASSET_NOT_FOUND",
                            format!("Angle asset '{aid}' is not registered."),
                            "Register every camera angle asset with register_asset first.",
                        ));
                    }
                }
                if *active_angle >= angle_asset_ids.len() {
                    return Err(StructuredError::new(
                        "INVALID_ANGLE",
                        format!(
                            "active_angle {active_angle} is out of bounds for {} angles.",
                            angle_asset_ids.len()
                        ),
                        format!("Pass active_angle in 0..{}.", angle_asset_ids.len()),
                    ));
                }
                if *duration_frames < 2 {
                    return Err(StructuredError::new(
                        "INVALID_DURATION",
                        "Multicam clip duration must be at least 2 frames.",
                        "Provide duration_frames >= 2.",
                    ));
                }
                let end_frame = start_frame.saturating_add(*duration_frames);
                if timeline.track_has_overlap(track_id, *start_frame, end_frame, &[]) {
                    return Err(StructuredError::new(
                        "CLIP_OVERLAP",
                        format!(
                            "Multicam range [{start_frame}, {end_frame}) overlaps an existing clip on '{track_id}'."
                        ),
                        "Choose a non-overlapping start_frame or target another track.",
                    ));
                }
                let active_asset_id = angle_asset_ids[*active_angle].clone();
                let source_dur = timeline
                    .assets
                    .iter()
                    .find(|a| a.id == active_asset_id)
                    .map(|a| a.duration_frames);
                let clip_id = timeline.alloc_id("clip");
                let clip = new_default_clip(ClipSpec {
                    id: clip_id.clone(),
                    track_id: track_id.clone(),
                    asset_id: active_asset_id,
                    name: name.clone(),
                    start_frame: *start_frame,
                    duration_frames: *duration_frames,
                    source_in_frame: 0,
                    source_duration_frames: source_dur,
                });
                timeline.clips.push(clip);
                timeline.multicam_clips.insert(
                    clip_id.clone(),
                    MulticamClipState {
                        angle_asset_ids: angle_asset_ids.clone(),
                        active_angle: *active_angle,
                    },
                );
                Ok(format!(
                    "Created multicam clip '{clip_id}' with {} angles on '{track_id}'",
                    angle_asset_ids.len()
                ))
            }
            Command::SwitchMulticamAngle {
                clip_id,
                angle_index,
                at_frame,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &track_id)?;
                let state = timeline.multicam_clips.get(clip_id).cloned().ok_or_else(|| {
                    StructuredError::new(
                        "NOT_MULTICAM_CLIP",
                        format!("Clip '{clip_id}' is not a multicam clip."),
                        "Create a multicam clip with create_multicam_clip before switching angles.",
                    )
                })?;
                if *angle_index >= state.angle_asset_ids.len() {
                    return Err(StructuredError::new(
                        "INVALID_ANGLE",
                        format!(
                            "angle_index {angle_index} is out of bounds for {} angles.",
                            state.angle_asset_ids.len()
                        ),
                        format!("Pass angle_index in 0..{}.", state.angle_asset_ids.len()),
                    ));
                }
                let new_asset_id = state.angle_asset_ids[*angle_index].clone();
                if let Some(cut_frame) = *at_frame {
                    let clip_start = timeline.clips[idx].start_frame;
                    let clip_end = timeline.clips[idx].end_frame();
                    if cut_frame <= clip_start || cut_frame >= clip_end {
                        return Err(StructuredError::new(
                            "SPLIT_OUT_OF_BOUNDS",
                            format!(
                                "Multicam cut frame {cut_frame} must be strictly inside ({clip_start}, {clip_end})."
                            ),
                            format!(
                                "Pass at_frame between {} and {} or omit at_frame to switch the entire clip.",
                                clip_start + 1,
                                clip_end.saturating_sub(1)
                            ),
                        ));
                    }
                    let left_dur = cut_frame - clip_start;
                    let right_dur = clip_end - cut_frame;
                    let right_id = timeline.alloc_id("clip");
                    let mut right_clip = timeline.clips[idx].clone();
                    right_clip.id = right_id.clone();
                    right_clip.start_frame = cut_frame;
                    right_clip.duration_frames = right_dur;
                    right_clip.source_in_frame = right_clip.source_in_frame.saturating_add(left_dur);
                    right_clip.asset_id = new_asset_id;
                    timeline.clips[idx].duration_frames = left_dur;
                    timeline.clips.push(right_clip);
                    timeline.multicam_clips.insert(
                        right_id.clone(),
                        MulticamClipState {
                            angle_asset_ids: state.angle_asset_ids,
                            active_angle: *angle_index,
                        },
                    );
                    Ok(format!(
                        "Cut multicam clip '{clip_id}' at frame {cut_frame} to angle {angle_index} (new clip '{right_id}')"
                    ))
                } else {
                    timeline.clips[idx].asset_id = new_asset_id;
                    if let Some(entry) = timeline.multicam_clips.get_mut(clip_id) {
                        entry.active_angle = *angle_index;
                    }
                    Ok(format!(
                        "Switched multicam clip '{clip_id}' to angle {angle_index}"
                    ))
                }
            }
            Command::SetCaptionCues { track_id, cues } => {
                if let Some(ref tid) = track_id {
                    if !timeline.tracks.iter().any(|t| t.id == *tid) {
                        return Err(StructuredError::new(
                            "TRACK_NOT_FOUND",
                            format!("Track '{tid}' does not exist."),
                            "Pass a valid track_id or omit track_id.",
                        ));
                    }
                }
                for cue in cues {
                    if cue.id.trim().is_empty()
                        || cue.text.trim().is_empty()
                        || cue.end_frame <= cue.start_frame
                    {
                        return Err(StructuredError::new(
                            "INVALID_CAPTION",
                            format!(
                                "Caption cue '{}' must have non-empty id/text and end_frame > start_frame.",
                                cue.id
                            ),
                            "Provide non-empty id/text and end_frame strictly greater than start_frame.",
                        ));
                    }
                }
                let mut sorted = cues.clone();
                sorted.sort_by(|a, b| {
                    a.start_frame
                        .cmp(&b.start_frame)
                        .then_with(|| a.end_frame.cmp(&b.end_frame))
                        .then_with(|| a.id.cmp(&b.id))
                });
                let count = sorted.len();
                timeline.captions = sorted;
                Ok(format!("Updated {count} caption cue(s)"))
            }
            Command::SetClipTranscript {
                clip_id,
                language,
                words,
            } => {
                let _idx = find_clip_index(timeline, clip_id)?;
                if language.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "Transcript language cannot be empty.",
                        "Pass a BCP-47 language code such as 'en'.",
                    ));
                }
                let mut seen_ids = BTreeSet::new();
                for word in words {
                    if word.id.trim().is_empty()
                        || word.text.trim().is_empty()
                        || word.end_frame <= word.start_frame
                        || !word.confidence.is_finite()
                        || !(0.0..=1.0).contains(&word.confidence)
                    {
                        return Err(StructuredError::new(
                            "INVALID_TRANSCRIPT",
                            format!(
                                "Transcript word '{}' must have non-empty id/text, end_frame > start_frame, and confidence in [0.0, 1.0].",
                                word.id
                            ),
                            "Fix word timestamps, non-empty id/text, and confidence values before calling set_clip_transcript.",
                        ));
                    }
                    if !seen_ids.insert(word.id.as_str()) {
                        return Err(StructuredError::new(
                            "INVALID_TRANSCRIPT",
                            format!("Duplicate transcript word ID '{}'.", word.id),
                            "Ensure every TranscriptWord has a unique id within the clip transcript.",
                        ));
                    }
                }
                let mut sorted_words = words.clone();
                sorted_words.sort_by(|a, b| {
                    a.start_frame
                        .cmp(&b.start_frame)
                        .then_with(|| a.end_frame.cmp(&b.end_frame))
                        .then_with(|| a.id.cmp(&b.id))
                });
                let count = sorted_words.len();
                timeline.transcripts.insert(
                    clip_id.clone(),
                    ClipTranscript {
                        clip_id: clip_id.clone(),
                        language: language.trim().to_string(),
                        words: sorted_words,
                    },
                );
                Ok(format!(
                    "Set transcript for clip '{clip_id}' with {count} word(s)"
                ))
            }
            Command::DeleteTranscriptWords {
                clip_id,
                word_ids,
                ripple,
            } => {
                let idx = find_clip_index(timeline, clip_id)?;
                let track_id = timeline.clips[idx].track_id.clone();
                let clip_start = timeline.clips[idx].start_frame;
                let clip_end = timeline.clips[idx].end_frame();
                require_unlocked_track(timeline, &track_id)?;
                if word_ids.is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "word_ids cannot be empty.",
                        "Provide at least one transcript word ID to delete.",
                    ));
                }
                let transcript = timeline.transcripts.get(clip_id).cloned().ok_or_else(|| {
                    StructuredError::new(
                        "TRANSCRIPT_NOT_FOUND",
                        format!("Clip '{clip_id}' has no transcript."),
                        "Run set_clip_transcript or auto_captions on this clip first.",
                    )
                })?;
                let delete_set: BTreeSet<&str> = word_ids.iter().map(String::as_str).collect();
                for wid in &delete_set {
                    if !transcript.words.iter().any(|w| w.id == *wid) {
                        return Err(StructuredError::new(
                            "WORD_NOT_FOUND",
                            format!("Transcript word '{wid}' not found on clip '{clip_id}'."),
                            "Inspect the clip transcript to pass valid word IDs.",
                        ));
                    }
                }

                // Build merged clip-local intervals and timeline intervals for deleted words.
                let mut local_intervals: Vec<(u64, u64)> = transcript
                    .words
                    .iter()
                    .filter(|w| delete_set.contains(w.id.as_str()))
                    .map(|w| (w.start_frame, w.end_frame))
                    .collect();
                local_intervals.sort_unstable();
                let mut merged_local: Vec<(u64, u64)> = Vec::new();
                for (s, e) in local_intervals {
                    if let Some(last) = merged_local.last_mut() {
                        if s <= last.1 {
                            last.1 = last.1.max(e);
                            continue;
                        }
                    }
                    merged_local.push((s, e));
                }

                // Cut timeline intervals right-to-left so earlier cuts do not shift later cut frames.
                for &(ls, le) in merged_local.iter().rev() {
                    let tl_start = clip_start.saturating_add(ls);
                    let tl_end = clip_start.saturating_add(le).min(clip_end);
                    if tl_end > tl_start {
                        carve_range_on_track(timeline, &track_id, tl_start, tl_end);
                        if *ripple {
                            let shift = tl_end - tl_start;
                            for c in &mut timeline.clips {
                                if c.track_id == track_id && c.start_frame >= tl_end {
                                    c.start_frame = c.start_frame.saturating_sub(shift);
                                }
                            }
                        }
                    }
                }

                // Update stored transcript by removing deleted words and adjusting timestamps on ripple.
                let mut remaining_words = Vec::new();
                for mut word in transcript.words {
                    if delete_set.contains(word.id.as_str()) {
                        continue;
                    }
                    if *ripple {
                        let shift: u64 = merged_local
                            .iter()
                            .filter(|&&(_, e)| e <= word.start_frame)
                            .map(|&(s, e)| e - s)
                            .sum();
                        word.start_frame = word.start_frame.saturating_sub(shift);
                        word.end_frame = word.end_frame.saturating_sub(shift).max(word.start_frame + 1);
                    }
                    remaining_words.push(word);
                }
                if let Some(entry) = timeline.transcripts.get_mut(clip_id) {
                    entry.words = remaining_words;
                }
                Ok(format!(
                    "Deleted {} transcript word(s) from clip '{clip_id}' (ripple={ripple})",
                    delete_set.len()
                ))
            }
            Command::SetAssetProxy {
                asset_id,
                proxy_path,
                use_proxy,
                width,
                height,
                profile,
            } => {
                if !timeline.assets.iter().any(|a| a.id == *asset_id) {
                    return Err(StructuredError::new(
                        "ASSET_NOT_FOUND",
                        format!("Asset '{asset_id}' not found."),
                        "Register the asset with register_asset before attaching a proxy.",
                    ));
                }
                if proxy_path.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_PATH",
                        "proxy_path cannot be empty.",
                        "Provide a non-empty filesystem path to the generated proxy media.",
                    ));
                }
                if *width == 0 || *height == 0 {
                    return Err(StructuredError::new(
                        "INVALID_DIMENSIONS",
                        format!("Proxy dimensions {width}x{height} must both be > 0."),
                        "Provide positive proxy width and height.",
                    ));
                }
                if profile.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "Proxy profile name cannot be empty.",
                        "Pass a proxy profile such as 'quarter_720p' or 'half_1080p'.",
                    ));
                }
                timeline.asset_proxies.insert(
                    asset_id.clone(),
                    AssetProxyConfig {
                        proxy_path: proxy_path.trim().to_string(),
                        use_proxy: *use_proxy,
                        width: *width,
                        height: *height,
                        profile: profile.trim().to_string(),
                    },
                );
                let meta = timeline
                    .asset_metadata
                    .entry(asset_id.clone())
                    .or_default();
                meta.proxy_status = ProxyStatus::Ready;
                Ok(format!(
                    "Configured proxy '{}' for asset '{asset_id}' (use_proxy={use_proxy})",
                    proxy_path.trim()
                ))
            }
            Command::RelinkAsset { asset_id, new_path } => {
                if new_path.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_PATH",
                        "new_path cannot be empty.",
                        "Provide a non-empty replacement media path.",
                    ));
                }
                let asset = timeline
                    .assets
                    .iter_mut()
                    .find(|a| a.id == *asset_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "ASSET_NOT_FOUND",
                            format!("Asset '{asset_id}' not found."),
                            "Register the asset before calling relink_asset.",
                        )
                    })?;
                asset.path = new_path.trim().to_string();
                if let Some(meta) = timeline.asset_metadata.get_mut(asset_id) {
                    if meta.proxy_status == ProxyStatus::Offline {
                        meta.proxy_status = ProxyStatus::None;
                    }
                }
                Ok(format!(
                    "Relinked asset '{asset_id}' to '{}'",
                    new_path.trim()
                ))
            }
            Command::SetMotionTrack {
                id,
                clip_id,
                label,
                samples,
            } => {
                let _idx = find_clip_index(timeline, clip_id)?;
                if id.trim().is_empty() || label.trim().is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "Motion track id and label must be non-empty.",
                        "Provide non-empty id and label strings for set_motion_track.",
                    ));
                }
                if samples.is_empty() {
                    return Err(StructuredError::new(
                        "INVALID_TRACK_SAMPLES",
                        "Motion track requires at least one sample.",
                        "Provide one or more TrackSample entries.",
                    ));
                }
                let mut by_frame = BTreeMap::new();
                for s in samples {
                    if !s.x.is_finite()
                        || !s.y.is_finite()
                        || !s.scale.is_finite()
                        || s.scale <= 0.0
                        || !s.rotation_deg.is_finite()
                        || !s.confidence.is_finite()
                        || !(0.0..=1.0).contains(&s.confidence)
                    {
                        return Err(StructuredError::new(
                            "INVALID_TRACK_SAMPLES",
                            format!("Motion track sample at frame {} contains invalid numeric values.", s.frame),
                            "Ensure finite x/y/rotation_deg, scale > 0.0, and confidence in [0.0, 1.0].",
                        ));
                    }
                    by_frame.insert(s.frame, *s);
                }
                let sorted_samples: Vec<TrackSample> = by_frame.into_values().collect();
                let sample_count = sorted_samples.len();
                timeline.motion_tracks.insert(
                    id.trim().to_string(),
                    MotionTrack {
                        id: id.trim().to_string(),
                        clip_id: clip_id.clone(),
                        label: label.trim().to_string(),
                        samples: sorted_samples,
                    },
                );
                Ok(format!(
                    "Stored motion track '{}' on clip '{clip_id}' with {sample_count} sample(s)",
                    id.trim()
                ))
            }
            Command::ApplyTrackToClip {
                track_id,
                target_clip_id,
                apply_position,
                apply_scale,
                apply_rotation,
                target_mask_id,
            } => {
                let motion_track =
                    timeline
                        .motion_tracks
                        .get(track_id)
                        .cloned()
                        .ok_or_else(|| {
                            StructuredError::new(
                                "MOTION_TRACK_NOT_FOUND",
                                format!("Motion track '{track_id}' not found."),
                                "Create a motion track with set_motion_track or track_motion first.",
                            )
                        })?;
                let idx = find_clip_index(timeline, target_clip_id)?;
                let clip_track_id = timeline.clips[idx].track_id.clone();
                require_unlocked_track(timeline, &clip_track_id)?;
                if target_mask_id.is_none()
                    && !*apply_position
                    && !*apply_scale
                    && !*apply_rotation
                {
                    return Err(StructuredError::new(
                        "INVALID_PARAM",
                        "At least one of apply_position, apply_scale, apply_rotation, or target_mask_id must be enabled.",
                        "Enable apply_position/apply_scale/apply_rotation or provide target_mask_id.",
                    ));
                }
                let base = motion_track.samples[0];
                let canvas_w = f64::from(timeline.width.max(1));
                let canvas_h = f64::from(timeline.height.max(1));

                if let Some(ref mask_id) = target_mask_id {
                    let mask = timeline.clips[idx]
                        .masks
                        .iter_mut()
                        .find(|m| m.id == *mask_id)
                        .ok_or_else(|| {
                            StructuredError::new(
                                "MASK_NOT_FOUND",
                                format!("Mask '{mask_id}' not found on clip '{target_clip_id}'."),
                                "Add the mask with add_mask before applying a motion track to it.",
                            )
                        })?;
                    let base_verts = mask.vertices.clone();
                    let closed = mask.closed;
                    for sample in &motion_track.samples {
                        let dx = sample.x - base.x;
                        let dy = sample.y - base.y;
                        let shifted: Vec<MaskVertex> = base_verts
                            .iter()
                            .map(|v| MaskVertex {
                                position: crate::model::Point2D {
                                    x: v.position.x + dx,
                                    y: v.position.y + dy,
                                },
                                in_handle: crate::model::Point2D {
                                    x: v.in_handle.x + dx,
                                    y: v.in_handle.y + dy,
                                },
                                out_handle: crate::model::Point2D {
                                    x: v.out_handle.x + dx,
                                    y: v.out_handle.y + dy,
                                },
                            })
                            .collect();
                        if let Some(existing) =
                            mask.path_keyframes.iter_mut().find(|k| k.frame == sample.frame)
                        {
                            existing.vertices = shifted;
                            existing.closed = closed;
                        } else {
                            mask.path_keyframes.push(MaskKeyframe {
                                frame: sample.frame,
                                vertices: shifted,
                                closed,
                            });
                        }
                    }
                    mask.path_keyframes.sort_by_key(|k| k.frame);
                    Ok(format!(
                        "Applied motion track '{track_id}' ({} samples) to mask '{mask_id}' on clip '{target_clip_id}'",
                        motion_track.samples.len()
                    ))
                } else {
                    let upsert_kf = |clip: &mut Clip, param: &str, frame: u64, value: f64| {
                        let track = clip.keyframes.entry(param.to_string()).or_insert_with(|| {
                            KeyframeTrack {
                                param: param.to_string(),
                                keyframes: Vec::new(),
                            }
                        });
                        if let Some(kf) = track.keyframes.iter_mut().find(|k| k.frame == frame) {
                            kf.value = value;
                            kf.interpolation = InterpolationMode::Linear;
                        } else {
                            track.keyframes.push(Keyframe {
                                frame,
                                value,
                                interpolation: InterpolationMode::Linear,
                            });
                        }
                        track.keyframes.sort_by_key(|k| k.frame);
                    };
                    let clip = &mut timeline.clips[idx];
                    for sample in &motion_track.samples {
                        if *apply_position {
                            upsert_kf(
                                clip,
                                "position.x",
                                sample.frame,
                                (sample.x - base.x) * canvas_w,
                            );
                            upsert_kf(
                                clip,
                                "position.y",
                                sample.frame,
                                (sample.y - base.y) * canvas_h,
                            );
                        }
                        if *apply_scale {
                            upsert_kf(clip, "scale.x", sample.frame, sample.scale);
                            upsert_kf(clip, "scale.y", sample.frame, sample.scale);
                        }
                        if *apply_rotation {
                            upsert_kf(clip, "rotation.z", sample.frame, sample.rotation_deg);
                        }
                    }
                    Ok(format!(
                        "Applied motion track '{track_id}' ({} samples) to clip '{target_clip_id}'",
                        motion_track.samples.len()
                    ))
                }
            }
        }
    }
}

fn validate_audio_dsp_params(
    mix: f64,
    params: &BTreeMap<String, f64>,
    eq_bands: &[EqBand],
) -> Result<(), StructuredError> {
    if !mix.is_finite() || !(0.0..=1.0).contains(&mix) {
        return Err(StructuredError::new(
            "INVALID_PARAM",
            format!("Audio DSP mix {mix} is outside [0.0, 1.0]."),
            "Pass finite mix within [0.0, 1.0].",
        ));
    }
    for (k, v) in params {
        if !v.is_finite() {
            return Err(StructuredError::new(
                "INVALID_PARAM",
                format!("Audio DSP parameter '{k}' is non-finite."),
                "Pass finite numeric DSP parameter values.",
            ));
        }
    }
    for band in eq_bands {
        if !band.freq_hz.is_finite()
            || !(20.0..=22_000.0).contains(&band.freq_hz)
            || !band.gain_db.is_finite()
            || !(-36.0..=36.0).contains(&band.gain_db)
            || !band.q.is_finite()
            || !(0.1..=24.0).contains(&band.q)
        {
            return Err(StructuredError::new(
                "INVALID_PARAM",
                format!(
                    "Invalid EQ band (freq_hz={}, gain_db={}, q={}).",
                    band.freq_hz, band.gain_db, band.q
                ),
                "Require freq_hz in [20, 22000], gain_db in [-36, 36], and q in [0.1, 24].",
            ));
        }
    }
    Ok(())
}

fn resolve_audio_dsp_chain_mut<'a>(
    timeline: &'a mut Timeline,
    target_kind: AudioDspTargetKind,
    target_id: Option<&str>,
) -> Result<&'a mut Vec<AudioDspEffect>, StructuredError> {
    match target_kind {
        AudioDspTargetKind::Master => Ok(&mut timeline.master_audio_dsp),
        AudioDspTargetKind::Clip => {
            let cid = target_id.ok_or_else(|| {
                StructuredError::new(
                    "INVALID_PARAM",
                    "target_id is required when target_kind is 'clip'.",
                    "Pass target_id set to an existing clip_id.",
                )
            })?;
            let idx = find_clip_index(timeline, cid)?;
            let track_id = timeline.clips[idx].track_id.clone();
            require_unlocked_track(timeline, &track_id)?;
            Ok(&mut timeline.clips[idx].audio.dsp_chain)
        }
        AudioDspTargetKind::Track => {
            let tid = target_id.ok_or_else(|| {
                StructuredError::new(
                    "INVALID_PARAM",
                    "target_id is required when target_kind is 'track'.",
                    "Pass target_id set to an existing track_id.",
                )
            })?;
            require_unlocked_track(timeline, tid)?;
            let track = timeline
                .tracks
                .iter_mut()
                .find(|t| t.id == tid)
                .ok_or_else(|| {
                    StructuredError::new(
                        "TRACK_NOT_FOUND",
                        format!("Track '{tid}' does not exist."),
                        "Pass an existing track_id.",
                    )
                })?;
            Ok(&mut track.audio.dsp_chain)
        }
        AudioDspTargetKind::Bus => {
            let bid = target_id.ok_or_else(|| {
                StructuredError::new(
                    "INVALID_PARAM",
                    "target_id is required when target_kind is 'bus'.",
                    "Pass target_id set to an existing bus_id.",
                )
            })?;
            let bus = timeline
                .audio_buses
                .iter_mut()
                .find(|b| b.id == bid)
                .ok_or_else(|| {
                    StructuredError::new(
                        "BUS_NOT_FOUND",
                        format!("Audio bus '{bid}' does not exist."),
                        "Create the bus with create_audio_bus first.",
                    )
                })?;
            Ok(&mut bus.dsp_chain)
        }
    }
}

fn validate_single_vertex(v: &MaskVertex) -> Result<(), StructuredError> {
    let vals = [
        v.position.x,
        v.position.y,
        v.in_handle.x,
        v.in_handle.y,
        v.out_handle.x,
        v.out_handle.y,
    ];
    if vals.iter().any(|x| !x.is_finite()) {
        return Err(StructuredError::new(
            "INVALID_PARAM",
            "Path vertex contains non-finite coordinates.",
            "Pass finite coordinates for position, in_handle, and out_handle.",
        ));
    }
    Ok(())
}

fn validate_mask_vertices(vertices: &[MaskVertex]) -> Result<(), StructuredError> {
    if vertices.len() < 3 {
        return Err(StructuredError::new(
            "INVALID_MASK_PATH",
            format!(
                "Mask path requires at least 3 vertices, got {}.",
                vertices.len()
            ),
            "Provide 3 or more MaskVertex points to form a mask region.",
        ));
    }
    for v in vertices {
        validate_single_vertex(v)?;
    }
    Ok(())
}

fn validate_mask_scalars(feather: f64, expand: f64, opacity: f64) -> Result<(), StructuredError> {
    if !feather.is_finite() || feather < 0.0 || !expand.is_finite() {
        return Err(StructuredError::new(
            "INVALID_PARAM",
            "Mask feather must be >= 0 and expand must be finite.",
            "Pass finite feather >= 0.0 and finite expand.",
        ));
    }
    if !opacity.is_finite() || !(0.0..=1.0).contains(&opacity) {
        return Err(StructuredError::new(
            "INVALID_PARAM",
            format!("Mask opacity {opacity} is outside [0.0, 1.0]."),
            "Pass opacity in 0.0..=1.0.",
        ));
    }
    Ok(())
}

fn validate_text_animator(anim: &TextAnimator) -> Result<(), StructuredError> {
    if !anim.range_start.is_finite()
        || !anim.range_end.is_finite()
        || !anim.range_offset.is_finite()
        || !anim.amplitude.is_finite()
        || !anim.frequency.is_finite()
        || !(0.0..=1.0).contains(&anim.range_start)
        || !(0.0..=1.0).contains(&anim.range_end)
        || anim.range_start > anim.range_end
        || anim.duration_frames == 0
    {
        return Err(StructuredError::new(
            "INVALID_PARAM",
            "Invalid text animator range or duration.",
            "Ensure 0.0 <= range_start <= range_end <= 1.0, finite values, and duration_frames >= 1.",
        ));
    }
    Ok(())
}

fn validate_text_clip_data(text: &TextClipData) -> Result<(), StructuredError> {
    if text.spans.is_empty() || text.spans.iter().all(|s| s.text.is_empty()) {
        return Err(StructuredError::new(
            "INVALID_TEXT",
            "Text clip must contain at least one non-empty span.",
            "Provide at least one TextSpan with non-empty text.",
        ));
    }
    if !text.font_size.is_finite()
        || text.font_size <= 0.0
        || !text.tracking.is_finite()
        || !text.leading.is_finite()
        || text.leading <= 0.0
        || text
            .color
            .iter()
            .any(|c| !c.is_finite() || !(0.0..=1.0).contains(c))
    {
        return Err(StructuredError::new(
            "INVALID_PARAM",
            "Text style contains invalid font_size, leading, tracking, or color.",
            "Ensure font_size > 0, leading > 0, and color channels are in [0, 1].",
        ));
    }
    if let Some(ref path) = text.text_on_path {
        if path.vertices.len() < 2 {
            return Err(StructuredError::new(
                "INVALID_PARAM",
                "TextOnPath requires at least 2 vertices.",
                "Provide 2 or more vertices for text_on_path.",
            ));
        }
        for v in &path.vertices {
            validate_single_vertex(v)?;
        }
    }
    if let Some(ref anim) = text.animator {
        validate_text_animator(anim)?;
    }
    Ok(())
}

fn validate_shape_geometry(geom: &ShapeGeometry) -> Result<(), StructuredError> {
    match geom {
        ShapeGeometry::Rect {
            x,
            y,
            width,
            height,
        } => {
            if !x.is_finite()
                || !y.is_finite()
                || !width.is_finite()
                || !height.is_finite()
                || *width <= 0.0
                || *height <= 0.0
            {
                return Err(StructuredError::new(
                    "INVALID_SHAPE",
                    "Rect requires finite coordinates and positive width/height.",
                    "Provide width > 0 and height > 0.",
                ));
            }
        }
        ShapeGeometry::RoundedRect {
            x,
            y,
            width,
            height,
            corner_radius,
        } => {
            if !x.is_finite()
                || !y.is_finite()
                || !width.is_finite()
                || !height.is_finite()
                || !corner_radius.is_finite()
                || *width <= 0.0
                || *height <= 0.0
                || *corner_radius < 0.0
            {
                return Err(StructuredError::new(
                    "INVALID_SHAPE",
                    "RoundedRect requires positive width/height and corner_radius >= 0.",
                    "Provide positive dimensions and non-negative corner_radius.",
                ));
            }
        }
        ShapeGeometry::Ellipse { cx, cy, rx, ry } => {
            if !cx.is_finite()
                || !cy.is_finite()
                || !rx.is_finite()
                || !ry.is_finite()
                || *rx <= 0.0
                || *ry <= 0.0
            {
                return Err(StructuredError::new(
                    "INVALID_SHAPE",
                    "Ellipse requires positive rx and ry.",
                    "Provide rx > 0 and ry > 0.",
                ));
            }
        }
        ShapeGeometry::Polygon {
            cx,
            cy,
            radius,
            sides,
            rotation_deg,
        } => {
            if !cx.is_finite()
                || !cy.is_finite()
                || !radius.is_finite()
                || !rotation_deg.is_finite()
                || *radius <= 0.0
                || *sides < 3
            {
                return Err(StructuredError::new(
                    "INVALID_SHAPE",
                    "Polygon requires sides >= 3 and radius > 0.",
                    "Provide sides >= 3 and positive radius.",
                ));
            }
        }
        ShapeGeometry::Star {
            cx,
            cy,
            outer_radius,
            inner_radius,
            points,
            rotation_deg,
        } => {
            if !cx.is_finite()
                || !cy.is_finite()
                || !outer_radius.is_finite()
                || !inner_radius.is_finite()
                || !rotation_deg.is_finite()
                || *outer_radius <= 0.0
                || *inner_radius <= 0.0
                || *points < 3
            {
                return Err(StructuredError::new(
                    "INVALID_SHAPE",
                    "Star requires points >= 3 and positive outer/inner radii.",
                    "Provide points >= 3 and positive radii.",
                ));
            }
        }
        ShapeGeometry::Path { vertices, .. } => {
            if vertices.len() < 2 {
                return Err(StructuredError::new(
                    "INVALID_SHAPE",
                    "Path shape requires at least 2 vertices.",
                    "Provide 2 or more vertices in ShapeGeometry::Path.",
                ));
            }
            for v in vertices {
                validate_single_vertex(v)?;
            }
        }
    }
    Ok(())
}

fn validate_shape_data(shape: &VectorShapeData) -> Result<(), StructuredError> {
    validate_shape_geometry(&shape.geometry)?;
    for layer in &shape.boolean_layers {
        validate_shape_geometry(&layer.geometry)?;
    }
    if let Some(ref st) = shape.stroke {
        if !st.width.is_finite() || st.width <= 0.0 || !st.dash_offset.is_finite() {
            return Err(StructuredError::new(
                "INVALID_SHAPE",
                "Stroke width must be positive and finite.",
                "Provide stroke.width > 0.",
            ));
        }
    }
    if let Some(ref tr) = shape.trim_path {
        if !tr.start.is_finite()
            || !tr.end.is_finite()
            || !tr.offset.is_finite()
            || !(0.0..=1.0).contains(&tr.start)
            || !(0.0..=1.0).contains(&tr.end)
        {
            return Err(StructuredError::new(
                "INVALID_SHAPE",
                "TrimPath start and end must be in [0.0, 1.0].",
                "Provide trim_path start/end in 0.0..=1.0.",
            ));
        }
    }
    Ok(())
}
