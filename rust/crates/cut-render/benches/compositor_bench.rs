#![forbid(unsafe_code)]

use cut_core::{BlendMode, Command, CommandBus, Point2D, Timeline, TrackKind, Transform3D, Vec3};
use cut_render::{ActiveBackend, Compositor, ProceduralFrameSource, RenderConfig};
use std::time::Instant;

fn build_3layer_1080p() -> Timeline {
    let mut bus = CommandBus::new(Timeline::new("bench_3layer", 30, 1920, 1080));
    bus.execute_batch(
        &[
            Command::AddTrack {
                id: Some("track_v2".into()),
                name: "V2".into(),
                kind: TrackKind::Overlay,
            },
            Command::AddTrack {
                id: Some("track_v3".into()),
                name: "V3".into(),
                kind: TrackKind::Overlay,
            },
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "layer_1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 120,
            },
            Command::AddClip {
                track_id: "track_v2".into(),
                asset_id: "layer_2".into(),
                name: None,
                start_frame: 0,
                duration_frames: 120,
            },
            Command::AddClip {
                track_id: "track_v3".into(),
                asset_id: "layer_3".into(),
                name: None,
                start_frame: 0,
                duration_frames: 120,
            },
        ],
        false,
    )
    .unwrap();
    bus.timeline
}

fn build_5layer_transform_blend_1080p() -> Timeline {
    let mut bus = CommandBus::new(Timeline::new("bench_5layer", 30, 1920, 1080));
    let modes = [
        BlendMode::Normal,
        BlendMode::Screen,
        BlendMode::Multiply,
        BlendMode::SoftLight,
        BlendMode::HardLight,
    ];
    for i in 2..=5 {
        bus.execute(
            &Command::AddTrack {
                id: Some(format!("track_v{i}")),
                name: format!("V{i}"),
                kind: TrackKind::Overlay,
            },
            false,
        )
        .unwrap();
    }
    for (idx, mode) in modes.iter().enumerate() {
        let track_id = format!("track_v{}", idx + 1);
        bus.execute(
            &Command::AddClip {
                track_id,
                asset_id: format!("layer_{}", idx + 1),
                name: None,
                start_frame: 0,
                duration_frames: 120,
            },
            false,
        )
        .unwrap();
        let clip_id = format!("clip_{}", idx + 1);
        bus.execute(
            &Command::SetClipParams {
                clip_id,
                reversed: None,
                freeze_frame: None,
                transform: Some(Transform3D {
                    position: Vec3 {
                        x: (idx as f64) * 18.0,
                        y: (idx as f64) * -10.0,
                        z: (idx as f64) * 20.0,
                    },
                    rotation_deg: Vec3 {
                        x: (idx as f64) * 3.0,
                        y: (idx as f64) * -4.0,
                        z: (idx as f64) * 5.0,
                    },
                    scale: Vec3 {
                        x: 0.9,
                        y: 0.9,
                        z: 1.0,
                    },
                    anchor: Point2D { x: 0.5, y: 0.5 },
                    skew: Point2D { x: 4.0, y: -2.0 },
                    corner_pin: None,
                    opacity: 0.85,
                }),
                frame_blending: None,
                blend_mode: Some(*mode),
                motion_blur: None,
            },
            false,
        )
        .unwrap();
    }
    bus.timeline
}

fn run_bench(name: &str, tl: &Timeline, iterations: u64, threshold_ms: Option<f64>) {
    let mut comp = Compositor::new(RenderConfig::default()).expect("init compositor for bench");
    let mut src = ProceduralFrameSource;

    // Warm up pipeline and texture uploads.
    let warmup = comp
        .render_frame(tl, 0, &mut src)
        .expect("warmup render failed");
    let adapter_desc = match &warmup.backend_used {
        ActiveBackend::Gpu {
            adapter_name,
            backend,
            device_type,
        } => format!("{adapter_name} ({backend}, {device_type})"),
        #[cfg(feature = "oracle")]
        ActiveBackend::CpuOracleFp16 => "CpuOracleFp16".to_string(),
    };

    let start = Instant::now();
    for i in 0..iterations {
        let _ = comp
            .render_frame(tl, i % 4, &mut src)
            .expect("bench render failed");
    }
    let elapsed = start.elapsed();
    let ms_per_frame = elapsed.as_secs_f64() * 1000.0 / iterations as f64;

    println!(
        "[bench] {name}: {ms_per_frame:.2} ms/frame ({iterations} frames, total {:.2} ms) | adapter: {adapter_desc}",
        elapsed.as_secs_f64() * 1000.0
    );
    if adapter_desc.to_lowercase().contains("llvmpipe") {
        println!(
            "  note: llvmpipe is a software CPU Vulkan rasterizer; these numbers are not representative of real GPUs."
        );
    }

    if let Some(max_ms) = threshold_ms {
        assert!(
            ms_per_frame <= max_ms,
            "Benchmark regression on '{name}': {ms_per_frame:.2} ms/frame exceeded threshold {max_ms:.2} ms/frame"
        );
    }
}

fn build_5effect_stack_1080p() -> Timeline {
    let mut bus = CommandBus::new(Timeline::new("bench_5effect_stack", 30, 1920, 1080));
    let mut p_blur = std::collections::BTreeMap::new();
    p_blur.insert("radius".into(), 4.0);
    let mut p_sharp = std::collections::BTreeMap::new();
    p_sharp.insert("amount".into(), 1.1);
    p_sharp.insert("radius".into(), 1.5);
    let mut p_glow = std::collections::BTreeMap::new();
    p_glow.insert("threshold".into(), 0.55);
    p_glow.insert("intensity".into(), 0.9);
    p_glow.insert("radius".into(), 5.0);
    let mut p_vig = std::collections::BTreeMap::new();
    p_vig.insert("strength".into(), 0.6);
    p_vig.insert("radius".into(), 0.45);
    p_vig.insert("softness".into(), 0.45);
    let mut p_ca = std::collections::BTreeMap::new();
    p_ca.insert("amount".into(), 4.0);
    p_ca.insert("angle_deg".into(), 0.0);
    p_ca.insert("radial".into(), 1.0);

    bus.execute_batch(
        &[
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "fx_layer_1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 120,
            },
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_1".into()),
                effect_id: "gaussian_blur".into(),
                params: p_blur,
                mix: Some(0.8),
                enabled: Some(true),
            },
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_2".into()),
                effect_id: "sharpen".into(),
                params: p_sharp,
                mix: Some(0.75),
                enabled: Some(true),
            },
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_3".into()),
                effect_id: "glow".into(),
                params: p_glow,
                mix: Some(0.8),
                enabled: Some(true),
            },
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_4".into()),
                effect_id: "vignette".into(),
                params: p_vig,
                mix: Some(1.0),
                enabled: Some(true),
            },
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_5".into()),
                effect_id: "chromatic_aberration".into(),
                params: p_ca,
                mix: Some(1.0),
                enabled: Some(true),
            },
        ],
        false,
    )
    .unwrap();
    bus.timeline
}

fn build_1080p_3layer_masks_text_5effects() -> Timeline {
    let mut bus = CommandBus::new(Timeline::new("bench_m3b_composite", 30, 1920, 1080));
    let mut p_blur = std::collections::BTreeMap::new();
    p_blur.insert("radius".into(), 4.0);
    let mut p_sharp = std::collections::BTreeMap::new();
    p_sharp.insert("amount".into(), 1.1);
    p_sharp.insert("radius".into(), 1.5);
    let mut p_glow = std::collections::BTreeMap::new();
    p_glow.insert("threshold".into(), 0.55);
    p_glow.insert("intensity".into(), 0.9);
    p_glow.insert("radius".into(), 5.0);
    let mut p_vig = std::collections::BTreeMap::new();
    p_vig.insert("strength".into(), 0.6);
    p_vig.insert("radius".into(), 0.45);
    p_vig.insert("softness".into(), 0.45);
    let mut p_ca = std::collections::BTreeMap::new();
    p_ca.insert("amount".into(), 4.0);
    p_ca.insert("angle_deg".into(), 0.0);
    p_ca.insert("radial".into(), 1.0);

    let text = cut_core::TextClipData {
        spans: vec![cut_core::TextSpan {
            text: "CUT 1080p BENCHMARK".into(),
            style: cut_core::TextSpanStyle::default(),
        }],
        font_size: 72.0,
        color: [1.0, 0.95, 0.4, 1.0],
        align: cut_core::TextAlign::Center,
        stroke: Some(cut_core::TextStroke {
            color: [0.08, 0.08, 0.12, 1.0],
            width: 3.0,
        }),
        shadow: Some(cut_core::TextShadow {
            color: [0.0, 0.0, 0.0, 0.75],
            offset_x: 4.0,
            offset_y: 4.0,
            blur: 3.0,
        }),
        ..cut_core::TextClipData::default()
    };

    bus.execute_batch(
        &[
            Command::AddTrack {
                id: Some("track_v2".into()),
                name: "V2 Masked".into(),
                kind: TrackKind::Overlay,
            },
            Command::AddTrack {
                id: Some("track_v3".into()),
                name: "V3 Text".into(),
                kind: TrackKind::Overlay,
            },
            Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "layer_1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 120,
            },
            Command::AddClip {
                track_id: "track_v2".into(),
                asset_id: "layer_2".into(),
                name: None,
                start_frame: 0,
                duration_frames: 120,
            },
            Command::AddMask {
                clip_id: "clip_2".into(),
                mask_id: Some("m_bench".into()),
                name: Some("Feather Window".into()),
                vertices: vec![
                    cut_core::MaskVertex::corner(0.15, 0.15),
                    cut_core::MaskVertex::corner(0.85, 0.15),
                    cut_core::MaskVertex::corner(0.85, 0.85),
                    cut_core::MaskVertex::corner(0.15, 0.85),
                ],
                closed: Some(true),
                feather: Some(12.0),
                expand: Some(0.0),
                invert: Some(false),
                opacity: Some(0.95),
                mode: Some(cut_core::MaskMode::Add),
                enabled: Some(true),
                effects_only: Some(false),
            },
            Command::AddText {
                track_id: "track_v3".into(),
                name: Some("Title".into()),
                start_frame: 0,
                duration_frames: 120,
                text,
            },
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_1".into()),
                effect_id: "gaussian_blur".into(),
                params: p_blur,
                mix: Some(0.8),
                enabled: Some(true),
            },
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_2".into()),
                effect_id: "sharpen".into(),
                params: p_sharp,
                mix: Some(0.75),
                enabled: Some(true),
            },
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_3".into()),
                effect_id: "glow".into(),
                params: p_glow,
                mix: Some(0.8),
                enabled: Some(true),
            },
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_4".into()),
                effect_id: "vignette".into(),
                params: p_vig,
                mix: Some(1.0),
                enabled: Some(true),
            },
            Command::ApplyEffect {
                clip_id: "clip_1".into(),
                instance_id: Some("fx_5".into()),
                effect_id: "chromatic_aberration".into(),
                params: p_ca,
                mix: Some(1.0),
                enabled: Some(true),
            },
        ],
        false,
    )
    .unwrap();
    bus.timeline
}

fn main() {
    let threshold = std::env::var("CUT_BENCH_MAX_MS_PER_FRAME")
        .ok()
        .and_then(|v| v.parse::<f64>().ok());

    let tl3 = build_3layer_1080p();
    run_bench("1080p_3layer_composite", &tl3, 6, threshold);

    let tl5 = build_5layer_transform_blend_1080p();
    run_bench("1080p_5layer_transform_blend", &tl5, 6, threshold);

    let tl_fx = build_5effect_stack_1080p();
    run_bench("1080p_5effect_stack", &tl_fx, 4, threshold);

    let m3b_threshold = std::env::var("CUT_BENCH_M3B_MAX_MS_PER_FRAME")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .or(threshold);
    let tl_m3b = build_1080p_3layer_masks_text_5effects();
    run_bench(
        "1080p_3layer_masks_text_5effects",
        &tl_m3b,
        4,
        m3b_threshold,
    );
}
