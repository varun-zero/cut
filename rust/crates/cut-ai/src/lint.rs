use cut_core::{ClipKind, Timeline};
use cut_render::FrameBuffer;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Diagnostic severity for visual timeline lints.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VisualLintSeverity {
    Warning,
    Error,
}

/// Categories of automated visual QA lints executed on rendered frames and timeline state.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VisualLintKind {
    BlackFrame,
    JumpCut,
    CaptionOverflow,
    SafeAreaViolation,
}

/// Configurable thresholds for visual timeline linting.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
pub struct VisualLintConfig {
    /// Mean normalized luminance below which a frame is flagged as a black frame (default `0.02`).
    pub black_luma_threshold: f64,
    /// Minimum normalized frame-to-frame difference across a same-asset cut to suspect a jump cut.
    pub jump_cut_min_delta: f64,
    /// Maximum normalized difference across a same-asset cut (above this it is a full angle change).
    pub jump_cut_max_delta: f64,
    /// Maximum recommended characters per caption line before overflow warning (default `42`).
    pub max_caption_chars_per_line: usize,
    /// Title-safe margin fraction from each canvas edge (default `0.10` = 10% broadcast title-safe).
    pub title_safe_margin: f64,
}

impl Default for VisualLintConfig {
    fn default() -> Self {
        Self {
            black_luma_threshold: 0.02,
            jump_cut_min_delta: 0.04,
            jump_cut_max_delta: 0.35,
            max_caption_chars_per_line: 42,
            title_safe_margin: 0.10,
        }
    }
}

/// Single diagnostic item returned by `lint_timeline_visuals`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct TimelineLintDiagnostic {
    pub kind: VisualLintKind,
    pub severity: VisualLintSeverity,
    pub frame: u64,
    pub clip_id: Option<String>,
    pub message: String,
    pub fix_hint: String,
}

/// Aggregated visual QA lint report for a timeline.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct VisualLintReport {
    pub total_frames_checked: usize,
    pub error_count: usize,
    pub warning_count: usize,
    pub diagnostics: Vec<TimelineLintDiagnostic>,
}

fn mean_luma_norm(frame: &FrameBuffer) -> f64 {
    let total = (frame.width as usize * frame.height as usize).max(1) as f64;
    let mut sum = 0.0;
    for px in frame.rgba.as_chunks::<4>().0 {
        sum += (0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]))
            / 255.0;
    }
    sum / total
}

fn mean_abs_diff_norm(a: &FrameBuffer, b: &FrameBuffer) -> f64 {
    let n = a.rgba.len().min(b.rgba.len());
    if n == 0 {
        return 0.0;
    }
    let mut sum = 0.0;
    let mut count: f64 = 0.0;
    for (pa, pb) in a
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.rgba.as_chunks::<4>().0.iter())
    {
        let da = (f64::from(pa[0]) - f64::from(pb[0])).abs()
            + (f64::from(pa[1]) - f64::from(pb[1])).abs()
            + (f64::from(pa[2]) - f64::from(pb[2])).abs();
        sum += da / (3.0 * 255.0);
        count += 1.0;
    }
    sum / count.max(1.0)
}

/// Lints a timeline and optional rendered frame samples for:
/// 1. Black frames (unintentional dark dropouts),
/// 2. Jump cuts (adjacent cuts on the same asset with discontinuous source frames / jarring visual delta),
/// 3. Caption overflow (lines exceeding safe character width), and
/// 4. Title/action safe-area violations on text/overlay clips.
#[must_use]
pub fn lint_timeline_visuals(
    timeline: &Timeline,
    sampled_frames: &[(u64, FrameBuffer)],
    config: &VisualLintConfig,
) -> VisualLintReport {
    let mut diagnostics = Vec::new();

    // 1. Black frame detection across sampled frames
    for (frame_idx, fb) in sampled_frames {
        let luma = mean_luma_norm(fb);
        if luma <= config.black_luma_threshold {
            diagnostics.push(TimelineLintDiagnostic {
                kind: VisualLintKind::BlackFrame,
                severity: VisualLintSeverity::Error,
                frame: *frame_idx,
                clip_id: None,
                message: format!(
                    "Black frame detected at frame {frame_idx} (mean luma {:.4} <= {:.4}).",
                    luma, config.black_luma_threshold
                ),
                fix_hint: "Close timeline gaps with close_gap or trim black leader frames."
                    .to_string(),
            });
        }
    }

    // 2. Jump cut detection across adjacent same-asset clips on video tracks
    let frame_map: std::collections::BTreeMap<u64, &FrameBuffer> =
        sampled_frames.iter().map(|(f, fb)| (*f, fb)).collect();
    for track in &timeline.tracks {
        let mut clips: Vec<_> = timeline
            .clips
            .iter()
            .filter(|c| c.track_id == track.id && c.kind == ClipKind::Media)
            .collect();
        clips.sort_by_key(|c| c.start_frame);
        for pair in clips.windows(2) {
            let left = pair[0];
            let right = pair[1];
            let touches = left.end_frame() == right.start_frame;
            if !touches || left.asset_id != right.asset_id {
                continue;
            }
            let expected_cont_in = left.source_in_frame.saturating_add(left.duration_frames);
            let source_jumped = right.source_in_frame != expected_cont_in;
            if !source_jumped {
                continue;
            }
            let cut_frame = right.start_frame;
            let visual_confirms = match (
                cut_frame.checked_sub(1).and_then(|f| frame_map.get(&f)),
                frame_map.get(&cut_frame),
            ) {
                (Some(prev_fb), Some(cur_fb)) => {
                    let delta = mean_abs_diff_norm(prev_fb, cur_fb);
                    delta >= config.jump_cut_min_delta && delta <= config.jump_cut_max_delta
                }
                _ => true,
            };
            if visual_confirms {
                diagnostics.push(TimelineLintDiagnostic {
                    kind: VisualLintKind::JumpCut,
                    severity: VisualLintSeverity::Warning,
                    frame: cut_frame,
                    clip_id: Some(right.id.clone()),
                    message: format!(
                        "Potential jump cut at frame {cut_frame} between '{}' and '{}' on same asset '{}'.",
                        left.id, right.id, left.asset_id
                    ),
                    fix_hint: "Insert a B-roll cutaway, punch-in scale change (10-15%), or smooth dissolve transition."
                        .to_string(),
                });
            }
        }
    }

    // 3. Caption overflow checks
    let max_chars = config.max_caption_chars_per_line.max(1);
    for cue in &timeline.captions {
        let longest_line = cue
            .text
            .lines()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0);
        if longest_line > max_chars {
            diagnostics.push(TimelineLintDiagnostic {
                kind: VisualLintKind::CaptionOverflow,
                severity: VisualLintSeverity::Warning,
                frame: cue.start_frame,
                clip_id: None,
                message: format!(
                    "Caption '{}' has a {longest_line}-character line exceeding safe limit ({max_chars} chars).",
                    cue.id
                ),
                fix_hint: "Split long captions into two lines or shorter timed cues using set_caption_cues."
                    .to_string(),
            });
        }
    }

    // 4. Title-safe area checks on text/overlay clips
    let half_w = f64::from(timeline.width.max(1)) * 0.5;
    let half_h = f64::from(timeline.height.max(1)) * 0.5;
    let safe_x = half_w * (1.0 - 2.0 * config.title_safe_margin.clamp(0.0, 0.45));
    let safe_y = half_h * (1.0 - 2.0 * config.title_safe_margin.clamp(0.0, 0.45));
    for clip in &timeline.clips {
        if matches!(clip.kind, ClipKind::Text | ClipKind::Shape | ClipKind::Svg) {
            let px = clip.transform.position.x.abs();
            let py = clip.transform.position.y.abs();
            if px > safe_x || py > safe_y {
                diagnostics.push(TimelineLintDiagnostic {
                    kind: VisualLintKind::SafeAreaViolation,
                    severity: VisualLintSeverity::Warning,
                    frame: clip.start_frame,
                    clip_id: Some(clip.id.clone()),
                    message: format!(
                        "Overlay clip '{}' positioned at ({:.1}, {:.1}) exceeds {:.0}% title-safe bounds (±{:.1}, ±{:.1}).",
                        clip.id,
                        clip.transform.position.x,
                        clip.transform.position.y,
                        (1.0 - 2.0 * config.title_safe_margin) * 100.0,
                        safe_x,
                        safe_y
                    ),
                    fix_hint: "Move the clip inside the title-safe margin with set_clip_params."
                        .to_string(),
                });
            }
        }
    }

    let error_count = diagnostics
        .iter()
        .filter(|d| d.severity == VisualLintSeverity::Error)
        .count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == VisualLintSeverity::Warning)
        .count();

    VisualLintReport {
        total_frames_checked: sampled_frames.len(),
        error_count,
        warning_count,
        diagnostics,
    }
}
