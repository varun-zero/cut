use crate::*;
use cut_gfx::{FontManager, RgbaBuffer};
use std::collections::BTreeMap;

fn make_solid_png(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        let mut data = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..(width * height) {
            data.extend_from_slice(&rgba);
        }
        writer.write_image_data(&data).expect("png data");
    }
    bytes
}

fn make_two_frame_gif(width: u16, height: u16) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let color_map = &[255, 0, 0, 0, 255, 0];
        let mut enc = gif::Encoder::new(&mut bytes, width, height, color_map).expect("gif init");
        enc.set_repeat(gif::Repeat::Infinite).expect("gif repeat");
        let f0 = gif::Frame {
            width,
            height,
            buffer: std::borrow::Cow::Owned(vec![0u8; usize::from(width) * usize::from(height)]),
            ..gif::Frame::default()
        };
        enc.write_frame(&f0).expect("gif f0");
        let f1 = gif::Frame {
            width,
            height,
            buffer: std::borrow::Cow::Owned(vec![1u8; usize::from(width) * usize::from(height)]),
            ..gif::Frame::default()
        };
        enc.write_frame(&f1).expect("gif f1");
    }
    bytes
}

#[test]
fn ts_tsx_transpilation_local_es_modules_and_sourcemap_error_reporting() {
    // 1. Multi-file TSX + TS relative module resolution
    let mut files = BTreeMap::new();
    files.insert(
        "badge.tsx".to_string(),
        r###"
export interface BadgeProps {
  label: string;
}
export const Badge = ({ label }: BadgeProps) => (
  <div style={{ padding: 8, backgroundColor: "#224466" }}>{label}</div>
);
"###
        .to_string(),
    );
    files.insert(
        "entry.tsx".to_string(),
        r###"
import { AbsoluteFill, useCurrentFrame } from "remotion";
import { Badge } from "./badge";

export default function Main() {
  const f: number = useCurrentFrame();
  return (
    <AbsoluteFill style={{ backgroundColor: "#10141c" }}>
      <Badge label={`Frame ${f}`} />
    </AbsoluteFill>
  );
}
"###
        .to_string(),
    );

    let comp = CompiledComposition::from_virtual_files(
        "entry.tsx",
        &files,
        None,
        RuntimeConfig::default(),
    )
    .expect("multi-file TSX bundle compiles");
    let eval = comp
        .evaluate_frame(None, 7, &serde_json::json!({}), None)
        .expect("frame 7 evaluates");
    assert_eq!(eval.root.children.len(), 1);
    assert_eq!(eval.root.children[0].text.as_deref(), Some("Frame 7"));

    // 2. Syntax error reports file:line:col in original TSX
    let broken_tsx = "const x: number = 1;\nconst y = (\n  <div style={{ color: 'red' }\n);\n";
    let err = transpile_single_module("broken.tsx", broken_tsx).expect_err("syntax error expected");
    match err {
        CompError::Transpile { location, .. } => {
            assert_eq!(location.file, "broken.tsx");
            assert!(
                location.line >= 3,
                "expected error on line >= 3, got {location}"
            );
            assert!(location.column >= 1);
        }
        other => panic!("expected Transpile error, got {other:?}"),
    }

    // 3. Runtime error maps back through source map to original TSX file
    let runtime_err_tsx = r###"
import { AbsoluteFill } from "remotion";
interface UnusedType { a: number; b: string; }
export default function Crash() {
  throw new Error("boom_at_line_5");
  return <AbsoluteFill />;
}
"###;
    let crash_comp = CompiledComposition::from_single_source(
        "crash.tsx",
        runtime_err_tsx,
        RuntimeConfig::default(),
    )
    .expect("transpiles cleanly");
    let rt_err = crash_comp
        .evaluate_frame(None, 0, &serde_json::json!({}), None)
        .expect_err("runtime throw expected");
    match rt_err {
        CompError::Runtime { location, message } => {
            assert_eq!(location.file, "crash.tsx");
            assert!(message.contains("boom_at_line_5"), "msg={message}");
            assert!(location.line >= 1);
        }
        other => panic!("expected Runtime error, got {other:?}"),
    }

    // 4. Circular import detection
    let mut cycle = BTreeMap::new();
    cycle.insert(
        "a.ts".to_string(),
        "import './b'; export const a = 1;".to_string(),
    );
    cycle.insert(
        "b.ts".to_string(),
        "import './a'; export const b = 2;".to_string(),
    );
    let cyc_err =
        CompiledComposition::from_virtual_files("a.ts", &cycle, None, RuntimeConfig::default())
            .expect_err("circular import must fail");
    assert!(matches!(cyc_err, CompError::CircularImport { .. }));

    // 5. Missing module detection
    let mut missing = BTreeMap::new();
    missing.insert(
        "entry.tsx".to_string(),
        "import { nope } from './does_not_exist'; export default () => nope;".to_string(),
    );
    let miss_err = CompiledComposition::from_virtual_files(
        "entry.tsx",
        &missing,
        None,
        RuntimeConfig::default(),
    )
    .expect_err("missing module must fail");
    assert!(matches!(miss_err, CompError::ModuleNotFound { .. }));
}

#[test]
fn interpolate_clamp_extend_identity_and_interpolate_colors() {
    // Clamp
    assert_eq!(
        interpolate(
            -10.0,
            &[0.0, 100.0],
            &[10.0, 210.0],
            ExtrapolateMode::Clamp,
            ExtrapolateMode::Clamp,
            None,
        )
        .unwrap(),
        10.0
    );
    assert_eq!(
        interpolate(
            150.0,
            &[0.0, 100.0],
            &[10.0, 210.0],
            ExtrapolateMode::Clamp,
            ExtrapolateMode::Clamp,
            None,
        )
        .unwrap(),
        210.0
    );

    // Extend
    assert!(
        (interpolate(
            150.0,
            &[0.0, 100.0],
            &[10.0, 210.0],
            ExtrapolateMode::Extend,
            ExtrapolateMode::Extend,
            None,
        )
        .unwrap()
            - 310.0)
            .abs()
            < 1e-6
    );

    // Identity
    assert_eq!(
        interpolate(
            -25.0,
            &[0.0, 100.0],
            &[10.0, 210.0],
            ExtrapolateMode::Identity,
            ExtrapolateMode::Clamp,
            None,
        )
        .unwrap(),
        -25.0
    );

    // Multi-segment + easing
    let eased = interpolate(
        50.0,
        &[0.0, 100.0, 200.0],
        &[0.0, 100.0, 0.0],
        ExtrapolateMode::Clamp,
        ExtrapolateMode::Clamp,
        Some(&Easing::quad()),
    )
    .unwrap();
    assert!((eased - 25.0).abs() < 1e-6);

    // interpolateColors across hex, rgb, hsl
    let mid = interpolate_colors(
        0.5,
        &[0.0, 1.0],
        &["#000000".to_string(), "rgb(200, 100, 50)".to_string()],
    )
    .unwrap();
    assert_eq!(mid, "rgba(100, 50, 25, 1)");

    let clamped_hi = interpolate_colors(
        2.0,
        &[0.0, 1.0],
        &["hsl(0, 100%, 50%)".to_string(), "#0000ff".to_string()],
    )
    .unwrap();
    assert_eq!(clamped_hi, "rgba(0, 0, 255, 1)");
}

#[test]
fn spring_measure_spring_easing_curves_and_random_seed_determinism() {
    let cfg = SpringConfig::default();
    assert_eq!(spring(0.0, 30.0, cfg, None, 0.0), 0.0);
    assert_eq!(spring(4.0, 30.0, cfg, None, 5.0), 0.0);
    let mid = spring(10.0, 30.0, cfg, None, 0.0);
    assert!(mid > 0.3 && mid < 1.3, "mid={mid}");

    // Overshoot clamping stays within [0, 1]
    let clamped_cfg = SpringConfig {
        mass: 1.0,
        damping: 6.0,
        stiffness: 200.0,
        overshoot_clamping: true,
    };
    for f in 0..90 {
        let v = spring(f as f64, 30.0, clamped_cfg, None, 0.0);
        assert!((0.0..=1.0).contains(&v), "frame {f} overshoot={v}");
    }

    // Critically damped and overdamped converge cleanly to 1.0
    let crit = SpringConfig {
        mass: 1.0,
        damping: 20.0,
        stiffness: 100.0,
        overshoot_clamping: false,
    };
    let over = SpringConfig {
        mass: 1.0,
        damping: 35.0,
        stiffness: 100.0,
        overshoot_clamping: false,
    };
    assert!((spring(120.0, 30.0, crit, None, 0.0) - 1.0).abs() < 1e-3);
    assert!((spring(180.0, 30.0, over, None, 0.0) - 1.0).abs() < 1e-3);

    // durationInFrames reaches 1.0 exactly at duration
    let stretched = spring(20.0, 30.0, cfg, Some(20.0), 0.0);
    assert!((stretched - 1.0).abs() < 1e-6);

    // measureSpring returns realistic settling duration
    let settle_frames = measure_spring(30.0, cfg, 0.005);
    assert!(
        (15..=120).contains(&settle_frames),
        "settle_frames={settle_frames}"
    );

    // Full Easing set endpoints & monotonicity/character
    let curves = vec![
        Easing::linear(),
        Easing::quad(),
        Easing::cubic(),
        Easing::quart(),
        Easing::quint(),
        Easing::sin(),
        Easing::exp(),
        Easing::circ(),
        Easing::back(1.70158),
        Easing::elastic(1.0),
        Easing::bounce(),
        Easing::bezier(0.25, 0.1, 0.25, 1.0),
        Easing::ease_in(Easing::cubic()),
        Easing::ease_out(Easing::cubic()),
        Easing::ease_in_out(Easing::cubic()),
    ];
    for curve in &curves {
        assert!(
            curve.evaluate(0.0).abs() < 1e-3,
            "{curve:?} at 0 = {}",
            curve.evaluate(0.0)
        );
        assert!(
            (curve.evaluate(1.0) - 1.0).abs() < 1e-3,
            "{curve:?} at 1 = {}",
            curve.evaluate(1.0)
        );
    }
    assert!(Easing::back(1.70158).evaluate(0.2) < 0.0);
    assert!((Easing::ease_in_out(Easing::quad()).evaluate(0.5) - 0.5).abs() < 1e-6);

    // random(seed) determinism & JS parity
    let r1 = random("scene-42");
    let r2 = random("scene-42");
    let r3 = random("scene-43");
    assert_eq!(r1, r2);
    assert_ne!(r1, r3);
    assert!((0.0..1.0).contains(&r1));

    let js_src = r###"
import { random, spring, measureSpring, interpolate, interpolateColors, Easing } from "remotion";
export default function Check() {
  const r = random("scene-42");
  const s = spring({ frame: 10, fps: 30 });
  const m = measureSpring({ fps: 30 });
  const i = interpolate(50, [0, 100], [0, 200], { easing: Easing.out(Easing.quad) });
  const c = interpolateColors(0.5, [0, 1], ["#000000", "#ffffff"]);
  return <div>{`${r.toFixed(8)}|${s.toFixed(6)}|${m}|${i.toFixed(2)}|${c}`}</div>;
}
"###;
    let comp =
        CompiledComposition::from_single_source("math.tsx", js_src, RuntimeConfig::default())
            .expect("compiles");
    let eval = comp
        .evaluate_frame(None, 0, &serde_json::json!({}), None)
        .expect("evaluates");
    let expected = format!(
        "{:.8}|{:.6}|{}|{:.2}|rgba(128, 128, 128, 1)",
        r1,
        mid,
        settle_frames,
        interpolate(
            50.0,
            &[0.0, 100.0],
            &[0.0, 200.0],
            ExtrapolateMode::Extend,
            ExtrapolateMode::Extend,
            Some(&Easing::ease_out(Easing::quad())),
        )
        .unwrap()
    );
    assert_eq!(eval.root.text.as_deref(), Some(expected.as_str()));
}

#[test]
fn sequence_series_loop_freeze_still_folder_and_calculate_metadata() {
    let src = r###"
import {
  AbsoluteFill, Sequence, Series, Loop, Freeze, Composition, Still, Folder,
  useCurrentFrame, useVideoConfig, useCurrentScale, getInputProps
} from "remotion";

const FrameProbe = ({ prefix }: { prefix: string }) => {
  const f = useCurrentFrame();
  return <div>{`${prefix}:${f}`}</div>;
};

const Scene = (props: { title?: string }) => {
  const cfg = useVideoConfig();
  const scale = useCurrentScale();
  const input = getInputProps();
  return (
    <AbsoluteFill>
      <div name="meta">{`${cfg.id}:${cfg.width}x${cfg.height}@${cfg.fps}:${scale}:${props.title || input.title}`}</div>
      <Sequence from={10} durationInFrames={15} premountFor={2} postmountFor={1} name="seqA">
        <FrameProbe prefix="seqA" />
      </Sequence>
      <Sequence from={5} durationInFrames={10} layout="none">
        <FrameProbe prefix="nolayout" />
      </Sequence>
      <Series>
        <Series.Sequence durationInFrames={10} name="s1">
          <FrameProbe prefix="s1" />
        </Series.Sequence>
        <Series.Sequence durationInFrames={10} offset={-3} name="s2">
          <FrameProbe prefix="s2" />
        </Series.Sequence>
      </Series>
      <Loop durationInFrames={6} times={3} name="loopA">
        <FrameProbe prefix="loop" />
      </Loop>
      <Freeze frame={42}>
        <FrameProbe prefix="freeze" />
      </Freeze>
    </AbsoluteFill>
  );
};

export const RemotionRoot = () => (
  <Folder name="Titles">
    <Composition
      id="Hero"
      component={Scene}
      durationInFrames={60}
      fps={30}
      width={640}
      height={360}
      defaultProps={{ title: "Default" }}
      calculateMetadata={({ props }) => ({
        durationInFrames: props.overrideDur || 90,
        props: { ...props, title: `${props.title}!` }
      })}
    />
    <Still id="Thumb" component={Scene} width={320} height={180} defaultProps={{ title: "Still" }} />
  </Folder>
);
"###;

    let comp = CompiledComposition::from_single_source("root.tsx", src, RuntimeConfig::default())
        .expect("compiles root");

    let list = comp
        .list_compositions(&serde_json::json!({ "overrideDur": 120 }))
        .expect("lists compositions");
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, "Hero");
    assert_eq!(list[0].duration_in_frames, 120);
    assert_eq!(list[0].folder.as_deref(), Some("Titles"));
    assert!(!list[0].is_still);
    assert_eq!(list[1].id, "Thumb");
    assert_eq!(list[1].duration_in_frames, 1);
    assert!(list[1].is_still);

    // Evaluate at frame 8:
    // - seqA (from=10, premountFor=2): premounted at localFrame=-2 with opacity 0!
    // - nolayout (from=5, dur=10, layout=none): localFrame=3 directly in children
    // - s1 (0..10): localFrame=8
    // - s2 (offset=-3 -> starts at 7, dur=10): localFrame=1
    // - loopA (dur=6, times=3): 8 % 6 = 2
    // - freeze (frame=42): 42
    let eval8 = comp
        .evaluate_frame(
            Some("Hero"),
            8,
            &serde_json::json!({ "title": "Intro" }),
            None,
        )
        .expect("frame 8");
    let texts = collect_all_texts(&eval8.root);
    assert!(
        texts.contains(&"Hero:640x360@30:1:Intro!".to_string()),
        "texts={texts:?}"
    );
    assert!(texts.contains(&"seqA:-2".to_string()), "texts={texts:?}");
    assert!(texts.contains(&"nolayout:3".to_string()), "texts={texts:?}");
    assert!(texts.contains(&"s1:8".to_string()), "texts={texts:?}");
    assert!(texts.contains(&"s2:1".to_string()), "texts={texts:?}");
    assert!(texts.contains(&"loop:2".to_string()), "texts={texts:?}");
    assert!(texts.contains(&"freeze:42".to_string()), "texts={texts:?}");

    // Verify premounted Sequence has opacity 0
    let seq_a = eval8
        .root
        .children
        .iter()
        .find(|n| n.name.as_deref() == Some("seqA"))
        .expect("seqA node");
    assert_eq!(seq_a.style.opacity, Some(0.0));

    // At frame 25: seqA (from=10, dur=15, postmountFor=1) is postmounted at localFrame=15;
    // loopA (dur=6, times=3 -> active < 18) is unmounted!
    let eval25 = comp
        .evaluate_frame(Some("Hero"), 25, &serde_json::json!({}), None)
        .expect("frame 25");
    let texts25 = collect_all_texts(&eval25.root);
    assert!(texts25.contains(&"seqA:15".to_string()));
    assert!(!texts25.iter().any(|t| t.starts_with("loop:")));
}

fn collect_all_texts(node: &crate::SceneNode) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(ref t) = node.text {
        out.push(t.clone());
    }
    for c in &node.children {
        out.extend(collect_all_texts(c));
    }
    out
}

#[test]
fn taffy_flexbox_layout_computes_exact_rects() {
    let src = r###"
export default function FlexGrid() {
  return (
    <div style={{ width: 600, height: 300, display: "flex", flexDirection: "row", padding: 20, gap: 20, alignItems: "center" }}>
      <div name="left" style={{ width: 160, height: 100 }} />
      <div name="right" style={{ flex: 1, height: 200, position: "relative" }}>
        <div name="badge" style={{ position: "absolute", top: 10, right: 15, width: 50, height: 30 }} />
      </div>
    </div>
  );
}
"###;
    let comp = CompiledComposition::from_single_source("flex.tsx", src, RuntimeConfig::default())
        .expect("compiles");
    let cfg = VideoConfig {
        id: "Flex".into(),
        width: 600,
        height: 300,
        fps: 30.0,
        duration_in_frames: 1,
    };
    let eval = comp
        .evaluate_frame(None, 0, &serde_json::json!({}), Some(&cfg))
        .expect("eval");
    let laid = compute_scene_layout(&eval.root, 600, 300).expect("taffy layout");

    assert_eq!(laid.abs_rect.width, 600.0);
    assert_eq!(laid.abs_rect.height, 300.0);

    let left = &laid.children[0];
    // padding 20, available height 260, centered height 100 -> y = 20 + (260 - 100)/2 = 100
    assert!(
        (left.abs_rect.x - 20.0).abs() < 0.5,
        "left={:?}",
        left.abs_rect
    );
    assert!(
        (left.abs_rect.y - 100.0).abs() < 0.5,
        "left={:?}",
        left.abs_rect
    );
    assert!((left.abs_rect.width - 160.0).abs() < 0.5);

    let right = &laid.children[1];
    // x = 20 + 160 + 20 = 200; remaining width = 600 - 20 - 20 - 160 - 20 = 380
    assert!(
        (right.abs_rect.x - 200.0).abs() < 0.5,
        "right={:?}",
        right.abs_rect
    );
    assert!(
        (right.abs_rect.width - 380.0).abs() < 0.5,
        "right={:?}",
        right.abs_rect
    );
    assert!(
        (right.abs_rect.y - 50.0).abs() < 0.5,
        "right={:?}",
        right.abs_rect
    );

    let badge = &right.children[0];
    // absolute top: 10, right: 15 inside right(x=200, y=50, w=380) -> x = 200 + 380 - 15 - 50 = 515, y = 60
    assert!(
        (badge.abs_rect.x - 515.0).abs() < 0.5,
        "badge={:?}",
        badge.abs_rect
    );
    assert!(
        (badge.abs_rect.y - 60.0).abs() < 0.5,
        "badge={:?}",
        badge.abs_rect
    );
}

#[test]
fn delay_render_continue_cancel_timeout_and_asset_prefetch_cache() {
    // 1. delayRender paired with continueRender succeeds
    let ok_src = r###"
import { delayRender, continueRender } from "remotion";
export default function OkDelay() {
  const h = delayRender("load-font", { timeoutInMilliseconds: 250 });
  continueRender(h);
  return <div>ready</div>;
}
"###;
    let ok_comp =
        CompiledComposition::from_single_source("ok.tsx", ok_src, RuntimeConfig::default())
            .expect("compiles");
    let eval = ok_comp
        .evaluate_frame(None, 0, &serde_json::json!({}), None)
        .expect("continued delayRender succeeds");
    assert_eq!(eval.root.text.as_deref(), Some("ready"));

    // 2. Unresolved delayRender fails with DelayRenderTimeout & configured timeout
    let timeout_src = r###"
import { delayRender } from "remotion";
export default function StuckDelay() {
  delayRender("pending-metadata", { timeoutInMilliseconds: 750 });
  return <div>waiting</div>;
}
"###;
    let timeout_comp =
        CompiledComposition::from_single_source("stuck.tsx", timeout_src, RuntimeConfig::default())
            .expect("compiles");
    let err = timeout_comp
        .evaluate_frame(None, 0, &serde_json::json!({}), None)
        .expect_err("must time out");
    match err {
        CompError::DelayRenderTimeout {
            handle,
            label,
            timeout_ms,
        } => {
            assert_eq!(handle, 1);
            assert_eq!(label, "pending-metadata");
            assert_eq!(timeout_ms, 750);
        }
        other => panic!("expected DelayRenderTimeout, got {other:?}"),
    }

    // 3. cancelRender returns RenderCancelled
    let cancel_src = r###"
import { cancelRender } from "remotion";
export default function Cancelled() {
  cancelRender(new Error("missing required prop"));
  return <div />;
}
"###;
    let cancel_comp =
        CompiledComposition::from_single_source("cancel.tsx", cancel_src, RuntimeConfig::default())
            .expect("compiles");
    let cancel_err = cancel_comp
        .evaluate_frame(None, 0, &serde_json::json!({}), None)
        .expect_err("must cancel");
    assert!(
        matches!(cancel_err, CompError::RenderCancelled { reason } if reason.contains("missing required prop"))
    );

    // 4. Bounded AssetPrefetchCache evicts oldest entry cleanly
    let mut cache = AssetPrefetchCache::new(2048);
    cache.register_bytes("/static/a.png", vec![1u8; 1200]);
    cache.register_bytes("/static/b.png", vec![2u8; 1200]);
    assert_eq!(cache.entry_count(), 1);
    assert!(cache.get_bytes("/static/a.png").is_none());
    assert_eq!(
        cache.get_bytes("/static/b.png").map(<[u8]>::len),
        Some(1200)
    );
}

#[test]
fn nondeterminism_linter_catches_date_now_math_random_and_blocks_fetch() {
    let source = r###"
// Comments mentioning Date.now() and Math.random() must not trigger warnings.
const safeLabel = "Math.random() and Date.now() in a string are fine";
export default function Bad() {
  const ts = Date.now();
  const rnd = Math.random();
  return <div>{`${safeLabel}:${ts}:${rnd}`}</div>;
}
"###;
    let warnings = lint_source_determinism("bad.tsx", source);
    assert_eq!(warnings.len(), 2, "warnings={warnings:?}");
    assert_eq!(warnings[0].code, "NONDETERMINISTIC_DATE");
    assert_eq!(warnings[0].location.file, "bad.tsx");
    assert_eq!(warnings[0].location.line, 5);
    assert_eq!(warnings[1].code, "NONDETERMINISTIC_RANDOM");
    assert_eq!(warnings[1].location.line, 6);

    // Runtime execution also logs runtime warnings while staying deterministic
    let comp = CompiledComposition::from_single_source("bad.tsx", source, RuntimeConfig::default())
        .expect("compiles");
    let e1 = comp
        .evaluate_frame(None, 0, &serde_json::json!({}), None)
        .expect("evaluates deterministically");
    let e2 = comp
        .evaluate_frame(None, 0, &serde_json::json!({}), None)
        .expect("evaluates deterministically");
    assert_eq!(e1.root.text, e2.root.text);
    assert!(e1.warnings.len() >= 4);

    // Unsandboxed fetch() is flagged by static linter AND blocked at runtime
    let fetch_src = r###"
export default function Net() {
  fetch("https://example.invalid/data.json");
  return <div />;
}
"###;
    let f_warns = lint_source_determinism("net.tsx", fetch_src);
    assert_eq!(f_warns.len(), 1);
    assert_eq!(f_warns[0].code, "UNSANDBOXED_FETCH");
    let f_comp =
        CompiledComposition::from_single_source("net.tsx", fetch_src, RuntimeConfig::default())
            .expect("compiles");
    assert!(f_comp
        .evaluate_frame(None, 0, &serde_json::json!({}), None)
        .is_err());
}

struct SolidVideoProvider;
impl VideoFrameProvider for SolidVideoProvider {
    fn sample_video_frame(
        &mut self,
        _src: &str,
        media_frame: f64,
        width: u32,
        height: u32,
    ) -> Option<RgbaBuffer> {
        let r = ((media_frame * 10.0) as u8).saturating_add(40);
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for px in rgba.as_chunks_mut::<4>().0 {
            *px = [r, 120, 200, 255];
        }
        Some(RgbaBuffer {
            width,
            height,
            rgba,
        })
    }
}

#[test]
fn media_primitives_img_gif_lottie_video_audio_and_imperative_canvas2d() {
    let src = r###"
import { AbsoluteFill, Img, Gif, Lottie, OffthreadVideo, Audio, Canvas, staticFile, useCurrentFrame } from "remotion";

const lottieAnim = {
  w: 100,
  h: 100,
  fr: 30,
  ip: 0,
  op: 30,
  layers: [
    {
      ty: 4,
      ip: 0,
      op: 30,
      ks: {
        p: { a: 1, k: [{ t: 0, s: [25, 50] }, { t: 30, s: [75, 50] }] },
        s: { a: 0, k: [100, 100] },
        r: { a: 0, k: 0 },
        o: { a: 0, k: 100 }
      },
      shapes: [
        { ty: "el", s: { a: 0, k: [36, 36] }, p: { a: 0, k: [0, 0] } },
        { ty: "fl", c: { a: 0, k: [1, 0.8, 0.1, 1] }, o: { a: 0, k: 100 } }
      ]
    }
  ]
};

export default function MediaShowcase() {
  const frame = useCurrentFrame();
  return (
    <AbsoluteFill style={{ flexDirection: "row", backgroundColor: "#111111" }}>
      <Img src={staticFile("tile.png")} style={{ width: 64, height: 64 }} />
      <Gif src={staticFile("blink.gif")} style={{ width: 64, height: 64 }} />
      <Lottie animationData={lottieAnim} style={{ width: 64, height: 64 }} />
      <OffthreadVideo
        src="clip.mp4"
        trimBefore={10}
        trimAfter={40}
        playbackRate={2}
        volume={(f: number) => Math.max(0, 1 - f / 30)}
        objectFit="cover"
        style={{ width: 64, height: 64 }}
      />
      <Audio src="music.wav" volume={0.6} loop />
      <Canvas
        width={64}
        height={64}
        draw={(ctx: any) => {
          ctx.fillStyle = "#22cc88";
          ctx.fillRect(4, 4, 24, 24);
          ctx.beginPath();
          ctx.strokeStyle = "#ffffff";
          ctx.lineWidth = 3;
          ctx.arc(40, 40, 12 + (frame % 4), 0, Math.PI * 2);
          ctx.stroke();
        }}
      />
    </AbsoluteFill>
  );
}
"###;
    let comp = CompiledComposition::from_single_source("media.tsx", src, RuntimeConfig::default())
        .expect("compiles");
    let cfg = VideoConfig {
        id: "Media".into(),
        width: 320,
        height: 64,
        fps: 30.0,
        duration_in_frames: 30,
    };
    let mut fonts = FontManager::new(false, None);
    let mut assets = AssetPrefetchCache::default();
    assets.register_bytes(
        "/static/tile.png",
        make_solid_png(16, 16, [255, 64, 32, 255]),
    );
    assets.register_bytes("/static/blink.gif", make_two_frame_gif(16, 16));
    let mut video_provider = SolidVideoProvider;

    let r0 = render_compiled_frame(
        &comp,
        &CompiledFrameParams {
            composition_id: None,
            frame: 0,
            input_props: &serde_json::json!({}),
            config_override: Some(&cfg),
        },
        &mut fonts,
        &mut assets,
        Some(&mut video_provider),
    )
    .expect("frame 0 renders");

    let r1 = render_compiled_frame(
        &comp,
        &CompiledFrameParams {
            composition_id: None,
            frame: 1,
            input_props: &serde_json::json!({}),
            config_override: Some(&cfg),
        },
        &mut fonts,
        &mut assets,
        Some(&mut video_provider),
    )
    .expect("frame 1 renders");

    // Audio directives captured for both OffthreadVideo and Audio
    assert_eq!(r0.evaluation.audio_directives.len(), 2);
    assert_eq!(r0.evaluation.audio_directives[0].media_frame, 10.0);
    assert_eq!(r1.evaluation.audio_directives[0].media_frame, 12.0);
    assert!((r0.evaluation.audio_directives[0].volume - 1.0).abs() < 1e-6);
    assert!((r1.evaluation.audio_directives[0].volume - (1.0 - 1.0 / 30.0)).abs() < 1e-6);
    assert!(r0.evaluation.audio_directives[1].loop_media);

    // Frame 0 and Frame 1 differ visually (GIF flips red->green, Lottie moves, Video shifts, Canvas arc grows)
    assert_ne!(rgba_hash(&r0.image), rgba_hash(&r1.image));
}

#[test]
fn tsx_composition_render_determinism_frames_0_15_30() {
    let src = r###"
import {
  AbsoluteFill, Sequence, Canvas, useCurrentFrame, useVideoConfig,
  interpolate, interpolateColors, spring, Easing, random
} from "remotion";

export default function KineticBanner() {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const pop = spring({ frame, fps, config: { mass: 1, damping: 12, stiffness: 140 } });
  const bg = interpolateColors(frame, [0, 30], ["#0f172a", "#1e3a5f"]);
  const slideY = interpolate(pop, [0, 1], [60, 0]);
  const accentAlpha = interpolate(frame, [0, 15, 30], [0.2, 1.0, 0.85], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: Easing.out(Easing.cubic)
  });
  const dotX = 40 + Math.floor(random("dot-seed") * 200);

  return (
    <AbsoluteFill style={{ background: `linear-gradient(135deg, ${bg}, #312e81)`, padding: 28, justifyContent: "space-between" }}>
      <div style={{
        backgroundColor: "rgba(255, 255, 255, 0.12)",
        borderRadius: 16,
        padding: 20,
        transform: `translateY(${slideY.toFixed(2)}px)`,
        boxShadow: "0 8 18 rgba(0, 0, 0, 0.35)"
      }}>
        <div style={{ fontSize: 30, fontWeight: 700, color: "#f8fafc" }}>CUT M5a Engine</div>
        <Sequence from={10} durationInFrames={30} layout="none">
          <div style={{ fontSize: 16, color: "#38bdf8", opacity: accentAlpha }}>
            {`Deterministic TSX Frame ${frame}`}
          </div>
        </Sequence>
      </div>
      <Canvas
        width={280}
        height={36}
        draw={(ctx: any) => {
          ctx.fillStyle = "#f59e0b";
          ctx.beginPath();
          ctx.arc(dotX + frame * 2, 18, 10, 0, Math.PI * 2);
          ctx.fill();
        }}
      />
    </AbsoluteFill>
  );
}
"###;

    let comp = CompiledComposition::from_single_source("banner.tsx", src, RuntimeConfig::default())
        .expect("compiles");
    let cfg = VideoConfig {
        id: "Banner".into(),
        width: 384,
        height: 216,
        fps: 30.0,
        duration_in_frames: 60,
    };

    let mut pass_a = Vec::new();
    let mut pass_b = Vec::new();

    for &frame in &[0u64, 15, 30] {
        let mut fonts_a = FontManager::new(false, None);
        let mut assets_a = AssetPrefetchCache::default();
        let out_a = render_compiled_frame(
            &comp,
            &CompiledFrameParams {
                composition_id: None,
                frame,
                input_props: &serde_json::json!({}),
                config_override: Some(&cfg),
            },
            &mut fonts_a,
            &mut assets_a,
            None,
        )
        .expect("pass A renders");

        let mut fonts_b = FontManager::new(false, None);
        let mut assets_b = AssetPrefetchCache::default();
        let out_b = render_compiled_frame(
            &comp,
            &CompiledFrameParams {
                composition_id: None,
                frame,
                input_props: &serde_json::json!({}),
                config_override: Some(&cfg),
            },
            &mut fonts_b,
            &mut assets_b,
            None,
        )
        .expect("pass B renders");

        assert_eq!(
            out_a.image.rgba, out_b.image.rgba,
            "frame {frame} must be byte-identical across runs"
        );
        pass_a.push(rgba_hash(&out_a.image));
        pass_b.push(rgba_hash(&out_b.image));
    }

    assert_eq!(pass_a, pass_b);
    assert_ne!(pass_a[0], pass_a[1], "frame 0 and frame 15 must differ");
    assert_ne!(pass_a[1], pass_a[2], "frame 15 and frame 30 must differ");
}

#[test]
fn stdlib_shapes_and_paths_full_geometry_and_evolve() {
    let circle = make_circle(40.0);
    let ellipse = make_ellipse(50.0, 30.0);
    let rect = make_rect(120.0, 60.0, 8.0);
    let tri = make_triangle(80.0, "up");
    let poly = make_polygon(6, 40.0);
    let star = make_star(5, 20.0, 45.0);
    let pie = make_pie(40.0, 0.75, true);
    let arrow = make_arrow(100.0, 40.0, 0.4);
    let heart = make_heart(90.0);

    for shape in [
        &circle, &ellipse, &rect, &tri, &poly, &star, &pie, &arrow, &heart,
    ] {
        assert!(!shape.path.is_empty());
        assert!(shape.width > 0.0 && shape.height > 0.0);
        let len = get_length(&shape.path).expect("get_length");
        assert!(
            len > 10.0,
            "shape path must have positive length: {shape:?}"
        );
        let bbox = get_bounding_box(&shape.path).expect("get_bounding_box");
        assert!(bbox.width > 0.0 && bbox.height > 0.0);
    }

    // Path operations: parse, getPointAtLength, getTangentAtLength, evolve, interpolate, scale, translate, reverse, warp
    let line = "M 0 0 L 100 0";
    assert!((get_length(line).expect("len") - 100.0).abs() < 1e-3);
    let mid = get_point_at_length(line, 50.0).expect("mid");
    assert!((mid.x - 50.0).abs() < 1e-3 && mid.y.abs() < 1e-3);
    let tan = get_tangent_at_length(line, 50.0).expect("tan");
    assert!((tan.x - 1.0).abs() < 1e-3 && tan.y.abs() < 1e-3);

    let evolved = evolve_path(0.4, line).expect("evolve");
    assert!((evolved.stroke_dashoffset - 60.0).abs() < 1e-3);
    assert!(evolved.stroke_dasharray.contains("100"));

    let interp = interpolate_path(0.5, "M 0 0 L 100 0", "M 0 100 L 100 100").expect("interp");
    let interp_mid = get_point_at_length(&interp, 50.0).expect("interp mid");
    assert!((interp_mid.y - 50.0).abs() < 1.0);

    let scaled = scale_path(line, 2.0, 1.0).expect("scale");
    assert!((get_length(&scaled).expect("scaled len") - 200.0).abs() < 1e-2);
    let moved = translate_path(line, 10.0, 20.0).expect("translate");
    let moved_pt = get_point_at_length(&moved, 0.0).expect("moved pt");
    assert!((moved_pt.x - 10.0).abs() < 1e-2 && (moved_pt.y - 20.0).abs() < 1e-2);

    let rev = reverse_path("M 0 0 L 100 0").expect("reverse");
    let rev_start = get_point_at_length(&rev, 0.0).expect("rev start");
    assert!((rev_start.x - 100.0).abs() < 1e-2);

    let warped = warp_path(line, |pt| PathPoint {
        x: pt.x,
        y: pt.y + 15.0,
    })
    .expect("warp");
    let warped_pt = get_point_at_length(&warped, 50.0).expect("warped pt");
    assert!((warped_pt.y - 15.0).abs() < 1e-2);
}

#[test]
fn stdlib_noise_2d_3d_4d_deterministic_and_smooth() {
    let a2 = noise2d("seed-a", 1.25, 2.5);
    let b2 = noise2d("seed-a", 1.25, 2.5);
    let c2 = noise2d("seed-b", 1.25, 2.5);
    assert_eq!(a2, b2);
    assert_ne!(a2, c2);
    assert!((-1.0..=1.0).contains(&a2));

    let a3 = noise3d("seed-a", 0.4, 0.8, 1.2);
    let a3_near = noise3d("seed-a", 0.401, 0.8, 1.2);
    assert!((a3 - a3_near).abs() < 0.05);

    let a4 = noise4d("seed-a", 0.2, 0.4, 0.6, 0.8);
    let b4 = noise4d("seed-a", 0.2, 0.4, 0.6, 0.8);
    assert_eq!(a4, b4);
    assert!((-1.0..=1.0).contains(&a4));
}

#[test]
fn stdlib_layout_utils_measure_fit_and_fill_text_box() {
    let m = measure_text("Hello CUT Studio", 24.0, 0.0, 1.2);
    assert!(m.width > 100.0 && m.height > 20.0);

    let fit = fit_text("Deterministic Motion Graphics", 200.0, 0.0);
    assert!(fit.font_size >= 4.0 && fit.font_size <= 400.0);
    assert!(fit.width <= 202.0);

    let fits = fill_text_box(180.0, 3, &[("Hello", 18.0), ("world", 18.0), ("CUT", 18.0)]);
    assert!(!fits.exceeds_box);

    let overflows = fill_text_box(
        90.0,
        2,
        &[
            ("extra_long_token", 18.0),
            ("extra_long_token", 18.0),
            ("extra_long_token", 18.0),
            ("extra_long_token", 18.0),
        ],
    );
    assert!(overflows.exceeds_box);
}

#[test]
fn stdlib_media_utils_audio_fft_waveform_and_video_metadata() {
    let sr = 48_000u32;
    let buf = cut_audio::AudioBuffer::sine(
        1000.0,
        sr,
        cut_core::AudioChannelLayout::Stereo,
        sr as usize,
        0.5,
    );
    let dir = tempfile::tempdir().expect("tempdir");
    let wav_path = dir.path().join("tone.wav");
    cut_audio::wav::write_wav_file(&wav_path, &buf, cut_core::AudioExportFormat::Wav16)
        .expect("write wav");

    let summary = get_audio_data(&wav_path).expect("get_audio_data");
    assert_eq!(summary.sample_rate, sr);
    assert!((summary.duration_in_seconds - 1.0).abs() < 0.02);

    let bins = visualize_audio(&summary, 15.0, 30.0, 16, true);
    assert_eq!(bins.len(), 16);
    assert!(bins.iter().any(|&v| v > 0.1));

    let wave = get_waveform_portion(&summary, 0.0, 1.0, 32);
    assert_eq!(wave.len(), 32);
    assert!(wave.iter().all(|&v| (0.0..=1.0).contains(&v)));

    let png_path = dir.path().join("frame.png");
    std::fs::write(&png_path, make_solid_png(64, 36, [10, 20, 30, 255])).expect("write png");
    let meta = get_video_metadata(&png_path.to_string_lossy(), None).expect("video metadata");
    assert_eq!(meta.width, 64);
    assert_eq!(meta.height, 36);
}

#[test]
fn stdlib_captions_srt_vtt_roundtrip_and_tiktok_pages() {
    let srt = "1\n00:00:00,000 --> 00:00:00,500\nHello\n\n2\n00:00:00,500 --> 00:00:01,000\nworld\n\n3\n00:00:02,500 --> 00:00:03,200\nCUT\n";
    let entries = parse_srt(srt).expect("parse_srt");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].text, "Hello");
    assert_eq!(entries[1].start_ms, 500);

    let reserialized_srt = serialize_srt(&entries);
    let reparsed_srt = parse_srt(&reserialized_srt).expect("reparse srt");
    assert_eq!(reparsed_srt, entries);

    let vtt = serialize_vtt(&entries);
    assert!(vtt.starts_with("WEBVTT"));
    let reparsed_vtt = parse_vtt(&vtt).expect("reparse vtt");
    assert_eq!(reparsed_vtt, entries);

    let pages = create_tiktok_style_captions(&entries, 1200);
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].tokens.len(), 2);
    assert_eq!(pages[1].tokens.len(), 1);
}

#[test]
fn stdlib_fonts_sfx_and_composition_audio_mixdown() {
    let cache_dir = default_google_fonts_cache_dir();
    assert!(!cache_dir.as_os_str().is_empty());

    let mut fonts = FontManager::new(false, None);
    let loaded = load_font_deterministic("JetBrains Mono", None, &mut fonts);
    assert_eq!(loaded.font_family, "JetBrains Mono");
    assert_eq!(loaded.source, "system_or_bundled");

    let whoosh = synthesize_sfx(SfxPreset::Whoosh);
    let click = synthesize_sfx(SfxPreset::MouseClick);
    assert_eq!(whoosh.num_samples(), 21_600);
    assert!(click.channels[0].iter().any(|&s| s.abs() > 0.05));

    let dir = tempfile::tempdir().expect("tempdir");
    let sfx_wav = dir.path().join("tone.wav");
    cut_audio::wav::write_wav_file(&sfx_wav, &whoosh, cut_core::AudioExportFormat::Wav16)
        .expect("write wav");

    let per_frame: Vec<Vec<AudioDirective>> = (0..30)
        .map(|f| {
            vec![
                AudioDirective {
                    src: "sfx://ding".into(),
                    media_frame: f as f64,
                    volume: 0.6,
                    playback_rate: 1.0,
                    muted: false,
                    loop_media: false,
                },
                AudioDirective {
                    src: sfx_wav.to_string_lossy().to_string(),
                    media_frame: f as f64,
                    volume: 0.5,
                    playback_rate: 1.0,
                    muted: false,
                    loop_media: false,
                },
            ]
        })
        .collect();
    let mixed = mix_composition_audio(&per_frame, 30.0, None).expect("mix audio");
    assert_eq!(mixed.num_samples(), 48_000);
    assert!(mixed.channels[0].iter().any(|&s| s.abs() > 0.01));
}

#[test]
fn scene3d_primitives_and_gltf_parser_deterministic_render() {
    // Build a valid minimal glTF 2.0 JSON with embedded base64 single-triangle buffer
    let mut raw_bytes = Vec::new();
    let verts: [[f32; 3]; 3] = [[-0.8, -0.6, 0.0], [0.8, -0.6, 0.0], [0.0, 0.8, 0.0]];
    for v in &verts {
        for c in v {
            raw_bytes.extend_from_slice(&c.to_le_bytes());
        }
    }
    let indices: [u16; 3] = [0, 1, 2];
    for idx in &indices {
        raw_bytes.extend_from_slice(&idx.to_le_bytes());
    }
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&raw_bytes);
    let gltf_val = serde_json::json!({
        "asset": { "version": "2.0" },
        "buffers": [{ "uri": format!("data:application/octet-stream;base64,{b64}"), "byteLength": raw_bytes.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 6 }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" }
        ],
        "meshes": [{
            "primitives": [{
                "attributes": { "POSITION": 0 },
                "indices": 1
            }]
        }]
    });

    let tris = parse_gltf_meshes(&gltf_val, [0.22, 0.74, 0.97, 1.0]).expect("parse gltf");
    assert_eq!(tris.len(), 1);

    let props = Scene3DNodeProps {
        camera: Camera3DProps {
            position: [0.0, 0.4, 3.2],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 50.0,
        },
        lights: vec![Light3DProps {
            kind: "directional".into(),
            direction: [0.4, 0.8, 0.6],
            color: [1.0, 1.0, 1.0],
            intensity: 1.0,
        }],
        meshes: vec![
            Mesh3DProps {
                kind: "box".into(),
                position: [-0.8, 0.0, 0.0],
                rotation: [20.0, 35.0, 0.0],
                scale: [0.9, 0.9, 0.9],
                color: "#ff5a1f".into(),
                gltf_json: None,
                gltf_src: None,
            },
            Mesh3DProps {
                kind: "gltf".into(),
                position: [0.8, 0.0, 0.0],
                rotation: [0.0, -15.0, 0.0],
                scale: [0.9, 0.9, 0.9],
                color: "#38bdf8".into(),
                gltf_json: Some(gltf_val),
                gltf_src: None,
            },
        ],
        background: Some("#0b0b0b".into()),
    };

    let mut assets = AssetPrefetchCache::default();
    let a = render_scene3d(&props, 160, 120, &mut assets).expect("render 3d a");
    let b = render_scene3d(&props, 160, 120, &mut assets).expect("render 3d b");
    assert_eq!(rgba_hash(&a), rgba_hash(&b));
    let non_bg = a
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] != 11 || px[1] != 11 || px[2] != 11)
        .count();
    assert!(non_bg > 500, "3D scene must rasterize visible geometry");
}

#[test]
fn schema_validation_all_types_and_default_props_write_back() {
    let schema = serde_json::json!({
        "type": "object",
        "required": ["title", "count", "enabled", "accent", "mode", "tags", "meta", "mat2d", "mat3d"],
        "properties": {
            "title": { "type": "string", "minLength": 2 },
            "count": { "type": "number", "minimum": 0, "maximum": 100 },
            "enabled": { "type": "boolean" },
            "accent": { "type": "string", "format": "color" },
            "mode": { "enum": ["fast", "quality"] },
            "tags": { "type": "array", "items": { "type": "string" } },
            "meta": {
                "type": "object",
                "properties": { "author": { "type": "string" } },
                "required": ["author"]
            },
            "mat2d": { "type": "matrix2d" },
            "mat3d": { "type": "matrix3d" }
        }
    });

    let valid = serde_json::json!({
        "title": "CUT",
        "count": 42,
        "enabled": true,
        "accent": "#ff5a1f",
        "mode": "quality",
        "tags": ["video", "rust"],
        "meta": { "author": "Studio" },
        "mat2d": [1, 0, 0, 1, 0, 0],
        "mat3d": [1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1]
    });
    validate_props_against_schema(&valid, &schema).expect("valid props pass");

    let bad_color = serde_json::json!({
        "title": "CUT",
        "count": 42,
        "enabled": true,
        "accent": "not-a-color",
        "mode": "quality",
        "tags": ["video"],
        "meta": { "author": "Studio" },
        "mat2d": [1, 0, 0, 1, 0, 0],
        "mat3d": [1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1]
    });
    assert!(validate_props_against_schema(&bad_color, &schema).is_err());

    let bad_matrix = serde_json::json!({
        "title": "CUT",
        "count": 42,
        "enabled": true,
        "accent": "#ff5a1f",
        "mode": "quality",
        "tags": ["video"],
        "meta": { "author": "Studio" },
        "mat2d": [1, 0, 0],
        "mat3d": [1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1]
    });
    assert!(validate_props_against_schema(&bad_matrix, &schema).is_err());

    // Safe defaultProps source write-back
    let src = r###"
import { Composition } from "remotion";
export const Root = () => (
  <Composition id="Hero" component={Hero} durationInFrames={60} fps={30} width={320} height={180} defaultProps={{ title: "Old", count: 1 }} />
);
"###;
    let updated = write_back_default_props(
        src,
        Some("Hero"),
        &serde_json::json!({ "title": "New", "count": 9 }),
    )
    .expect("write back succeeds");
    assert!(updated.contains("\"title\": \"New\"") || updated.contains("\"title\":\"New\""));
    assert!(updated.contains("\"count\": 9") || updated.contains("\"count\":9"));
    assert!(updated.contains("durationInFrames={60}"));
}

#[test]
fn hot_reload_preserves_frame_and_props_and_keeps_last_good_on_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let entry = dir.path().join("entry.tsx");
    std::fs::write(
        &entry,
        r###"
import { useCurrentFrame } from "remotion";
export default function Live({ label }: { label: string }) {
  const frame = useCurrentFrame();
  return <div>{`${label}:v1:f${frame}`}</div>;
}
"###,
    )
    .expect("write v1");

    let mut reloader = CompositionHotReloader::watch(
        dir.path(),
        "entry.tsx",
        RuntimeConfig::default(),
        serde_json::json!({ "label": "Studio" }),
    )
    .expect("watch starts");
    reloader.set_frame(12);

    let ev1 = reloader.evaluate_current(None).expect("eval v1");
    assert_eq!(ev1.root.text.as_deref(), Some("Studio:v1:f12"));

    // Write a syntax error — hot reloader MUST report error AND keep last good build + frame + props
    std::fs::write(&entry, "export default function Broken( { return <div>; }").expect("write bad");
    match reloader.reload_now() {
        HotReloadOutcome::KeptLastGood { error } => assert!(!error.is_empty()),
        other => panic!("expected KeptLastGood on broken source, got {other:?}"),
    }
    let ev_still_good = reloader.evaluate_current(None).expect("last good");
    assert_eq!(reloader.current_frame(), 12);
    assert_eq!(reloader.current_props()["label"], "Studio");
    assert_eq!(ev_still_good.root.text.as_deref(), Some("Studio:v1:f12"));

    // Fix the file — reloader swaps in v2 while preserving frame=12 and label="Studio"
    std::fs::write(
        &entry,
        r###"
import { useCurrentFrame } from "remotion";
export default function Live({ label }: { label: string }) {
  const frame = useCurrentFrame();
  return <div>{`${label}:v2:f${frame}`}</div>;
}
"###,
    )
    .expect("write v2");
    match reloader.reload_now() {
        HotReloadOutcome::Reloaded { .. } => {}
        other => panic!("expected Reloaded on fixed source, got {other:?}"),
    }
    let ev2 = reloader.evaluate_current(None).expect("eval v2");
    assert_eq!(ev2.root.text.as_deref(), Some("Studio:v2:f12"));
}

#[test]
fn html_layer_deterministic_fallback_renderer() {
    let props = HtmlLayerNodeProps {
        html: "<h1>CUT HtmlLayer</h1><p>Deterministic fallback rendering</p>".into(),
        css: Some("body { color: #ffffff; background: #141414; }".into()),
    };
    let mut fonts = FontManager::new(false, None);
    let a = render_html_layer_node(&props, 240, 120, &mut fonts).expect("html render a");
    let b = render_html_layer_node(&props, 240, 120, &mut fonts).expect("html render b");
    assert_eq!(rgba_hash(&a), rgba_hash(&b));
    assert_eq!(a.width, 240);
    assert_eq!(a.height, 120);
}

#[test]
fn js_stdlib_transition_series_motion_blur_animation_utils_light_leak_and_three_canvas() {
    let src = r###"
import { AbsoluteFill, SvgPath, useCurrentFrame } from "remotion";
import { TransitionSeries, linearTiming } from "@remotion/transitions";
import { wipe } from "@remotion/transitions/wipe";
import { makeStar } from "@remotion/shapes";
import { evolvePath } from "@remotion/paths";
import { noise2D } from "@remotion/noise";
import { Trail } from "@remotion/motion-blur";
import { makeTransform, translateX, scale, interpolateStyles } from "@remotion/animation-utils";
import { LightLeak } from "@remotion/light-leaks";
import { ThreeCanvas } from "@remotion/three";

export default function StdlibShowcase() {
  const frame = useCurrentFrame();
  const star = makeStar({ points: 5, innerRadius: 16, outerRadius: 36 });
  const evo = evolvePath(Math.min(1, frame / 20), star.path);
  const n = noise2D("s", frame * 0.1, 0.5);
  const xform = makeTransform([translateX(n * 20), scale(1 + frame * 0.01)]);
  const blended = interpolateStyles(frame / 30, { opacity: 0.5 }, { opacity: 1.0 });

  return (
    <AbsoluteFill style={{ backgroundColor: "#0b0b0b" }}>
      <TransitionSeries>
        <TransitionSeries.Sequence durationInFrames={20}>
          <AbsoluteFill style={{ backgroundColor: "#1d4ed8" }} />
        </TransitionSeries.Sequence>
        <TransitionSeries.Transition
          presentation={wipe({ direction: "from-left" })}
          timing={linearTiming({ durationInFrames: 10 })}
        />
        <TransitionSeries.Sequence durationInFrames={20}>
          <AbsoluteFill style={{ backgroundColor: "#ff5a1f" }} />
        </TransitionSeries.Sequence>
      </TransitionSeries>
      <Trail layers={3} lagInFrames={2}>
        <div style={{ width: 40, height: 40, backgroundColor: "#ffffff", transform: xform, opacity: blended.opacity }} />
      </Trail>
      <SvgPath
        d={star.path}
        viewBoxWidth={star.width}
        viewBoxHeight={star.height}
        fill="#ff5a1f"
        stroke="#ffffff"
        strokeWidth={2}
        strokeDasharray={evo.strokeDasharray}
        strokeDashoffset={evo.strokeDashoffset}
        style={{ position: "absolute", left: 10, top: 10, width: 72, height: 72 }}
      />
      <ThreeCanvas
        width={120}
        height={90}
        camera={{ position: [0, 0.5, 3], target: [0, 0, 0], fovDeg: 50 }}
        meshes={[{ kind: "box", rotation: [frame * 2, frame * 3, 0], color: "#38bdf8" }]}
        style={{ position: "absolute", right: 10, top: 10, width: 120, height: 90 }}
      />
      <LightLeak seed={7} hueShift={20} intensity={0.4} />
    </AbsoluteFill>
  );
}
"###;

    let comp = CompiledComposition::from_single_source("stdlib.tsx", src, RuntimeConfig::default())
        .expect("compiles");
    let cfg = VideoConfig {
        id: "Stdlib".into(),
        width: 320,
        height: 180,
        fps: 30.0,
        duration_in_frames: 30,
    };
    let mut fonts = FontManager::new(false, None);
    let mut assets = AssetPrefetchCache::default();
    let r15a = render_compiled_frame(
        &comp,
        &CompiledFrameParams {
            composition_id: None,
            frame: 15,
            input_props: &serde_json::json!({}),
            config_override: Some(&cfg),
        },
        &mut fonts,
        &mut assets,
        None,
    )
    .expect("renders frame 15");
    let r15b = render_compiled_frame(
        &comp,
        &CompiledFrameParams {
            composition_id: None,
            frame: 15,
            input_props: &serde_json::json!({}),
            config_override: Some(&cfg),
        },
        &mut fonts,
        &mut assets,
        None,
    )
    .expect("renders frame 15 twice");
    assert_eq!(rgba_hash(&r15a.image), rgba_hash(&r15b.image));
}

#[test]
fn m8_sequence_timing_extract_and_write_back_roundtrip() {
    let src = r#"import { AbsoluteFill, Sequence } from "cut";
export default function Demo() {
  return (
    <AbsoluteFill>
      <Sequence from={0} durationInFrames={30} name="Intro">
        <div>Intro</div>
      </Sequence>
      <Sequence from={25} name="MainBody">
        <div>Body</div>
      </Sequence>
    </AbsoluteFill>
  );
}
"#;
    let spans = extract_sequence_spans(src);
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].name.as_deref(), Some("Intro"));
    assert_eq!(spans[0].from, 0);
    assert_eq!(spans[0].duration_in_frames, Some(30));
    assert_eq!(spans[1].name.as_deref(), Some("MainBody"));
    assert_eq!(spans[1].from, 25);
    assert_eq!(spans[1].duration_in_frames, None);

    // Move Sequence 0 and resize its duration; verify Sequence 1 stays untouched and TSX still compiles.
    let updated = write_back_sequence_timing(src, 0, 12, Some(48)).expect("write back seq 0");
    let spans2 = extract_sequence_spans(&updated);
    assert_eq!(spans2[0].from, 12);
    assert_eq!(spans2[0].duration_in_frames, Some(48));
    assert_eq!(spans2[1].from, 25);

    // Insert durationInFrames on Sequence 1 which previously lacked it.
    let updated2 = write_back_sequence_timing(&updated, 1, 40, Some(60)).expect("write back seq 1");
    let spans3 = extract_sequence_spans(&updated2);
    assert_eq!(spans3[1].from, 40);
    assert_eq!(spans3[1].duration_in_frames, Some(60));

    // Recompile the rewritten TSX to guarantee syntactic validity.
    let compiled =
        CompiledComposition::from_single_source("seq.tsx", &updated2, RuntimeConfig::default())
            .expect("rewritten TSX compiles");
    let eval = compiled
        .evaluate_frame(None, 45, &serde_json::json!({}), None)
        .expect("evaluates frame 45");
    assert!(!eval.root.children.is_empty());

    // Out-of-bounds sequence index returns CompError::WriteBack.
    let err = write_back_sequence_timing(src, 9, 0, Some(10)).expect_err("out of bounds");
    assert!(matches!(err, CompError::WriteBack(_)));
}

#[test]
fn m8_templates_all_13_compile_lint_clean_and_render_deterministically() {
    let all = builtin_templates();
    assert_eq!(all.len(), 13);
    assert_eq!(list_template_summaries().len(), 13);
    assert!(get_template("tiktok-captions").is_some());
    assert!(get_template("shorts-captions").is_some());
    assert!(get_template("product-demo").is_some());
    assert!(get_template("nonexistent-template").is_none());

    let mut fonts = FontManager::new(false, None);
    let mut assets = AssetPrefetchCache::default();

    for tpl in &all {
        let entry_src = tpl
            .source_files
            .get(&tpl.entry_path)
            .expect("entry file present");
        let lint_warnings = lint_source_determinism(&tpl.entry_path, entry_src);
        assert!(
            lint_warnings.is_empty(),
            "template '{}' had determinism warnings: {lint_warnings:?}",
            tpl.id
        );

        let compiled = CompiledComposition::from_virtual_files(
            &tpl.entry_path,
            &tpl.source_files,
            None,
            RuntimeConfig::default(),
        )
        .unwrap_or_else(|e| panic!("template '{}' failed to compile: {e}", tpl.id));

        let metas = compiled
            .list_compositions(&serde_json::json!({}))
            .unwrap_or_else(|e| panic!("template '{}' list_compositions failed: {e}", tpl.id));
        assert!(
            metas.iter().any(|m| m.id == tpl.composition_id),
            "template '{}' missing composition '{}'",
            tpl.id,
            tpl.composition_id
        );

        // Render at scaled-down preview size for fast CI verification, twice for determinism hash.
        let scaled_cfg = VideoConfig {
            id: tpl.composition_id.clone(),
            width: (tpl.width / 6).max(64),
            height: (tpl.height / 6).max(64),
            fps: f64::from(tpl.fps),
            duration_in_frames: tpl.duration_in_frames,
        };
        let r1 = render_compiled_frame(
            &compiled,
            &CompiledFrameParams {
                composition_id: Some(&tpl.composition_id),
                frame: 15,
                input_props: &tpl.default_props,
                config_override: Some(&scaled_cfg),
            },
            &mut fonts,
            &mut assets,
            None,
        )
        .unwrap_or_else(|e| panic!("template '{}' frame 15 render 1 failed: {e}", tpl.id));
        let r2 = render_compiled_frame(
            &compiled,
            &CompiledFrameParams {
                composition_id: Some(&tpl.composition_id),
                frame: 15,
                input_props: &tpl.default_props,
                config_override: Some(&scaled_cfg),
            },
            &mut fonts,
            &mut assets,
            None,
        )
        .unwrap_or_else(|e| panic!("template '{}' frame 15 render 2 failed: {e}", tpl.id));

        assert_eq!(rgba_hash(&r1.image), rgba_hash(&r2.image));
        assert!(
            r1.image.rgba.iter().any(|&v| v > 0),
            "template '{}' rendered an empty black/transparent frame",
            tpl.id
        );
    }
}
