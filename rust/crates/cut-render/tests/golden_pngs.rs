#![forbid(unsafe_code)]
#![cfg(any(feature = "gpu", feature = "oracle"))]

//! Golden PNG regression tests for M2c.
//!
//! Regeneration command (local development ONLY; strictly disabled when `CI` is set):
//! `CUT_UPDATE_GOLDENS=1 cargo test --manifest-path rust/Cargo.toml -p cut-render --test golden_pngs`

use cut_core::{
    BlendMode, BooleanOp, Clip, ClipAudioParams, ClipColorLabel, ClipKind, ColorCurves,
    ColorGradeSpec, ColorWheels, Command, CommandBus, CompositionClipData, CornerPin, FillStyle,
    FreezeFrame, GradientStop, HslQualifier, MaskMode, MaskVertex, Point2D, ShapeBooleanLayer,
    ShapeGeometry, ShapePathOp, ShapeRevealKind, StrokeStyle, SvgData, TextAlign, TextAnimator,
    TextAnimatorPreset, TextAnimatorUnit, TextBackground, TextClipData, TextGradient, TextOnPath,
    TextShadow, TextSpan, TextSpanStyle, TextStroke, Timeline, ToneMapping, TrackKind, Transform3D,
    Transition, TransitionAlignment, TransitionKind, TrimPath, Vec3, VectorShapeData,
};
use cut_render::{
    decode_png, diff_framebuffers, encode_png, frame_hash, Compositor, FrameBuffer, FrameSource,
    ProceduralFrameSource, RenderConfig, SolidColorFrameSource,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

const MAX_CHANNEL_DIFF: u8 = 2;
const MAX_MEAN_DIFF: f64 = 0.35;

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("goldens")
        .join(format!("{name}.png"))
}

fn assert_matches_golden(name: &str, actual: &FrameBuffer) {
    let path = golden_path(name);
    let update = std::env::var("CUT_UPDATE_GOLDENS").as_deref() == Ok("1");
    let in_ci = std::env::var("CI").is_ok();

    if update && in_ci {
        panic!("Refusing to regenerate golden '{name}' while CI environment variable is set.");
    }

    if update {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create goldens dir");
        }
        let png = encode_png(actual).expect("encode golden PNG");
        std::fs::write(&path, png).expect("write golden PNG");
        return;
    }

    let bytes = std::fs::read(&path).unwrap_or_else(|e| {
        panic!(
            "Missing golden PNG {} ({e}). Regenerate locally with: CUT_UPDATE_GOLDENS=1 cargo test --manifest-path rust/Cargo.toml -p cut-render --test golden_pngs",
            path.display()
        )
    });
    let expected = decode_png(&bytes).expect("decode stored golden PNG");
    let (max_diff, mean_diff) = diff_framebuffers(actual, &expected).expect("compare framebuffers");
    assert!(
        max_diff <= MAX_CHANNEL_DIFF && mean_diff <= MAX_MEAN_DIFF,
        "Golden '{name}' mismatch: max_channel_diff={max_diff} (limit {MAX_CHANNEL_DIFF}), mean_diff={mean_diff:.4} (limit {MAX_MEAN_DIFF})"
    );
}

fn render_blend_mode_golden(name: &str, mode: BlendMode) {
    let mut bus = CommandBus::new(Timeline::new(name, 30, 128, 72));
    bus.execute_batch(
        &[
            Command::AddTrack {
                id: Some("track_v2".into()),
                name: "V2".into(),
                kind: TrackKind::Overlay,
            },
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "base".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            Command::AddClip {
                track_id: "track_v2".into(),
                asset_id: "top".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            Command::SetClipParams {
                clip_id: "clip_2".into(),
                reversed: None,
                freeze_frame: None,
                transform: None,
                frame_blending: None,
                blend_mode: Some(mode),
                motion_blur: None,
            },
        ],
        false,
    )
    .unwrap();

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 6, &mut src).unwrap();
    assert_matches_golden(name, &out.frame);
}

fn render_transform_golden(name: &str, transform: Transform3D) {
    let mut bus = CommandBus::new(Timeline::new(name, 30, 128, 72));
    bus.execute_batch(
        &[
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: None,
                freeze_frame: None,
                transform: Some(transform),
                frame_blending: None,
                blend_mode: None,
                motion_blur: None,
            },
        ],
        false,
    )
    .unwrap();

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 5, &mut src).unwrap();
    assert_matches_golden(name, &out.frame);
}

// --- 13 Blend Mode Goldens ---

#[test]
fn golden_png_blend_normal() {
    render_blend_mode_golden("blend_normal", BlendMode::Normal);
}

#[test]
fn golden_png_blend_multiply() {
    render_blend_mode_golden("blend_multiply", BlendMode::Multiply);
}

#[test]
fn golden_png_blend_screen() {
    render_blend_mode_golden("blend_screen", BlendMode::Screen);
}

#[test]
fn golden_png_blend_overlay() {
    render_blend_mode_golden("blend_overlay", BlendMode::Overlay);
}

#[test]
fn golden_png_blend_add() {
    render_blend_mode_golden("blend_add", BlendMode::Add);
}

#[test]
fn golden_png_blend_darken() {
    render_blend_mode_golden("blend_darken", BlendMode::Darken);
}

#[test]
fn golden_png_blend_lighten() {
    render_blend_mode_golden("blend_lighten", BlendMode::Lighten);
}

#[test]
fn golden_png_blend_difference() {
    render_blend_mode_golden("blend_difference", BlendMode::Difference);
}

#[test]
fn golden_png_blend_exclusion() {
    render_blend_mode_golden("blend_exclusion", BlendMode::Exclusion);
}

#[test]
fn golden_png_blend_color_dodge() {
    render_blend_mode_golden("blend_color_dodge", BlendMode::ColorDodge);
}

#[test]
fn golden_png_blend_color_burn() {
    render_blend_mode_golden("blend_color_burn", BlendMode::ColorBurn);
}

#[test]
fn golden_png_blend_soft_light() {
    render_blend_mode_golden("blend_soft_light", BlendMode::SoftLight);
}

#[test]
fn golden_png_blend_hard_light() {
    render_blend_mode_golden("blend_hard_light", BlendMode::HardLight);
}

// --- 7 Transform Goldens ---

#[test]
fn golden_png_transform_position() {
    render_transform_golden(
        "transform_position",
        Transform3D {
            position: Vec3 {
                x: 24.0,
                y: -14.0,
                z: 0.0,
            },
            ..Transform3D::default()
        },
    );
}

#[test]
fn golden_png_transform_scale() {
    render_transform_golden(
        "transform_scale",
        Transform3D {
            scale: Vec3 {
                x: 0.65,
                y: 0.75,
                z: 1.0,
            },
            ..Transform3D::default()
        },
    );
}

#[test]
fn golden_png_transform_rotation() {
    render_transform_golden(
        "transform_rotation",
        Transform3D {
            rotation_deg: Vec3 {
                x: 0.0,
                y: 0.0,
                z: 28.0,
            },
            ..Transform3D::default()
        },
    );
}

#[test]
fn golden_png_transform_anchor() {
    render_transform_golden(
        "transform_anchor",
        Transform3D {
            anchor: Point2D { x: 0.15, y: 0.2 },
            rotation_deg: Vec3 {
                x: 0.0,
                y: 0.0,
                z: 22.0,
            },
            scale: Vec3 {
                x: 0.8,
                y: 0.8,
                z: 1.0,
            },
            ..Transform3D::default()
        },
    );
}

#[test]
fn golden_png_transform_skew() {
    render_transform_golden(
        "transform_skew",
        Transform3D {
            skew: Point2D { x: 20.0, y: -12.0 },
            ..Transform3D::default()
        },
    );
}

#[test]
fn golden_png_transform_corner_pin() {
    render_transform_golden(
        "transform_corner_pin",
        Transform3D {
            corner_pin: Some(CornerPin {
                top_left: Point2D { x: 0.12, y: 0.08 },
                top_right: Point2D { x: 0.88, y: 0.18 },
                bottom_left: Point2D { x: 0.06, y: 0.92 },
                bottom_right: Point2D { x: 0.94, y: 0.82 },
            }),
            ..Transform3D::default()
        },
    );
}

#[test]
fn golden_png_transform_3d() {
    render_transform_golden(
        "transform_3d",
        Transform3D {
            rotation_deg: Vec3 {
                x: 24.0,
                y: -32.0,
                z: 8.0,
            },
            position: Vec3 {
                x: 6.0,
                y: -4.0,
                z: 140.0,
            },
            ..Transform3D::default()
        },
    );
}

// --- 7 Timeline / Clip Ops Goldens ---

#[test]
fn golden_png_nested_clip() {
    let mut bus = CommandBus::new(Timeline::new("nested", 30, 128, 72));
    bus.execute_batch(
        &[
            Command::CreateNestedSequence {
                id: Some("seq_nested".into()),
                name: "Nested".into(),
                fps: 30,
                width: 128,
                height: 72,
                tracks: vec![],
                clips: vec![Clip {
                    id: "inner_1".into(),
                    track_id: "track_v1".into(),
                    asset_id: "nested_shot".into(),
                    kind: ClipKind::Media,
                    name: "Inner".into(),
                    start_frame: 0,
                    duration_frames: 40,
                    source_in_frame: 3,
                    source_duration_frames: Some(120),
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
                    keyframes: std::collections::BTreeMap::new(),
                    time_remap: None,
                    effects: Vec::new(),
                    color_grade: None,
                    masks: Vec::new(),
                    text: None,
                    shape: None,
                    svg: None,
                    composition: None,
                    audio: ClipAudioParams::default(),
                }],
            },
            Command::AddNestedSequenceClip {
                track_id: "track_v1".into(),
                sequence_id: "seq_nested".into(),
                start_frame: 0,
                duration_frames: Some(40),
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 10, &mut src).unwrap();
    assert_matches_golden("nested_clip", &out.frame);
}

#[test]
fn golden_png_compound_clip() {
    let mut bus = CommandBus::new(Timeline::new("compound", 30, 128, 72));
    bus.execute_batch(
        &[
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "cmp_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 20,
            },
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "cmp_b".into(),
                name: None,
                start_frame: 20,
                duration_frames: 20,
            },
            Command::CreateCompoundClip {
                name: "Compound".into(),
                clip_ids: vec!["clip_1".into(), "clip_2".into()],
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 25, &mut src).unwrap();
    assert_matches_golden("compound_clip", &out.frame);
}

#[test]
fn golden_png_reverse() {
    let mut bus = CommandBus::new(Timeline::new("reverse", 30, 128, 72));
    bus.execute_batch(
        &[
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 40,
            },
            Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: Some(true),
                freeze_frame: None,
                transform: None,
                frame_blending: None,
                blend_mode: None,
                motion_blur: None,
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 5, &mut src).unwrap();
    assert_matches_golden("reverse", &out.frame);
}

#[test]
fn golden_png_freeze() {
    let mut bus = CommandBus::new(Timeline::new("freeze", 30, 128, 72));
    bus.execute_batch(
        &[
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 40,
            },
            Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: None,
                freeze_frame: Some(Some(FreezeFrame {
                    source_frame: 12,
                    hold_frames: 25,
                })),
                transform: None,
                frame_blending: None,
                blend_mode: None,
                motion_blur: None,
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 20, &mut src).unwrap();
    assert_matches_golden("freeze", &out.frame);
}

#[test]
fn golden_png_frame_blending() {
    let mut bus = CommandBus::new(Timeline::new("fblend", 30, 128, 72));
    bus.execute_batch(
        &[
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 40,
            },
            Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: None,
                freeze_frame: None,
                transform: None,
                frame_blending: Some(true),
                blend_mode: None,
                motion_blur: None,
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 8, &mut src).unwrap();
    assert_matches_golden("frame_blending", &out.frame);
}

#[test]
fn golden_png_fade() {
    let mut bus = CommandBus::new(Timeline::new("fade", 30, 128, 72));
    bus.execute_batch(
        &[
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 40,
            },
            Command::SetTransition {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                kind: TransitionKind::Fade,
                duration_frames: 20,
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 7, &mut src).unwrap();
    assert_matches_golden("fade", &out.frame);
}

#[test]
fn golden_png_dissolve() {
    let mut bus = CommandBus::new(Timeline::new("dissolve", 30, 128, 72));
    bus.execute_batch(
        &[
            Command::AddTrack {
                id: Some("track_v2".into()),
                name: "V2".into(),
                kind: TrackKind::Overlay,
            },
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 40,
            },
            Command::AddClip {
                track_id: "track_v2".into(),
                asset_id: "b".into(),
                name: None,
                start_frame: 0,
                duration_frames: 40,
            },
            Command::SetTransition {
                clip_id: "clip_2".into(),
                edge: "in".into(),
                kind: TransitionKind::Dissolve,
                duration_frames: 20,
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src: Box<dyn FrameSource> = Box::new(SolidColorFrameSource::new(vec![
        ("a".into(), [210, 60, 40, 255]),
        ("b".into(), [40, 180, 220, 255]),
    ]));
    let out = comp.render_frame(&bus.timeline, 9, src.as_mut()).unwrap();
    assert_matches_golden("dissolve", &out.frame);
}

// --- M3a: 13 Built-In Effect Goldens ---

fn render_effect_golden(golden_name: &str, effect_id: &str, params: &[(&str, f64)]) {
    let mut bus = CommandBus::new(Timeline::new(golden_name, 30, 128, 72));
    let mut param_map = std::collections::BTreeMap::new();
    for &(k, v) in params {
        param_map.insert(k.to_string(), v);
    }
    bus.execute_batch(
        &[
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_golden".into()),
                effect_id: effect_id.into(),
                params: param_map,
                mix: Some(1.0),
                enabled: Some(true),
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 6, &mut src).unwrap();
    assert_matches_golden(golden_name, &out.frame);
}

fn render_color_grade_golden(golden_name: &str, grade: ColorGradeSpec) {
    let mut bus = CommandBus::new(Timeline::new(golden_name, 30, 128, 72));
    bus.execute_batch(
        &[
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            Command::SetColorGrade {
                clip_id: "clip_1".into(),
                color_grade: Some(grade),
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 6, &mut src).unwrap();
    assert_matches_golden(golden_name, &out.frame);
}

#[test]
fn golden_png_fx_gaussian_blur() {
    render_effect_golden("fx_gaussian_blur", "gaussian_blur", &[("radius", 6.0)]);
}

#[test]
fn golden_png_fx_directional_blur() {
    render_effect_golden(
        "fx_directional_blur",
        "directional_blur",
        &[("radius", 8.0), ("angle_deg", 35.0)],
    );
}

#[test]
fn golden_png_fx_radial_blur() {
    render_effect_golden(
        "fx_radial_blur",
        "radial_blur",
        &[("strength", 16.0), ("center_x", 0.5), ("center_y", 0.5)],
    );
}

#[test]
fn golden_png_fx_zoom_blur() {
    render_effect_golden(
        "fx_zoom_blur",
        "zoom_blur",
        &[("strength", 0.28), ("center_x", 0.5), ("center_y", 0.5)],
    );
}

#[test]
fn golden_png_fx_box_blur() {
    render_effect_golden("fx_box_blur", "box_blur", &[("radius", 4.0)]);
}

#[test]
fn golden_png_fx_sharpen() {
    render_effect_golden("fx_sharpen", "sharpen", &[("amount", 1.2), ("radius", 1.0)]);
}

#[test]
fn golden_png_fx_glow() {
    render_effect_golden(
        "fx_glow",
        "glow",
        &[("threshold", 0.45), ("intensity", 1.3), ("radius", 6.0)],
    );
}

#[test]
fn golden_png_fx_vignette() {
    render_effect_golden(
        "fx_vignette",
        "vignette",
        &[("strength", 0.75), ("radius", 0.45), ("softness", 0.45)],
    );
}

#[test]
fn golden_png_fx_film_grain() {
    render_effect_golden(
        "fx_film_grain",
        "film_grain",
        &[("amount", 0.25), ("size", 1.5), ("seed", 1337.0)],
    );
}

#[test]
fn golden_png_fx_chromatic_aberration() {
    render_effect_golden(
        "fx_chromatic_aberration",
        "chromatic_aberration",
        &[("amount", 5.0), ("angle_deg", 15.0), ("radial", 1.0)],
    );
}

#[test]
fn golden_png_fx_glitch() {
    render_effect_golden(
        "fx_glitch",
        "glitch",
        &[("amount", 0.55), ("block_size", 8.0), ("seed", 77.0)],
    );
}

#[test]
fn golden_png_fx_pixelate() {
    render_effect_golden("fx_pixelate", "pixelate", &[("pixel_size", 8.0)]);
}

#[test]
fn golden_png_fx_halftone() {
    render_effect_golden(
        "fx_halftone",
        "halftone",
        &[("dot_size", 6.0), ("angle_deg", 30.0), ("contrast", 1.2)],
    );
}

// --- M3a: 3 Color Grading Goldens ---

#[test]
fn golden_png_color_wheels() {
    render_color_grade_golden(
        "color_wheels",
        ColorGradeSpec {
            tone_mapping: ToneMapping::AcesFit,
            wheels: ColorWheels {
                lift: [0.02, -0.01, -0.02],
                gamma: [1.08, 1.0, 0.92],
                gain: [1.18, 1.04, 0.88],
                offset: [0.01, 0.0, -0.01],
            },
            ..ColorGradeSpec::default()
        },
    );
}

#[test]
fn golden_png_color_curves() {
    render_color_grade_golden(
        "color_curves",
        ColorGradeSpec {
            curves: ColorCurves {
                rgb: vec![
                    Point2D { x: 0.0, y: 0.0 },
                    Point2D { x: 0.25, y: 0.16 },
                    Point2D { x: 0.75, y: 0.86 },
                    Point2D { x: 1.0, y: 1.0 },
                ],
                red: vec![
                    Point2D { x: 0.0, y: 0.0 },
                    Point2D { x: 0.5, y: 0.58 },
                    Point2D { x: 1.0, y: 1.0 },
                ],
                blue: vec![
                    Point2D { x: 0.0, y: 0.0 },
                    Point2D { x: 0.5, y: 0.42 },
                    Point2D { x: 1.0, y: 1.0 },
                ],
                ..ColorCurves::default()
            },
            ..ColorGradeSpec::default()
        },
    );
}

#[test]
fn golden_png_color_hsl_qualifier() {
    render_color_grade_golden(
        "color_hsl_qualifier",
        ColorGradeSpec {
            qualifier: Some(HslQualifier {
                enabled: true,
                hue_center: 50.0,
                hue_width: 60.0,
                sat_min: 0.15,
                sat_max: 1.0,
                luma_min: 0.05,
                luma_max: 0.98,
                softness: 0.15,
                hue_shift: 120.0,
                sat_scale: 1.35,
                luma_offset: 0.05,
            }),
            ..ColorGradeSpec::default()
        },
    );
}

// ============================================================================
// M3b: Transitions (0%, 50%, 100% Goldens + Custom WGSL + Alignment)
// ============================================================================

fn transition_test_frames(width: u32, height: u32) -> (FrameBuffer, FrameBuffer) {
    let mut src = ProceduralFrameSource;
    let a = src.sample_frame("tr_scene_alpha", 4, width, height);
    let b = src.sample_frame("tr_scene_beta", 19, width, height);
    (a, b)
}

fn assert_transition_goldens_0_50_100(name: &str, transition: Transition) {
    let (a, b) = transition_test_frames(128, 72);
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();

    let out_0 = comp
        .render_transition_pair(&a, &b, &transition, 0.0, 0)
        .unwrap();
    let out_50 = comp
        .render_transition_pair(&a, &b, &transition, 0.5, 10)
        .unwrap();
    let out_100 = comp
        .render_transition_pair(&a, &b, &transition, 1.0, 20)
        .unwrap();

    // Endpoints must match A at 0% and B at 100% within tolerance.
    let (d0, m0) = diff_framebuffers(&out_0.frame, &a).unwrap();
    assert!(
        d0 <= MAX_CHANNEL_DIFF && m0 <= MAX_MEAN_DIFF,
        "Transition '{name}' at 0% diverged from A: max={d0}, mean={m0:.4}"
    );
    let (d1, m1) = diff_framebuffers(&out_100.frame, &b).unwrap();
    assert!(
        d1 <= MAX_CHANNEL_DIFF && m1 <= MAX_MEAN_DIFF,
        "Transition '{name}' at 100% diverged from B: max={d1}, mean={m1:.4}"
    );

    assert_matches_golden(&format!("m3b_tr_{name}_0"), &out_0.frame);
    assert_matches_golden(&format!("m3b_tr_{name}_50"), &out_50.frame);
    assert_matches_golden(&format!("m3b_tr_{name}_100"), &out_100.frame);
}

fn make_transition(kind: TransitionKind) -> Transition {
    Transition {
        kind,
        duration_frames: 20,
        alignment: TransitionAlignment::Center,
        angle_deg: 25.0,
        color: [0.05, 0.08, 0.18, 1.0],
        shape: ShapeRevealKind::Circle,
        custom_id: None,
        params: BTreeMap::new(),
    }
}

#[test]
fn golden_png_m3b_tr_wipe_linear() {
    assert_transition_goldens_0_50_100("wipe_linear", make_transition(TransitionKind::WipeLinear));
}

#[test]
fn golden_png_m3b_tr_wipe_radial() {
    assert_transition_goldens_0_50_100("wipe_radial", make_transition(TransitionKind::WipeRadial));
}

#[test]
fn golden_png_m3b_tr_wipe_clock() {
    assert_transition_goldens_0_50_100("wipe_clock", make_transition(TransitionKind::WipeClock));
}

#[test]
fn golden_png_m3b_tr_wipe_iris() {
    assert_transition_goldens_0_50_100("wipe_iris", make_transition(TransitionKind::WipeIris));
}

#[test]
fn golden_png_m3b_tr_wipe_barn() {
    assert_transition_goldens_0_50_100("wipe_barn", make_transition(TransitionKind::WipeBarn));
}

#[test]
fn golden_png_m3b_tr_slide() {
    assert_transition_goldens_0_50_100("slide", make_transition(TransitionKind::Slide));
}

#[test]
fn golden_png_m3b_tr_push() {
    assert_transition_goldens_0_50_100("push", make_transition(TransitionKind::Push));
}

#[test]
fn golden_png_m3b_tr_zoom() {
    assert_transition_goldens_0_50_100("zoom", make_transition(TransitionKind::Zoom));
}

#[test]
fn golden_png_m3b_tr_spin() {
    assert_transition_goldens_0_50_100("spin", make_transition(TransitionKind::Spin));
}

#[test]
fn golden_png_m3b_tr_cube() {
    assert_transition_goldens_0_50_100("cube", make_transition(TransitionKind::Cube));
}

#[test]
fn golden_png_m3b_tr_page_peel() {
    assert_transition_goldens_0_50_100("page_peel", make_transition(TransitionKind::PagePeel));
}

#[test]
fn golden_png_m3b_tr_dip_to_color() {
    assert_transition_goldens_0_50_100("dip_to_color", make_transition(TransitionKind::DipToColor));
}

#[test]
fn golden_png_m3b_tr_glitch() {
    assert_transition_goldens_0_50_100("glitch", make_transition(TransitionKind::Glitch));
}

#[test]
fn golden_png_m3b_tr_flash() {
    assert_transition_goldens_0_50_100("flash", make_transition(TransitionKind::Flash));
}

#[test]
fn golden_png_m3b_tr_whip_pan() {
    assert_transition_goldens_0_50_100("whip_pan", make_transition(TransitionKind::WhipPan));
}

#[test]
fn golden_png_m3b_tr_blur() {
    assert_transition_goldens_0_50_100("blur", make_transition(TransitionKind::Blur));
}

#[test]
fn golden_png_m3b_tr_shape_reveal_circle() {
    let mut tr = make_transition(TransitionKind::ShapeReveal);
    tr.shape = ShapeRevealKind::Circle;
    assert_transition_goldens_0_50_100("shape_reveal_circle", tr);
}

#[test]
fn golden_png_m3b_tr_shape_reveal_diamond() {
    let mut tr = make_transition(TransitionKind::ShapeReveal);
    tr.shape = ShapeRevealKind::Diamond;
    assert_transition_goldens_0_50_100("shape_reveal_diamond", tr);
}

#[test]
fn golden_png_m3b_tr_shape_reveal_heart() {
    let mut tr = make_transition(TransitionKind::ShapeReveal);
    tr.shape = ShapeRevealKind::Heart;
    assert_transition_goldens_0_50_100("shape_reveal_heart", tr);
}

#[test]
fn golden_png_m3b_tr_shape_reveal_star() {
    let mut tr = make_transition(TransitionKind::ShapeReveal);
    tr.shape = ShapeRevealKind::Star;
    assert_transition_goldens_0_50_100("shape_reveal_star", tr);
}

#[test]
fn m3b_timeline_transition_alignment_start_center_end_and_custom_wgsl() {
    let mut src = SolidColorFrameSource::new(vec![
        ("red".into(), [220, 40, 40, 255]),
        ("blue".into(), [40, 80, 220, 255]),
    ]);
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();

    // Register a custom WGSL transition through TransitionRegistry.
    let mut reg = comp.transition_registry().clone();
    reg.register(
        cut_fx::TransitionManifest {
            id: "custom_checker".into(),
            name: "Custom Checker".into(),
            params: vec![],
        },
        r#"
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, };
@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    let p = positions[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}
struct TransitionUniforms { frame_info: vec4<f32>, control: vec4<f32>, color: vec4<f32>, p0: vec4<f32>, };
@group(0) @binding(0) var<uniform> u: TransitionUniforms;
@group(0) @binding(1) var tex_a: texture_2d<f32>;
@group(0) @binding(2) var tex_b: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;
@fragment
fn fs_transition(in: VsOut) -> @location(0) vec4<f32> {
    let a = textureSampleLevel(tex_a, lin_sampler, in.uv, 0.0);
    let b = textureSampleLevel(tex_b, lin_sampler, in.uv, 0.0);
    let t = clamp(u.control.x, 0.0, 1.0);
    return mix(a, b, t);
}
"#,
    )
    .unwrap();
    comp.set_transition_registry(reg);

    // Verify Start, Center, End alignments shift the active transition window on timeline.
    for (alignment, active_frame, outside_frame_is_a) in [
        (TransitionAlignment::Start, 32u64, 28u64),
        (TransitionAlignment::Center, 29u64, 20u64),
        (TransitionAlignment::End, 24u64, 15u64),
    ] {
        let mut bus = CommandBus::new(Timeline::new("tr_align", 30, 64, 64));
        bus.execute_batch(
            &[
                Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "red".into(),
                    name: None,
                    start_frame: 0,
                    duration_frames: 30,
                },
                Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "blue".into(),
                    name: None,
                    start_frame: 30,
                    duration_frames: 30,
                },
            ],
            false,
        )
        .unwrap();
        // Give clips generous handles before configuring transition so Center/End handle checks pass.
        bus.timeline.clips[0].source_duration_frames = Some(120);
        bus.timeline.clips[1].source_in_frame = 20;
        bus.timeline.clips[1].source_duration_frames = Some(120);
        bus.execute(
            &Command::ConfigureTransition {
                clip_id: "clip_2".into(),
                edge: "in".into(),
                kind: TransitionKind::WipeLinear,
                duration_frames: 10,
                alignment: Some(alignment),
                angle_deg: Some(0.0),
                color: None,
                shape: None,
                custom_id: None,
                params: None,
            },
            false,
        )
        .unwrap();

        let mid = comp
            .render_frame(&bus.timeline, active_frame, &mut src)
            .unwrap();
        let before = comp
            .render_frame(&bus.timeline, outside_frame_is_a, &mut src)
            .unwrap();
        assert_ne!(frame_hash(&mid.frame), frame_hash(&before.frame));
    }

    // Exercise custom WGSL transition via render_transition_pair.
    let (a, b) = transition_test_frames(64, 36);
    let mut custom_tr = make_transition(TransitionKind::Custom);
    custom_tr.custom_id = Some("custom_checker".into());
    let out = comp
        .render_transition_pair(&a, &b, &custom_tr, 0.5, 5)
        .unwrap();
    assert_ne!(frame_hash(&out.frame), frame_hash(&a));
    assert_ne!(frame_hash(&out.frame), frame_hash(&b));
}

// ============================================================================
// M3b: Masks (Bezier, Feather, Expand, Invert, Opacity, Add/Sub/Int, Keyframed, Effect-Aware)
// ============================================================================

fn rect_mask_vertices(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<MaskVertex> {
    vec![
        MaskVertex::corner(x0, y0),
        MaskVertex::corner(x1, y0),
        MaskVertex::corner(x1, y1),
        MaskVertex::corner(x0, y1),
    ]
}

fn bezier_oval_vertices() -> Vec<MaskVertex> {
    let k = 0.18;
    vec![
        MaskVertex {
            position: Point2D { x: 0.5, y: 0.18 },
            in_handle: Point2D {
                x: 0.5 - k,
                y: 0.18,
            },
            out_handle: Point2D {
                x: 0.5 + k,
                y: 0.18,
            },
        },
        MaskVertex {
            position: Point2D { x: 0.82, y: 0.5 },
            in_handle: Point2D {
                x: 0.82,
                y: 0.5 - k,
            },
            out_handle: Point2D {
                x: 0.82,
                y: 0.5 + k,
            },
        },
        MaskVertex {
            position: Point2D { x: 0.5, y: 0.82 },
            in_handle: Point2D {
                x: 0.5 + k,
                y: 0.82,
            },
            out_handle: Point2D {
                x: 0.5 - k,
                y: 0.82,
            },
        },
        MaskVertex {
            position: Point2D { x: 0.18, y: 0.5 },
            in_handle: Point2D {
                x: 0.18,
                y: 0.5 + k,
            },
            out_handle: Point2D {
                x: 0.18,
                y: 0.5 - k,
            },
        },
    ]
}

fn make_masked_two_track_bus(name: &str) -> CommandBus {
    let mut bus = CommandBus::new(Timeline::new(name, 30, 128, 72));
    bus.execute_batch(
        &[
            Command::AddTrack {
                id: Some("track_v2".into()),
                name: "V2".into(),
                kind: TrackKind::Overlay,
            },
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "bg_base".into(),
                name: None,
                start_frame: 0,
                duration_frames: 40,
            },
            Command::AddClip {
                track_id: "track_v2".into(),
                asset_id: "fg_shot".into(),
                name: None,
                start_frame: 0,
                duration_frames: 40,
            },
        ],
        false,
    )
    .unwrap();
    bus
}

#[test]
fn golden_png_m3b_mask_bezier() {
    let mut bus = make_masked_two_track_bus("mask_bezier");
    bus.execute(
        &Command::AddMask {
            clip_id: "clip_2".into(),
            mask_id: Some("m1".into()),
            name: Some("Oval".into()),
            vertices: bezier_oval_vertices(),
            closed: Some(true),
            feather: Some(0.0),
            expand: Some(0.0),
            invert: Some(false),
            opacity: Some(1.0),
            mode: Some(MaskMode::Add),
            enabled: Some(true),
            effects_only: Some(false),
        },
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 5, &mut src).unwrap();
    assert_matches_golden("m3b_mask_bezier", &out.frame);
}

#[test]
fn golden_png_m3b_mask_feather() {
    let mut bus = make_masked_two_track_bus("mask_feather");
    bus.execute(
        &Command::AddMask {
            clip_id: "clip_2".into(),
            mask_id: Some("m1".into()),
            name: None,
            vertices: rect_mask_vertices(0.25, 0.2, 0.75, 0.8),
            closed: Some(true),
            feather: Some(8.0),
            expand: Some(0.0),
            invert: Some(false),
            opacity: Some(1.0),
            mode: Some(MaskMode::Add),
            enabled: Some(true),
            effects_only: Some(false),
        },
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 5, &mut src).unwrap();
    assert_matches_golden("m3b_mask_feather", &out.frame);
}

#[test]
fn golden_png_m3b_mask_expand() {
    let mut bus = make_masked_two_track_bus("mask_expand");
    bus.execute(
        &Command::AddMask {
            clip_id: "clip_2".into(),
            mask_id: Some("m1".into()),
            name: None,
            vertices: rect_mask_vertices(0.32, 0.3, 0.68, 0.7),
            closed: Some(true),
            feather: Some(0.0),
            expand: Some(10.0),
            invert: Some(false),
            opacity: Some(1.0),
            mode: Some(MaskMode::Add),
            enabled: Some(true),
            effects_only: Some(false),
        },
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 5, &mut src).unwrap();
    assert_matches_golden("m3b_mask_expand", &out.frame);
}

#[test]
fn golden_png_m3b_mask_invert() {
    let mut bus = make_masked_two_track_bus("mask_invert");
    bus.execute(
        &Command::AddMask {
            clip_id: "clip_2".into(),
            mask_id: Some("m1".into()),
            name: None,
            vertices: rect_mask_vertices(0.28, 0.22, 0.72, 0.78),
            closed: Some(true),
            feather: Some(0.0),
            expand: Some(0.0),
            invert: Some(true),
            opacity: Some(1.0),
            mode: Some(MaskMode::Add),
            enabled: Some(true),
            effects_only: Some(false),
        },
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 5, &mut src).unwrap();
    assert_matches_golden("m3b_mask_invert", &out.frame);
}

#[test]
fn golden_png_m3b_mask_opacity() {
    let mut bus = make_masked_two_track_bus("mask_opacity");
    bus.execute(
        &Command::AddMask {
            clip_id: "clip_2".into(),
            mask_id: Some("m1".into()),
            name: None,
            vertices: rect_mask_vertices(0.2, 0.15, 0.8, 0.85),
            closed: Some(true),
            feather: Some(0.0),
            expand: Some(0.0),
            invert: Some(false),
            opacity: Some(0.45),
            mode: Some(MaskMode::Add),
            enabled: Some(true),
            effects_only: Some(false),
        },
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 5, &mut src).unwrap();
    assert_matches_golden("m3b_mask_opacity", &out.frame);
}

#[test]
fn golden_png_m3b_mask_add_subtract_intersect() {
    for (name, second_mode) in [
        ("m3b_mask_add", MaskMode::Add),
        ("m3b_mask_subtract", MaskMode::Subtract),
        ("m3b_mask_intersect", MaskMode::Intersect),
    ] {
        let mut bus = make_masked_two_track_bus(name);
        bus.execute_batch(
            &[
                Command::AddMask {
                    clip_id: "clip_2".into(),
                    mask_id: Some("m1".into()),
                    name: None,
                    vertices: rect_mask_vertices(0.15, 0.18, 0.65, 0.82),
                    closed: Some(true),
                    feather: Some(0.0),
                    expand: Some(0.0),
                    invert: Some(false),
                    opacity: Some(1.0),
                    mode: Some(MaskMode::Add),
                    enabled: Some(true),
                    effects_only: Some(false),
                },
                Command::AddMask {
                    clip_id: "clip_2".into(),
                    mask_id: Some("m2".into()),
                    name: None,
                    vertices: rect_mask_vertices(0.35, 0.25, 0.85, 0.75),
                    closed: Some(true),
                    feather: Some(0.0),
                    expand: Some(0.0),
                    invert: Some(false),
                    opacity: Some(1.0),
                    mode: Some(second_mode),
                    enabled: Some(true),
                    effects_only: Some(false),
                },
            ],
            false,
        )
        .unwrap();
        let mut comp = Compositor::new(RenderConfig::default()).unwrap();
        let mut src = ProceduralFrameSource;
        let out = comp.render_frame(&bus.timeline, 5, &mut src).unwrap();
        assert_matches_golden(name, &out.frame);
    }
}

#[test]
fn golden_png_m3b_mask_keyframed() {
    let mut bus = make_masked_two_track_bus("mask_kf");
    bus.execute_batch(
        &[
            Command::AddMask {
                clip_id: "clip_2".into(),
                mask_id: Some("m1".into()),
                name: None,
                vertices: rect_mask_vertices(0.1, 0.2, 0.4, 0.8),
                closed: Some(true),
                feather: Some(0.0),
                expand: Some(0.0),
                invert: Some(false),
                opacity: Some(1.0),
                mode: Some(MaskMode::Add),
                enabled: Some(true),
                effects_only: Some(false),
            },
            Command::SetMaskKeyframe {
                clip_id: "clip_2".into(),
                mask_id: "m1".into(),
                frame: 0,
                vertices: rect_mask_vertices(0.1, 0.2, 0.4, 0.8),
                closed: Some(true),
            },
            Command::SetMaskKeyframe {
                clip_id: "clip_2".into(),
                mask_id: "m1".into(),
                frame: 20,
                vertices: rect_mask_vertices(0.6, 0.2, 0.9, 0.8),
                closed: Some(true),
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out_0 = comp.render_frame(&bus.timeline, 0, &mut src).unwrap();
    let out_20 = comp.render_frame(&bus.timeline, 20, &mut src).unwrap();
    assert_ne!(frame_hash(&out_0.frame), frame_hash(&out_20.frame));
    assert_matches_golden("m3b_mask_keyframed_f0", &out_0.frame);
    assert_matches_golden("m3b_mask_keyframed_f20", &out_20.frame);
}

#[test]
fn golden_png_m3b_mask_effects_honor_mask() {
    let mut bus_plain = CommandBus::new(Timeline::new("fx_mask_plain", 30, 128, 72));
    bus_plain
        .execute(
            &Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            false,
        )
        .unwrap();

    let mut bus = bus_plain.clone();
    let mut params = BTreeMap::new();
    params.insert("pixel_size".to_string(), 10.0);
    bus.execute_batch(
        &[
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_pix".into()),
                effect_id: "pixelate".into(),
                params,
                mix: Some(1.0),
                enabled: Some(true),
            },
            Command::AddMask {
                clip_id: "clip_1".into(),
                mask_id: Some("m_fx".into()),
                name: Some("FX Region".into()),
                vertices: rect_mask_vertices(0.3, 0.2, 0.7, 0.8),
                closed: Some(true),
                feather: Some(0.0),
                expand: Some(0.0),
                invert: Some(false),
                opacity: Some(1.0),
                mode: Some(MaskMode::Add),
                enabled: Some(true),
                effects_only: Some(true),
            },
        ],
        false,
    )
    .unwrap();

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let plain = comp.render_frame(&bus_plain.timeline, 6, &mut src).unwrap();
    let masked = comp.render_frame(&bus.timeline, 6, &mut src).unwrap();

    // Pixels outside the mask (top-left corner 4,4) must match un-effected clip within tolerance.
    let corner_idx = ((4 * 128 + 4) * 4) as usize;
    for ch in 0..3 {
        let diff = plain.frame.rgba[corner_idx + ch].abs_diff(masked.frame.rgba[corner_idx + ch]);
        assert!(
            diff <= 2,
            "Pixel outside effects_only mask was altered: ch={ch}, diff={diff}"
        );
    }
    // Overall frame must differ from plain because center is pixelated.
    assert_ne!(frame_hash(&plain.frame), frame_hash(&masked.frame));
    assert_matches_golden("m3b_mask_effect_aware", &masked.frame);
}

// ============================================================================
// M3b: Adjustment Layers (Golden + Upper Tracks Unaffected Test)
// ============================================================================

#[test]
fn golden_png_m3b_adjustment_layer_and_upper_tracks_unaffected() {
    let build = |with_adjustment: bool| -> Timeline {
        let mut bus = CommandBus::new(Timeline::new("adj_test", 30, 128, 72));
        bus.execute_batch(
            &[
                Command::AddTrack {
                    id: Some("track_v2".into()),
                    name: "V2 Adjustment".into(),
                    kind: TrackKind::Overlay,
                },
                Command::AddTrack {
                    id: Some("track_v3".into()),
                    name: "V3 Top".into(),
                    kind: TrackKind::Overlay,
                },
                Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "base_bg".into(),
                    name: None,
                    start_frame: 0,
                    duration_frames: 40,
                },
                Command::AddClip {
                    track_id: "track_v3".into(),
                    asset_id: "top_badge".into(),
                    name: None,
                    start_frame: 0,
                    duration_frames: 40,
                },
                Command::SetClipParams {
                    clip_id: "clip_2".into(),
                    reversed: None,
                    freeze_frame: None,
                    transform: Some(Transform3D {
                        position: Vec3 {
                            x: -36.0,
                            y: -18.0,
                            z: 0.0,
                        },
                        scale: Vec3 {
                            x: 0.35,
                            y: 0.35,
                            z: 1.0,
                        },
                        ..Transform3D::default()
                    }),
                    frame_blending: None,
                    blend_mode: None,
                    motion_blur: None,
                },
            ],
            false,
        )
        .unwrap();

        if with_adjustment {
            let mut fx_params = BTreeMap::new();
            fx_params.insert("strength".to_string(), 0.7);
            fx_params.insert("radius".to_string(), 0.35);
            fx_params.insert("softness".to_string(), 0.35);
            bus.execute_batch(
                &[
                    Command::AddAdjustmentClip {
                        track_id: "track_v2".into(),
                        name: Some("Warm Grade + Vignette".into()),
                        start_frame: 0,
                        duration_frames: 40,
                    },
                    Command::SetColorGrade {
                        clip_id: "clip_3".into(),
                        color_grade: Some(ColorGradeSpec {
                            wheels: ColorWheels {
                                gain: [1.35, 0.95, 0.65],
                                ..ColorWheels::default()
                            },
                            ..ColorGradeSpec::default()
                        }),
                    },
                    Command::ApplyEffect {
                        clip_id: "clip_3".into(),
                        instance_id: Some("adj_vig".into()),
                        effect_id: "vignette".into(),
                        params: fx_params,
                        mix: Some(1.0),
                        enabled: Some(true),
                    },
                ],
                false,
            )
            .unwrap();
        }
        bus.timeline
    };

    let tl_with = build(true);
    let tl_without = build(false);

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = SolidColorFrameSource::new(vec![
        ("base_bg".into(), [120, 140, 190, 255]),
        ("top_badge".into(), [40, 210, 120, 255]),
    ]);

    let out_with = comp.render_frame(&tl_with, 10, &mut src).unwrap();
    let out_without = comp.render_frame(&tl_without, 10, &mut src).unwrap();

    // Region covered by V3 top_badge (top-left interior around x=28, y=18) must be unaffected by V2 adjustment!
    for y in 12..24 {
        for x in 16..38 {
            let idx = ((y * 128 + x) * 4) as usize;
            for ch in 0..4 {
                assert_eq!(
                    out_with.frame.rgba[idx + ch],
                    out_without.frame.rgba[idx + ch],
                    "Clip on track above adjustment layer was affected at ({x},{y}) ch={ch}"
                );
            }
        }
    }

    // Region showing V1 base_bg (bottom-right around x=100, y=55) MUST be altered by V2 adjustment!
    let bg_idx = ((55 * 128 + 100) * 4) as usize;
    assert_ne!(
        &out_with.frame.rgba[bg_idx..bg_idx + 3],
        &out_without.frame.rgba[bg_idx..bg_idx + 3],
        "Adjustment layer did not affect clip on track below"
    );

    assert_matches_golden("m3b_adjustment_layer", &out_with.frame);
}

// ============================================================================
// M3b: Rich Text Goldens (cosmic-text via cut-gfx)
// ============================================================================

fn render_text_golden(name: &str, text: TextClipData, frame: u64) -> FrameBuffer {
    let mut bus = CommandBus::new(Timeline::new(name, 30, 256, 128));
    bus.execute(
        &Command::AddText {
            track_id: "track_v1".into(),
            name: Some(name.into()),
            start_frame: 0,
            duration_frames: 60,
            text,
        },
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, frame, &mut src).unwrap();
    assert_matches_golden(name, &out.frame);
    out.frame
}

#[test]
fn golden_png_m3b_text_multistyle_tracking_leading_opentype() {
    let text = TextClipData {
        spans: vec![
            TextSpan {
                text: "CUT ".into(),
                style: TextSpanStyle {
                    color: Some([1.0, 0.35, 0.25, 1.0]),
                    weight: Some(700),
                    tracking: Some(2.5),
                    opentype_features: vec!["liga".into(), "kern".into()],
                    ..TextSpanStyle::default()
                },
            },
            TextSpan {
                text: "Engine\n".into(),
                style: TextSpanStyle {
                    color: Some([0.3, 0.85, 1.0, 1.0]),
                    italic: Some(true),
                    ..TextSpanStyle::default()
                },
            },
            TextSpan {
                text: "M3b Text".into(),
                style: TextSpanStyle {
                    font_size: Some(22.0),
                    color: Some([0.95, 0.95, 0.95, 1.0]),
                    ..TextSpanStyle::default()
                },
            },
        ],
        font_size: 32.0,
        leading: 1.35,
        align: TextAlign::Center,
        ..TextClipData::default()
    };
    render_text_golden("m3b_text_multistyle_opentype", text, 0);
}

#[test]
fn golden_png_m3b_text_stroke_shadow_background() {
    let text = TextClipData {
        spans: vec![TextSpan {
            text: "STUDIO".into(),
            style: TextSpanStyle::default(),
        }],
        font_size: 38.0,
        color: [1.0, 0.95, 0.4, 1.0],
        align: TextAlign::Center,
        stroke: Some(TextStroke {
            color: [0.1, 0.1, 0.15, 1.0],
            width: 3.0,
        }),
        shadow: Some(TextShadow {
            color: [0.0, 0.0, 0.0, 0.8],
            offset_x: 4.0,
            offset_y: 4.0,
            blur: 3.0,
        }),
        background: Some(TextBackground {
            color: [0.12, 0.22, 0.45, 0.92],
            padding_x: 14.0,
            padding_y: 10.0,
            corner_radius: 10.0,
        }),
        ..TextClipData::default()
    };
    render_text_golden("m3b_text_stroke_shadow_bg", text, 0);
}

#[test]
fn golden_png_m3b_text_gradient_fill() {
    let text = TextClipData {
        spans: vec![TextSpan {
            text: "GRADIENT".into(),
            style: TextSpanStyle::default(),
        }],
        font_size: 40.0,
        align: TextAlign::Center,
        gradient_fill: Some(TextGradient {
            angle_deg: 25.0,
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: [1.0, 0.2, 0.5, 1.0],
                },
                GradientStop {
                    offset: 0.5,
                    color: [1.0, 0.85, 0.2, 1.0],
                },
                GradientStop {
                    offset: 1.0,
                    color: [0.15, 0.85, 1.0, 1.0],
                },
            ],
        }),
        ..TextClipData::default()
    };
    render_text_golden("m3b_text_gradient", text, 0);
}

#[test]
fn golden_png_m3b_text_autofit_align() {
    let text = TextClipData {
        spans: vec![TextSpan {
            text: "Auto-Fit Bounded Title Box".into(),
            style: TextSpanStyle::default(),
        }],
        font_size: 44.0,
        align: TextAlign::Right,
        box_width: Some(190.0),
        box_height: Some(72.0),
        auto_fit: true,
        background: Some(TextBackground {
            color: [0.18, 0.16, 0.28, 0.85],
            padding_x: 8.0,
            padding_y: 6.0,
            corner_radius: 6.0,
        }),
        ..TextClipData::default()
    };
    render_text_golden("m3b_text_autofit", text, 0);
}

#[test]
fn golden_png_m3b_text_rtl_arabic() {
    let text = TextClipData {
        spans: vec![TextSpan {
            text: "مرحبا بالعالم".into(),
            style: TextSpanStyle::default(),
        }],
        font_family: "Noto Sans Arabic".into(),
        font_size: 32.0,
        color: [0.98, 0.92, 0.72, 1.0],
        align: TextAlign::Right,
        ..TextClipData::default()
    };
    render_text_golden("m3b_text_rtl_arabic", text, 0);
}

#[test]
fn golden_png_m3b_text_cjk() {
    let text = TextClipData {
        spans: vec![TextSpan {
            text: "映像編集 2026".into(),
            style: TextSpanStyle::default(),
        }],
        font_size: 30.0,
        color: [0.85, 0.98, 0.92, 1.0],
        align: TextAlign::Center,
        ..TextClipData::default()
    };
    render_text_golden("m3b_text_cjk", text, 0);
}

#[test]
fn golden_png_m3b_text_on_path() {
    let text = TextClipData {
        spans: vec![TextSpan {
            text: "CURVED PATH".into(),
            style: TextSpanStyle::default(),
        }],
        font_size: 24.0,
        color: [1.0, 0.72, 0.25, 1.0],
        text_on_path: Some(TextOnPath {
            vertices: vec![
                MaskVertex {
                    position: Point2D { x: 0.12, y: 0.75 },
                    in_handle: Point2D { x: 0.12, y: 0.75 },
                    out_handle: Point2D { x: 0.35, y: 0.15 },
                },
                MaskVertex {
                    position: Point2D { x: 0.88, y: 0.75 },
                    in_handle: Point2D { x: 0.65, y: 0.15 },
                    out_handle: Point2D { x: 0.88, y: 0.75 },
                },
            ],
            offset: 0.08,
            align_to_tangent: true,
        }),
        ..TextClipData::default()
    };
    render_text_golden("m3b_text_on_path", text, 0);
}

#[test]
fn golden_png_m3b_text_animator() {
    let text = TextClipData {
        spans: vec![TextSpan {
            text: "ANIMATE".into(),
            style: TextSpanStyle::default(),
        }],
        font_size: 34.0,
        color: [0.4, 0.9, 1.0, 1.0],
        align: TextAlign::Center,
        animator: Some(TextAnimator {
            unit: TextAnimatorUnit::Char,
            preset: TextAnimatorPreset::WaveLoop,
            range_start: 0.0,
            range_end: 1.0,
            range_offset: 0.0,
            duration_frames: 24,
            amplitude: 16.0,
            frequency: 1.0,
        }),
        ..TextClipData::default()
    };
    let f4 = render_text_golden("m3b_text_animator_f4", text.clone(), 4);
    let f14 = render_text_golden("m3b_text_animator_f14", text, 14);
    assert_ne!(frame_hash(&f4), frame_hash(&f14));
}

// ============================================================================
// M3b: Vector Graphics Goldens (Shapes, Pen Tool, Booleans, Strokes/Dashes, Trim, Gradients, SVG)
// ============================================================================

fn render_shape_golden(name: &str, shape: VectorShapeData) {
    let mut bus = CommandBus::new(Timeline::new(name, 30, 128, 128));
    bus.execute(
        &Command::AddShape {
            track_id: "track_v1".into(),
            name: Some(name.into()),
            start_frame: 0,
            duration_frames: 30,
            shape,
        },
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 0, &mut src).unwrap();
    assert_matches_golden(name, &out.frame);
}

#[test]
fn golden_png_m3b_shape_rect() {
    render_shape_golden(
        "m3b_shape_rect",
        VectorShapeData {
            geometry: ShapeGeometry::Rect {
                x: 0.18,
                y: 0.22,
                width: 0.64,
                height: 0.56,
            },
            boolean_layers: vec![],
            fill: FillStyle::Solid {
                color: [0.92, 0.35, 0.22, 1.0],
            },
            stroke: None,
            trim_path: None,
        },
    );
}

#[test]
fn golden_png_m3b_shape_rounded_rect() {
    render_shape_golden(
        "m3b_shape_rounded_rect",
        VectorShapeData {
            geometry: ShapeGeometry::RoundedRect {
                x: 0.15,
                y: 0.2,
                width: 0.7,
                height: 0.6,
                corner_radius: 0.14,
            },
            boolean_layers: vec![],
            fill: FillStyle::Solid {
                color: [0.22, 0.72, 0.94, 1.0],
            },
            stroke: None,
            trim_path: None,
        },
    );
}

#[test]
fn golden_png_m3b_shape_ellipse() {
    render_shape_golden(
        "m3b_shape_ellipse",
        VectorShapeData {
            geometry: ShapeGeometry::Ellipse {
                cx: 0.5,
                cy: 0.5,
                rx: 0.38,
                ry: 0.26,
            },
            boolean_layers: vec![],
            fill: FillStyle::Solid {
                color: [0.35, 0.88, 0.45, 1.0],
            },
            stroke: None,
            trim_path: None,
        },
    );
}

#[test]
fn golden_png_m3b_shape_polygon() {
    render_shape_golden(
        "m3b_shape_polygon",
        VectorShapeData {
            geometry: ShapeGeometry::Polygon {
                cx: 0.5,
                cy: 0.5,
                radius: 0.38,
                sides: 6,
                rotation_deg: 15.0,
            },
            boolean_layers: vec![],
            fill: FillStyle::Solid {
                color: [0.85, 0.4, 0.95, 1.0],
            },
            stroke: None,
            trim_path: None,
        },
    );
}

#[test]
fn golden_png_m3b_shape_star() {
    render_shape_golden(
        "m3b_shape_star",
        VectorShapeData {
            geometry: ShapeGeometry::Star {
                cx: 0.5,
                cy: 0.5,
                outer_radius: 0.42,
                inner_radius: 0.18,
                points: 5,
                rotation_deg: -18.0,
            },
            boolean_layers: vec![],
            fill: FillStyle::Solid {
                color: [1.0, 0.82, 0.2, 1.0],
            },
            stroke: None,
            trim_path: None,
        },
    );
}

#[test]
fn golden_png_m3b_shape_bezier_path_with_pen_edit() {
    let mut bus = CommandBus::new(Timeline::new("bezier_pen", 30, 128, 128));
    bus.execute_batch(
        &[
            Command::AddShape {
                track_id: "track_v1".into(),
                name: Some("Pen Path".into()),
                start_frame: 0,
                duration_frames: 30,
                shape: VectorShapeData {
                    geometry: ShapeGeometry::Path {
                        vertices: vec![
                            MaskVertex {
                                position: Point2D { x: 0.2, y: 0.78 },
                                in_handle: Point2D { x: 0.1, y: 0.5 },
                                out_handle: Point2D { x: 0.25, y: 0.25 },
                            },
                            MaskVertex {
                                position: Point2D { x: 0.8, y: 0.78 },
                                in_handle: Point2D { x: 0.75, y: 0.25 },
                                out_handle: Point2D { x: 0.9, y: 0.5 },
                            },
                        ],
                        closed: true,
                    },
                    boolean_layers: vec![],
                    fill: FillStyle::Solid {
                        color: [0.95, 0.55, 0.15, 1.0],
                    },
                    stroke: Some(StrokeStyle {
                        color: [1.0, 1.0, 1.0, 1.0],
                        width: 2.5,
                        dash_array: vec![],
                        dash_offset: 0.0,
                    }),
                    trim_path: None,
                },
            },
            Command::EditShapePath {
                clip_id: "clip_1".into(),
                op: ShapePathOp::InsertVertex {
                    index: 1,
                    vertex: MaskVertex {
                        position: Point2D { x: 0.5, y: 0.18 },
                        in_handle: Point2D { x: 0.35, y: 0.18 },
                        out_handle: Point2D { x: 0.65, y: 0.18 },
                    },
                },
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 0, &mut src).unwrap();
    assert_matches_golden("m3b_shape_bezier_path", &out.frame);
}

#[test]
fn golden_png_m3b_shape_booleans() {
    for (name, op) in [
        ("m3b_shape_bool_union", BooleanOp::Union),
        ("m3b_shape_bool_subtract", BooleanOp::Subtract),
        ("m3b_shape_bool_intersect", BooleanOp::Intersect),
        ("m3b_shape_bool_xor", BooleanOp::Xor),
    ] {
        render_shape_golden(
            name,
            VectorShapeData {
                geometry: ShapeGeometry::Ellipse {
                    cx: 0.4,
                    cy: 0.5,
                    rx: 0.28,
                    ry: 0.28,
                },
                boolean_layers: vec![ShapeBooleanLayer {
                    op,
                    geometry: ShapeGeometry::Ellipse {
                        cx: 0.6,
                        cy: 0.5,
                        rx: 0.28,
                        ry: 0.28,
                    },
                }],
                fill: FillStyle::Solid {
                    color: [0.3, 0.78, 0.96, 1.0],
                },
                stroke: None,
                trim_path: None,
            },
        );
    }
}

#[test]
fn golden_png_m3b_shape_stroke_dashes() {
    render_shape_golden(
        "m3b_shape_dashed_stroke",
        VectorShapeData {
            geometry: ShapeGeometry::RoundedRect {
                x: 0.16,
                y: 0.2,
                width: 0.68,
                height: 0.6,
                corner_radius: 0.12,
            },
            boolean_layers: vec![],
            fill: FillStyle::None,
            stroke: Some(StrokeStyle {
                color: [1.0, 0.9, 0.3, 1.0],
                width: 5.0,
                dash_array: vec![10.0, 6.0],
                dash_offset: 2.0,
            }),
            trim_path: None,
        },
    );
}

#[test]
fn golden_png_m3b_shape_trim_path() {
    render_shape_golden(
        "m3b_shape_trim_path",
        VectorShapeData {
            geometry: ShapeGeometry::Ellipse {
                cx: 0.5,
                cy: 0.5,
                rx: 0.36,
                ry: 0.36,
            },
            boolean_layers: vec![],
            fill: FillStyle::None,
            stroke: Some(StrokeStyle {
                color: [0.25, 0.95, 0.75, 1.0],
                width: 6.0,
                dash_array: vec![],
                dash_offset: 0.0,
            }),
            trim_path: Some(TrimPath {
                start: 0.1,
                end: 0.72,
                offset: 0.05,
            }),
        },
    );
}

#[test]
fn golden_png_m3b_shape_gradients() {
    let stops = vec![
        GradientStop {
            offset: 0.0,
            color: [1.0, 0.2, 0.35, 1.0],
        },
        GradientStop {
            offset: 0.5,
            color: [1.0, 0.85, 0.2, 1.0],
        },
        GradientStop {
            offset: 1.0,
            color: [0.15, 0.6, 1.0, 1.0],
        },
    ];
    render_shape_golden(
        "m3b_shape_grad_linear",
        VectorShapeData {
            geometry: ShapeGeometry::RoundedRect {
                x: 0.12,
                y: 0.12,
                width: 0.76,
                height: 0.76,
                corner_radius: 0.12,
            },
            boolean_layers: vec![],
            fill: FillStyle::LinearGradient {
                start: Point2D { x: 0.12, y: 0.12 },
                end: Point2D { x: 0.88, y: 0.88 },
                stops: stops.clone(),
            },
            stroke: None,
            trim_path: None,
        },
    );
    render_shape_golden(
        "m3b_shape_grad_radial",
        VectorShapeData {
            geometry: ShapeGeometry::Ellipse {
                cx: 0.5,
                cy: 0.5,
                rx: 0.42,
                ry: 0.42,
            },
            boolean_layers: vec![],
            fill: FillStyle::RadialGradient {
                center: Point2D { x: 0.45, y: 0.45 },
                radius: 0.44,
                stops: stops.clone(),
            },
            stroke: None,
            trim_path: None,
        },
    );
    render_shape_golden(
        "m3b_shape_grad_conic",
        VectorShapeData {
            geometry: ShapeGeometry::Ellipse {
                cx: 0.5,
                cy: 0.5,
                rx: 0.42,
                ry: 0.42,
            },
            boolean_layers: vec![],
            fill: FillStyle::ConicGradient {
                center: Point2D { x: 0.5, y: 0.5 },
                start_angle_deg: 0.0,
                stops,
            },
            stroke: None,
            trim_path: None,
        },
    );
}

#[test]
fn golden_png_m3b_svg_resvg() {
    let xml = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120">
        <rect x="10" y="10" width="100" height="100" rx="18" fill="#1b263b"/>
        <circle cx="60" cy="60" r="34" fill="#e63946"/>
        <polygon points="60,30 84,78 36,78" fill="#f1faee"/>
    </svg>"##;
    let mut bus = CommandBus::new(Timeline::new("svg_resvg", 30, 128, 128));
    bus.execute(
        &Command::AddSvg {
            track_id: "track_v1".into(),
            name: Some("Badge SVG".into()),
            start_frame: 0,
            duration_frames: 30,
            svg: SvgData {
                xml: xml.into(),
                preserve_aspect: true,
            },
        },
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 0, &mut src).unwrap();
    assert_matches_golden("m3b_svg_resvg", &out.frame);
}

// ============================================================================
// M3b: Effects Batch 2 (All 26 Built-In Effects Goldens + Determinism)
// ============================================================================

struct AlphaShapeSource;
impl FrameSource for AlphaShapeSource {
    fn sample_frame(
        &mut self,
        asset_id: &str,
        _source_frame: u64,
        width: u32,
        height: u32,
    ) -> FrameBuffer {
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        let wf = width as f32;
        let hf = height as f32;
        for y in 0..height {
            let v = (y as f32 + 0.5) / hf;
            for x in 0..width {
                let u = (x as f32 + 0.5) / wf;
                let idx = ((y * width + x) * 4) as usize;
                let d = ((u - 0.5) * (wf / hf)).hypot(v - 0.5);
                if asset_id == "greenscreen" {
                    if d < 0.28 {
                        rgba[idx] = 220;
                        rgba[idx + 1] = 75;
                        rgba[idx + 2] = 60;
                        rgba[idx + 3] = 255;
                    } else {
                        rgba[idx] = 25;
                        rgba[idx + 1] = 215;
                        rgba[idx + 2] = 45;
                        rgba[idx + 3] = 255;
                    }
                } else if asset_id == "alpha_disc" {
                    if d < 0.28 {
                        rgba[idx] = 235;
                        rgba[idx + 1] = 165;
                        rgba[idx + 2] = 55;
                        rgba[idx + 3] = 255;
                    } else {
                        rgba[idx] = 0;
                        rgba[idx + 1] = 0;
                        rgba[idx + 2] = 0;
                        rgba[idx + 3] = 0;
                    }
                } else {
                    rgba[idx] = 40;
                    rgba[idx + 1] = 70;
                    rgba[idx + 2] = 140;
                    rgba[idx + 3] = 255;
                }
            }
        }
        FrameBuffer {
            width,
            height,
            rgba,
        }
    }
}

fn render_batch2_over_bg(
    golden_name: &str,
    fg_asset: &str,
    effect_id: &str,
    params: &[(&str, f64)],
) {
    let mut bus = CommandBus::new(Timeline::new(golden_name, 30, 128, 72));
    let mut param_map = BTreeMap::new();
    for &(k, v) in params {
        param_map.insert(k.to_string(), v);
    }
    bus.execute_batch(
        &[
            Command::AddTrack {
                id: Some("track_v2".into()),
                name: "V2".into(),
                kind: TrackKind::Overlay,
            },
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "bg".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            Command::AddClip {
                track_id: "track_v2".into(),
                asset_id: fg_asset.into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            Command::ApplyEffect {
                clip_id: "clip_2".into(),
                instance_id: Some("fx_b2".into()),
                effect_id: effect_id.into(),
                params: param_map,
                mix: Some(1.0),
                enabled: Some(true),
            },
        ],
        false,
    )
    .unwrap();
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = AlphaShapeSource;
    let out = comp.render_frame(&bus.timeline, 6, &mut src).unwrap();
    assert_matches_golden(golden_name, &out.frame);
}

#[test]
fn golden_png_m3b_fx_vhs_crt() {
    render_effect_golden(
        "m3b_fx_vhs_crt",
        "vhs_crt",
        &[
            ("scanline", 0.55),
            ("curvature", 0.25),
            ("bleed", 0.5),
            ("noise", 0.15),
            ("seed", 42.0),
        ],
    );
}

#[test]
fn golden_png_m3b_fx_fisheye() {
    render_effect_golden("m3b_fx_fisheye", "fisheye", &[("strength", 0.55)]);
}

#[test]
fn golden_png_m3b_fx_twirl() {
    render_effect_golden(
        "m3b_fx_twirl",
        "twirl",
        &[("angle_deg", 120.0), ("radius", 0.45)],
    );
}

#[test]
fn golden_png_m3b_fx_bulge() {
    render_effect_golden(
        "m3b_fx_bulge",
        "bulge",
        &[("strength", 0.55), ("radius", 0.42)],
    );
}

#[test]
fn golden_png_m3b_fx_ripple() {
    render_effect_golden(
        "m3b_fx_ripple",
        "ripple",
        &[("amplitude", 0.03), ("frequency", 14.0), ("phase", 0.6)],
    );
}

#[test]
fn golden_png_m3b_fx_wave() {
    render_effect_golden(
        "m3b_fx_wave",
        "wave",
        &[("amp_x", 0.025), ("amp_y", 0.02), ("freq", 10.0)],
    );
}

#[test]
fn golden_png_m3b_fx_mirror() {
    render_effect_golden(
        "m3b_fx_mirror",
        "mirror",
        &[("axis", 0.0), ("position", 0.5)],
    );
}

#[test]
fn golden_png_m3b_fx_kaleidoscope() {
    render_effect_golden(
        "m3b_fx_kaleidoscope",
        "kaleidoscope",
        &[("segments", 6.0), ("rotation_deg", 20.0)],
    );
}

#[test]
fn golden_png_m3b_fx_displacement_map() {
    render_effect_golden(
        "m3b_fx_displacement_map",
        "displacement_map",
        &[("scale_x", 0.06), ("scale_y", 0.04)],
    );
}

#[test]
fn golden_png_m3b_fx_edge_outline() {
    render_effect_golden(
        "m3b_fx_edge_outline",
        "edge_outline",
        &[("strength", 1.2), ("threshold", 0.08)],
    );
}

#[test]
fn golden_png_m3b_fx_emboss() {
    render_effect_golden(
        "m3b_fx_emboss",
        "emboss",
        &[("strength", 1.4), ("angle_deg", 45.0)],
    );
}

#[test]
fn golden_png_m3b_fx_drop_shadow() {
    render_batch2_over_bg(
        "m3b_fx_drop_shadow",
        "alpha_disc",
        "drop_shadow",
        &[
            ("offset_x", 6.0),
            ("offset_y", 6.0),
            ("opacity", 0.85),
            ("softness", 3.0),
        ],
    );
}

#[test]
fn golden_png_m3b_fx_stroke() {
    render_batch2_over_bg(
        "m3b_fx_stroke",
        "alpha_disc",
        "stroke",
        &[
            ("width", 4.0),
            ("color_r", 1.0),
            ("color_g", 1.0),
            ("color_b", 1.0),
        ],
    );
}

#[test]
fn golden_png_m3b_fx_light_leaks() {
    render_effect_golden(
        "m3b_fx_light_leaks",
        "light_leaks",
        &[("intensity", 0.65), ("warmth", 0.75), ("seed", 19.0)],
    );
}

#[test]
fn golden_png_m3b_fx_lens_flare() {
    render_effect_golden(
        "m3b_fx_lens_flare",
        "lens_flare",
        &[
            ("pos_x", 0.3),
            ("pos_y", 0.3),
            ("intensity", 0.9),
            ("scale", 1.1),
        ],
    );
}

#[test]
fn golden_png_m3b_fx_film_burn() {
    render_effect_golden(
        "m3b_fx_film_burn",
        "film_burn",
        &[("amount", 0.6), ("edge", 0.4), ("seed", 31.0)],
    );
}

#[test]
fn golden_png_m3b_fx_fractal_noise() {
    render_effect_golden(
        "m3b_fx_fractal_noise",
        "fractal_noise",
        &[
            ("scale", 6.0),
            ("contrast", 1.2),
            ("opacity", 0.7),
            ("seed", 101.0),
        ],
    );
}

#[test]
fn golden_png_m3b_fx_gradient_gen() {
    render_effect_golden(
        "m3b_fx_gradient_gen",
        "gradient_gen",
        &[
            ("angle_deg", 35.0),
            ("opacity", 0.85),
            ("start_r", 0.95),
            ("start_g", 0.2),
            ("start_b", 0.35),
            ("end_r", 0.1),
            ("end_g", 0.75),
            ("end_b", 0.95),
        ],
    );
}

#[test]
fn golden_png_m3b_fx_chroma_key() {
    render_batch2_over_bg(
        "m3b_fx_chroma_key",
        "greenscreen",
        "chroma_key",
        &[
            ("key_r", 0.1),
            ("key_g", 0.84),
            ("key_b", 0.18),
            ("similarity", 0.32),
            ("smoothness", 0.1),
            ("spill_suppress", 0.75),
            ("matte_choke", 0.15),
        ],
    );
}

#[test]
fn golden_png_m3b_fx_luma_key() {
    render_effect_golden(
        "m3b_fx_luma_key",
        "luma_key",
        &[("threshold", 0.25), ("softness", 0.1), ("invert", 0.0)],
    );
}

#[test]
fn golden_png_m3b_fx_difference_key() {
    render_effect_golden(
        "m3b_fx_difference_key",
        "difference_key",
        &[
            ("ref_r", 0.3),
            ("ref_g", 0.3),
            ("ref_b", 0.3),
            ("threshold", 0.22),
            ("softness", 0.08),
        ],
    );
}

#[test]
fn golden_png_m3b_fx_color_key() {
    render_batch2_over_bg(
        "m3b_fx_color_key",
        "greenscreen",
        "color_key",
        &[
            ("key_r", 0.1),
            ("key_g", 0.84),
            ("key_b", 0.18),
            ("tolerance", 0.35),
            ("feather", 0.1),
        ],
    );
}

#[test]
fn golden_png_m3b_fx_denoise() {
    render_effect_golden(
        "m3b_fx_denoise",
        "denoise",
        &[("strength", 0.75), ("sigma_color", 0.15)],
    );
}

#[test]
fn golden_png_m3b_fx_deflicker() {
    render_effect_golden(
        "m3b_fx_deflicker",
        "deflicker",
        &[("strength", 0.8), ("target_luma", 0.32)],
    );
}

#[test]
fn golden_png_m3b_fx_deband() {
    render_effect_golden(
        "m3b_fx_deband",
        "deband",
        &[("threshold", 0.08), ("dither", 0.4), ("seed", 7.0)],
    );
}

#[test]
fn golden_png_m3b_fx_particles() {
    render_effect_golden(
        "m3b_fx_particles",
        "particles",
        &[
            ("count", 28.0),
            ("size", 0.032),
            ("speed", 0.65),
            ("emit_x", 0.5),
            ("emit_y", 0.85),
            ("seed", 99.0),
        ],
    );
}

#[test]
fn m3b_seeded_effects_batch2_are_deterministic_and_seed_sensitive() {
    let seeded_effects: &[(&str, &[(&str, f64)])] = &[
        ("vhs_crt", &[("noise", 0.35)]),
        ("light_leaks", &[("intensity", 0.7)]),
        ("film_burn", &[("amount", 0.65)]),
        ("fractal_noise", &[("opacity", 0.75)]),
        ("deband", &[("dither", 0.6)]),
        ("particles", &[("count", 24.0), ("size", 0.035)]),
    ];
    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;

    for &(fx_id, base_params) in seeded_effects {
        let render_with_seed =
            |comp: &mut Compositor, src: &mut ProceduralFrameSource, seed: f64| {
                let mut bus = CommandBus::new(Timeline::new("det", 30, 96, 54));
                let mut params = BTreeMap::new();
                for &(k, v) in base_params {
                    params.insert(k.to_string(), v);
                }
                params.insert("seed".to_string(), seed);
                bus.execute_batch(
                    &[
                        Command::AddClip {
                            track_id: "track_v1".into(),
                            asset_id: "shot_a".into(),
                            name: None,
                            start_frame: 0,
                            duration_frames: 30,
                        },
                        Command::ApplyEffect {
                            clip_id: "clip_1".into(),
                            instance_id: Some("fx_det".into()),
                            effect_id: fx_id.into(),
                            params,
                            mix: Some(1.0),
                            enabled: Some(true),
                        },
                    ],
                    false,
                )
                .unwrap();
                comp.render_frame(&bus.timeline, 6, src).unwrap().frame
            };

        let a1 = render_with_seed(&mut comp, &mut src, 123.0);
        let a2 = render_with_seed(&mut comp, &mut src, 123.0);
        let b1 = render_with_seed(&mut comp, &mut src, 987.0);

        assert_eq!(
            a1.rgba, a2.rgba,
            "Seeded effect '{fx_id}' was not deterministic for identical seed"
        );
        assert_ne!(
            frame_hash(&a1),
            frame_hash(&b1),
            "Seeded effect '{fx_id}' ignored seed parameter"
        );
    }
}

// ============================================================================
// M5a: Programmable TSX Composition Goldens (`cut-comp` -> `cut-render`)
// ============================================================================

#[test]
fn golden_png_m5a_comp_flexbox_card() {
    let tsx = r###"
import { AbsoluteFill } from "remotion";

export default function FlexboxCard() {
  return (
    <AbsoluteFill style={{
      background: "linear-gradient(135deg, #0f172a, #1d4ed8, #0ea5e9)",
      padding: 20,
      justifyContent: "center",
      alignItems: "center"
    }}>
      <div style={{
        width: 280,
        padding: 16,
        borderRadius: 14,
        background: "linear-gradient(180deg, rgba(15, 23, 42, 0.92), rgba(30, 41, 59, 0.92))",
        borderColor: "#38bdf8",
        borderWidth: 2,
        boxShadow: "0 8 16 rgba(0, 0, 0, 0.45)",
        gap: 10
      }}>
        <div style={{ flexDirection: "row", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
          <div style={{ backgroundColor: "#38bdf8", borderRadius: 6, padding: "4 8", fontSize: 12, fontWeight: 700, color: "#0f172a" }}>
            LIVE
          </div>
          <div style={{ fontSize: 12, color: "#94a3b8" }}>48 kHz / FP16</div>
        </div>
        <div style={{ fontSize: 22, fontWeight: 700, color: "#f8fafc" }}>CUT Studio Card</div>
        <div style={{ fontSize: 13, color: "#cbd5e1" }}>Flexbox + Gradient + Text</div>
      </div>
    </AbsoluteFill>
  );
}
"###;

    let mut bus = CommandBus::new(Timeline::new("m5a_flexbox_card", 30, 320, 180));
    bus.execute(
        &Command::AddCompositionClip {
            track_id: "track_v1".into(),
            name: Some("Flexbox Card".into()),
            start_frame: 0,
            duration_frames: 60,
            composition: CompositionClipData {
                entry_path: "card.tsx".into(),
                source_files: [("card.tsx".to_string(), tsx.to_string())]
                    .into_iter()
                    .collect(),
                composition_id: None,
                props: serde_json::json!({}),
                root_dir: None,
            },
        },
        false,
    )
    .unwrap();

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 0, &mut src).unwrap();
    assert_matches_golden("m5a_comp_flexbox_card", &out.frame);
}

#[test]
fn golden_png_m5a_comp_sequence_spring_f15() {
    let tsx = r###"
import { AbsoluteFill, Sequence, useCurrentFrame, useVideoConfig, spring, interpolate, interpolateColors } from "remotion";

const KineticWord = ({ text, accent }: { text: string; accent: string }) => {
  const f = useCurrentFrame();
  const { fps } = useVideoConfig();
  const pop = spring({ frame: f, fps, config: { mass: 1, damping: 10, stiffness: 150 } });
  const ty = interpolate(pop, [0, 1], [42, 0]);
  const sc = interpolate(pop, [0, 1], [0.82, 1.0]);
  const barW = interpolate(pop, [0, 1], [10, 220], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  return (
    <div style={{ gap: 8, transform: `translateY(${ty.toFixed(2)}px) scale(${sc.toFixed(3)})` }}>
      <div style={{ fontSize: 30, fontWeight: 700, color: "#f8fafc" }}>{text}</div>
      <div style={{ width: barW, height: 6, borderRadius: 3, backgroundColor: accent }} />
    </div>
  );
};

export default function KineticTitle() {
  const frame = useCurrentFrame();
  const bgTop = interpolateColors(frame, [0, 30], ["#1e1b4b", "#312e81"]);
  const bgBot = interpolateColors(frame, [0, 30], ["#0f172a", "#0c4a6e"]);
  return (
    <AbsoluteFill style={{
      background: `linear-gradient(150deg, ${bgTop}, ${bgBot})`,
      padding: 24,
      justifyContent: "center"
    }}>
      <Sequence from={3} durationInFrames={50} layout="none">
        <KineticWord text="KINETIC TITLE" accent="#f59e0b" />
      </Sequence>
      <Sequence from={9} durationInFrames={45} layout="none">
        <div style={{ marginTop: 10, fontSize: 15, color: "#38bdf8" }}>
          {`Sequence + Spring @ Frame ${frame}`}
        </div>
      </Sequence>
    </AbsoluteFill>
  );
}
"###;

    let mut bus = CommandBus::new(Timeline::new("m5a_kinetic_spring", 30, 320, 180));
    bus.execute(
        &Command::AddCompositionClip {
            track_id: "track_v1".into(),
            name: Some("Kinetic Title".into()),
            start_frame: 0,
            duration_frames: 60,
            composition: CompositionClipData {
                entry_path: "kinetic.tsx".into(),
                source_files: [("kinetic.tsx".to_string(), tsx.to_string())]
                    .into_iter()
                    .collect(),
                composition_id: None,
                props: serde_json::json!({}),
                root_dir: None,
            },
        },
        false,
    )
    .unwrap();

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out_f0 = comp.render_frame(&bus.timeline, 0, &mut src).unwrap();
    let out_f15 = comp.render_frame(&bus.timeline, 15, &mut src).unwrap();
    assert_ne!(
        frame_hash(&out_f0.frame),
        frame_hash(&out_f15.frame),
        "Animated Sequence + spring composition must evolve between frame 0 and frame 15"
    );
    assert_matches_golden("m5a_comp_sequence_spring_f15", &out_f15.frame);
}

#[test]
fn golden_png_m5a_comp_embedded_over_video() {
    let tsx = r###"
import { AbsoluteFill, useCurrentFrame, useVideoConfig, spring, interpolate } from "remotion";

export default function LowerThird({ speaker, role }: { speaker: string; role: string }) {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const enter = spring({ frame, fps, config: { mass: 1, damping: 14, stiffness: 160 } });
  const tx = interpolate(enter, [0, 1], [-80, 0]);
  return (
    <AbsoluteFill style={{ justifyContent: "flex-end", alignItems: "flex-start", padding: 16 }}>
      <div style={{
        flexDirection: "row",
        alignItems: "center",
        gap: 10,
        padding: "10 14",
        borderRadius: 10,
        backgroundColor: "rgba(15, 23, 42, 0.88)",
        borderColor: "#38bdf8",
        borderWidth: 2,
        transform: `translateX(${tx.toFixed(2)}px)`
      }}>
        <div style={{ width: 6, height: 34, borderRadius: 3, backgroundColor: "#f59e0b" }} />
        <div style={{ gap: 2 }}>
          <div style={{ fontSize: 18, fontWeight: 700, color: "#ffffff" }}>{speaker}</div>
          <div style={{ fontSize: 12, color: "#7dd3fc" }}>{role}</div>
        </div>
      </div>
    </AbsoluteFill>
  );
}
"###;

    let mut bus = CommandBus::new(Timeline::new("m5a_embedded_over_video", 30, 320, 180));
    bus.execute_batch(
        &[
            Command::AddTrack {
                id: Some("track_v2".into()),
                name: "V2 Comp Overlay".into(),
                kind: TrackKind::Comp,
            },
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "bg_video".into(),
                name: Some("Background Video".into()),
                start_frame: 0,
                duration_frames: 60,
            },
            Command::AddCompositionClip {
                track_id: "track_v2".into(),
                name: Some("Lower Third Comp".into()),
                start_frame: 0,
                duration_frames: 60,
                composition: CompositionClipData {
                    entry_path: "lower_third.tsx".into(),
                    source_files: [("lower_third.tsx".to_string(), tsx.to_string())]
                        .into_iter()
                        .collect(),
                    composition_id: None,
                    props: serde_json::json!({
                        "speaker": "Alex Rivera",
                        "role": "Lead Colorist"
                    }),
                    root_dir: None,
                },
            },
        ],
        false,
    )
    .unwrap();

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 15, &mut src).unwrap();

    // Verify top-right pixel shows the underlying video track (not blank/black),
    // and bottom-left lower-third region shows the composited overlay differing from raw video.
    let raw_video = src.sample_frame("bg_video", 15, 320, 180);
    let top_right_idx = ((12 * 320 + 290) * 4) as usize;
    assert_eq!(
        &out.frame.rgba[top_right_idx..top_right_idx + 3],
        &raw_video.rgba[top_right_idx..top_right_idx + 3],
        "Transparent top-right area of composition must reveal underlying V1 video"
    );
    let lower_left_idx = ((145 * 320 + 60) * 4) as usize;
    assert_ne!(
        &out.frame.rgba[lower_left_idx..lower_left_idx + 3],
        &raw_video.rgba[lower_left_idx..lower_left_idx + 3],
        "Lower-third composition overlay must composite visibly over V1 video"
    );

    assert_matches_golden("m5a_comp_embedded_over_video", &out.frame);
}

#[test]
fn golden_png_m5b_comp_transition_series_wipe() {
    let tsx = r###"
import { AbsoluteFill } from "remotion";
import { TransitionSeries, linearTiming } from "@remotion/transitions";
import { wipe } from "@remotion/transitions/wipe";

export default function WipeScene() {
  return (
    <AbsoluteFill style={{ backgroundColor: "#0b0b0b" }}>
      <TransitionSeries>
        <TransitionSeries.Sequence durationInFrames={20}>
          <AbsoluteFill style={{ backgroundColor: "#1d4ed8", justifyContent: "center", alignItems: "center" }}>
            <div style={{ fontSize: 24, fontWeight: 700, color: "#ffffff" }}>SCENE A</div>
          </AbsoluteFill>
        </TransitionSeries.Sequence>
        <TransitionSeries.Transition
          presentation={wipe({ direction: "from-left" })}
          timing={linearTiming({ durationInFrames: 10 })}
        />
        <TransitionSeries.Sequence durationInFrames={20}>
          <AbsoluteFill style={{ backgroundColor: "#ff5a1f", justifyContent: "center", alignItems: "center" }}>
            <div style={{ fontSize: 24, fontWeight: 700, color: "#0b0b0b" }}>SCENE B</div>
          </AbsoluteFill>
        </TransitionSeries.Sequence>
      </TransitionSeries>
    </AbsoluteFill>
  );
}
"###;

    let mut bus = CommandBus::new(Timeline::new("m5b_transition_wipe", 30, 320, 180));
    bus.execute(
        &Command::AddCompositionClip {
            track_id: "track_v1".into(),
            name: Some("Wipe Comp".into()),
            start_frame: 0,
            duration_frames: 40,
            composition: CompositionClipData {
                entry_path: "wipe.tsx".into(),
                source_files: [("wipe.tsx".to_string(), tsx.to_string())]
                    .into_iter()
                    .collect(),
                composition_id: None,
                props: serde_json::json!({}),
                root_dir: None,
            },
        },
        false,
    )
    .unwrap();

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 15, &mut src).unwrap();
    assert_matches_golden("m5b_comp_transition_series_wipe", &out.frame);
}

#[test]
fn golden_png_m5b_comp_shapes_and_evolve_path() {
    let tsx = r###"
import { AbsoluteFill, SvgPath, useCurrentFrame } from "remotion";
import { makeStar, makeHeart, makeArrow } from "@remotion/shapes";
import { evolvePath } from "@remotion/paths";

export default function ShapesGallery() {
  const frame = useCurrentFrame();
  const star = makeStar({ points: 5, innerRadius: 18, outerRadius: 42 });
  const heart = makeHeart({ height: 78 });
  const arrow = makeArrow({ width: 84, height: 48, headRatio: 0.4 });
  const starEvo = evolvePath(Math.min(1, (frame + 1) / 20), star.path);

  return (
    <AbsoluteFill style={{ backgroundColor: "#141414", flexDirection: "row", alignItems: "center", justifyContent: "space-around", padding: 16 }}>
      <SvgPath
        d={star.path}
        viewBoxWidth={star.width}
        viewBoxHeight={star.height}
        fill="#ff5a1f"
        stroke="#ffffff"
        strokeWidth={3}
        strokeDasharray={starEvo.strokeDasharray}
        strokeDashoffset={starEvo.strokeDashoffset}
        style={{ width: 84, height: 84 }}
      />
      <SvgPath
        d={heart.path}
        viewBoxWidth={heart.width}
        viewBoxHeight={heart.height}
        fill="#ef4444"
        stroke="#fef2f2"
        strokeWidth={2}
        style={{ width: 84, height: 84 }}
      />
      <SvgPath
        d={arrow.path}
        viewBoxWidth={arrow.width}
        viewBoxHeight={arrow.height}
        fill="#38bdf8"
        stroke="#0f172a"
        strokeWidth={2}
        style={{ width: 84, height: 56 }}
      />
    </AbsoluteFill>
  );
}
"###;

    let mut bus = CommandBus::new(Timeline::new("m5b_shapes_paths", 30, 320, 180));
    bus.execute(
        &Command::AddCompositionClip {
            track_id: "track_v1".into(),
            name: Some("Shapes Comp".into()),
            start_frame: 0,
            duration_frames: 30,
            composition: CompositionClipData {
                entry_path: "shapes.tsx".into(),
                source_files: [("shapes.tsx".to_string(), tsx.to_string())]
                    .into_iter()
                    .collect(),
                composition_id: None,
                props: serde_json::json!({}),
                root_dir: None,
            },
        },
        false,
    )
    .unwrap();

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 12, &mut src).unwrap();
    assert_matches_golden("m5b_comp_shapes_and_evolve_path", &out.frame);
}

#[test]
fn golden_png_m5b_comp_noise_and_light_leak() {
    let tsx = r###"
import { AbsoluteFill, useCurrentFrame } from "remotion";
import { noise2D } from "@remotion/noise";
import { makeTransform, translateX, translateY, rotate } from "@remotion/animation-utils";
import { LightLeak } from "@remotion/light-leaks";

export default function NoiseLeakScene() {
  const frame = useCurrentFrame();
  const dx = noise2D("drift-x", frame * 0.12, 0.3) * 40;
  const dy = noise2D("drift-y", frame * 0.12, 0.9) * 24;
  const ang = noise2D("rot", frame * 0.08, 0.1) * 18;
  const xform = makeTransform([translateX(dx), translateY(dy), rotate(ang)]);

  return (
    <AbsoluteFill style={{ backgroundColor: "#0b0b0b", justifyContent: "center", alignItems: "center" }}>
      <div style={{
        width: 170,
        height: 76,
        borderRadius: 12,
        backgroundColor: "#1c1c1c",
        borderColor: "#ff5a1f",
        borderWidth: 2,
        justifyContent: "center",
        alignItems: "center",
        transform: xform
      }}>
        <div style={{ fontSize: 18, fontWeight: 700, color: "#ededed" }}>NOISE + LEAK</div>
      </div>
      <LightLeak seed={42} hueShift={15} intensity={0.65} />
    </AbsoluteFill>
  );
}
"###;

    let mut bus = CommandBus::new(Timeline::new("m5b_noise_leak", 30, 320, 180));
    bus.execute(
        &Command::AddCompositionClip {
            track_id: "track_v1".into(),
            name: Some("Noise Leak Comp".into()),
            start_frame: 0,
            duration_frames: 30,
            composition: CompositionClipData {
                entry_path: "leak.tsx".into(),
                source_files: [("leak.tsx".to_string(), tsx.to_string())]
                    .into_iter()
                    .collect(),
                composition_id: None,
                props: serde_json::json!({}),
                root_dir: None,
            },
        },
        false,
    )
    .unwrap();

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 10, &mut src).unwrap();
    assert_matches_golden("m5b_comp_noise_and_light_leak", &out.frame);
}

#[test]
fn golden_png_m5b_comp_trail_motion_blur_and_captions() {
    let tsx = r###"
import { AbsoluteFill, useCurrentFrame } from "remotion";
import { Trail } from "@remotion/motion-blur";
import { parseSrt, createTikTokStyleCaptions } from "@remotion/captions";
import { fitText } from "@remotion/layout-utils";

const SRT = "1\n00:00:00,000 --> 00:00:00,600\nCUT\n\n2\n00:00:00,600 --> 00:00:01,200\nENGINE\n";

export default function MotionBlurCaptions() {
  const frame = useCurrentFrame();
  const { captions } = parseSrt({ input: SRT });
  const { pages } = createTikTokStyleCaptions({ captions, combineTokensWithinMilliseconds: 1500 });
  const label = pages[0] ? pages[0].text : "CUT";
  const fitted = fitText({ text: label, withinWidth: 220 });

  return (
    <AbsoluteFill style={{ backgroundColor: "#0b0b0b", padding: 16, justifyContent: "space-between" }}>
      <Trail layers={4} lagInFrames={2}>
        <div style={{
          width: 44,
          height: 44,
          borderRadius: 10,
          backgroundColor: "#ff5a1f",
          transform: `translateX(${frame * 10}px)`
        }} />
      </Trail>
      <div style={{
        backgroundColor: "#1c1c1c",
        borderRadius: 8,
        padding: "8 12",
        alignItems: "center"
      }}>
        <div style={{ fontSize: Math.min(28, fitted.fontSize), fontWeight: 700, color: "#ededed" }}>
          {label}
        </div>
      </div>
    </AbsoluteFill>
  );
}
"###;

    let mut bus = CommandBus::new(Timeline::new("m5b_trail_captions", 30, 320, 180));
    bus.execute(
        &Command::AddCompositionClip {
            track_id: "track_v1".into(),
            name: Some("Trail Captions Comp".into()),
            start_frame: 0,
            duration_frames: 30,
            composition: CompositionClipData {
                entry_path: "trail.tsx".into(),
                source_files: [("trail.tsx".to_string(), tsx.to_string())]
                    .into_iter()
                    .collect(),
                composition_id: None,
                props: serde_json::json!({}),
                root_dir: None,
            },
        },
        false,
    )
    .unwrap();

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out = comp.render_frame(&bus.timeline, 12, &mut src).unwrap();
    assert_matches_golden("m5b_comp_trail_motion_blur_and_captions", &out.frame);
}

#[test]
fn golden_png_m5b_comp_scene3d_and_keyframed_props() {
    let tsx = r###"
import { AbsoluteFill } from "remotion";
import { ThreeCanvas } from "@remotion/three";

export default function Keyframed3D({ yaw, pitch }: { yaw: number; pitch: number }) {
  return (
    <AbsoluteFill style={{ backgroundColor: "#0b0b0b" }}>
      <ThreeCanvas
        width={320}
        height={180}
        background="#0b0b0b"
        camera={{ position: [0, 0.5, 3.1], target: [0, 0, 0], fovDeg: 48 }}
        lights={[{ kind: "directional", direction: [0.5, 0.8, 0.7], color: [1, 1, 1], intensity: 1.0 }]}
        meshes={[
          { kind: "box", position: [-0.65, 0, 0], rotation: [pitch, yaw, 0], scale: [0.85, 0.85, 0.85], color: "#ff5a1f" },
          { kind: "pyramid", position: [0.75, -0.1, 0], rotation: [0, -yaw, 0], scale: [0.9, 0.9, 0.9], color: "#5e7a94" }
        ]}
        style={{ width: 320, height: 180 }}
      />
    </AbsoluteFill>
  );
}
"###;

    let mut bus = CommandBus::new(Timeline::new("m5b_scene3d_kf", 30, 320, 180));
    bus.execute_batch(
        &[
            Command::CreateComposition {
                id: "scene3d".into(),
                entry_path: "scene3d.tsx".into(),
                source_files: [("scene3d.tsx".to_string(), tsx.to_string())]
                    .into_iter()
                    .collect(),
                composition_id: None,
                props: serde_json::json!({ "yaw": 0.0, "pitch": 10.0 }),
                root_dir: None,
            },
            Command::EmbedCompositionOnTimeline {
                composition_id: "scene3d".into(),
                track_id: "track_v1".into(),
                name: Some("3D Comp".into()),
                start_frame: 0,
                duration_frames: 60,
                props_override: None,
            },
        ],
        false,
    )
    .unwrap();
    let clip_id = bus.timeline.clips[0].id.clone();
    bus.execute_batch(
        &[
            Command::SetKeyframe {
                clip_id: clip_id.clone(),
                param: "prop.yaw".into(),
                frame: 0,
                value: 10.0,
                interpolation: Some(cut_core::InterpolationMode::Linear),
            },
            Command::SetKeyframe {
                clip_id: clip_id.clone(),
                param: "prop.yaw".into(),
                frame: 30,
                value: 70.0,
                interpolation: Some(cut_core::InterpolationMode::Linear),
            },
            Command::SetKeyframe {
                clip_id: clip_id.clone(),
                param: "prop.pitch".into(),
                frame: 0,
                value: 15.0,
                interpolation: Some(cut_core::InterpolationMode::Linear),
            },
            Command::SetKeyframe {
                clip_id,
                param: "prop.pitch".into(),
                frame: 30,
                value: 35.0,
                interpolation: Some(cut_core::InterpolationMode::Linear),
            },
        ],
        false,
    )
    .unwrap();

    let mut comp = Compositor::new(RenderConfig::default()).unwrap();
    let mut src = ProceduralFrameSource;
    let out_f0 = comp.render_frame(&bus.timeline, 0, &mut src).unwrap();
    let out_f15 = comp.render_frame(&bus.timeline, 15, &mut src).unwrap();
    assert_ne!(
        frame_hash(&out_f0.frame),
        frame_hash(&out_f15.frame),
        "Keyframed prop.yaw/prop.pitch must animate the 3D composition across frames"
    );
    assert_matches_golden("m5b_comp_scene3d_and_keyframed_props", &out_f15.frame);
}
