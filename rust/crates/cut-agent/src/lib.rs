#![forbid(unsafe_code)]

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use cut_ai::{
    build_delete_filler_words_command, compute_auto_reframe_commands, is_filler_word,
    lint_timeline_visuals, track_planar_box_sequence, track_point_sequence,
    transcribe_audio_buffer, transcript_to_caption_cues, ModelCache, PlanarTrackConfig,
    PointTrackConfig, TranscribeOptions, VisualLintConfig,
};
use cut_audio::analysis::{
    compute_spectrum, detect_beats, detect_silences, extract_waveform, measure_loudness,
};
use cut_audio::decode::AudioDecoder;
use cut_audio::dsp::apply_dsp_chain;
use cut_audio::mixer::{mix_timeline, FileAudioSource};
use cut_audio::{pcm_hash, AudioBuffer, INTERNAL_SAMPLE_RATE};
use cut_comp::{
    get_template, lint_source_determinism, list_template_summaries,
    render_composition_frame_headless, rgba_hash, CompiledComposition, CompositionRenderRequest,
    RuntimeConfig, VideoConfig,
};
use cut_core::{
    evaluate_param, ClipSelector, CoEditEventKind, Command, CommandBus, EditActor,
    SharedProjectSession, StructuredError, TrackKind, TranscriptWord,
};
use cut_fx::scopes::{
    compute_histogram, compute_rgb_parade, compute_vectorscope, compute_waveform, encode_scope_png,
};
use cut_media::{
    export_edl, export_fcpxml, export_otio, import_edl, import_fcpxml, import_otio,
    relink_missing_media, scale_rgba_bilinear, scan_missing_assets, timeline_to_import_commands,
    InterchangeFormat,
};
use cut_render::{
    encode_png, frame_hash, Compositor, FrameBuffer, ProceduralFrameSource, RenderConfig,
    RenderQuality,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord,
)]
#[serde(rename_all = "snake_case")]
pub enum ToolSet {
    ReadOnly,
    TimelineEdit,
    StructureEdit,
    MetadataEdit,
    HistoryAndBranches,
    All,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct PermissionPolicy {
    pub allowed_sets: BTreeSet<ToolSet>,
}

impl Default for PermissionPolicy {
    fn default() -> Self {
        Self::allow_all()
    }
}

impl PermissionPolicy {
    pub fn allow_all() -> Self {
        let mut allowed_sets = BTreeSet::new();
        allowed_sets.insert(ToolSet::All);
        Self { allowed_sets }
    }

    pub fn read_only() -> Self {
        let mut allowed_sets = BTreeSet::new();
        allowed_sets.insert(ToolSet::ReadOnly);
        Self { allowed_sets }
    }

    pub fn from_sets(sets: impl IntoIterator<Item = ToolSet>) -> Self {
        Self {
            allowed_sets: sets.into_iter().collect(),
        }
    }

    pub fn permits(&self, required: ToolSet) -> bool {
        self.allowed_sets.contains(&ToolSet::All) || self.allowed_sets.contains(&required)
    }

    pub fn check_tool_set(
        &self,
        tool_name: &str,
        required: ToolSet,
    ) -> Result<(), StructuredError> {
        if self.permits(required) {
            Ok(())
        } else {
            Err(StructuredError::new(
                "PERMISSION_DENIED",
                format!("Tool '{tool_name}' requires tool set '{required:?}', which is not enabled by the active permission policy."),
                format!("Grant ToolSet::{required:?} or ToolSet::All in PermissionPolicy before calling '{tool_name}'."),
            ))
        }
    }
}

pub fn tool_set_for_command_name(name: &str) -> Option<ToolSet> {
    match name {
        "register_asset"
        | "add_clip"
        | "split_clip"
        | "trim_clip"
        | "delete_clip"
        | "set_transition"
        | "roll_trim"
        | "slip_trim"
        | "slide_trim"
        | "ripple_trim"
        | "extend_edit"
        | "insert_edit"
        | "overwrite_edit"
        | "lift_range"
        | "extract_range"
        | "replace_edit"
        | "close_gap"
        | "copy_clips"
        | "paste_clips"
        | "paste_attributes"
        | "set_clip_params"
        | "set_keyframe"
        | "delete_keyframe"
        | "move_keyframe"
        | "scale_keyframes"
        | "copy_keyframes"
        | "paste_keyframes"
        | "set_keyframe_interpolation"
        | "set_time_remap"
        | "apply_effect"
        | "remove_effect"
        | "reorder_effects"
        | "update_effect_params"
        | "set_effect_mix"
        | "set_effect_enabled"
        | "save_effect_preset"
        | "apply_effect_preset"
        | "copy_effects"
        | "paste_effects"
        | "set_color_grade"
        | "set_clip_input_transform"
        | "set_sequence_output_transform"
        | "configure_transition"
        | "remove_transition"
        | "set_track_default_transition"
        | "add_mask"
        | "update_mask"
        | "delete_mask"
        | "reorder_masks"
        | "set_mask_keyframe"
        | "add_adjustment_clip"
        | "add_text"
        | "update_text_style"
        | "set_text_animator"
        | "add_shape"
        | "edit_shape_path"
        | "add_svg"
        | "set_clip_audio_params"
        | "set_track_audio_mix"
        | "add_audio_dsp"
        | "update_audio_dsp"
        | "remove_audio_dsp"
        | "add_sidechain_link"
        | "remove_sidechain_link"
        | "set_audio_crossfade"
        | "record_voiceover"
        | "export_audio"
        | "add_composition_clip"
        | "update_composition_props"
        | "create_composition"
        | "write_file"
        | "set_composition_props"
        | "embed_composition_on_timeline"
        | "move_clip"
        | "create_multicam_clip"
        | "switch_multicam_angle"
        | "set_caption_cues"
        | "set_clip_transcript"
        | "delete_transcript_words"
        | "set_motion_track"
        | "apply_track_to_clip" => Some(ToolSet::TimelineEdit),
        "add_track"
        | "delete_track"
        | "reorder_tracks"
        | "set_track_target"
        | "set_track_height"
        | "link_clips"
        | "unlink_clips"
        | "group_clips"
        | "ungroup_clips"
        | "create_subclip"
        | "add_subclip_to_timeline"
        | "create_nested_sequence"
        | "add_nested_sequence_clip"
        | "create_compound_clip"
        | "create_audio_bus"
        | "route_track_to_bus" => Some(ToolSet::StructureEdit),
        "set_clip_color_label"
        | "set_asset_metadata"
        | "set_asset_proxy"
        | "relink_asset"
        | "add_marker"
        | "update_marker"
        | "delete_marker" => Some(ToolSet::MetadataEdit),
        _ => None,
    }
}

pub fn tool_set_for_command(cmd: &Command) -> ToolSet {
    tool_set_for_command_name(cmd.name()).unwrap_or(ToolSet::TimelineEdit)
}

#[derive(Debug, Deserialize)]
pub struct RpcRequest {
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize)]
pub struct RpcResponse {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
}

const QUERY_TOOLS: &[&str] = &[
    "get_timeline",
    "get_clip",
    "select_clips",
    "list_assets",
    "get_scene_cuts",
    "resolve_timeline",
    "get_frame",
    "get_keyframes",
    "evaluate_param",
    "get_scopes",
    "get_waveform",
    "get_audio_levels",
    "detect_beats",
    "detect_silences",
    "get_spectrum",
    "lint_audio",
    "list_compositions",
    "get_composition_schema",
    "lint_composition",
    "render_still",
    "render",
    "export_interchange",
    "select_track_forward",
    "poll_coedit_events",
    "list_templates",
    "get_template",
    "get_transcript",
    "search_transcript",
    "get_thumbnails",
    "lint_timeline",
    "list_ai_models",
    "scan_missing_media",
    "plan_distributed_render",
];

const AUDIO_MACRO_TOOLS: &[&str] = &[
    "remove_silences",
    "cut_to_beat",
    "normalize_audio",
    "import_interchange",
    "instantiate_template",
    "auto_captions",
    "remove_filler_words",
    "auto_reframe",
    "track_motion",
    "relink_missing_media",
];

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ListCompositionsArgs {}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GetCompositionSchemaArgs {
    pub composition_id: String,
    #[serde(default)]
    pub export_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct LintCompositionArgs {
    pub composition_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RenderStillArgs {
    pub composition_id: String,
    #[serde(default)]
    pub frame: u64,
    #[serde(default)]
    pub export_id: Option<String>,
    #[serde(default)]
    pub props: Option<Value>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub output_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RenderCompositionArgs {
    pub composition_id: String,
    #[serde(default)]
    pub start_frame: u64,
    #[serde(default)]
    pub end_frame: Option<u64>,
    #[serde(default)]
    pub every_nth_frame: Option<u64>,
    #[serde(default)]
    pub export_id: Option<String>,
    #[serde(default)]
    pub props: Option<Value>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub output_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExportInterchangeArgs {
    /// Interchange format: "otio", "fcpxml", or "edl".
    pub format: String,
    #[serde(default)]
    pub output_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ImportInterchangeArgs {
    /// Interchange format: "otio", "fcpxml", or "edl".
    pub format: String,
    /// Raw OTIO JSON, FCPXML, or CMX3600 EDL document text.
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SelectTrackForwardArgs {
    #[serde(default)]
    pub track_id: Option<String>,
    pub from_frame: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PollCoeditEventsArgs {
    #[serde(default)]
    pub after_seq: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ListTemplatesArgs {
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GetTemplateArgs {
    pub template_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InstantiateTemplateArgs {
    pub template_id: String,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub props: Option<Value>,
    #[serde(default)]
    pub root_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GetTranscriptArgs {
    #[serde(default)]
    pub clip_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SearchTranscriptArgs {
    pub query: String,
    #[serde(default)]
    pub speaker: Option<String>,
    #[serde(default)]
    pub clip_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PlanDistributedRenderArgs {
    pub composition_id: String,
    #[serde(default)]
    pub export_id: Option<String>,
    /// Distributed worker adapter: "docker", "aws_lambda", "cloud_run", "vercel_sandbox", or "local".
    pub adapter: String,
    #[serde(default)]
    pub chunk_size: Option<usize>,
    #[serde(default)]
    pub max_parallel_chunks: Option<usize>,
    #[serde(default)]
    pub worker_memory_mb: Option<u32>,
    #[serde(default)]
    pub worker_vcpus: Option<f64>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub codec: Option<String>,
    #[serde(default)]
    pub props: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GetThumbnailsArgs {
    #[serde(default)]
    pub start_frame: u64,
    pub end_frame: u64,
    #[serde(default)]
    pub count: Option<usize>,
    #[serde(default)]
    pub max_width: Option<u32>,
    #[serde(default)]
    pub max_height: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct LintTimelineArgs {
    #[serde(default)]
    pub sample_frames: Option<Vec<u64>>,
    #[serde(default)]
    pub max_caption_chars_per_line: Option<usize>,
    #[serde(default)]
    pub title_safe_margin: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ListAiModelsArgs {
    #[serde(default)]
    pub cache_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ScanMissingMediaArgs {}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AutoCaptionsArgs {
    pub clip_id: String,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub hint_words: Option<Vec<String>>,
    #[serde(default)]
    pub max_speakers: Option<usize>,
    #[serde(default)]
    pub max_words_per_cue: Option<usize>,
    #[serde(default)]
    pub populate_captions: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RemoveFillerWordsArgs {
    pub clip_id: String,
    #[serde(default)]
    pub ripple: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AutoReframeArgs {
    pub clip_id: String,
    pub target_width: u32,
    pub target_height: u32,
    #[serde(default)]
    pub sample_step: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TrackMotionArgs {
    pub clip_id: String,
    pub track_id: String,
    #[serde(default)]
    pub label: Option<String>,
    pub init_x: f64,
    pub init_y: f64,
    #[serde(default)]
    pub sample_frames: Option<u64>,
    #[serde(default)]
    pub planar: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RelinkMissingMediaArgs {
    pub search_dirs: Vec<String>,
}

fn query_input_schema(name: &str) -> Value {
    match name {
        "list_compositions" => {
            serde_json::to_value(schemars::schema_for!(ListCompositionsArgs)).unwrap_or(Value::Null)
        }
        "get_composition_schema" => {
            serde_json::to_value(schemars::schema_for!(GetCompositionSchemaArgs))
                .unwrap_or(Value::Null)
        }
        "lint_composition" => {
            serde_json::to_value(schemars::schema_for!(LintCompositionArgs)).unwrap_or(Value::Null)
        }
        "render_still" => {
            serde_json::to_value(schemars::schema_for!(RenderStillArgs)).unwrap_or(Value::Null)
        }
        "render" => serde_json::to_value(schemars::schema_for!(RenderCompositionArgs))
            .unwrap_or(Value::Null),
        "export_interchange" => serde_json::to_value(schemars::schema_for!(ExportInterchangeArgs))
            .unwrap_or(Value::Null),
        "select_track_forward" => {
            serde_json::to_value(schemars::schema_for!(SelectTrackForwardArgs))
                .unwrap_or(Value::Null)
        }
        "poll_coedit_events" => {
            serde_json::to_value(schemars::schema_for!(PollCoeditEventsArgs)).unwrap_or(Value::Null)
        }
        "list_templates" => {
            serde_json::to_value(schemars::schema_for!(ListTemplatesArgs)).unwrap_or(Value::Null)
        }
        "get_template" => {
            serde_json::to_value(schemars::schema_for!(GetTemplateArgs)).unwrap_or(Value::Null)
        }
        "get_transcript" => {
            serde_json::to_value(schemars::schema_for!(GetTranscriptArgs)).unwrap_or(Value::Null)
        }
        "search_transcript" => {
            serde_json::to_value(schemars::schema_for!(SearchTranscriptArgs)).unwrap_or(Value::Null)
        }
        "get_thumbnails" => {
            serde_json::to_value(schemars::schema_for!(GetThumbnailsArgs)).unwrap_or(Value::Null)
        }
        "lint_timeline" => {
            serde_json::to_value(schemars::schema_for!(LintTimelineArgs)).unwrap_or(Value::Null)
        }
        "list_ai_models" => {
            serde_json::to_value(schemars::schema_for!(ListAiModelsArgs)).unwrap_or(Value::Null)
        }
        "scan_missing_media" => {
            serde_json::to_value(schemars::schema_for!(ScanMissingMediaArgs)).unwrap_or(Value::Null)
        }
        "plan_distributed_render" => {
            serde_json::to_value(schemars::schema_for!(PlanDistributedRenderArgs))
                .unwrap_or(Value::Null)
        }
        _ => Value::Null,
    }
}

fn macro_input_schema(name: &str) -> Value {
    match name {
        "import_interchange" => serde_json::to_value(schemars::schema_for!(ImportInterchangeArgs))
            .unwrap_or(Value::Null),
        "instantiate_template" => {
            serde_json::to_value(schemars::schema_for!(InstantiateTemplateArgs))
                .unwrap_or(Value::Null)
        }
        "auto_captions" => {
            serde_json::to_value(schemars::schema_for!(AutoCaptionsArgs)).unwrap_or(Value::Null)
        }
        "remove_filler_words" => serde_json::to_value(schemars::schema_for!(RemoveFillerWordsArgs))
            .unwrap_or(Value::Null),
        "auto_reframe" => {
            serde_json::to_value(schemars::schema_for!(AutoReframeArgs)).unwrap_or(Value::Null)
        }
        "track_motion" => {
            serde_json::to_value(schemars::schema_for!(TrackMotionArgs)).unwrap_or(Value::Null)
        }
        "relink_missing_media" => {
            serde_json::to_value(schemars::schema_for!(RelinkMissingMediaArgs))
                .unwrap_or(Value::Null)
        }
        _ => Value::Null,
    }
}

/// Parses a SMPTE timecode (`HH:MM:SS:FF`), fractional timecode (`HH:MM:SS.mmm` or `SS.mmm`),
/// or integer frame string into a frame index at `fps`.
pub fn parse_timecode_to_frame(timecode: &str, fps: u32) -> Result<u64, StructuredError> {
    let fps_u64 = u64::from(fps.max(1));
    let trimmed = timecode.trim();
    if trimmed.is_empty() {
        return Err(StructuredError::new(
            "INVALID_TIMECODE",
            "Timecode cannot be empty.",
            "Pass 'HH:MM:SS:FF' (e.g. '00:00:01:15'), 'HH:MM:SS.mmm', or a numeric 'frame' parameter.",
        ));
    }
    if let Ok(frame) = trimmed.parse::<u64>() {
        return Ok(frame);
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() == 4 {
        let h: u64 = parts[0].parse().map_err(|_| invalid_tc_err(trimmed))?;
        let m: u64 = parts[1].parse().map_err(|_| invalid_tc_err(trimmed))?;
        let s: u64 = parts[2].parse().map_err(|_| invalid_tc_err(trimmed))?;
        let f: u64 = parts[3].parse().map_err(|_| invalid_tc_err(trimmed))?;
        if m >= 60 || s >= 60 || f >= fps_u64 {
            return Err(StructuredError::new(
                "INVALID_TIMECODE",
                format!("Timecode '{trimmed}' has out-of-range component for {fps_u64} fps."),
                format!("Ensure MM < 60, SS < 60, and FF < {fps_u64}."),
            ));
        }
        return Ok(((h * 3600) + (m * 60) + s) * fps_u64 + f);
    }
    if parts.len() == 3 {
        let h: f64 = parts[0].parse().map_err(|_| invalid_tc_err(trimmed))?;
        let m: f64 = parts[1].parse().map_err(|_| invalid_tc_err(trimmed))?;
        let s: f64 = parts[2].parse().map_err(|_| invalid_tc_err(trimmed))?;
        if h < 0.0 || m < 0.0 || s < 0.0 || m >= 60.0 || s >= 60.0 {
            return Err(invalid_tc_err(trimmed));
        }
        let total_secs = h * 3600.0 + m * 60.0 + s;
        return Ok((total_secs * fps_u64 as f64).round() as u64);
    }
    if let Ok(secs) = trimmed.parse::<f64>() {
        if secs.is_finite() && secs >= 0.0 {
            return Ok((secs * fps_u64 as f64).round() as u64);
        }
    }
    Err(invalid_tc_err(trimmed))
}

fn invalid_tc_err(raw: &str) -> StructuredError {
    StructuredError::new(
        "INVALID_TIMECODE",
        format!("Could not parse timecode '{raw}'."),
        "Use 'HH:MM:SS:FF' (e.g. '00:00:02:10'), 'HH:MM:SS.mmm', seconds ('1.5'), or integer frame.",
    )
}

pub fn format_frame_as_timecode(frame: u64, fps: u32) -> String {
    let fps_u64 = u64::from(fps.max(1));
    let f = frame % fps_u64;
    let total_secs = frame / fps_u64;
    let s = total_secs % 60;
    let m = (total_secs / 60) % 60;
    let h = total_secs / 3600;
    format!("{h:02}:{m:02}:{s:02}:{f:02}")
}

const HISTORY_TOOLS: &[&str] = &[
    "undo",
    "redo",
    "checkpoint/create",
    "checkpoint/list",
    "checkpoint/restore",
    "checkpoint/diff",
    "branch/create",
    "branch/list",
    "branch/switch",
    "branch/diff",
];

fn extract_command_schemas() -> Map<String, Value> {
    let root = serde_json::to_value(CommandBus::command_json_schema()).unwrap_or(Value::Null);
    let mut map = Map::new();
    if let Some(variants) = root.get("oneOf").and_then(Value::as_array) {
        for variant in variants {
            if let Some(tag) = variant
                .get("properties")
                .and_then(|p| p.get("type"))
                .and_then(|t| t.get("enum"))
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(Value::as_str)
            {
                map.insert(tag.to_string(), variant.clone());
            }
        }
    }
    map
}

fn build_tools_manifest() -> Value {
    let schema_map = extract_command_schemas();
    let mut tools = Vec::with_capacity(
        Command::ALL_NAMES.len()
            + QUERY_TOOLS.len()
            + AUDIO_MACRO_TOOLS.len()
            + HISTORY_TOOLS.len(),
    );

    for &cmd_name in Command::ALL_NAMES {
        let tool_set = tool_set_for_command_name(cmd_name).unwrap_or(ToolSet::TimelineEdit);
        tools.push(json!({
            "name": cmd_name,
            "kind": "command",
            "tool_set": tool_set,
            "input_schema": schema_map.get(cmd_name).cloned().unwrap_or(Value::Null),
        }));
    }

    for &q in QUERY_TOOLS {
        let input_schema = query_input_schema(q);
        if input_schema.is_object() {
            tools.push(json!({
                "name": q,
                "kind": "query",
                "tool_set": ToolSet::ReadOnly,
                "input_schema": input_schema,
            }));
        } else {
            tools.push(json!({
                "name": q,
                "kind": "query",
                "tool_set": ToolSet::ReadOnly,
            }));
        }
    }

    for &m in AUDIO_MACRO_TOOLS {
        let input_schema = macro_input_schema(m);
        if input_schema.is_object() {
            tools.push(json!({
                "name": m,
                "kind": "macro",
                "tool_set": ToolSet::TimelineEdit,
                "input_schema": input_schema,
            }));
        } else {
            tools.push(json!({
                "name": m,
                "kind": "macro",
                "tool_set": ToolSet::TimelineEdit,
            }));
        }
    }

    for &h in HISTORY_TOOLS {
        let ts = if h.ends_with("/list") || h.ends_with("/diff") {
            ToolSet::ReadOnly
        } else {
            ToolSet::HistoryAndBranches
        };
        tools.push(json!({
            "name": h,
            "kind": "history",
            "tool_set": ts,
        }));
    }

    json!({
        "tools": tools,
        "commands": Command::ALL_NAMES,
        "queries": QUERY_TOOLS,
        "macros": AUDIO_MACRO_TOOLS,
        "history_tools": HISTORY_TOOLS,
        "schema": CommandBus::command_json_schema(),
    })
}

/// Decode real clip audio (applying clip source trim, DSP chain, and static gain) or mix the full timeline.
fn load_audio_for_rpc(
    timeline: &cut_core::Timeline,
    clip_id: Option<&str>,
) -> Result<AudioBuffer, StructuredError> {
    if let Some(cid) = clip_id {
        let clip = timeline.clips.iter().find(|c| c.id == cid).ok_or_else(|| {
            StructuredError::new(
                "CLIP_NOT_FOUND",
                format!("Clip '{cid}' does not exist."),
                "Pass a valid clip_id from get_timeline.",
            )
        })?;
        let asset = timeline
            .assets
            .iter()
            .find(|a| a.id == clip.asset_id)
            .ok_or_else(|| {
                StructuredError::new(
                    "ASSET_NOT_FOUND",
                    format!(
                        "Asset '{}' for clip '{cid}' is not registered.",
                        clip.asset_id
                    ),
                    "Register the audio file via register_asset before analyzing clip audio.",
                )
            })?;
        let full = AudioDecoder::decode_file_to_48k(Path::new(&asset.path)).map_err(|e| {
            StructuredError::new(
                "AUDIO_DECODE_FAILED",
                format!("Failed to decode audio file '{}': {e}", asset.path),
                "Ensure the registered asset path points to a readable WAV/MP3/FLAC/AAC/OGG/Opus file.",
            )
        })?;
        let fps = f64::from(timeline.fps.max(1));
        let sr = f64::from(INTERNAL_SAMPLE_RATE);
        let src_in = ((clip.source_in_frame as f64) * sr / fps).round() as usize;
        let len = ((clip.duration_frames as f64) * sr / fps).round().max(1.0) as usize;
        let mut buf = full.slice(src_in, len);
        apply_dsp_chain(&mut buf, &clip.audio.dsp_chain);
        if clip.audio.gain_db.abs() > 1e-6 {
            buf.apply_gain_db(clip.audio.gain_db);
        }
        Ok(buf)
    } else {
        let mut source = FileAudioSource::default();
        mix_timeline(timeline, &mut source).map_err(|e| {
            StructuredError::new(
                "AUDIO_MIX_FAILED",
                format!("Failed to mix timeline audio: {e}"),
                "Ensure every audio clip references a registered readable audio asset on disk.",
            )
        })
    }
}

fn ok_result(id: Value, value: Value) -> RpcResponse {
    RpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(value),
        error: None,
    }
}

fn app_error(id: Value, err: StructuredError) -> RpcResponse {
    RpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(json!({ "ok": false, "error": err })),
        error: None,
    }
}

fn invalid_params(id: Value, msg: impl Into<String>) -> RpcResponse {
    RpcResponse {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(json!({ "code": -32602, "message": msg.into() })),
    }
}

fn execute_single_command(
    bus: &mut CommandBus,
    policy: &PermissionPolicy,
    id: Value,
    cmd: Command,
    dry_run: bool,
    idempotency_key: Option<&str>,
) -> RpcResponse {
    if let Err(err) = policy.check_tool_set(cmd.name(), tool_set_for_command(&cmd)) {
        return app_error(id, err);
    }
    match bus.execute_with_diff(&cmd, dry_run, idempotency_key) {
        Ok(outcome) => ok_result(
            id,
            json!({
                "ok": true,
                "dry_run": dry_run,
                "idempotent_replay": outcome.idempotent_replay,
                "summary": outcome.summary,
                "diff": outcome.diff,
            }),
        ),
        Err(err) => app_error(id, err),
    }
}

pub fn handle_rpc(bus: &mut CommandBus, req: RpcRequest) -> RpcResponse {
    handle_rpc_with_policy(bus, &PermissionPolicy::allow_all(), req)
}

pub fn handle_rpc_with_policy(
    bus: &mut CommandBus,
    policy: &PermissionPolicy,
    req: RpcRequest,
) -> RpcResponse {
    let dry_run = req
        .params
        .get("dry_run")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let idempotency_key = req
        .params
        .get("idempotency_key")
        .and_then(Value::as_str)
        .map(ToString::to_string);

    match req.method.as_str() {
        "tools/list" => {
            if let Err(err) = policy.check_tool_set("tools/list", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            ok_result(req.id, build_tools_manifest())
        }
        "tools/call" => {
            let name = match req.params.get("name").and_then(Value::as_str) {
                Some(n) => n.to_string(),
                None => return invalid_params(req.id, "Missing required string parameter 'name'."),
            };
            let arguments = req
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            if tool_set_for_command_name(&name).is_some() {
                let mut obj = match arguments {
                    Value::Object(m) => m,
                    _ => return invalid_params(req.id, "'arguments' must be a JSON object."),
                };
                obj.insert("type".to_string(), Value::String(name));
                match serde_json::from_value::<Command>(Value::Object(obj)) {
                    Ok(cmd) => execute_single_command(
                        bus,
                        policy,
                        req.id,
                        cmd,
                        dry_run,
                        idempotency_key.as_deref(),
                    ),
                    Err(e) => invalid_params(req.id, e.to_string()),
                }
            } else {
                let mut forwarded = arguments;
                if let Value::Object(ref mut map) = forwarded {
                    if dry_run && !map.contains_key("dry_run") {
                        map.insert("dry_run".to_string(), Value::Bool(true));
                    }
                    if let Some(ref key) = idempotency_key {
                        if !map.contains_key("idempotency_key") {
                            map.insert("idempotency_key".to_string(), Value::String(key.clone()));
                        }
                    }
                }
                let nested = RpcRequest {
                    jsonrpc: "2.0".into(),
                    id: req.id,
                    method: name,
                    params: forwarded,
                };
                handle_rpc_with_policy(bus, policy, nested)
            }
        }
        "get_timeline" | "query/get_timeline" => {
            if let Err(err) = policy.check_tool_set("get_timeline", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            ok_result(req.id, json!(bus.timeline))
        }
        "get_clip" | "query/get_clip" => {
            if let Err(err) = policy.check_tool_set("get_clip", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let clip_id = req
                .params
                .get("clip_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            let clip = bus.timeline.clips.iter().find(|c| c.id == clip_id);
            ok_result(req.id, json!(clip))
        }
        "select_clips" | "query/select_clips" => {
            if let Err(err) = policy.check_tool_set("select_clips", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let selector_val = req
                .params
                .get("selector")
                .cloned()
                .unwrap_or_else(|| req.params.clone());
            match serde_json::from_value::<ClipSelector>(selector_val) {
                Ok(selector) => {
                    let clips = bus.timeline.select_clips(&selector);
                    ok_result(req.id, json!({ "ok": true, "clips": clips }))
                }
                Err(e) => invalid_params(req.id, e.to_string()),
            }
        }
        "list_assets" | "query/list_assets" => {
            if let Err(err) = policy.check_tool_set("list_assets", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            ok_result(req.id, json!(bus.timeline.assets))
        }
        "get_scene_cuts" | "query/get_scene_cuts" => {
            if let Err(err) = policy.check_tool_set("get_scene_cuts", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            ok_result(req.id, json!({ "cuts": bus.timeline.scene_cuts() }))
        }
        "resolve_timeline" | "query/resolve_timeline" => {
            if let Err(err) = policy.check_tool_set("resolve_timeline", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            match bus.timeline.resolve_flattened_clips() {
                Ok(segments) => ok_result(req.id, json!({ "ok": true, "segments": segments })),
                Err(err) => app_error(req.id, err),
            }
        }
        "get_frame" | "query/get_frame" => {
            if let Err(err) = policy.check_tool_set("get_frame", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let frame = if let Some(tc) = req.params.get("timecode").and_then(Value::as_str) {
                match parse_timecode_to_frame(tc, bus.timeline.fps) {
                    Ok(f) => f,
                    Err(err) => return app_error(req.id, err),
                }
            } else {
                req.params
                    .get("frame")
                    .and_then(Value::as_u64)
                    .unwrap_or_default()
            };

            let quality = match req.params.get("quality").and_then(Value::as_str) {
                Some("half") => RenderQuality::Half,
                Some("quarter") => RenderQuality::Quarter,
                Some("full") | None => RenderQuality::Full,
                Some(other) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "INVALID_QUALITY",
                            format!("Unknown render quality '{other}'."),
                            "Pass quality as 'full', 'half', or 'quarter'.",
                        ),
                    );
                }
            };

            let cfg = RenderConfig {
                quality,
                ..RenderConfig::default()
            };
            let mut compositor = match Compositor::new(cfg) {
                Ok(c) => c,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "RENDER_INIT_FAILED",
                            err.to_string(),
                            "Ensure a compatible GPU/Vulkan adapter is available for frame rendering.",
                        ),
                    );
                }
            };
            let mut source = ProceduralFrameSource;
            let rendered = match compositor.render_frame(&bus.timeline, frame, &mut source) {
                Ok(r) => r,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "RENDER_FAILED",
                            err.to_string(),
                            "Inspect timeline clips and parameters for valid render settings.",
                        ),
                    );
                }
            };
            let png_bytes = match encode_png(&rendered.frame) {
                Ok(b) => b,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "PNG_ENCODE_FAILED",
                            err.to_string(),
                            "Verify timeline width and height are non-zero.",
                        ),
                    );
                }
            };
            let hash = frame_hash(&rendered.frame);
            let timecode = format_frame_as_timecode(frame, bus.timeline.fps);
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "frame": frame,
                    "timecode": timecode,
                    "width": rendered.frame.width,
                    "height": rendered.frame.height,
                    "mime_type": "image/png",
                    "png_base64": BASE64_STANDARD.encode(&png_bytes),
                    "byte_len": png_bytes.len(),
                    "frame_hash": format!("0x{hash:016x}"),
                    "backend": format!("{:?}", rendered.backend_used),
                }),
            )
        }
        "get_keyframes" | "query/get_keyframes" => {
            if let Err(err) = policy.check_tool_set("get_keyframes", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let clip_id = req
                .params
                .get("clip_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            let Some(clip) = bus.timeline.clips.iter().find(|c| c.id == clip_id) else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "CLIP_NOT_FOUND",
                        format!("Clip '{clip_id}' does not exist."),
                        "Pass a valid clip_id from get_timeline.",
                    ),
                );
            };
            if let Some(param) = req.params.get("param").and_then(Value::as_str) {
                let track = clip.keyframes.get(param);
                ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "clip_id": clip.id,
                        "param": param,
                        "keyframes": track,
                        "time_remap": clip.time_remap,
                    }),
                )
            } else {
                ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "clip_id": clip.id,
                        "keyframes": clip.keyframes,
                        "time_remap": clip.time_remap,
                    }),
                )
            }
        }
        "evaluate_param" | "query/evaluate_param" => {
            if let Err(err) = policy.check_tool_set("evaluate_param", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let clip_id = req
                .params
                .get("clip_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            let param = req
                .params
                .get("param")
                .and_then(Value::as_str)
                .unwrap_or("");
            let frame = req
                .params
                .get("frame")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let Some(clip) = bus.timeline.clips.iter().find(|c| c.id == clip_id) else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "CLIP_NOT_FOUND",
                        format!("Clip '{clip_id}' does not exist."),
                        "Pass a valid clip_id from get_timeline.",
                    ),
                );
            };
            match evaluate_param(clip, param, frame) {
                Ok(value) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "clip_id": clip.id,
                        "param": param,
                        "frame": frame,
                        "value": value,
                    }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        "get_scopes" | "query/get_scopes" => {
            if let Err(err) = policy.check_tool_set("get_scopes", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let frame = if let Some(tc) = req.params.get("timecode").and_then(Value::as_str) {
                match parse_timecode_to_frame(tc, bus.timeline.fps) {
                    Ok(f) => f,
                    Err(err) => return app_error(req.id, err),
                }
            } else {
                req.params
                    .get("frame")
                    .and_then(Value::as_u64)
                    .unwrap_or_default()
            };
            let quality = match req.params.get("quality").and_then(Value::as_str) {
                Some("half") => RenderQuality::Half,
                Some("quarter") => RenderQuality::Quarter,
                Some("full") | None => RenderQuality::Full,
                Some(other) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "INVALID_QUALITY",
                            format!("Unknown render quality '{other}'."),
                            "Pass quality as 'full', 'half', or 'quarter'.",
                        ),
                    );
                }
            };
            let requested: Vec<String> = match req.params.get("scopes").and_then(Value::as_array) {
                Some(arr) => arr
                    .iter()
                    .filter_map(Value::as_str)
                    .map(ToString::to_string)
                    .collect(),
                None => vec![
                    "waveform".into(),
                    "vectorscope".into(),
                    "histogram".into(),
                    "rgb_parade".into(),
                ],
            };

            let cfg = RenderConfig {
                quality,
                ..RenderConfig::default()
            };
            let mut compositor = match Compositor::new(cfg) {
                Ok(c) => c,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "RENDER_INIT_FAILED",
                            err.to_string(),
                            "Ensure a compatible GPU/Vulkan adapter is available for scope rendering.",
                        ),
                    );
                }
            };
            let mut source = ProceduralFrameSource;
            let rendered = match compositor.render_frame(&bus.timeline, frame, &mut source) {
                Ok(r) => r,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "RENDER_FAILED",
                            err.to_string(),
                            "Inspect timeline clips and parameters for valid render settings.",
                        ),
                    );
                }
            };

            let fb = &rendered.frame;
            let mut scopes_out = Map::new();
            for name in &requested {
                match name.as_str() {
                    "waveform" => {
                        let (img, stats) = compute_waveform(&fb.rgba, fb.width, fb.height, 128, 64);
                        let png = match encode_scope_png(&img) {
                            Ok(b) => b,
                            Err(e) => {
                                return app_error(
                                    req.id,
                                    StructuredError::new(
                                        "SCOPE_ENCODE_FAILED",
                                        e,
                                        "Verify scope dimensions are non-zero.",
                                    ),
                                );
                            }
                        };
                        scopes_out.insert(
                            "waveform".into(),
                            json!({
                                "stats": stats,
                                "width": img.width,
                                "height": img.height,
                                "mime_type": "image/png",
                                "png_base64": BASE64_STANDARD.encode(&png),
                            }),
                        );
                    }
                    "vectorscope" => {
                        let (img, stats) = compute_vectorscope(&fb.rgba, fb.width, fb.height, 96);
                        let png = match encode_scope_png(&img) {
                            Ok(b) => b,
                            Err(e) => {
                                return app_error(
                                    req.id,
                                    StructuredError::new(
                                        "SCOPE_ENCODE_FAILED",
                                        e,
                                        "Verify scope dimensions are non-zero.",
                                    ),
                                );
                            }
                        };
                        scopes_out.insert(
                            "vectorscope".into(),
                            json!({
                                "stats": stats,
                                "width": img.width,
                                "height": img.height,
                                "mime_type": "image/png",
                                "png_base64": BASE64_STANDARD.encode(&png),
                            }),
                        );
                    }
                    "histogram" => {
                        let (img, data) = compute_histogram(&fb.rgba, 128, 64);
                        let png = match encode_scope_png(&img) {
                            Ok(b) => b,
                            Err(e) => {
                                return app_error(
                                    req.id,
                                    StructuredError::new(
                                        "SCOPE_ENCODE_FAILED",
                                        e,
                                        "Verify scope dimensions are non-zero.",
                                    ),
                                );
                            }
                        };
                        scopes_out.insert(
                            "histogram".into(),
                            json!({
                                "data": data,
                                "width": img.width,
                                "height": img.height,
                                "mime_type": "image/png",
                                "png_base64": BASE64_STANDARD.encode(&png),
                            }),
                        );
                    }
                    "rgb_parade" => {
                        let (img, stats) =
                            compute_rgb_parade(&fb.rgba, fb.width, fb.height, 144, 64);
                        let png = match encode_scope_png(&img) {
                            Ok(b) => b,
                            Err(e) => {
                                return app_error(
                                    req.id,
                                    StructuredError::new(
                                        "SCOPE_ENCODE_FAILED",
                                        e,
                                        "Verify scope dimensions are non-zero.",
                                    ),
                                );
                            }
                        };
                        scopes_out.insert(
                            "rgb_parade".into(),
                            json!({
                                "stats": stats,
                                "width": img.width,
                                "height": img.height,
                                "mime_type": "image/png",
                                "png_base64": BASE64_STANDARD.encode(&png),
                            }),
                        );
                    }
                    other => {
                        return app_error(
                            req.id,
                            StructuredError::new(
                                "INVALID_SCOPE",
                                format!("Unknown scope '{other}'."),
                                "Request one or more of 'waveform', 'vectorscope', 'histogram', 'rgb_parade'.",
                            ),
                        );
                    }
                }
            }

            let timecode = format_frame_as_timecode(frame, bus.timeline.fps);
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "frame": frame,
                    "timecode": timecode,
                    "source_width": fb.width,
                    "source_height": fb.height,
                    "scopes": scopes_out,
                }),
            )
        }
        "get_waveform" | "query/get_waveform" => {
            if let Err(err) = policy.check_tool_set("get_waveform", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let clip_id = req.params.get("clip_id").and_then(Value::as_str);
            let buckets = req
                .params
                .get("buckets")
                .and_then(Value::as_u64)
                .unwrap_or(128)
                .clamp(1, 8192) as usize;
            let buf = match load_audio_for_rpc(&bus.timeline, clip_id) {
                Ok(b) => b,
                Err(err) => return app_error(req.id, err),
            };
            let wf = extract_waveform(&buf, buckets);
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "clip_id": clip_id,
                    "waveform": wf,
                }),
            )
        }
        "get_audio_levels" | "query/get_audio_levels" => {
            if let Err(err) = policy.check_tool_set("get_audio_levels", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let clip_id = req.params.get("clip_id").and_then(Value::as_str);
            let buf = match load_audio_for_rpc(&bus.timeline, clip_id) {
                Ok(b) => b,
                Err(err) => return app_error(req.id, err),
            };
            let report = measure_loudness(&buf);
            let hash = format!("0x{:016x}", pcm_hash(&buf));
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "clip_id": clip_id,
                    "sample_rate": buf.sample_rate,
                    "channels": buf.num_channels(),
                    "duration_secs": buf.duration_secs(),
                    "pcm_hash": hash,
                    "levels": report,
                }),
            )
        }
        "detect_beats" | "query/detect_beats" => {
            if let Err(err) = policy.check_tool_set("detect_beats", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let clip_id = req.params.get("clip_id").and_then(Value::as_str);
            let buf = match load_audio_for_rpc(&bus.timeline, clip_id) {
                Ok(b) => b,
                Err(err) => return app_error(req.id, err),
            };
            let analysis = detect_beats(&buf, bus.timeline.fps);
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "clip_id": clip_id,
                    "bpm": analysis.bpm,
                    "beats_sec": analysis.beats_sec,
                    "beat_frames": analysis.beat_frames,
                }),
            )
        }
        "detect_silences" | "query/detect_silences" => {
            if let Err(err) = policy.check_tool_set("detect_silences", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let clip_id = req.params.get("clip_id").and_then(Value::as_str);
            let threshold_db = req
                .params
                .get("threshold_db")
                .and_then(Value::as_f64)
                .unwrap_or(-40.0);
            let min_duration_ms = req
                .params
                .get("min_duration_ms")
                .and_then(Value::as_f64)
                .unwrap_or(300.0);
            let buf = match load_audio_for_rpc(&bus.timeline, clip_id) {
                Ok(b) => b,
                Err(err) => return app_error(req.id, err),
            };
            let intervals = detect_silences(&buf, threshold_db, min_duration_ms, bus.timeline.fps);
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "clip_id": clip_id,
                    "threshold_db": threshold_db,
                    "min_duration_ms": min_duration_ms,
                    "intervals": intervals,
                }),
            )
        }
        "get_spectrum" | "query/get_spectrum" => {
            if let Err(err) = policy.check_tool_set("get_spectrum", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let clip_id = req.params.get("clip_id").and_then(Value::as_str);
            let fft_size = req
                .params
                .get("fft_size")
                .and_then(Value::as_u64)
                .unwrap_or(2048)
                .clamp(64, 16384) as usize;
            let buf = match load_audio_for_rpc(&bus.timeline, clip_id) {
                Ok(b) => b,
                Err(err) => return app_error(req.id, err),
            };
            let bins = compute_spectrum(&buf, fft_size);
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "clip_id": clip_id,
                    "fft_size": fft_size,
                    "bins": bins,
                }),
            )
        }
        "lint_audio" | "query/lint_audio" => {
            if let Err(err) = policy.check_tool_set("lint_audio", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let target_lufs = req
                .params
                .get("target_lufs")
                .and_then(Value::as_f64)
                .unwrap_or(-14.0);
            let max_true_peak_dbtp = req
                .params
                .get("max_true_peak_dbtp")
                .and_then(Value::as_f64)
                .unwrap_or(-1.0);
            let silence_threshold_db = req
                .params
                .get("silence_threshold_db")
                .and_then(Value::as_f64)
                .unwrap_or(-45.0);
            let min_silence_ms = req
                .params
                .get("min_silence_ms")
                .and_then(Value::as_f64)
                .unwrap_or(500.0);

            let buf = match load_audio_for_rpc(&bus.timeline, None) {
                Ok(b) => b,
                Err(err) => return app_error(req.id, err),
            };
            let levels = measure_loudness(&buf);
            let silences =
                detect_silences(&buf, silence_threshold_db, min_silence_ms, bus.timeline.fps);

            let mut diagnostics = Vec::new();
            if levels.true_peak_dbtp > max_true_peak_dbtp {
                diagnostics.push(json!({
                    "code": "AUDIO_CLIPPING",
                    "severity": "error",
                    "message": format!(
                        "Master true peak {:.2} dBTP exceeds ceiling {:.2} dBTP.",
                        levels.true_peak_dbtp, max_true_peak_dbtp
                    ),
                    "fix_hint": "Add a limiter DSP effect on master or reduce clip/track gain.",
                }));
            }
            if levels.integrated_lufs > -100.0 && (levels.integrated_lufs - target_lufs).abs() > 2.0
            {
                diagnostics.push(json!({
                    "code": "LOUDNESS_OUT_OF_RANGE",
                    "severity": "warning",
                    "message": format!(
                        "Integrated loudness {:.2} LUFS deviates from target {:.2} LUFS by more than 2.0 LU.",
                        levels.integrated_lufs, target_lufs
                    ),
                    "fix_hint": "Call normalize_audio with your target_lufs to align loudness.",
                }));
            }
            for iv in &silences {
                diagnostics.push(json!({
                    "code": "SILENCE_GAP",
                    "severity": "info",
                    "message": format!(
                        "Detected {:.0} ms silence gap ({:.2}s..{:.2}s).",
                        (iv.end_sec - iv.start_sec) * 1000.0,
                        iv.start_sec,
                        iv.end_sec
                    ),
                    "start_frame": iv.start_frame,
                    "end_frame": iv.end_frame,
                    "fix_hint": "Call remove_silences to ripple-remove dead air.",
                }));
            }

            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "passed": diagnostics.iter().all(|d| d["severity"] != json!("error")),
                    "levels": levels,
                    "silences": silences,
                    "diagnostics": diagnostics,
                }),
            )
        }
        "remove_silences" => {
            if let Err(err) = policy.check_tool_set("remove_silences", ToolSet::TimelineEdit) {
                return app_error(req.id, err);
            }
            let Some(clip_id) = req.params.get("clip_id").and_then(Value::as_str) else {
                return invalid_params(req.id, "Missing required string parameter 'clip_id'.");
            };
            let threshold_db = req
                .params
                .get("threshold_db")
                .and_then(Value::as_f64)
                .unwrap_or(-40.0);
            let min_duration_ms = req
                .params
                .get("min_duration_ms")
                .and_then(Value::as_f64)
                .unwrap_or(250.0);
            let ripple = req
                .params
                .get("ripple")
                .and_then(Value::as_bool)
                .unwrap_or(true);

            let Some(clip_snap) = bus.timeline.clips.iter().find(|c| c.id == clip_id).cloned()
            else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "CLIP_NOT_FOUND",
                        format!("Clip '{clip_id}' does not exist."),
                        "Pass a valid clip_id from get_timeline.",
                    ),
                );
            };
            let buf = match load_audio_for_rpc(&bus.timeline, Some(clip_id)) {
                Ok(b) => b,
                Err(err) => return app_error(req.id, err),
            };
            let intervals = detect_silences(&buf, threshold_db, min_duration_ms, bus.timeline.fps);

            // Build timeline-space silent frame ranges and remove back-to-front so earlier coordinates stay valid.
            let mut ranges: Vec<(u64, u64)> = intervals
                .iter()
                .filter_map(|iv| {
                    let s = clip_snap.start_frame.saturating_add(iv.start_frame);
                    let e = clip_snap
                        .start_frame
                        .saturating_add(iv.end_frame)
                        .min(clip_snap.end_frame());
                    if e > s {
                        Some((s, e))
                    } else {
                        None
                    }
                })
                .collect();
            ranges.sort_by_key(|a| std::cmp::Reverse(a.0));

            let cmds: Vec<Command> = ranges
                .iter()
                .map(|&(start_frame, end_frame)| {
                    if ripple {
                        Command::ExtractRange {
                            track_id: clip_snap.track_id.clone(),
                            start_frame,
                            end_frame,
                        }
                    } else {
                        Command::LiftRange {
                            track_id: clip_snap.track_id.clone(),
                            start_frame,
                            end_frame,
                        }
                    }
                })
                .collect();

            if cmds.is_empty() {
                return ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "clip_id": clip_id,
                        "intervals": intervals,
                        "commands_applied": 0,
                        "diff": { "changed": false },
                    }),
                );
            }

            match bus.execute_batch_with_diff(&cmds, dry_run, idempotency_key.as_deref()) {
                Ok(outcome) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "clip_id": clip_id,
                        "intervals": intervals,
                        "commands_applied": cmds.len(),
                        "dry_run": dry_run,
                        "diff": outcome.diff,
                    }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        "cut_to_beat" => {
            if let Err(err) = policy.check_tool_set("cut_to_beat", ToolSet::TimelineEdit) {
                return app_error(req.id, err);
            }
            let audio_clip_id = req.params.get("audio_clip_id").and_then(Value::as_str);
            let target_clip_id = req.params.get("target_clip_id").and_then(Value::as_str);
            let add_markers = req
                .params
                .get("add_markers")
                .and_then(Value::as_bool)
                .unwrap_or(true);

            let audio_offset = audio_clip_id
                .and_then(|cid| bus.timeline.clips.iter().find(|c| c.id == cid))
                .map_or(0, |c| c.start_frame);

            let buf = match load_audio_for_rpc(&bus.timeline, audio_clip_id) {
                Ok(b) => b,
                Err(err) => return app_error(req.id, err),
            };
            let analysis = detect_beats(&buf, bus.timeline.fps);
            let mut beat_frames: Vec<u64> = analysis
                .beat_frames
                .iter()
                .map(|&f| f.saturating_add(audio_offset))
                .collect();
            beat_frames.sort_unstable();
            beat_frames.dedup();

            let mut cmds = Vec::new();
            let mut markers_added = 0usize;
            if add_markers {
                for (idx, &bf) in beat_frames.iter().enumerate() {
                    cmds.push(Command::AddMarker {
                        start_frame: bf,
                        duration_frames: 1,
                        label: format!("Beat {}", idx + 1),
                        color: cut_core::ClipColorLabel::Blue,
                        notes: format!("Detected {:.1} BPM beat", analysis.bpm),
                    });
                    markers_added += 1;
                }
            }

            let mut splits_applied = 0usize;
            if let Some(tid) = target_clip_id {
                let Some(target) = bus.timeline.clips.iter().find(|c| c.id == tid) else {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "CLIP_NOT_FOUND",
                            format!("Target clip '{tid}' does not exist."),
                            "Pass a valid target_clip_id from get_timeline.",
                        ),
                    );
                };
                // Split right-to-left so every split stays strictly inside target_clip_id without guessing child IDs.
                let mut split_points: Vec<u64> = beat_frames
                    .iter()
                    .copied()
                    .filter(|&f| f > target.start_frame && f < target.end_frame())
                    .collect();
                split_points.sort_by(|a, b| b.cmp(a));
                for sp in split_points {
                    cmds.push(Command::SplitClip {
                        clip_id: tid.to_string(),
                        frame: sp,
                    });
                    splits_applied += 1;
                }
            }

            if cmds.is_empty() {
                return ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "bpm": analysis.bpm,
                        "beats_sec": analysis.beats_sec,
                        "beat_frames": beat_frames,
                        "markers_added": 0,
                        "splits_applied": 0,
                        "diff": { "changed": false },
                    }),
                );
            }

            match bus.execute_batch_with_diff(&cmds, dry_run, idempotency_key.as_deref()) {
                Ok(outcome) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "bpm": analysis.bpm,
                        "beats_sec": analysis.beats_sec,
                        "beat_frames": beat_frames,
                        "markers_added": markers_added,
                        "splits_applied": splits_applied,
                        "dry_run": dry_run,
                        "diff": outcome.diff,
                    }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        "normalize_audio" => {
            if let Err(err) = policy.check_tool_set("normalize_audio", ToolSet::TimelineEdit) {
                return app_error(req.id, err);
            }
            let clip_id = req.params.get("clip_id").and_then(Value::as_str);
            let target_lufs = req
                .params
                .get("target_lufs")
                .and_then(Value::as_f64)
                .unwrap_or(-14.0);
            if !target_lufs.is_finite() || !(-60.0..=-1.0).contains(&target_lufs) {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "INVALID_TARGET_LUFS",
                        format!("target_lufs {target_lufs} is out of valid range [-60, -1]."),
                        "Pass target_lufs between -60.0 and -1.0 (e.g. -14.0 or -23.0).",
                    ),
                );
            }

            let target_clips: Vec<cut_core::Clip> = if let Some(cid) = clip_id {
                match bus.timeline.clips.iter().find(|c| c.id == cid) {
                    Some(c) => vec![c.clone()],
                    None => {
                        return app_error(
                            req.id,
                            StructuredError::new(
                                "CLIP_NOT_FOUND",
                                format!("Clip '{cid}' does not exist."),
                                "Pass a valid clip_id from get_timeline.",
                            ),
                        );
                    }
                }
            } else {
                let audio_tracks: BTreeSet<&str> = bus
                    .timeline
                    .tracks
                    .iter()
                    .filter(|t| t.kind == TrackKind::Audio)
                    .map(|t| t.id.as_str())
                    .collect();
                bus.timeline
                    .clips
                    .iter()
                    .filter(|c| audio_tracks.contains(c.track_id.as_str()))
                    .cloned()
                    .collect()
            };

            let mut cmds = Vec::new();
            let mut adjustments = Vec::new();
            for clip in &target_clips {
                let buf = match load_audio_for_rpc(&bus.timeline, Some(&clip.id)) {
                    Ok(b) => b,
                    Err(err) => return app_error(req.id, err),
                };
                let before = measure_loudness(&buf);
                if before.integrated_lufs <= -100.0 {
                    continue;
                }
                let delta_db = (target_lufs - before.integrated_lufs).clamp(-48.0, 48.0);
                let new_gain_db = (clip.audio.gain_db + delta_db).clamp(-96.0, 24.0);
                cmds.push(Command::SetClipAudioParams {
                    clip_id: clip.id.clone(),
                    gain_db: Some(new_gain_db),
                    pan: None,
                    speed: None,
                    pitch_semitones: None,
                    pitch_preserve: None,
                });
                adjustments.push(json!({
                    "clip_id": clip.id,
                    "measured_before_lufs": before.integrated_lufs,
                    "delta_db": delta_db,
                    "new_gain_db": new_gain_db,
                }));
            }

            if cmds.is_empty() {
                return ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "target_lufs": target_lufs,
                        "clips_normalized": 0,
                        "adjustments": adjustments,
                        "diff": { "changed": false },
                    }),
                );
            }

            match bus.execute_batch_with_diff(&cmds, dry_run, idempotency_key.as_deref()) {
                Ok(outcome) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "target_lufs": target_lufs,
                        "clips_normalized": cmds.len(),
                        "adjustments": adjustments,
                        "dry_run": dry_run,
                        "diff": outcome.diff,
                    }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        "command/execute" => {
            let cmd: Result<Command, _> =
                serde_json::from_value(req.params.get("command").cloned().unwrap_or(Value::Null));
            match cmd {
                Ok(c) => execute_single_command(
                    bus,
                    policy,
                    req.id,
                    c,
                    dry_run,
                    idempotency_key.as_deref(),
                ),
                Err(e) => invalid_params(req.id, e.to_string()),
            }
        }
        "command/batch" => {
            let cmds: Result<Vec<Command>, _> =
                serde_json::from_value(req.params.get("commands").cloned().unwrap_or(Value::Null));
            match cmds {
                Ok(list) => {
                    for c in &list {
                        if let Err(err) = policy.check_tool_set(c.name(), tool_set_for_command(c)) {
                            return app_error(req.id, err);
                        }
                    }
                    match bus.execute_batch_with_diff(&list, dry_run, idempotency_key.as_deref()) {
                        Ok(outcome) => ok_result(
                            req.id,
                            json!({
                                "ok": true,
                                "dry_run": dry_run,
                                "idempotent_replay": outcome.idempotent_replay,
                                "applied": outcome.summaries,
                                "diff": outcome.diff,
                            }),
                        ),
                        Err(err) => app_error(req.id, err),
                    }
                }
                Err(e) => invalid_params(req.id, e.to_string()),
            }
        }
        "undo" => {
            if let Err(err) = policy.check_tool_set("undo", ToolSet::HistoryAndBranches) {
                return app_error(req.id, err);
            }
            match bus.undo() {
                Ok(diff) => ok_result(req.id, json!({ "ok": true, "diff": diff })),
                Err(err) => app_error(req.id, err),
            }
        }
        "redo" => {
            if let Err(err) = policy.check_tool_set("redo", ToolSet::HistoryAndBranches) {
                return app_error(req.id, err);
            }
            match bus.redo() {
                Ok(diff) => ok_result(req.id, json!({ "ok": true, "diff": diff })),
                Err(err) => app_error(req.id, err),
            }
        }
        "checkpoint/create" => {
            if let Err(err) =
                policy.check_tool_set("checkpoint/create", ToolSet::HistoryAndBranches)
            {
                return app_error(req.id, err);
            }
            let label = req
                .params
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("");
            match bus.create_checkpoint(label) {
                Ok(cp) => ok_result(req.id, json!({ "ok": true, "checkpoint": cp })),
                Err(err) => app_error(req.id, err),
            }
        }
        "checkpoint/list" => {
            if let Err(err) = policy.check_tool_set("checkpoint/list", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            ok_result(
                req.id,
                json!({ "ok": true, "checkpoints": bus.list_checkpoints() }),
            )
        }
        "checkpoint/restore" => {
            if let Err(err) =
                policy.check_tool_set("checkpoint/restore", ToolSet::HistoryAndBranches)
            {
                return app_error(req.id, err);
            }
            let cp_id = req
                .params
                .get("checkpoint_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            match bus.restore_checkpoint(cp_id) {
                Ok(diff) => ok_result(req.id, json!({ "ok": true, "diff": diff })),
                Err(err) => app_error(req.id, err),
            }
        }
        "checkpoint/diff" => {
            if let Err(err) = policy.check_tool_set("checkpoint/diff", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let cp_id = req
                .params
                .get("checkpoint_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            match bus.diff_checkpoint(cp_id) {
                Ok(diff) => ok_result(req.id, json!({ "ok": true, "diff": diff })),
                Err(err) => app_error(req.id, err),
            }
        }
        "branch/create" => {
            if let Err(err) = policy.check_tool_set("branch/create", ToolSet::HistoryAndBranches) {
                return app_error(req.id, err);
            }
            let name = req.params.get("name").and_then(Value::as_str).unwrap_or("");
            let from_cp = req.params.get("from_checkpoint").and_then(Value::as_str);
            match bus.create_branch(name, from_cp) {
                Ok(branch) => ok_result(req.id, json!({ "ok": true, "branch": branch })),
                Err(err) => app_error(req.id, err),
            }
        }
        "branch/list" => {
            if let Err(err) = policy.check_tool_set("branch/list", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            ok_result(
                req.id,
                json!({ "ok": true, "branches": bus.list_branches() }),
            )
        }
        "branch/switch" => {
            if let Err(err) = policy.check_tool_set("branch/switch", ToolSet::HistoryAndBranches) {
                return app_error(req.id, err);
            }
            let name = req.params.get("name").and_then(Value::as_str).unwrap_or("");
            match bus.switch_branch(name) {
                Ok(diff) => ok_result(
                    req.id,
                    json!({ "ok": true, "active_branch": bus.active_branch(), "diff": diff }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        "branch/diff" => {
            if let Err(err) = policy.check_tool_set("branch/diff", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let from = req.params.get("from").and_then(Value::as_str).unwrap_or("");
            let to = req.params.get("to").and_then(Value::as_str).unwrap_or("");
            match bus.diff_branches(from, to) {
                Ok(diff) => ok_result(req.id, json!({ "ok": true, "diff": diff })),
                Err(err) => app_error(req.id, err),
            }
        }
        "list_compositions" | "query/list_compositions" => {
            if let Err(err) = policy.check_tool_set("list_compositions", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let mut items = Vec::with_capacity(bus.timeline.compositions.len());
            for (id, proj) in &bus.timeline.compositions {
                let root = proj.root_dir.as_deref().map(Path::new);
                let discovered = CompiledComposition::from_virtual_files(
                    &proj.entry_path,
                    &proj.source_files,
                    root,
                    RuntimeConfig::default(),
                )
                .and_then(|compiled| {
                    let comps = compiled.list_compositions(&proj.props)?;
                    let ev = compiled.evaluate_frame(
                        proj.composition_id.as_deref(),
                        0,
                        &proj.props,
                        None,
                    )?;
                    Ok((comps, ev.config))
                });
                let (exports, config, compile_error) = match discovered {
                    Ok((comps, cfg)) => (json!(comps), json!(cfg), Value::Null),
                    Err(e) => (json!([]), Value::Null, json!(e.to_string())),
                };
                items.push(json!({
                    "id": id,
                    "entry_path": proj.entry_path,
                    "files": proj.source_files.keys().collect::<Vec<_>>(),
                    "composition_id": proj.composition_id,
                    "props": proj.props,
                    "config": config,
                    "exports": exports,
                    "compile_error": compile_error,
                }));
            }
            ok_result(req.id, json!({ "ok": true, "compositions": items }))
        }
        "get_composition_schema" | "query/get_composition_schema" => {
            if let Err(err) = policy.check_tool_set("get_composition_schema", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: GetCompositionSchemaArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let Some(proj) = bus.timeline.compositions.get(&args.composition_id) else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "COMPOSITION_NOT_FOUND",
                        format!("Composition '{}' does not exist.", args.composition_id),
                        "Call create_composition first or inspect list_compositions.",
                    ),
                );
            };
            let root = proj.root_dir.as_deref().map(Path::new);
            let compiled = match CompiledComposition::from_virtual_files(
                &proj.entry_path,
                &proj.source_files,
                root,
                RuntimeConfig::default(),
            ) {
                Ok(c) => c,
                Err(e) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "COMPOSITION_COMPILE_FAILED",
                            e.to_string(),
                            "Fix the TSX syntax or module import error via write_file.",
                        ),
                    );
                }
            };
            let export_id = args.export_id.as_deref().or(proj.composition_id.as_deref());
            let comps = match compiled.list_compositions(&proj.props) {
                Ok(c) => c,
                Err(e) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "COMPOSITION_EVAL_FAILED",
                            e.to_string(),
                            "Fix runtime errors or prop types using write_file / set_composition_props.",
                        ),
                    );
                }
            };
            let eval = match compiled.evaluate_frame(export_id, 0, &proj.props, None) {
                Ok(ev) => ev,
                Err(e) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "COMPOSITION_EVAL_FAILED",
                            e.to_string(),
                            "Fix runtime errors or prop types using write_file / set_composition_props.",
                        ),
                    );
                }
            };
            let selected = export_id
                .and_then(|eid| comps.iter().find(|c| c.id == eid))
                .or_else(|| comps.first());
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "composition_id": args.composition_id,
                    "config": eval.config,
                    "schema": selected.and_then(|c| c.schema.clone()).unwrap_or(Value::Null),
                    "default_props": selected.map(|c| c.default_props.clone()).unwrap_or_else(|| json!({})),
                    "compositions": comps,
                }),
            )
        }
        "lint_composition" | "query/lint_composition" => {
            if let Err(err) = policy.check_tool_set("lint_composition", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: LintCompositionArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let Some(proj) = bus.timeline.compositions.get(&args.composition_id) else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "COMPOSITION_NOT_FOUND",
                        format!("Composition '{}' does not exist.", args.composition_id),
                        "Call create_composition first or inspect list_compositions.",
                    ),
                );
            };
            let mut warnings = Vec::new();
            for (path, src) in &proj.source_files {
                warnings.extend(lint_source_determinism(path, src));
            }
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "composition_id": args.composition_id,
                    "passed": warnings.is_empty(),
                    "warnings": warnings,
                }),
            )
        }
        "render_still" | "query/render_still" => {
            if let Err(err) = policy.check_tool_set("render_still", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: RenderStillArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let Some(proj) = bus.timeline.compositions.get(&args.composition_id) else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "COMPOSITION_NOT_FOUND",
                        format!("Composition '{}' does not exist.", args.composition_id),
                        "Call create_composition first or inspect list_compositions.",
                    ),
                );
            };
            let props = args.props.as_ref().unwrap_or(&proj.props);
            let export_id = args.export_id.as_deref().or(proj.composition_id.as_deref());
            let cfg_override = match (args.width, args.height) {
                (Some(w), Some(h)) => Some(VideoConfig {
                    id: export_id.unwrap_or(&proj.id).to_string(),
                    width: w.max(2),
                    height: h.max(2),
                    fps: f64::from(bus.timeline.fps.max(1)),
                    duration_in_frames: args.frame.saturating_add(1).max(1),
                }),
                _ => None,
            };
            let req_comp = CompositionRenderRequest {
                entry_path: &proj.entry_path,
                virtual_files: &proj.source_files,
                root_dir: proj.root_dir.as_deref().map(Path::new),
                composition_id: export_id,
                frame: args.frame,
                input_props: props,
                config_override: cfg_override.as_ref(),
                runtime_config: RuntimeConfig::default(),
            };
            let rendered = match render_composition_frame_headless(&req_comp) {
                Ok(r) => r,
                Err(e) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "COMPOSITION_RENDER_FAILED",
                            e.to_string(),
                            "Inspect TSX source, schema validation, and props via lint_composition / get_composition_schema.",
                        ),
                    );
                }
            };
            let hash = rgba_hash(&rendered.image);
            let fb = FrameBuffer {
                width: rendered.image.width,
                height: rendered.image.height,
                rgba: rendered.image.rgba,
            };
            let png_bytes = match encode_png(&fb) {
                Ok(b) => b,
                Err(e) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "PNG_ENCODE_FAILED",
                            e.to_string(),
                            "Ensure composition width and height are non-zero.",
                        ),
                    );
                }
            };
            if let Some(ref out_path) = args.output_path {
                if let Err(e) = std::fs::write(out_path, &png_bytes) {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "IO_ERROR",
                            format!("Failed writing still PNG to '{out_path}': {e}"),
                            "Ensure the output_path parent directory exists and is writable.",
                        ),
                    );
                }
            }
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "composition_id": args.composition_id,
                    "frame": args.frame,
                    "width": fb.width,
                    "height": fb.height,
                    "mime_type": "image/png",
                    "png_base64": BASE64_STANDARD.encode(&png_bytes),
                    "byte_len": png_bytes.len(),
                    "frame_hash": format!("0x{hash:016x}"),
                    "output_path": args.output_path,
                }),
            )
        }
        "render" | "query/render" => {
            if let Err(err) = policy.check_tool_set("render", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: RenderCompositionArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let Some(proj) = bus.timeline.compositions.get(&args.composition_id) else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "COMPOSITION_NOT_FOUND",
                        format!("Composition '{}' does not exist.", args.composition_id),
                        "Call create_composition first or inspect list_compositions.",
                    ),
                );
            };
            let step = args.every_nth_frame.unwrap_or(1).max(1);
            let props = args.props.as_ref().unwrap_or(&proj.props);
            let export_id = args.export_id.as_deref().or(proj.composition_id.as_deref());
            let compiled = match CompiledComposition::from_virtual_files(
                &proj.entry_path,
                &proj.source_files,
                proj.root_dir.as_deref().map(Path::new),
                RuntimeConfig::default(),
            ) {
                Ok(c) => c,
                Err(e) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "COMPOSITION_COMPILE_FAILED",
                            e.to_string(),
                            "Fix compilation errors with write_file before rendering.",
                        ),
                    );
                }
            };
            let probe = match compiled.evaluate_frame(export_id, args.start_frame, props, None) {
                Ok(ev) => ev,
                Err(e) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "COMPOSITION_RENDER_FAILED",
                            e.to_string(),
                            "Inspect props and composition logic before rendering.",
                        ),
                    );
                }
            };
            let default_end = probe.config.duration_in_frames.saturating_sub(1);
            let end_frame = args.end_frame.unwrap_or(default_end);
            if end_frame < args.start_frame {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "INVALID_FRAME_RANGE",
                        format!(
                            "end_frame ({end_frame}) is less than start_frame ({}).",
                            args.start_frame
                        ),
                        "Pass end_frame >= start_frame.",
                    ),
                );
            }
            if let Some(ref dir) = args.output_dir {
                if let Err(e) = std::fs::create_dir_all(dir) {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "IO_ERROR",
                            format!("Failed creating output_dir '{dir}': {e}"),
                            "Provide a writable directory path for output_dir.",
                        ),
                    );
                }
            }
            let cfg_override = match (args.width, args.height) {
                (Some(w), Some(h)) => Some(VideoConfig {
                    width: w.max(2),
                    height: h.max(2),
                    ..probe.config.clone()
                }),
                _ => None,
            };

            let mut frame_hashes = Vec::new();
            let mut output_files = Vec::new();
            let mut audio_directives_count = 0usize;
            let mut f = args.start_frame;
            while f <= end_frame {
                let req_comp = CompositionRenderRequest {
                    entry_path: &proj.entry_path,
                    virtual_files: &proj.source_files,
                    root_dir: proj.root_dir.as_deref().map(Path::new),
                    composition_id: export_id,
                    frame: f,
                    input_props: props,
                    config_override: cfg_override.as_ref(),
                    runtime_config: RuntimeConfig::default(),
                };
                let rendered = match render_composition_frame_headless(&req_comp) {
                    Ok(r) => r,
                    Err(e) => {
                        return app_error(
                            req.id,
                            StructuredError::new(
                                "COMPOSITION_RENDER_FAILED",
                                format!("Frame {f} render failed: {e}"),
                                "Inspect the failing frame and composition props.",
                            ),
                        );
                    }
                };
                audio_directives_count += rendered.evaluation.audio_directives.len();
                let hash = rgba_hash(&rendered.image);
                frame_hashes.push(format!("0x{hash:016x}"));
                if let Some(ref dir) = args.output_dir {
                    let fb = FrameBuffer {
                        width: rendered.image.width,
                        height: rendered.image.height,
                        rgba: rendered.image.rgba,
                    };
                    if let Ok(png_bytes) = encode_png(&fb) {
                        let out_file = Path::new(dir).join(format!("frame_{f:06}.png"));
                        if let Err(e) = std::fs::write(&out_file, &png_bytes) {
                            return app_error(
                                req.id,
                                StructuredError::new(
                                    "IO_ERROR",
                                    format!("Failed writing '{}': {e}", out_file.display()),
                                    "Ensure output_dir is writable.",
                                ),
                            );
                        }
                        output_files.push(out_file.to_string_lossy().to_string());
                    }
                }
                f = f.saturating_add(step);
            }
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "composition_id": args.composition_id,
                    "frames_rendered": frame_hashes.len(),
                    "frame_hashes": frame_hashes,
                    "audio_directives_count": audio_directives_count,
                    "output_files": output_files,
                }),
            )
        }
        "export_interchange" | "query/export_interchange" => {
            if let Err(err) = policy.check_tool_set("export_interchange", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: ExportInterchangeArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let fmt = match InterchangeFormat::parse(&args.format) {
                Ok(f) => f,
                Err(e) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "UNSUPPORTED_INTERCHANGE_FORMAT",
                            e.to_string(),
                            "Pass format as 'otio', 'fcpxml', or 'edl'.",
                        ),
                    );
                }
            };
            let exported = match fmt {
                InterchangeFormat::Otio => export_otio(&bus.timeline),
                InterchangeFormat::Fcpxml => export_fcpxml(&bus.timeline),
                InterchangeFormat::Edl => export_edl(&bus.timeline),
            };
            let content = match exported {
                Ok(c) => c,
                Err(e) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "INTERCHANGE_EXPORT_FAILED",
                            e.to_string(),
                            "Ensure timeline tracks and clips are valid before exporting.",
                        ),
                    );
                }
            };
            if let Some(ref out_path) = args.output_path {
                if let Err(e) = std::fs::write(out_path, &content) {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "IO_ERROR",
                            format!("Failed writing interchange file '{out_path}': {e}"),
                            "Ensure the output_path parent directory exists and is writable.",
                        ),
                    );
                }
            }
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "format": args.format,
                    "byte_len": content.len(),
                    "output_path": args.output_path,
                    "content": content,
                }),
            )
        }
        "import_interchange" => {
            if let Err(err) = policy.check_tool_set("import_interchange", ToolSet::TimelineEdit) {
                return app_error(req.id, err);
            }
            let args: ImportInterchangeArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let fmt = match InterchangeFormat::parse(&args.format) {
                Ok(f) => f,
                Err(e) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "UNSUPPORTED_INTERCHANGE_FORMAT",
                            e.to_string(),
                            "Pass format as 'otio', 'fcpxml', or 'edl'.",
                        ),
                    );
                }
            };
            let parsed = match fmt {
                InterchangeFormat::Otio => import_otio(&args.content),
                InterchangeFormat::Fcpxml => import_fcpxml(&args.content),
                InterchangeFormat::Edl => import_edl(
                    &args.content,
                    bus.timeline.fps,
                    bus.timeline.width,
                    bus.timeline.height,
                ),
            };
            let imported = match parsed {
                Ok(tl) => tl,
                Err(e) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "INTERCHANGE_PARSE_FAILED",
                            e.to_string(),
                            "Provide a valid OTIO JSON, FCPXML v1.x, or CMX3600 EDL document.",
                        ),
                    );
                }
            };
            let existing_tracks: Vec<String> =
                bus.timeline.tracks.iter().map(|t| t.id.clone()).collect();
            let cmds = timeline_to_import_commands(&imported, &existing_tracks);
            if cmds.is_empty() {
                return ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "format": args.format,
                        "commands_applied": 0,
                        "clips_imported": 0,
                        "dry_run": dry_run,
                        "diff": { "changed": false },
                    }),
                );
            }
            match bus.execute_batch_with_diff(&cmds, dry_run, idempotency_key.as_deref()) {
                Ok(outcome) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "format": args.format,
                        "commands_applied": cmds.len(),
                        "clips_imported": imported.clips.len(),
                        "markers_imported": imported.markers.len(),
                        "dry_run": dry_run,
                        "diff": outcome.diff,
                    }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        "select_track_forward" | "query/select_track_forward" => {
            if let Err(err) = policy.check_tool_set("select_track_forward", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: SelectTrackForwardArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            if let Some(ref tid) = args.track_id {
                if !bus.timeline.tracks.iter().any(|t| t.id == *tid) {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "TRACK_NOT_FOUND",
                            format!("Track '{tid}' does not exist."),
                            "Pass a valid track_id or omit track_id to select across all unlocked tracks.",
                        ),
                    );
                }
            }
            let clip_ids = bus
                .timeline
                .select_track_forward(args.track_id.as_deref(), args.from_frame);
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "track_id": args.track_id,
                    "from_frame": args.from_frame,
                    "clip_ids": clip_ids,
                }),
            )
        }
        "poll_coedit_events" | "query/poll_coedit_events" => {
            if let Err(err) = policy.check_tool_set("poll_coedit_events", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: PollCoeditEventsArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "after_seq": args.after_seq,
                    "latest_seq": 0,
                    "events": [],
                }),
            )
        }
        "list_templates" | "query/list_templates" => {
            if let Err(err) = policy.check_tool_set("list_templates", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: ListTemplatesArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let mut templates = list_template_summaries();
            if let Some(ref cat) = args.category {
                let needle = cat.trim().to_ascii_lowercase();
                templates.retain(|t| t.category.to_ascii_lowercase() == needle);
            }
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "count": templates.len(),
                    "templates": templates,
                }),
            )
        }
        "get_template" | "query/get_template" => {
            if let Err(err) = policy.check_tool_set("get_template", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: GetTemplateArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let Some(tpl) = get_template(&args.template_id) else {
                let valid: Vec<String> = list_template_summaries()
                    .into_iter()
                    .map(|t| t.id)
                    .collect();
                return app_error(
                    req.id,
                    StructuredError::new(
                        "TEMPLATE_NOT_FOUND",
                        format!("Template '{}' does not exist.", args.template_id),
                        format!("Call list_templates or pass one of: {}.", valid.join(", ")),
                    ),
                );
            };
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "template": tpl,
                }),
            )
        }
        "instantiate_template" => {
            if let Err(err) = policy.check_tool_set("instantiate_template", ToolSet::TimelineEdit) {
                return app_error(req.id, err);
            }
            let args: InstantiateTemplateArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let Some(tpl) = get_template(&args.template_id) else {
                let valid: Vec<String> = list_template_summaries()
                    .into_iter()
                    .map(|t| t.id)
                    .collect();
                return app_error(
                    req.id,
                    StructuredError::new(
                        "TEMPLATE_NOT_FOUND",
                        format!("Template '{}' does not exist.", args.template_id),
                        format!("Call list_templates or pass one of: {}.", valid.join(", ")),
                    ),
                );
            };
            let comp_id = args
                .id
                .unwrap_or_else(|| format!("tpl_{}", tpl.id.replace('-', "_")));
            let merged_props = args.props.unwrap_or_else(|| tpl.default_props.clone());
            let cmd = Command::CreateComposition {
                id: comp_id.clone(),
                entry_path: tpl.entry_path.clone(),
                composition_id: Some(tpl.composition_id.clone()),
                source_files: tpl.source_files.clone(),
                props: merged_props,
                root_dir: args.root_dir,
            };
            match bus.execute_with_diff(&cmd, dry_run, idempotency_key.as_deref()) {
                Ok(outcome) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "composition_id": comp_id,
                        "template_id": tpl.id,
                        "export_id": tpl.composition_id,
                        "summary": outcome.summary,
                        "dry_run": dry_run,
                        "diff": outcome.diff,
                    }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        "get_transcript" | "query/get_transcript" => {
            if let Err(err) = policy.check_tool_set("get_transcript", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: GetTranscriptArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            if let Some(ref cid) = args.clip_id {
                let Some(tr) = bus.timeline.transcripts.get(cid) else {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "TRANSCRIPT_NOT_FOUND",
                            format!("Clip '{cid}' does not have a transcript."),
                            "Run set_clip_transcript or auto_captions on this clip first.",
                        ),
                    );
                };
                ok_result(req.id, json!({ "ok": true, "transcript": tr }))
            } else {
                ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "count": bus.timeline.transcripts.len(),
                        "transcripts": bus.timeline.transcripts,
                    }),
                )
            }
        }
        "search_transcript" | "query/search_transcript" => {
            if let Err(err) = policy.check_tool_set("search_transcript", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: SearchTranscriptArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let needle = args.query.trim().to_ascii_lowercase();
            if needle.is_empty() {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "INVALID_PARAM",
                        "Search query cannot be empty.",
                        "Pass a non-empty substring in 'query'.",
                    ),
                );
            }
            let speaker_filter = args.speaker.as_deref().map(str::to_ascii_lowercase);
            let mut hits = Vec::new();
            for (cid, tr) in &bus.timeline.transcripts {
                if let Some(ref target_cid) = args.clip_id {
                    if cid != target_cid {
                        continue;
                    }
                }
                let clip_start = bus
                    .timeline
                    .clips
                    .iter()
                    .find(|c| c.id == *cid)
                    .map_or(0, |c| c.start_frame);
                for w in &tr.words {
                    if let Some(ref spk_f) = speaker_filter {
                        let matches_spk = w
                            .speaker
                            .as_deref()
                            .is_some_and(|s| s.to_ascii_lowercase().contains(spk_f));
                        if !matches_spk {
                            continue;
                        }
                    }
                    if w.text.to_ascii_lowercase().contains(&needle) {
                        hits.push(json!({
                            "clip_id": cid,
                            "word": w,
                            "timeline_start_frame": clip_start.saturating_add(w.start_frame),
                            "timeline_end_frame": clip_start.saturating_add(w.end_frame),
                        }));
                    }
                }
            }
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "query": args.query,
                    "count": hits.len(),
                    "matches": hits,
                }),
            )
        }
        "get_thumbnails" | "query/get_thumbnails" => {
            if let Err(err) = policy.check_tool_set("get_thumbnails", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: GetThumbnailsArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            if args.end_frame < args.start_frame {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "INVALID_RANGE",
                        format!(
                            "end_frame ({}) must be >= start_frame ({}).",
                            args.end_frame, args.start_frame
                        ),
                        "Pass end_frame >= start_frame.",
                    ),
                );
            }
            let count = args.count.unwrap_or(6).clamp(1, 32);
            let max_w = args.max_width.unwrap_or(160).clamp(16, 640);
            let max_h = args.max_height.unwrap_or(90).clamp(16, 360);
            let cfg = RenderConfig {
                quality: RenderQuality::Quarter,
                ..RenderConfig::default()
            };
            let mut compositor = match Compositor::new(cfg) {
                Ok(c) => c,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "RENDER_INIT_FAILED",
                            err.to_string(),
                            "Ensure a compatible GPU adapter or test oracle is enabled.",
                        ),
                    );
                }
            };
            let mut source = ProceduralFrameSource;
            let span = args.end_frame - args.start_frame;
            let mut thumbs = Vec::with_capacity(count);
            for i in 0..count {
                let frame = if count == 1 || span == 0 {
                    args.start_frame
                } else {
                    args.start_frame
                        + ((span as f64) * (i as f64) / ((count - 1) as f64)).round() as u64
                };
                let rendered = match compositor.render_frame(&bus.timeline, frame, &mut source) {
                    Ok(r) => r,
                    Err(err) => {
                        return app_error(
                            req.id,
                            StructuredError::new(
                                "RENDER_FAILED",
                                err.to_string(),
                                "Verify timeline clip parameters before requesting thumbnails.",
                            ),
                        );
                    }
                };
                let fb = rendered.frame;
                let (tw, th) = if fb.width > max_w || fb.height > max_h {
                    let sx = f64::from(max_w) / f64::from(fb.width.max(1));
                    let sy = f64::from(max_h) / f64::from(fb.height.max(1));
                    let s = sx.min(sy);
                    (
                        ((f64::from(fb.width) * s).round() as u32).max(2),
                        ((f64::from(fb.height) * s).round() as u32).max(2),
                    )
                } else {
                    (fb.width, fb.height)
                };
                let scaled_rgba = if (tw, th) == (fb.width, fb.height) {
                    fb.rgba
                } else {
                    scale_rgba_bilinear(fb.width, fb.height, &fb.rgba, tw, th)
                };
                let thumb_fb = FrameBuffer {
                    width: tw,
                    height: th,
                    rgba: scaled_rgba,
                };
                let hash = frame_hash(&thumb_fb);
                let png = match encode_png(&thumb_fb) {
                    Ok(p) => p,
                    Err(err) => {
                        return app_error(
                            req.id,
                            StructuredError::new(
                                "PNG_ENCODE_FAILED",
                                err.to_string(),
                                "Check thumbnail dimensions are non-zero.",
                            ),
                        );
                    }
                };
                thumbs.push(json!({
                    "frame": frame,
                    "timecode": format_frame_as_timecode(frame, bus.timeline.fps),
                    "width": tw,
                    "height": th,
                    "hash": hash,
                    "mime_type": "image/png",
                    "png_base64": BASE64_STANDARD.encode(&png),
                }));
            }
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "count": thumbs.len(),
                    "thumbnails": thumbs,
                }),
            )
        }
        "lint_timeline" | "query/lint_timeline" => {
            if let Err(err) = policy.check_tool_set("lint_timeline", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: LintTimelineArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let mut cfg = VisualLintConfig::default();
            if let Some(mc) = args.max_caption_chars_per_line {
                cfg.max_caption_chars_per_line = mc.max(1);
            }
            if let Some(m) = args.title_safe_margin {
                cfg.title_safe_margin = m.clamp(0.0, 0.45);
            }
            let frames_to_check = args.sample_frames.unwrap_or_else(|| {
                let mut f = vec![0u64];
                for cut in bus.timeline.scene_cuts() {
                    if cut > 0 {
                        f.push(cut - 1);
                    }
                    f.push(cut);
                }
                f.sort_unstable();
                f.dedup();
                f.truncate(16);
                f
            });
            let mut rendered_samples: Vec<(u64, FrameBuffer)> = Vec::new();
            let render_cfg = RenderConfig {
                quality: RenderQuality::Quarter,
                ..RenderConfig::default()
            };
            if let Ok(mut compositor) = Compositor::new(render_cfg) {
                let mut source = ProceduralFrameSource;
                for frame in frames_to_check {
                    if let Ok(out) = compositor.render_frame(&bus.timeline, frame, &mut source) {
                        rendered_samples.push((frame, out.frame));
                    }
                }
            }
            let report = lint_timeline_visuals(&bus.timeline, &rendered_samples, &cfg);
            ok_result(req.id, json!({ "ok": true, "report": report }))
        }
        "list_ai_models" | "query/list_ai_models" => {
            if let Err(err) = policy.check_tool_set("list_ai_models", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: ListAiModelsArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let dir = args.cache_dir.unwrap_or_else(|| ".cut/models".to_string());
            let cache = ModelCache::new(dir);
            match cache.list_models() {
                Ok(models) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "count": models.len(),
                        "models": models,
                    }),
                ),
                Err(err) => app_error(
                    req.id,
                    StructuredError::new(
                        "MODEL_CACHE_ERROR",
                        err.to_string(),
                        "Pass a readable cache_dir path.",
                    ),
                ),
            }
        }
        "scan_missing_media" | "query/scan_missing_media" => {
            if let Err(err) = policy.check_tool_set("scan_missing_media", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let _args: ScanMissingMediaArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let missing = scan_missing_assets(&bus.timeline);
            ok_result(
                req.id,
                json!({
                    "ok": true,
                    "missing_count": missing.len(),
                    "missing_assets": missing,
                }),
            )
        }
        "plan_distributed_render" | "query/plan_distributed_render" => {
            if let Err(err) = policy.check_tool_set("plan_distributed_render", ToolSet::ReadOnly) {
                return app_error(req.id, err);
            }
            let args: PlanDistributedRenderArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let Some(proj) = bus.timeline.compositions.get(&args.composition_id) else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "COMPOSITION_NOT_FOUND",
                        format!("Composition '{}' does not exist.", args.composition_id),
                        "Call create_composition first or inspect list_compositions.",
                    ),
                );
            };
            let adapter = match cut_sdk::DistributedAdapterKind::parse(&args.adapter) {
                Ok(a) => a,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "INVALID_ADAPTER",
                            err.to_string(),
                            "Pass adapter as one of: docker, aws_lambda, cloud_run, vercel_sandbox, local.",
                        ),
                    );
                }
            };
            let codec = match args.codec.as_deref() {
                Some(raw) => match cut_media::VideoExportCodec::parse(raw) {
                    Ok(c) => c,
                    Err(err) => {
                        return app_error(
                            req.id,
                            StructuredError::new(
                                "INVALID_CODEC",
                                err.to_string(),
                                "Pass a supported codec such as h264, vp9, prores422, or apng.",
                            ),
                        );
                    }
                },
                None => cut_media::VideoExportCodec::H264,
            };
            let mut bundle_opts = cut_sdk::BundleOptions::from_virtual_files(
                proj.entry_path.clone(),
                proj.source_files.clone(),
            );
            bundle_opts.root_dir = proj.root_dir.as_deref().map(PathBuf::from);
            let bundled = match cut_sdk::bundle(&bundle_opts) {
                Ok(b) => b,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "COMPOSITION_COMPILE_FAILED",
                            err.to_string(),
                            "Fix TSX syntax or imports via write_file.",
                        ),
                    );
                }
            };
            let props = args.props.as_ref().unwrap_or(&proj.props);
            let export_id = args.export_id.as_deref().or(proj.composition_id.as_deref());
            let selected = match cut_sdk::select_composition(&bundled, export_id, props) {
                Ok(s) => s,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "COMPOSITION_NOT_FOUND",
                            err.to_string(),
                            "Inspect list_compositions and pass a valid export_id.",
                        ),
                    );
                }
            };
            let encode = cut_media::StreamEncodeConfig::new(
                selected.width,
                selected.height,
                selected.fps.round().max(1.0) as u32,
                selected.duration_in_frames.max(1),
                codec,
            );
            let mut dist_cfg = cut_sdk::DistributedRenderConfig {
                adapter,
                ..cut_sdk::DistributedRenderConfig::default()
            };
            if let Some(cs) = args.chunk_size {
                dist_cfg.chunk_size = cs.max(1);
            }
            if let Some(par) = args.max_parallel_chunks {
                dist_cfg.max_parallel_chunks = par.max(1);
            }
            if let Some(mem) = args.worker_memory_mb {
                dist_cfg.worker_memory_mb = mem.max(128);
            }
            if let Some(vcpus) = args.worker_vcpus {
                dist_cfg.worker_vcpus = vcpus;
            }
            if let Some(region) = args.region {
                dist_cfg.region = region;
            }
            if let Some(target) = args.target {
                dist_cfg.target = target;
            }
            match cut_sdk::plan_distributed_render(&bundled, &selected, &encode, &dist_cfg) {
                Ok(plan) => ok_result(req.id, json!({ "ok": true, "plan": plan })),
                Err(err) => app_error(
                    req.id,
                    StructuredError::new(
                        "DISTRIBUTED_PLAN_FAILED",
                        err.to_string(),
                        "Check composition duration and distributed chunk parameters.",
                    ),
                ),
            }
        }
        "auto_captions" => {
            if let Err(err) = policy.check_tool_set("auto_captions", ToolSet::TimelineEdit) {
                return app_error(req.id, err);
            }
            let args: AutoCaptionsArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let Some(clip) = bus
                .timeline
                .clips
                .iter()
                .find(|c| c.id == args.clip_id)
                .cloned()
            else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "CLIP_NOT_FOUND",
                        format!("Clip '{}' does not exist.", args.clip_id),
                        "Call get_timeline to list valid clip IDs.",
                    ),
                );
            };
            let lang = args.language.unwrap_or_else(|| "en".to_string());
            let max_words_per_cue = args.max_words_per_cue.unwrap_or(6).max(1);
            let max_speakers = args.max_speakers.unwrap_or(2).clamp(1, 4);

            let (words, cues) = match load_audio_for_rpc(&bus.timeline, Some(&args.clip_id)) {
                Ok(buf) => {
                    let opts = TranscribeOptions {
                        language: lang.clone(),
                        max_speakers,
                        hint_words: args.hint_words,
                        max_words_per_cue,
                        ..TranscribeOptions::default()
                    };
                    let res = transcribe_audio_buffer(&buf, bus.timeline.fps, &opts);
                    (res.words, res.caption_cues)
                }
                Err(audio_err) => {
                    if let Some(hints) = args.hint_words {
                        if hints.is_empty() {
                            return app_error(req.id, audio_err);
                        }
                        let dur = clip.duration_frames.max(hints.len() as u64);
                        let step = (dur / hints.len() as u64).max(1);
                        let mut aligned = Vec::with_capacity(hints.len());
                        for (i, text) in hints.into_iter().enumerate() {
                            let sf = (i as u64) * step;
                            let ef = if i + 1 == aligned.capacity() {
                                dur.max(sf + 1)
                            } else {
                                (sf + step).max(sf + 1)
                            };
                            let filler = is_filler_word(&text);
                            aligned.push(TranscriptWord {
                                id: format!("w_{}", i + 1),
                                text,
                                start_frame: sf,
                                end_frame: ef,
                                confidence: 0.95,
                                speaker: Some("Speaker 1".to_string()),
                                is_filler: filler,
                            });
                        }
                        let cues = transcript_to_caption_cues(&aligned, max_words_per_cue);
                        (aligned, cues)
                    } else {
                        return app_error(req.id, audio_err);
                    }
                }
            };

            let mut cmds = vec![Command::SetClipTranscript {
                clip_id: args.clip_id.clone(),
                language: lang.clone(),
                words: words.clone(),
            }];
            if args.populate_captions.unwrap_or(true) && !cues.is_empty() {
                let shifted_cues = cues
                    .into_iter()
                    .map(|mut c| {
                        c.start_frame = c.start_frame.saturating_add(clip.start_frame);
                        c.end_frame = c.end_frame.saturating_add(clip.start_frame);
                        c
                    })
                    .collect();
                cmds.push(Command::SetCaptionCues {
                    track_id: None,
                    cues: shifted_cues,
                });
            }
            match bus.execute_batch_with_diff(&cmds, dry_run, idempotency_key.as_deref()) {
                Ok(outcome) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "clip_id": args.clip_id,
                        "language": lang,
                        "word_count": words.len(),
                        "dry_run": dry_run,
                        "diff": outcome.diff,
                    }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        "remove_filler_words" => {
            if let Err(err) = policy.check_tool_set("remove_filler_words", ToolSet::TimelineEdit) {
                return app_error(req.id, err);
            }
            let args: RemoveFillerWordsArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let Some(tr) = bus.timeline.transcripts.get(&args.clip_id).cloned() else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "TRANSCRIPT_NOT_FOUND",
                        format!("Clip '{}' has no transcript.", args.clip_id),
                        "Run auto_captions or set_clip_transcript on this clip first.",
                    ),
                );
            };
            let ripple = args.ripple.unwrap_or(true);
            let Some(cmd) = build_delete_filler_words_command(&args.clip_id, &tr.words, ripple)
            else {
                return ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "clip_id": args.clip_id,
                        "removed_count": 0,
                        "dry_run": dry_run,
                        "diff": { "changed": false },
                    }),
                );
            };
            let removed_count = match &cmd {
                Command::DeleteTranscriptWords { word_ids, .. } => word_ids.len(),
                _ => 0,
            };
            match bus.execute_with_diff(&cmd, dry_run, idempotency_key.as_deref()) {
                Ok(outcome) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "clip_id": args.clip_id,
                        "removed_count": removed_count,
                        "ripple": ripple,
                        "dry_run": dry_run,
                        "diff": outcome.diff,
                    }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        "auto_reframe" => {
            if let Err(err) = policy.check_tool_set("auto_reframe", ToolSet::TimelineEdit) {
                return app_error(req.id, err);
            }
            let args: AutoReframeArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let Some(clip) = bus
                .timeline
                .clips
                .iter()
                .find(|c| c.id == args.clip_id)
                .cloned()
            else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "CLIP_NOT_FOUND",
                        format!("Clip '{}' does not exist.", args.clip_id),
                        "Call get_timeline to list valid clip IDs.",
                    ),
                );
            };
            let step = args.sample_step.unwrap_or(10).max(1);
            let cfg = RenderConfig {
                quality: RenderQuality::Quarter,
                ..RenderConfig::default()
            };
            let mut compositor = match Compositor::new(cfg) {
                Ok(c) => c,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "RENDER_INIT_FAILED",
                            err.to_string(),
                            "Ensure a GPU adapter or test oracle is available for auto_reframe.",
                        ),
                    );
                }
            };
            let mut source = ProceduralFrameSource;
            let mut frames = Vec::new();
            let mut offset = 0u64;
            while offset < clip.duration_frames && frames.len() < 12 {
                let rendered = match compositor.render_frame(
                    &bus.timeline,
                    clip.start_frame + offset,
                    &mut source,
                ) {
                    Ok(r) => r,
                    Err(err) => {
                        return app_error(
                            req.id,
                            StructuredError::new(
                                "RENDER_FAILED",
                                err.to_string(),
                                "Inspect clip parameters before running auto_reframe.",
                            ),
                        );
                    }
                };
                frames.push(rendered.frame);
                offset = offset.saturating_add(step);
            }
            let (focals, cmds) = match compute_auto_reframe_commands(
                &frames,
                &args.clip_id,
                args.target_width,
                args.target_height,
            ) {
                Ok(pair) => pair,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "INVALID_PARAM",
                            err.to_string(),
                            "Pass positive target_width and target_height.",
                        ),
                    );
                }
            };
            match bus.execute_batch_with_diff(&cmds, dry_run, idempotency_key.as_deref()) {
                Ok(outcome) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "clip_id": args.clip_id,
                        "focal_points": focals,
                        "keyframes_applied": cmds.len(),
                        "dry_run": dry_run,
                        "diff": outcome.diff,
                    }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        "track_motion" => {
            if let Err(err) = policy.check_tool_set("track_motion", ToolSet::TimelineEdit) {
                return app_error(req.id, err);
            }
            let args: TrackMotionArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            let Some(clip) = bus
                .timeline
                .clips
                .iter()
                .find(|c| c.id == args.clip_id)
                .cloned()
            else {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "CLIP_NOT_FOUND",
                        format!("Clip '{}' does not exist.", args.clip_id),
                        "Call get_timeline to list valid clip IDs.",
                    ),
                );
            };
            let count = args
                .sample_frames
                .unwrap_or(6)
                .clamp(1, 24)
                .min(clip.duration_frames.max(1));
            let cfg = RenderConfig {
                quality: RenderQuality::Quarter,
                ..RenderConfig::default()
            };
            let mut compositor = match Compositor::new(cfg) {
                Ok(c) => c,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "RENDER_INIT_FAILED",
                            err.to_string(),
                            "Ensure a GPU adapter or test oracle is available for track_motion.",
                        ),
                    );
                }
            };
            let mut source = ProceduralFrameSource;
            let mut frames = Vec::with_capacity(count as usize);
            for f in 0..count {
                let rendered =
                    match compositor.render_frame(&bus.timeline, clip.start_frame + f, &mut source)
                    {
                        Ok(r) => r,
                        Err(err) => {
                            return app_error(
                                req.id,
                                StructuredError::new(
                                    "RENDER_FAILED",
                                    err.to_string(),
                                    "Inspect clip settings before running track_motion.",
                                ),
                            );
                        }
                    };
                // Downscale to compact tracking grid (64x36) for fast deterministic NCC tracking.
                let tw = rendered.frame.width.clamp(8, 64);
                let th = rendered.frame.height.clamp(8, 36);
                let rgba = scale_rgba_bilinear(
                    rendered.frame.width,
                    rendered.frame.height,
                    &rendered.frame.rgba,
                    tw,
                    th,
                );
                frames.push(FrameBuffer {
                    width: tw,
                    height: th,
                    rgba,
                });
            }
            let label = args.label.unwrap_or_else(|| args.track_id.clone());
            let track_res = if args.planar.unwrap_or(false) {
                track_planar_box_sequence(
                    &frames,
                    &args.clip_id,
                    &args.track_id,
                    &PlanarTrackConfig {
                        label,
                        center_x_norm: args.init_x,
                        center_y_norm: args.init_y,
                        half_w_norm: 0.08,
                        half_h_norm: 0.08,
                        patch_radius: 2,
                        search_radius: 4,
                    },
                )
            } else {
                track_point_sequence(
                    &frames,
                    &args.clip_id,
                    &args.track_id,
                    &PointTrackConfig {
                        label,
                        init_x_norm: args.init_x,
                        init_y_norm: args.init_y,
                        patch_radius: 3,
                        search_radius: 5,
                    },
                )
            };
            let track = match track_res {
                Ok(t) => t,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "TRACKING_FAILED",
                            err.to_string(),
                            "Ensure init_x and init_y are within [0.0, 1.0].",
                        ),
                    );
                }
            };
            let cmd = Command::SetMotionTrack {
                id: track.id.clone(),
                clip_id: track.clip_id.clone(),
                label: track.label.clone(),
                samples: track.samples.clone(),
            };
            match bus.execute_with_diff(&cmd, dry_run, idempotency_key.as_deref()) {
                Ok(outcome) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "track": track,
                        "dry_run": dry_run,
                        "diff": outcome.diff,
                    }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        "relink_missing_media" => {
            if let Err(err) = policy.check_tool_set("relink_missing_media", ToolSet::TimelineEdit) {
                return app_error(req.id, err);
            }
            let args: RelinkMissingMediaArgs = match serde_json::from_value(req.params) {
                Ok(a) => a,
                Err(e) => return invalid_params(req.id, e.to_string()),
            };
            if args.search_dirs.is_empty() {
                return app_error(
                    req.id,
                    StructuredError::new(
                        "INVALID_PARAM",
                        "search_dirs cannot be empty.",
                        "Provide at least one directory path to search for missing media files.",
                    ),
                );
            }
            let dirs: Vec<std::path::PathBuf> = args
                .search_dirs
                .iter()
                .map(std::path::PathBuf::from)
                .collect();
            let (matches, cmds) = match relink_missing_media(&bus.timeline, &dirs) {
                Ok(res) => res,
                Err(err) => {
                    return app_error(
                        req.id,
                        StructuredError::new(
                            "RELINK_FAILED",
                            err.to_string(),
                            "Verify that search_dirs paths are readable.",
                        ),
                    );
                }
            };
            if cmds.is_empty() {
                return ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "relinked_count": 0,
                        "matches": [],
                        "dry_run": dry_run,
                        "diff": { "changed": false },
                    }),
                );
            }
            match bus.execute_batch_with_diff(&cmds, dry_run, idempotency_key.as_deref()) {
                Ok(outcome) => ok_result(
                    req.id,
                    json!({
                        "ok": true,
                        "relinked_count": matches.len(),
                        "matches": matches,
                        "dry_run": dry_run,
                        "diff": outcome.diff,
                    }),
                ),
                Err(err) => app_error(req.id, err),
            }
        }
        other => RpcResponse {
            jsonrpc: "2.0",
            id: req.id,
            result: None,
            error: Some(json!({
                "code": -32601,
                "message": format!("Unknown method '{other}'"),
                "fix_hint": "Call tools/list to inspect all available commands, queries, and history methods."
            })),
        },
    }
}

/// Executes a JSON-RPC / MCP request against a live `SharedProjectSession`, broadcasting
/// any timeline mutation to the GUI and other subscribers via `CoEditEventBus` and serving
/// `poll_coedit_events` directly from the shared event history.
pub fn handle_rpc_on_session(
    session: &SharedProjectSession,
    agent_id: &str,
    policy: &PermissionPolicy,
    req: RpcRequest,
) -> RpcResponse {
    // Handle `poll_coedit_events` (both direct and via `tools/call`) directly against the shared event bus.
    let is_poll_direct =
        req.method == "poll_coedit_events" || req.method == "query/poll_coedit_events";
    let is_poll_tool_call = req.method == "tools/call"
        && req
            .params
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|n| n == "poll_coedit_events");
    if is_poll_direct || is_poll_tool_call {
        if let Err(err) = policy.check_tool_set("poll_coedit_events", ToolSet::ReadOnly) {
            return app_error(req.id, err);
        }
        let raw_args = if is_poll_tool_call {
            req.params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}))
        } else {
            req.params
        };
        let args: PollCoeditEventsArgs = match serde_json::from_value(raw_args) {
            Ok(a) => a,
            Err(e) => return invalid_params(req.id, e.to_string()),
        };
        let events = session.events().events_since(args.after_seq);
        let latest_seq = session.events().latest_seq();
        return ok_result(
            req.id,
            json!({
                "ok": true,
                "after_seq": args.after_seq,
                "latest_seq": latest_seq,
                "events": events,
            }),
        );
    }

    let before = session.timeline_snapshot();
    let method_name = if req.method == "tools/call" {
        req.params
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("tools/call")
            .to_string()
    } else {
        req.method.clone()
    };

    let (resp, diff) = session.with_bus_mut(|bus| {
        let resp = handle_rpc_with_policy(bus, policy, req);
        let diff = cut_core::compute_diff(&before, &bus.timeline);
        (resp, diff)
    });
    if diff.changed {
        let actor = EditActor::Agent {
            agent_id: agent_id.to_string(),
        };
        let _ = session.events().publish(
            actor,
            CoEditEventKind::CommandExecuted {
                command_name: method_name.clone(),
                summary: format!("MCP '{method_name}' applied"),
                diff,
            },
            true,
        );
    }
    resp
}

/// Runs the stdio JSON-RPC / MCP loop for Claude Code, OpenCode, and Antigravity.
pub fn run_stdio_mcp(bus: &mut CommandBus) -> std::io::Result<()> {
    run_stdio_mcp_with_policy(bus, &PermissionPolicy::allow_all())
}

pub fn run_stdio_mcp_with_policy(
    bus: &mut CommandBus,
    policy: &PermissionPolicy,
) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let raw = line?;
        if raw.trim().is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<RpcRequest>(&raw) {
            Ok(req) => handle_rpc_with_policy(bus, policy, req),
            Err(e) => RpcResponse {
                jsonrpc: "2.0",
                id: Value::Null,
                result: None,
                error: Some(json!({ "code": -32700, "message": e.to_string() })),
            },
        };
        serde_json::to_writer(&mut stdout, &resp)?;
        stdout.write_all(b"\n")?;
        stdout.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cut_core::Timeline;

    fn make_req(id: u64, method: &str, params: Value) -> RpcRequest {
        RpcRequest {
            jsonrpc: "2.0".into(),
            id: json!(id),
            method: method.into(),
            params,
        }
    }

    #[test]
    fn tools_list_matches_all_commands_one_to_one() {
        let mut bus = CommandBus::new(Timeline::new("rpc_schema", 30, 1920, 1080));
        let resp = handle_rpc(&mut bus, make_req(1, "tools/list", json!({})));
        assert!(resp.error.is_none());
        let res = resp.result.unwrap();

        let tools = res["tools"].as_array().unwrap();
        let command_tools: BTreeSet<String> = tools
            .iter()
            .filter(|t| t["kind"] == json!("command"))
            .map(|t| {
                assert!(
                    t["input_schema"].is_object(),
                    "tool {} missing input_schema",
                    t["name"]
                );
                t["name"].as_str().unwrap().to_string()
            })
            .collect();

        let expected: BTreeSet<String> = Command::ALL_NAMES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        assert_eq!(command_tools, expected);
        assert_eq!(command_tools.len(), 104);
    }

    #[test]
    fn tools_call_executes_with_dry_run_diff_and_idempotency() {
        let mut bus = CommandBus::new(Timeline::new("rpc_call", 30, 1920, 1080));

        // Dry-run returns diff and does not mutate or consume idempotency key
        let dry = handle_rpc(
            &mut bus,
            make_req(
                1,
                "tools/call",
                json!({
                    "name": "add_clip",
                    "dry_run": true,
                    "idempotency_key": "k-add-1",
                    "arguments": {
                        "track_id": "track_v1",
                        "asset_id": "shot_a",
                        "start_frame": 0,
                        "duration_frames": 60
                    }
                }),
            ),
        );
        let dry_res = dry.result.unwrap();
        assert_eq!(dry_res["ok"], json!(true));
        assert_eq!(dry_res["diff"]["changed"], json!(true));
        assert_eq!(dry_res["diff"]["added_clips"], json!(["clip_1"]));
        assert!(bus.timeline.clips.is_empty());

        // Real execution
        let first = handle_rpc(
            &mut bus,
            make_req(
                2,
                "tools/call",
                json!({
                    "name": "add_clip",
                    "idempotency_key": "k-add-1",
                    "arguments": {
                        "track_id": "track_v1",
                        "asset_id": "shot_a",
                        "start_frame": 0,
                        "duration_frames": 60
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(first["ok"], json!(true));
        assert_eq!(first["idempotent_replay"], json!(false));
        assert_eq!(bus.timeline.clips.len(), 1);

        // Replay is a no-op
        let replay = handle_rpc(
            &mut bus,
            make_req(
                3,
                "tools/call",
                json!({
                    "name": "add_clip",
                    "idempotency_key": "k-add-1",
                    "arguments": {
                        "track_id": "track_v1",
                        "asset_id": "shot_a",
                        "start_frame": 0,
                        "duration_frames": 60
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(replay["ok"], json!(true));
        assert_eq!(replay["idempotent_replay"], json!(true));
        assert_eq!(replay["diff"]["changed"], json!(false));
        assert_eq!(bus.timeline.clips.len(), 1);
    }

    #[test]
    fn rpc_select_clips_and_resolve_timeline() {
        let mut bus = CommandBus::new(Timeline::new("rpc_queries", 30, 1920, 1080));
        handle_rpc(
            &mut bus,
            make_req(
                1,
                "command/batch",
                json!({
                    "commands": [
                        {
                            "type": "register_asset",
                            "id": "asset_1",
                            "path": "/tmp/a.mp4",
                            "duration_frames": 240,
                            "width": 1920,
                            "height": 1080,
                            "fps": 30
                        },
                        {
                            "type": "add_clip",
                            "track_id": "track_v1",
                            "asset_id": "asset_1",
                            "name": "Hero Shot",
                            "start_frame": 0,
                            "duration_frames": 90
                        },
                        {
                            "type": "set_clip_color_label",
                            "clip_id": "clip_1",
                            "color": "orange"
                        }
                    ]
                }),
            ),
        );

        let selected = handle_rpc(
            &mut bus,
            make_req(
                2,
                "select_clips",
                json!({
                    "selector": {
                        "color_label": "orange",
                        "name_contains": "hero"
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(selected["ok"], json!(true));
        assert_eq!(selected["clips"].as_array().unwrap().len(), 1);

        let resolved = handle_rpc(&mut bus, make_req(3, "resolve_timeline", json!({})))
            .result
            .unwrap();
        assert_eq!(resolved["ok"], json!(true));
        assert_eq!(resolved["segments"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn rpc_checkpoints_branches_and_undo_redo() {
        let mut bus = CommandBus::new(Timeline::new("rpc_branches", 30, 1920, 1080));
        handle_rpc(
            &mut bus,
            make_req(
                1,
                "tools/call",
                json!({
                    "name": "add_clip",
                    "arguments": {
                        "track_id": "track_v1",
                        "asset_id": "a1",
                        "start_frame": 0,
                        "duration_frames": 60
                    }
                }),
            ),
        );
        let cp = handle_rpc(
            &mut bus,
            make_req(2, "checkpoint/create", json!({ "label": "v1" })),
        )
        .result
        .unwrap();
        let cp_id = cp["checkpoint"]["id"].as_str().unwrap().to_string();

        handle_rpc(
            &mut bus,
            make_req(
                3,
                "branch/create",
                json!({ "name": "social_cut", "from_checkpoint": cp_id }),
            ),
        );
        let sw = handle_rpc(
            &mut bus,
            make_req(4, "branch/switch", json!({ "name": "social_cut" })),
        )
        .result
        .unwrap();
        assert_eq!(sw["active_branch"], json!("social_cut"));

        handle_rpc(
            &mut bus,
            make_req(
                5,
                "tools/call",
                json!({
                    "name": "add_clip",
                    "arguments": {
                        "track_id": "track_v1",
                        "asset_id": "a2",
                        "start_frame": 60,
                        "duration_frames": 30
                    }
                }),
            ),
        );
        let bdiff = handle_rpc(
            &mut bus,
            make_req(
                6,
                "branch/diff",
                json!({ "from": "main", "to": "social_cut" }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(bdiff["diff"]["changed"], json!(true));
        assert_eq!(bdiff["diff"]["added_clips"], json!(["clip_2"]));

        let undo = handle_rpc(&mut bus, make_req(7, "undo", json!({})))
            .result
            .unwrap();
        assert_eq!(undo["ok"], json!(true));
        assert_eq!(bus.timeline.clips.len(), 1);

        let redo = handle_rpc(&mut bus, make_req(8, "redo", json!({})))
            .result
            .unwrap();
        assert_eq!(redo["ok"], json!(true));
        assert_eq!(bus.timeline.clips.len(), 2);

        let restored = handle_rpc(
            &mut bus,
            make_req(9, "checkpoint/restore", json!({ "checkpoint_id": cp_id })),
        )
        .result
        .unwrap();
        assert_eq!(restored["ok"], json!(true));
        assert_eq!(bus.timeline.clips.len(), 1);
    }

    #[test]
    fn permission_policy_enforces_tool_sets() {
        let mut bus = CommandBus::new(Timeline::new("rpc_policy", 30, 1920, 1080));
        let read_only = PermissionPolicy::read_only();

        // ReadOnly allows get_timeline and tools/list
        let list_resp =
            handle_rpc_with_policy(&mut bus, &read_only, make_req(1, "tools/list", json!({})));
        assert!(list_resp.error.is_none());

        // ReadOnly blocks add_clip with PERMISSION_DENIED + fix_hint
        let denied = handle_rpc_with_policy(
            &mut bus,
            &read_only,
            make_req(
                2,
                "tools/call",
                json!({
                    "name": "add_clip",
                    "arguments": {
                        "track_id": "track_v1",
                        "asset_id": "a1",
                        "start_frame": 0,
                        "duration_frames": 30
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(denied["ok"], json!(false));
        assert_eq!(denied["error"]["code"], json!("PERMISSION_DENIED"));
        assert!(!denied["error"]["fix_hint"].as_str().unwrap().is_empty());

        // Metadata-only policy allows add_marker but blocks add_track (StructureEdit)
        let meta_policy = PermissionPolicy::from_sets([ToolSet::ReadOnly, ToolSet::MetadataEdit]);
        let marker_ok = handle_rpc_with_policy(
            &mut bus,
            &meta_policy,
            make_req(
                3,
                "tools/call",
                json!({
                    "name": "add_marker",
                    "arguments": {
                        "start_frame": 0,
                        "duration_frames": 10,
                        "label": "Intro",
                        "color": "red",
                        "notes": "Start here"
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(marker_ok["ok"], json!(true));

        let track_denied = handle_rpc_with_policy(
            &mut bus,
            &meta_policy,
            make_req(
                4,
                "tools/call",
                json!({
                    "name": "add_track",
                    "arguments": {
                        "name": "V2",
                        "kind": "video"
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(track_denied["ok"], json!(false));
        assert_eq!(track_denied["error"]["code"], json!("PERMISSION_DENIED"));
    }

    #[test]
    fn rpc_batch_rollback_and_unknown_method() {
        let mut bus = CommandBus::new(Timeline::new("rpc_exec", 30, 1920, 1080));
        let ok = handle_rpc(
            &mut bus,
            make_req(
                1,
                "command/batch",
                json!({
                    "commands": [
                        {
                            "type": "add_clip",
                            "track_id": "track_v1",
                            "asset_id": "shot_a",
                            "start_frame": 0,
                            "duration_frames": 90
                        },
                        {
                            "type": "split_clip",
                            "clip_id": "clip_1",
                            "frame": 45
                        }
                    ]
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(ok["ok"], json!(true));
        assert_eq!(bus.timeline.clips.len(), 2);

        let fail = handle_rpc(
            &mut bus,
            make_req(
                2,
                "command/batch",
                json!({
                    "commands": [
                        {
                            "type": "add_clip",
                            "track_id": "track_v1",
                            "asset_id": "shot_b",
                            "start_frame": 90,
                            "duration_frames": 60
                        },
                        {
                            "type": "split_clip",
                            "clip_id": "no_such_clip",
                            "frame": 10
                        }
                    ]
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(fail["ok"], json!(false));
        assert!(fail["error"]["code"]
            .as_str()
            .unwrap()
            .starts_with("BATCH_ROLLED_BACK:"));
        assert_eq!(bus.timeline.clips.len(), 2);

        let unknown = handle_rpc(&mut bus, make_req(3, "nope", json!({})));
        assert_eq!(unknown.error.unwrap()["code"], json!(-32601));
    }

    #[test]
    fn rpc_get_frame_returns_valid_png_at_timecode() {
        let mut bus = CommandBus::new(Timeline::new("rpc_frame", 30, 160, 90));
        handle_rpc(
            &mut bus,
            make_req(
                1,
                "tools/call",
                json!({
                    "name": "add_clip",
                    "arguments": {
                        "track_id": "track_v1",
                        "asset_id": "scene_alpha",
                        "start_frame": 0,
                        "duration_frames": 90
                    }
                }),
            ),
        );

        let resp = handle_rpc(
            &mut bus,
            make_req(
                2,
                "tools/call",
                json!({
                    "name": "get_frame",
                    "arguments": {
                        "timecode": "00:00:01:15",
                        "quality": "full"
                    }
                }),
            ),
        );
        assert!(resp.error.is_none());
        let res = resp.result.unwrap();
        assert_eq!(res["ok"], json!(true));
        assert_eq!(res["frame"], json!(45));
        assert_eq!(res["timecode"], json!("00:00:01:15"));
        assert_eq!(res["width"], json!(160));
        assert_eq!(res["height"], json!(90));
        assert_eq!(res["mime_type"], json!("image/png"));

        let b64 = res["png_base64"].as_str().unwrap();
        let png_bytes = BASE64_STANDARD.decode(b64).expect("valid base64");
        assert_eq!(&png_bytes[0..8], b"\x89PNG\r\n\x1a\n");
        let decoded = cut_render::decode_png(&png_bytes).expect("valid PNG payload");
        assert_eq!(decoded.width, 160);
        assert_eq!(decoded.height, 90);
        assert!(decoded.rgba.iter().any(|&v| v > 0));

        // Invalid timecode returns structured error with fix_hint
        let bad = handle_rpc(
            &mut bus,
            make_req(3, "get_frame", json!({ "timecode": "00:99:00:00" })),
        )
        .result
        .unwrap();
        assert_eq!(bad["ok"], json!(false));
        assert_eq!(bad["error"]["code"], json!("INVALID_TIMECODE"));
        assert!(!bad["error"]["fix_hint"].as_str().unwrap().is_empty());
    }

    #[test]
    fn rpc_keyframes_and_evaluate_param() {
        let mut bus = CommandBus::new(Timeline::new("rpc_kf", 30, 160, 90));
        let setup = handle_rpc(
            &mut bus,
            make_req(
                1,
                "command/batch",
                json!({
                    "commands": [
                        {
                            "type": "add_clip",
                            "track_id": "track_v1",
                            "asset_id": "shot_kf",
                            "start_frame": 0,
                            "duration_frames": 60
                        },
                        {
                            "type": "set_keyframe",
                            "clip_id": "clip_1",
                            "param": "opacity",
                            "frame": 0,
                            "value": 0.0,
                            "interpolation": { "mode": "linear" }
                        },
                        {
                            "type": "set_keyframe",
                            "clip_id": "clip_1",
                            "param": "opacity",
                            "frame": 20,
                            "value": 1.0,
                            "interpolation": { "mode": "linear" }
                        }
                    ]
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(setup["ok"], json!(true));

        let kfs = handle_rpc(
            &mut bus,
            make_req(
                2,
                "tools/call",
                json!({
                    "name": "get_keyframes",
                    "arguments": { "clip_id": "clip_1", "param": "opacity" }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(kfs["ok"], json!(true));
        assert_eq!(kfs["keyframes"]["keyframes"].as_array().unwrap().len(), 2);

        let mid = handle_rpc(
            &mut bus,
            make_req(
                3,
                "tools/call",
                json!({
                    "name": "evaluate_param",
                    "arguments": {
                        "clip_id": "clip_1",
                        "param": "opacity",
                        "frame": 10.0
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(mid["ok"], json!(true));
        assert!((mid["value"].as_f64().unwrap() - 0.5).abs() < 1e-6);

        let unknown = handle_rpc(
            &mut bus,
            make_req(
                4,
                "evaluate_param",
                json!({ "clip_id": "clip_1", "param": "nonexistent.field", "frame": 5.0 }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(unknown["ok"], json!(false));
        assert_eq!(unknown["error"]["code"], json!("UNKNOWN_PARAM"));
    }

    #[test]
    fn rpc_get_scopes_returns_all_four_scopes_with_pngs() {
        let mut bus = CommandBus::new(Timeline::new("rpc_scopes", 30, 128, 72));
        handle_rpc(
            &mut bus,
            make_req(
                1,
                "tools/call",
                json!({
                    "name": "add_clip",
                    "arguments": {
                        "track_id": "track_v1",
                        "asset_id": "scope_shot",
                        "start_frame": 0,
                        "duration_frames": 60
                    }
                }),
            ),
        );

        let resp = handle_rpc(
            &mut bus,
            make_req(
                2,
                "tools/call",
                json!({
                    "name": "get_scopes",
                    "arguments": { "timecode": "00:00:00:08", "quality": "full" }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(resp["ok"], json!(true));
        assert_eq!(resp["frame"], json!(8));
        for key in ["waveform", "vectorscope", "histogram", "rgb_parade"] {
            let entry = &resp["scopes"][key];
            assert_eq!(entry["mime_type"], json!("image/png"));
            let b64 = entry["png_base64"].as_str().unwrap();
            let png = BASE64_STANDARD.decode(b64).expect("valid scope base64");
            assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
        }
        assert_eq!(
            resp["scopes"]["histogram"]["data"]["luma"]
                .as_array()
                .unwrap()
                .len(),
            256
        );

        let bad_scope = handle_rpc(
            &mut bus,
            make_req(3, "get_scopes", json!({ "scopes": ["unknown_scope"] })),
        )
        .result
        .unwrap();
        assert_eq!(bad_scope["ok"], json!(false));
        assert_eq!(bad_scope["error"]["code"], json!("INVALID_SCOPE"));
    }

    #[test]
    fn rpc_effect_stack_and_color_grade_workflow() {
        let mut bus = CommandBus::new(Timeline::new("rpc_fx_grade", 30, 128, 72));
        let res = handle_rpc(
            &mut bus,
            make_req(
                1,
                "command/batch",
                json!({
                    "commands": [
                        {
                            "type": "add_clip",
                            "track_id": "track_v1",
                            "asset_id": "fx_shot",
                            "start_frame": 0,
                            "duration_frames": 60
                        },
                        {
                            "type": "apply_effect",
                            "clip_id": "clip_1",
                            "instance_id": "fx_1",
                            "effect_id": "gaussian_blur",
                            "params": { "radius": 4.0 },
                            "mix": 0.75,
                            "enabled": true
                        },
                        {
                            "type": "set_color_grade",
                            "clip_id": "clip_1",
                            "color_grade": {
                                "input_space": "srgb",
                                "tone_mapping": "aces_fit",
                                "wheels": {
                                    "lift": [0.0, 0.0, 0.0],
                                    "gamma": [1.05, 1.0, 0.95],
                                    "gain": [1.1, 1.0, 0.9],
                                    "offset": [0.0, 0.0, 0.0]
                                }
                            }
                        }
                    ]
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(res["ok"], json!(true));
        let frame_resp = handle_rpc(
            &mut bus,
            make_req(
                2,
                "tools/call",
                json!({ "name": "get_frame", "arguments": { "frame": 5 } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(frame_resp["ok"], json!(true));
    }

    #[test]
    fn rpc_m4_audio_analysis_queries_and_lint_on_real_wav() {
        let sr = INTERNAL_SAMPLE_RATE;
        let pid = std::process::id();
        let wav_path = std::env::temp_dir().join(format!("cut_agent_m4_analysis_{pid}.wav"));

        // Build a 3.0s WAV: 0..1s -23 LUFS 1 kHz tone, 1..2s exact silence, 2..3s -23 LUFS 1 kHz tone.
        let n = (sr * 3) as usize;
        let amp = 10.0f64.powf(-23.0 / 20.0) as f32;
        let mut buf = AudioBuffer::sine(1000.0, sr, cut_core::AudioChannelLayout::Stereo, n, amp);
        for ch in &mut buf.channels {
            for s in &mut ch[sr as usize..(sr * 2) as usize] {
                *s = 0.0;
            }
        }
        cut_audio::wav::write_wav_file(&wav_path, &buf, cut_core::AudioExportFormat::Wav24)
            .expect("write test wav");

        let mut bus = CommandBus::new(Timeline::new("rpc_audio_queries", 30, 160, 90));
        let setup = handle_rpc(
            &mut bus,
            make_req(
                1,
                "command/batch",
                json!({
                    "commands": [
                        {
                            "type": "register_asset",
                            "id": "aud_1",
                            "path": wav_path.to_string_lossy(),
                            "duration_frames": 90,
                            "width": 1,
                            "height": 1,
                            "fps": 30
                        },
                        {
                            "type": "add_clip",
                            "track_id": "track_a1",
                            "asset_id": "aud_1",
                            "name": "Dialogue",
                            "start_frame": 0,
                            "duration_frames": 90
                        }
                    ]
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(setup["ok"], json!(true));

        let wf = handle_rpc(
            &mut bus,
            make_req(
                2,
                "tools/call",
                json!({ "name": "get_waveform", "arguments": { "clip_id": "clip_1", "buckets": 30 } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(wf["ok"], json!(true));
        let buckets = wf["waveform"]["buckets"].as_array().unwrap();
        assert_eq!(buckets.len(), 30);
        // Middle third (bucket 14) is silent; first third (bucket 4) has signal.
        assert!(buckets[4]["peak"].as_f64().unwrap() > 0.05);
        assert!(buckets[14]["peak"].as_f64().unwrap() < 0.001);

        let levels = handle_rpc(
            &mut bus,
            make_req(
                3,
                "tools/call",
                json!({ "name": "get_audio_levels", "arguments": { "clip_id": "clip_1" } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(levels["ok"], json!(true));
        let lufs = levels["levels"]["integrated_lufs"].as_f64().unwrap();
        // With a 1s silence gap inside a 3s -23 LUFS tone, BS.1770-4 400ms straddling blocks
        // pass the -10 LU relative gate and pull integrated loudness slightly below -23.0 LUFS.
        assert!(
            (-24.0..=-22.8).contains(&lufs),
            "Expected gated loudness in [-24.0, -22.8] LUFS for 1s-gapped -23 LUFS tone, got {lufs:.3}"
        );

        let sil = handle_rpc(
            &mut bus,
            make_req(
                4,
                "tools/call",
                json!({
                    "name": "detect_silences",
                    "arguments": { "clip_id": "clip_1", "threshold_db": -40.0, "min_duration_ms": 500.0 }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(sil["ok"], json!(true));
        let ivs = sil["intervals"].as_array().unwrap();
        assert_eq!(ivs.len(), 1);
        assert!((ivs[0]["start_sec"].as_f64().unwrap() - 1.0).abs() < 0.03);
        assert!((ivs[0]["end_sec"].as_f64().unwrap() - 2.0).abs() < 0.03);

        let spec = handle_rpc(
            &mut bus,
            make_req(
                5,
                "tools/call",
                json!({ "name": "get_spectrum", "arguments": { "clip_id": "clip_1", "fft_size": 4096 } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(spec["ok"], json!(true));
        let bins = spec["bins"].as_array().unwrap();
        let peak_bin = bins
            .iter()
            .max_by(|a, b| {
                a["magnitude_db"]
                    .as_f64()
                    .unwrap()
                    .total_cmp(&b["magnitude_db"].as_f64().unwrap())
            })
            .unwrap();
        assert!((peak_bin["freq_hz"].as_f64().unwrap() - 1000.0).abs() < 20.0);

        let lint = handle_rpc(
            &mut bus,
            make_req(
                6,
                "tools/call",
                json!({ "name": "lint_audio", "arguments": { "target_lufs": -14.0 } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(lint["ok"], json!(true));
        let diags = lint["diagnostics"].as_array().unwrap();
        assert!(diags
            .iter()
            .any(|d| d["code"] == json!("LOUDNESS_OUT_OF_RANGE")));
        assert!(diags.iter().any(|d| d["code"] == json!("SILENCE_GAP")));

        let _ = std::fs::remove_file(&wav_path);
    }

    #[test]
    fn rpc_m4_audio_macros_normalize_remove_silences_and_cut_to_beat() {
        let sr = INTERNAL_SAMPLE_RATE;
        let pid = std::process::id();
        let speech_wav = std::env::temp_dir().join(format!("cut_agent_m4_speech_{pid}.wav"));
        let beat_wav = std::env::temp_dir().join(format!("cut_agent_m4_beats_{pid}.wav"));

        // 1. Speech clip: 3s @ -23 LUFS with a 1.0s silence gap at [1.0s, 2.0s]
        let amp = 10.0f64.powf(-23.0 / 20.0) as f32;
        let mut speech = AudioBuffer::sine(
            1000.0,
            sr,
            cut_core::AudioChannelLayout::Stereo,
            (sr * 3) as usize,
            amp,
        );
        for ch in &mut speech.channels {
            for s in &mut ch[sr as usize..(sr * 2) as usize] {
                *s = 0.0;
            }
        }
        cut_audio::wav::write_wav_file(&speech_wav, &speech, cut_core::AudioExportFormat::Wav24)
            .unwrap();

        // 2. 120 BPM click track (4.0s = 8 beats every 0.5s)
        let mut clicks =
            AudioBuffer::silent(sr, cut_core::AudioChannelLayout::Stereo, (sr * 4) as usize);
        let click_len = (0.020 * f64::from(sr)) as usize;
        for b in 0..8 {
            let start = ((b as f64) * 0.5 * f64::from(sr)).round() as usize;
            for k in 0..click_len {
                if start + k < clicks.num_samples() {
                    let env = (-f64::from(k as u32) / (0.004 * f64::from(sr))).exp() as f32;
                    let s = ((2.0 * std::f64::consts::PI * 1800.0 * (k as f64) / f64::from(sr))
                        .sin() as f32)
                        * env
                        * 0.85;
                    clicks.channels[0][start + k] = s;
                    clicks.channels[1][start + k] = s;
                }
            }
        }
        cut_audio::wav::write_wav_file(&beat_wav, &clicks, cut_core::AudioExportFormat::Wav24)
            .unwrap();

        let mut bus = CommandBus::new(Timeline::new("rpc_audio_macros", 30, 160, 90));
        let setup = handle_rpc(
            &mut bus,
            make_req(
                1,
                "command/batch",
                json!({
                    "commands": [
                        {
                            "type": "register_asset",
                            "id": "speech_asset",
                            "path": speech_wav.to_string_lossy(),
                            "duration_frames": 90,
                            "width": 1,
                            "height": 1,
                            "fps": 30
                        },
                        {
                            "type": "register_asset",
                            "id": "beat_asset",
                            "path": beat_wav.to_string_lossy(),
                            "duration_frames": 120,
                            "width": 1,
                            "height": 1,
                            "fps": 30
                        },
                        {
                            "type": "add_clip",
                            "track_id": "track_a1",
                            "asset_id": "speech_asset",
                            "start_frame": 0,
                            "duration_frames": 90
                        },
                        {
                            "type": "add_track",
                            "id": "track_a2",
                            "name": "A2 Beats",
                            "kind": "audio"
                        },
                        {
                            "type": "add_clip",
                            "track_id": "track_a2",
                            "asset_id": "beat_asset",
                            "start_frame": 0,
                            "duration_frames": 120
                        },
                        {
                            "type": "add_clip",
                            "track_id": "track_v1",
                            "asset_id": "video_hero",
                            "start_frame": 0,
                            "duration_frames": 120
                        }
                    ]
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(setup["ok"], json!(true));

        // normalize_audio on clip_1 (-23 LUFS -> -14 LUFS)
        let norm = handle_rpc(
            &mut bus,
            make_req(
                2,
                "tools/call",
                json!({
                    "name": "normalize_audio",
                    "arguments": { "clip_id": "clip_1", "target_lufs": -14.0 }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(norm["ok"], json!(true));
        assert_eq!(norm["clips_normalized"], json!(1));

        let after_norm = handle_rpc(
            &mut bus,
            make_req(3, "get_audio_levels", json!({ "clip_id": "clip_1" })),
        )
        .result
        .unwrap();
        let norm_lufs = after_norm["levels"]["integrated_lufs"].as_f64().unwrap();
        assert!(
            (norm_lufs - (-14.0)).abs() <= 0.3,
            "Expected normalized clip_1 at -14.0 LUFS ±0.3, got {norm_lufs:.3}"
        );

        // remove_silences ripple-deletes the 1.0s dead air in clip_1
        let rem = handle_rpc(
            &mut bus,
            make_req(
                4,
                "tools/call",
                json!({
                    "name": "remove_silences",
                    "arguments": { "clip_id": "clip_1", "threshold_db": -40.0, "min_duration_ms": 500.0 }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(rem["ok"], json!(true));
        assert_eq!(rem["commands_applied"], json!(1));
        let a1_total_dur: u64 = bus
            .timeline
            .clips
            .iter()
            .filter(|c| c.track_id == "track_a1")
            .map(|c| c.duration_frames)
            .sum();
        assert!(
            (55..=65).contains(&a1_total_dur),
            "Expected ~60 frames remaining after removing 30f silence, got {a1_total_dur}"
        );

        // cut_to_beat detects ~120 BPM on clip_2 and splits clip_3 (video_hero) at beat frames
        let ctb = handle_rpc(
            &mut bus,
            make_req(
                5,
                "tools/call",
                json!({
                    "name": "cut_to_beat",
                    "arguments": {
                        "audio_clip_id": "clip_2",
                        "target_clip_id": "clip_3",
                        "add_markers": true
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(ctb["ok"], json!(true));
        let bpm = ctb["bpm"].as_f64().unwrap();
        assert!(
            (bpm - 120.0).abs() <= 1.0,
            "Expected ~120 BPM, got {bpm:.2}"
        );
        assert!(ctb["markers_added"].as_u64().unwrap() >= 6);
        assert!(ctb["splits_applied"].as_u64().unwrap() >= 5);
        let v1_clips = bus
            .timeline
            .clips
            .iter()
            .filter(|c| c.track_id == "track_v1")
            .count();
        assert!(
            v1_clips >= 6,
            "Expected video clip split into >= 6 beat segments, got {v1_clips}"
        );

        let _ = std::fs::remove_file(&speech_wav);
        let _ = std::fs::remove_file(&beat_wav);
    }

    #[test]
    fn rpc_m5_composition_mcp_tools_full_lifecycle_and_errors() {
        let mut bus = CommandBus::new(Timeline::new("rpc_m5_comp", 30, 320, 180));

        // 1. create_composition
        let created = handle_rpc(
            &mut bus,
            make_req(
                1,
                "tools/call",
                json!({
                    "name": "create_composition",
                    "arguments": {
                        "id": "promo",
                        "entry_path": "entry.tsx",
                        "source_files": {
                            "entry.tsx": r###"
import { AbsoluteFill, Composition, useCurrentFrame } from "remotion";
const Hero = ({ title }: { title: string }) => {
  const f = useCurrentFrame();
  return (
    <AbsoluteFill style={{ backgroundColor: "#141414", justifyContent: "center", alignItems: "center" }}>
      <div style={{ fontSize: 22, color: "#ff5a1f" }}>{`${title} #${f}`}</div>
    </AbsoluteFill>
  );
};
export const Root = () => (
  <Composition
    id="Hero"
    component={Hero}
    durationInFrames={30}
    fps={30}
    width={160}
    height={90}
    defaultProps={{ title: "CUT" }}
    schema={{
      type: "object",
      required: ["title"],
      properties: { title: { type: "string", minLength: 1 } }
    }}
  />
);
"###
                        },
                        "composition_id": "Hero",
                        "props": { "title": "Launch" }
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(created["ok"], json!(true));

        // 2. write_file
        let wrote = handle_rpc(
            &mut bus,
            make_req(
                2,
                "tools/call",
                json!({
                    "name": "write_file",
                    "arguments": {
                        "composition_id": "promo",
                        "path": "bad_nondet.ts",
                        "content": "export const bad = () => Date.now() + Math.random();"
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(wrote["ok"], json!(true));

        // 3. list_compositions
        let listed = handle_rpc(
            &mut bus,
            make_req(
                3,
                "tools/call",
                json!({ "name": "list_compositions", "arguments": {} }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(listed["ok"], json!(true));
        assert_eq!(listed["compositions"].as_array().unwrap().len(), 1);
        assert_eq!(listed["compositions"][0]["id"], json!("promo"));

        // 4. get_composition_schema
        let schema_resp = handle_rpc(
            &mut bus,
            make_req(
                4,
                "tools/call",
                json!({ "name": "get_composition_schema", "arguments": { "composition_id": "promo" } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(schema_resp["ok"], json!(true));
        assert_eq!(schema_resp["schema"]["type"], json!("object"));
        assert_eq!(schema_resp["default_props"]["title"], json!("CUT"));

        // 5. lint_composition flags Date.now & Math.random in bad_nondet.ts
        let lint = handle_rpc(
            &mut bus,
            make_req(
                5,
                "tools/call",
                json!({ "name": "lint_composition", "arguments": { "composition_id": "promo" } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(lint["ok"], json!(true));
        assert_eq!(lint["passed"], json!(false));
        assert!(lint["warnings"].as_array().unwrap().len() >= 2);

        // 6. set_composition_props
        let set_props = handle_rpc(
            &mut bus,
            make_req(
                6,
                "tools/call",
                json!({
                    "name": "set_composition_props",
                    "arguments": { "composition_id": "promo", "props": { "title": "Updated" } }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(set_props["ok"], json!(true));

        // 7. render_still (with PNG check)
        let still = handle_rpc(
            &mut bus,
            make_req(
                7,
                "tools/call",
                json!({
                    "name": "render_still",
                    "arguments": { "composition_id": "promo", "frame": 5 }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(still["ok"], json!(true));
        assert_eq!(still["width"], json!(160));
        assert_eq!(still["height"], json!(90));
        let png_bytes = BASE64_STANDARD
            .decode(still["png_base64"].as_str().unwrap())
            .unwrap();
        assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");

        // 8. render (frame range deterministic hashes)
        let seq_a = handle_rpc(
            &mut bus,
            make_req(
                8,
                "tools/call",
                json!({
                    "name": "render",
                    "arguments": { "composition_id": "promo", "start_frame": 0, "end_frame": 4, "every_nth_frame": 2 }
                }),
            ),
        )
        .result
        .unwrap();
        let seq_b = handle_rpc(
            &mut bus,
            make_req(
                9,
                "tools/call",
                json!({
                    "name": "render",
                    "arguments": { "composition_id": "promo", "start_frame": 0, "end_frame": 4, "every_nth_frame": 2 }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(seq_a["ok"], json!(true));
        assert_eq!(seq_a["frames_rendered"], json!(3));
        assert_eq!(seq_a["frame_hashes"], seq_b["frame_hashes"]);

        // 9. embed_composition_on_timeline
        let embedded = handle_rpc(
            &mut bus,
            make_req(
                10,
                "tools/call",
                json!({
                    "name": "embed_composition_on_timeline",
                    "arguments": {
                        "composition_id": "promo",
                        "track_id": "track_v1",
                        "start_frame": 0,
                        "duration_frames": 30
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(embedded["ok"], json!(true));
        assert_eq!(bus.timeline.clips.len(), 1);
        assert_eq!(bus.timeline.clips[0].kind, cut_core::ClipKind::Composition);

        // Structured errors + fix_hint on missing composition / bad frame range
        let missing = handle_rpc(
            &mut bus,
            make_req(
                11,
                "tools/call",
                json!({ "name": "render_still", "arguments": { "composition_id": "nope", "frame": 0 } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(missing["ok"], json!(false));
        assert_eq!(missing["error"]["code"], json!("COMPOSITION_NOT_FOUND"));
        assert!(!missing["error"]["fix_hint"].as_str().unwrap().is_empty());

        let bad_range = handle_rpc(
            &mut bus,
            make_req(
                12,
                "tools/call",
                json!({ "name": "render", "arguments": { "composition_id": "promo", "start_frame": 10, "end_frame": 2 } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(bad_range["ok"], json!(false));
        assert_eq!(bad_range["error"]["code"], json!("INVALID_FRAME_RANGE"));
        assert!(!bad_range["error"]["fix_hint"].as_str().unwrap().is_empty());
    }

    #[test]
    fn rpc_m6_interchange_otio_fcpxml_edl_roundtrip_and_errors() {
        let mut src_bus = CommandBus::new(Timeline::new("m6_interchange", 30, 1920, 1080));
        src_bus
            .execute_batch(
                &[
                    Command::RegisterAsset {
                        id: "cam_a".into(),
                        path: "/media/cam_a.mov".into(),
                        duration_frames: 180,
                        width: 1920,
                        height: 1080,
                        fps: 30,
                    },
                    Command::OverwriteEdit {
                        track_id: "track_v1".into(),
                        asset_id: "cam_a".into(),
                        name: Some("Scene 1".into()),
                        source_in_frame: Some(10),
                        source_out_frame: Some(70),
                        target_in_frame: 0,
                        target_out_frame: Some(60),
                    },
                    Command::AddMarker {
                        start_frame: 30,
                        duration_frames: 10,
                        label: "Chapter 1".into(),
                        color: cut_core::ClipColorLabel::Orange,
                        notes: "Key moment".into(),
                    },
                ],
                false,
            )
            .unwrap();

        // Manifest exposes schemars input_schema for export_interchange & import_interchange
        let manifest = handle_rpc(&mut src_bus, make_req(1, "tools/list", json!({})))
            .result
            .unwrap();
        let tools = manifest["tools"].as_array().unwrap();
        for tool_name in ["export_interchange", "import_interchange"] {
            let entry = tools
                .iter()
                .find(|t| t["name"] == tool_name)
                .unwrap_or_else(|| panic!("missing tool {tool_name}"));
            assert!(entry["input_schema"].is_object());
        }

        // Round-trip each interchange format through MCP export -> import -> undo
        for (idx, fmt) in ["otio", "fcpxml", "edl"].iter().enumerate() {
            let exported = handle_rpc(
                &mut src_bus,
                make_req(
                    (idx as u64) * 10 + 2,
                    "tools/call",
                    json!({ "name": "export_interchange", "arguments": { "format": fmt } }),
                ),
            )
            .result
            .unwrap();
            assert_eq!(exported["ok"], json!(true));
            let content = exported["content"].as_str().unwrap().to_string();

            let mut dst_bus = CommandBus::new(Timeline::new("dst", 30, 1920, 1080));
            let imported = handle_rpc(
                &mut dst_bus,
                make_req(
                    (idx as u64) * 10 + 3,
                    "tools/call",
                    json!({ "name": "import_interchange", "arguments": { "format": fmt, "content": content } }),
                ),
            )
            .result
            .unwrap();
            assert_eq!(imported["ok"], json!(true));
            assert_eq!(dst_bus.timeline.clips.len(), 1);
            assert_eq!(dst_bus.timeline.clips[0].duration_frames, 60);

            // Undo reverts the imported batch cleanly
            let undone = handle_rpc(
                &mut dst_bus,
                make_req((idx as u64) * 10 + 4, "undo", json!({})),
            )
            .result
            .unwrap();
            assert_eq!(undone["ok"], json!(true));
            assert!(dst_bus.timeline.clips.is_empty());
        }

        // Structured errors + fix_hint for unsupported format and malformed document
        let bad_fmt = handle_rpc(
            &mut src_bus,
            make_req(
                90,
                "tools/call",
                json!({ "name": "export_interchange", "arguments": { "format": "aaf" } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(bad_fmt["ok"], json!(false));
        assert_eq!(
            bad_fmt["error"]["code"],
            json!("UNSUPPORTED_INTERCHANGE_FORMAT")
        );
        assert!(!bad_fmt["error"]["fix_hint"].as_str().unwrap().is_empty());

        let bad_doc = handle_rpc(
            &mut src_bus,
            make_req(
                91,
                "tools/call",
                json!({ "name": "import_interchange", "arguments": { "format": "otio", "content": "{not json" } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(bad_doc["ok"], json!(false));
        assert_eq!(bad_doc["error"]["code"], json!("INTERCHANGE_PARSE_FAILED"));
        assert!(!bad_doc["error"]["fix_hint"].as_str().unwrap().is_empty());
    }

    #[test]
    fn rpc_m7_commands_and_live_coedit_event_bus_roundtrip() {
        let session = SharedProjectSession::new(Timeline::new("m7_live", 30, 1920, 1080));
        let gui_sub = session.subscribe();

        // Human adds asset & clip on GUI
        session
            .execute_as(
                EditActor::Human,
                &Command::RegisterAsset {
                    id: "cam1".into(),
                    path: "/tmp/cam1.mp4".into(),
                    duration_frames: 200,
                    width: 1920,
                    height: 1080,
                    fps: 30,
                },
                false,
                None,
            )
            .unwrap();
        session
            .execute_as(
                EditActor::Human,
                &Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "cam1".into(),
                    name: Some("Opening".into()),
                    start_frame: 0,
                    duration_frames: 60,
                },
                false,
                None,
            )
            .unwrap();

        // Agent polls human edits over MCP
        let polled = handle_rpc_on_session(
            &session,
            "claude",
            &PermissionPolicy::allow_all(),
            make_req(
                1,
                "tools/call",
                json!({ "name": "poll_coedit_events", "arguments": { "after_seq": 0 } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(polled["ok"], json!(true));
        assert_eq!(polled["events"].as_array().unwrap().len(), 2);

        // Agent executes M7 move_clip & set_track_height via MCP on the shared session
        let moved = handle_rpc_on_session(
            &session,
            "claude",
            &PermissionPolicy::allow_all(),
            make_req(
                2,
                "tools/call",
                json!({
                    "name": "move_clip",
                    "arguments": { "clip_id": "clip_1", "start_frame": 30 }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(moved["ok"], json!(true));
        assert_eq!(session.timeline_snapshot().clips[0].start_frame, 30);

        // GUI subscriber immediately received the agent's edit!
        let gui_events = gui_sub.drain_pending();
        assert!(gui_events
            .iter()
            .any(|e| matches!(&e.actor, EditActor::Agent { agent_id } if agent_id == "claude")));

        // Query select_track_forward via MCP
        let fwd = handle_rpc_on_session(
            &session,
            "claude",
            &PermissionPolicy::allow_all(),
            make_req(
                3,
                "tools/call",
                json!({
                    "name": "select_track_forward",
                    "arguments": { "track_id": "track_v1", "from_frame": 25 }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(fwd["clip_ids"], json!(["clip_1"]));
    }

    #[test]
    fn rpc_m8_template_gallery_and_studio_writeback_roundtrip() {
        let mut bus = CommandBus::new(Timeline::new("m8_templates", 30, 1920, 1080));

        // 1. tools/list exposes schemars input_schema for list_templates, get_template, instantiate_template
        let manifest = handle_rpc(&mut bus, make_req(1, "tools/list", json!({})))
            .result
            .unwrap();
        let tools = manifest["tools"].as_array().unwrap();
        for tool_name in ["list_templates", "get_template", "instantiate_template"] {
            let entry = tools
                .iter()
                .find(|t| t["name"] == tool_name)
                .unwrap_or_else(|| panic!("missing M8 tool {tool_name}"));
            assert!(entry["input_schema"].is_object());
        }

        // 2. list_templates returns all 13 built-in templates and supports category filter
        let all_res = handle_rpc(
            &mut bus,
            make_req(
                2,
                "tools/call",
                json!({ "name": "list_templates", "arguments": {} }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(all_res["ok"], json!(true));
        assert_eq!(all_res["count"], json!(13));

        let broadcast_res = handle_rpc(
            &mut bus,
            make_req(
                3,
                "tools/call",
                json!({ "name": "list_templates", "arguments": { "category": "broadcast" } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(broadcast_res["ok"], json!(true));
        assert!(broadcast_res["count"].as_u64().unwrap() >= 2);

        // 3. get_template returns full TSX source for tiktok-captions
        let tt = handle_rpc(
            &mut bus,
            make_req(
                4,
                "tools/call",
                json!({ "name": "get_template", "arguments": { "template_id": "tiktok-captions" } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(tt["ok"], json!(true));
        assert_eq!(tt["template"]["composition_id"], json!("TikTokCaptions"));
        assert!(tt["template"]["source_files"]["src/index.tsx"]
            .as_str()
            .unwrap()
            .contains("createTikTokStyleCaptions"));

        // 4. instantiate_template dry_run leaves state untouched, real call creates composition, undo reverts it
        let dry = handle_rpc(
            &mut bus,
            make_req(
                5,
                "tools/call",
                json!({
                    "name": "instantiate_template",
                    "dry_run": true,
                    "arguments": { "template_id": "lower-thirds", "id": "lt_comp" }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(dry["ok"], json!(true));
        assert!(!bus.timeline.compositions.contains_key("lt_comp"));

        let created = handle_rpc(
            &mut bus,
            make_req(
                6,
                "tools/call",
                json!({
                    "name": "instantiate_template",
                    "arguments": { "template_id": "lower-thirds", "id": "lt_comp" }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(created["ok"], json!(true));
        assert!(bus.timeline.compositions.contains_key("lt_comp"));

        let undone = handle_rpc(&mut bus, make_req(7, "undo", json!({})))
            .result
            .unwrap();
        assert_eq!(undone["ok"], json!(true));
        assert!(!bus.timeline.compositions.contains_key("lt_comp"));

        // 5. Unknown template_id returns deterministic TEMPLATE_NOT_FOUND with fix_hint
        let missing_get = handle_rpc(
            &mut bus,
            make_req(
                8,
                "tools/call",
                json!({ "name": "get_template", "arguments": { "template_id": "does-not-exist" } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(missing_get["ok"], json!(false));
        assert_eq!(missing_get["error"]["code"], json!("TEMPLATE_NOT_FOUND"));
        assert!(!missing_get["error"]["fix_hint"]
            .as_str()
            .unwrap()
            .is_empty());

        let missing_inst = handle_rpc(
            &mut bus,
            make_req(
                9,
                "tools/call",
                json!({ "name": "instantiate_template", "arguments": { "template_id": "does-not-exist" } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(missing_inst["ok"], json!(false));
        assert_eq!(missing_inst["error"]["code"], json!("TEMPLATE_NOT_FOUND"));
        assert!(!missing_inst["error"]["fix_hint"]
            .as_str()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn rpc_m9_ai_transcript_tracking_thumbnails_lint_and_relink_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let found_dir = dir.path().join("found_media");
        std::fs::create_dir_all(&found_dir).unwrap();
        let recovered_file = found_dir.join("missing_cam.mp4");
        std::fs::write(&recovered_file, b"recovered-media-v1").unwrap();

        let mut bus = CommandBus::new(Timeline::new("m9_rpc", 30, 320, 180));

        // 1. tools/list advertises all new M9 queries and macros with JSON schemas
        let list = handle_rpc(&mut bus, make_req(1, "tools/list", json!({})))
            .result
            .unwrap();
        let tools = list["tools"].as_array().unwrap();
        for tool_name in [
            "get_transcript",
            "search_transcript",
            "get_thumbnails",
            "lint_timeline",
            "list_ai_models",
            "scan_missing_media",
            "auto_captions",
            "remove_filler_words",
            "auto_reframe",
            "track_motion",
            "relink_missing_media",
        ] {
            let entry = tools
                .iter()
                .find(|t| t["name"] == tool_name)
                .unwrap_or_else(|| panic!("missing M9 tool {tool_name}"));
            assert!(entry["input_schema"].is_object());
        }

        // 2. Register missing asset + add clip
        handle_rpc(
            &mut bus,
            make_req(
                2,
                "command/batch",
                json!({
                    "commands": [
                        {
                            "type": "register_asset",
                            "id": "a_cam",
                            "path": "/nonexistent/path/missing_cam.mp4",
                            "duration_frames": 90,
                            "width": 320,
                            "height": 180,
                            "fps": 30
                        },
                        {
                            "type": "add_clip",
                            "track_id": "track_v1",
                            "asset_id": "a_cam",
                            "name": "Cam A",
                            "start_frame": 0,
                            "duration_frames": 60
                        }
                    ]
                }),
            ),
        );

        // 3. scan_missing_media & relink_missing_media
        let missing = handle_rpc(
            &mut bus,
            make_req(
                3,
                "tools/call",
                json!({ "name": "scan_missing_media", "arguments": {} }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(missing["missing_count"], json!(1));

        let relinked = handle_rpc(
            &mut bus,
            make_req(
                4,
                "tools/call",
                json!({
                    "name": "relink_missing_media",
                    "arguments": { "search_dirs": [found_dir.display().to_string()] }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(relinked["ok"], json!(true));
        assert_eq!(relinked["relinked_count"], json!(1));

        // 4. auto_captions + search_transcript + remove_filler_words
        let cap_res = handle_rpc(
            &mut bus,
            make_req(
                5,
                "tools/call",
                json!({
                    "name": "auto_captions",
                    "arguments": {
                        "clip_id": "clip_1",
                        "language": "en",
                        "hint_words": ["Welcome", "um", "creators"]
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(cap_res["ok"], json!(true));
        assert_eq!(cap_res["word_count"], json!(3));

        let search = handle_rpc(
            &mut bus,
            make_req(
                6,
                "tools/call",
                json!({ "name": "search_transcript", "arguments": { "query": "creators" } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(search["count"], json!(1));

        let removed = handle_rpc(
            &mut bus,
            make_req(
                7,
                "tools/call",
                json!({ "name": "remove_filler_words", "arguments": { "clip_id": "clip_1", "ripple": true } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(removed["ok"], json!(true));
        assert_eq!(removed["removed_count"], json!(1));

        // 5. get_thumbnails returns filmstrip PNG frames
        let thumbs = handle_rpc(
            &mut bus,
            make_req(
                8,
                "tools/call",
                json!({
                    "name": "get_thumbnails",
                    "arguments": { "start_frame": 0, "end_frame": 20, "count": 3, "max_width": 80, "max_height": 45 }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(thumbs["ok"], json!(true));
        assert_eq!(thumbs["count"], json!(3));

        // 6. track_motion + auto_reframe + lint_timeline + list_ai_models
        let tracked = handle_rpc(
            &mut bus,
            make_req(
                9,
                "tools/call",
                json!({
                    "name": "track_motion",
                    "arguments": { "clip_id": "clip_1", "track_id": "mt_1", "init_x": 0.5, "init_y": 0.5, "sample_frames": 3 }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(tracked["ok"], json!(true));
        assert!(bus.timeline.motion_tracks.contains_key("mt_1"));

        let reframed = handle_rpc(
            &mut bus,
            make_req(
                10,
                "tools/call",
                json!({
                    "name": "auto_reframe",
                    "arguments": { "clip_id": "clip_1", "target_width": 1080, "target_height": 1920, "sample_step": 10 }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(reframed["ok"], json!(true));

        let lint = handle_rpc(
            &mut bus,
            make_req(
                11,
                "tools/call",
                json!({ "name": "lint_timeline", "arguments": { "sample_frames": [0, 5] } }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(lint["ok"], json!(true));

        let models = handle_rpc(
            &mut bus,
            make_req(
                12,
                "tools/call",
                json!({ "name": "list_ai_models", "arguments": {} }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(models["ok"], json!(true));
        assert_eq!(models["count"], json!(7));
    }

    #[test]
    fn rpc_m10_plan_distributed_render_query_and_errors() {
        let mut bus = CommandBus::new(Timeline::new("M10 Distributed MCP", 30, 1280, 720));
        let create = handle_rpc(
            &mut bus,
            make_req(
                1,
                "tools/call",
                json!({
                    "name": "instantiate_template",
                    "arguments": {
                        "template_id": "product-promo",
                        "id": "promo_comp"
                    }
                }),
            ),
        );
        assert!(create.error.is_none());

        let planned = handle_rpc(
            &mut bus,
            make_req(
                2,
                "tools/call",
                json!({
                    "name": "plan_distributed_render",
                    "arguments": {
                        "composition_id": "promo_comp",
                        "adapter": "aws_lambda",
                        "chunk_size": 30,
                        "max_parallel_chunks": 4,
                        "worker_memory_mb": 4096,
                        "region": "us-east-1",
                        "target": "cut-worker-fn"
                    }
                }),
            ),
        )
        .result
        .unwrap();
        assert_eq!(planned["ok"], json!(true));
        assert!(planned["plan"]["chunk_count"].as_u64().unwrap() >= 1);
        assert!(
            planned["plan"]["cost_estimate"]["total_cost_usd"]
                .as_f64()
                .unwrap()
                > 0.0
        );

        let bad_adapter = handle_rpc(
            &mut bus,
            make_req(
                3,
                "tools/call",
                json!({
                    "name": "plan_distributed_render",
                    "arguments": {
                        "composition_id": "promo_comp",
                        "adapter": "unknown_cloud"
                    }
                }),
            ),
        );
        let bad_adapter = bad_adapter.result.unwrap();
        assert_eq!(bad_adapter["ok"], json!(false));
        assert_eq!(bad_adapter["error"]["code"], json!("INVALID_ADAPTER"));
    }
}
