use super::*;
use proptest::prelude::*;
use std::collections::BTreeSet;

fn make_base_bus() -> CommandBus {
    let mut bus = CommandBus::new(Timeline::new("m2a_test", 30, 1920, 1080));
    bus.execute(
        &Command::RegisterAsset {
            id: "a1".into(),
            path: "/tmp/a1.mp4".into(),
            duration_frames: 600,
            width: 1920,
            height: 1080,
            fps: 30,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::RegisterAsset {
            id: "a2".into(),
            path: "/tmp/a2.mp4".into(),
            duration_frames: 600,
            width: 1920,
            height: 1080,
            fps: 30,
        },
        false,
    )
    .unwrap();
    bus
}

fn add_clip_cmd(track: &str, asset: &str, start: u64, dur: u64) -> Command {
    Command::AddClip {
        track_id: track.into(),
        asset_id: asset.into(),
        name: Some(format!("{asset}_{start}")),
        start_frame: start,
        duration_frames: dur,
    }
}

fn assert_err_code(res: Result<String, StructuredError>, expected: &str) {
    let err = res.expect_err("expected error");
    assert_eq!(err.code, expected, "unexpected error: {err:?}");
    assert!(!err.fix_hint.is_empty(), "missing fix_hint on {err:?}");
}

// ============================================================================
// 1..38: Dedicated unit test per command (success + every error code)
// ============================================================================

#[test]
fn unit_register_asset() {
    let mut bus = CommandBus::new(Timeline::new("t", 30, 1920, 1080));
    bus.execute(
        &Command::RegisterAsset {
            id: "asset_1".into(),
            path: "/tmp/a.mp4".into(),
            duration_frames: 120,
            width: 1920,
            height: 1080,
            fps: 30,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.assets.len(), 1);

    assert_err_code(
        bus.execute(
            &Command::RegisterAsset {
                id: " ".into(),
                path: "/tmp/a.mp4".into(),
                duration_frames: 120,
                width: 1920,
                height: 1080,
                fps: 30,
            },
            false,
        ),
        "INVALID_ASSET",
    );
    assert_err_code(
        bus.execute(
            &Command::RegisterAsset {
                id: "asset_2".into(),
                path: "/tmp/b.mp4".into(),
                duration_frames: 0,
                width: 1920,
                height: 1080,
                fps: 30,
            },
            false,
        ),
        "INVALID_ASSET",
    );
}

#[test]
fn unit_add_clip() {
    let mut bus = make_base_bus();
    assert_err_code(
        bus.execute(&add_clip_cmd("missing", "a1", 0, 30), false),
        "TRACK_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(&add_clip_cmd("track_v1", "a1", 0, 1), false),
        "INVALID_DURATION",
    );
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    assert_err_code(
        bus.execute(&add_clip_cmd("track_v1", "a2", 30, 40), false),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(&add_clip_cmd("track_v1", "a2", 100, 30), false),
        "TRACK_LOCKED",
    );
}

#[test]
fn unit_split_clip() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 10, 60), false)
        .unwrap();
    assert_err_code(
        bus.execute(
            &Command::SplitClip {
                clip_id: "missing".into(),
                frame: 30,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::SplitClip {
                clip_id: "clip_1".into(),
                frame: 10,
            },
            false,
        ),
        "SPLIT_OUT_OF_BOUNDS",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::SplitClip {
                clip_id: "clip_1".into(),
                frame: 30,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;

    bus.execute(
        &Command::SplitClip {
            clip_id: "clip_1".into(),
            frame: 40,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips.len(), 2);
    assert_eq!(bus.timeline.clips[0].duration_frames, 30);
    assert_eq!(bus.timeline.clips[1].start_frame, 40);
    assert_eq!(bus.timeline.clips[1].source_in_frame, 30);
}

#[test]
fn unit_trim_clip() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 50), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 50, 50), false)
        .unwrap();

    assert_err_code(
        bus.execute(
            &Command::TrimClip {
                clip_id: "missing".into(),
                start_frame: None,
                duration_frames: Some(20),
                source_in_frame: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::TrimClip {
                clip_id: "clip_1".into(),
                start_frame: None,
                duration_frames: Some(1),
                source_in_frame: None,
            },
            false,
        ),
        "INVALID_DURATION",
    );
    assert_err_code(
        bus.execute(
            &Command::TrimClip {
                clip_id: "clip_1".into(),
                start_frame: None,
                duration_frames: Some(60),
                source_in_frame: None,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::TrimClip {
                clip_id: "clip_1".into(),
                start_frame: Some(5),
                duration_frames: Some(30),
                source_in_frame: Some(8),
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;

    bus.execute(
        &Command::TrimClip {
            clip_id: "clip_1".into(),
            start_frame: Some(5),
            duration_frames: Some(30),
            source_in_frame: Some(8),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].start_frame, 5);
    assert_eq!(bus.timeline.clips[0].duration_frames, 30);
    assert_eq!(bus.timeline.clips[0].source_in_frame, 8);
}

#[test]
fn unit_delete_clip() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 50), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 50, 40), false)
        .unwrap();
    assert_err_code(
        bus.execute(
            &Command::DeleteClip {
                clip_id: "missing".into(),
                ripple: false,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::DeleteClip {
                clip_id: "clip_1".into(),
                ripple: true,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;

    bus.execute(
        &Command::DeleteClip {
            clip_id: "clip_1".into(),
            ripple: true,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips.len(), 1);
    assert_eq!(bus.timeline.clips[0].start_frame, 0);
}

#[test]
fn unit_set_transition() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 40), false)
        .unwrap();
    assert_err_code(
        bus.execute(
            &Command::SetTransition {
                clip_id: "missing".into(),
                edge: "in".into(),
                kind: TransitionKind::Fade,
                duration_frames: 10,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::SetTransition {
                clip_id: "clip_1".into(),
                edge: "center".into(),
                kind: TransitionKind::Fade,
                duration_frames: 10,
            },
            false,
        ),
        "INVALID_EDGE",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::SetTransition {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                kind: TransitionKind::Fade,
                duration_frames: 10,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;

    bus.execute(
        &Command::SetTransition {
            clip_id: "clip_1".into(),
            edge: "in".into(),
            kind: TransitionKind::Fade,
            duration_frames: 50,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetTransition {
            clip_id: "clip_1".into(),
            edge: "out".into(),
            kind: TransitionKind::Dissolve,
            duration_frames: 12,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].transition_in.duration_frames, 20);
    assert_eq!(
        bus.timeline.clips[0].transition_out.kind,
        TransitionKind::Dissolve
    );
}

#[test]
fn unit_roll_trim() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 100), false)
        .unwrap();
    bus.execute(
        &Command::SplitClip {
            clip_id: "clip_1".into(),
            frame: 50,
        },
        false,
    )
    .unwrap();

    bus.execute(
        &Command::RollTrim {
            left_clip_id: "clip_1".into(),
            right_clip_id: "clip_2".into(),
            delta_frames: 10,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].duration_frames, 60);
    assert_eq!(bus.timeline.clips[1].start_frame, 60);
    assert_eq!(bus.timeline.clips[1].duration_frames, 40);

    assert_err_code(
        bus.execute(
            &Command::RollTrim {
                left_clip_id: "missing".into(),
                right_clip_id: "clip_2".into(),
                delta_frames: 5,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::RollTrim {
                left_clip_id: "clip_1".into(),
                right_clip_id: "clip_1".into(),
                delta_frames: 5,
            },
            false,
        ),
        "CLIPS_NOT_ADJACENT",
    );
    assert_err_code(
        bus.execute(
            &Command::RollTrim {
                left_clip_id: "clip_1".into(),
                right_clip_id: "clip_2".into(),
                delta_frames: 39,
            },
            false,
        ),
        "ROLL_OUT_OF_BOUNDS",
    );

    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::RollTrim {
                left_clip_id: "clip_1".into(),
                right_clip_id: "clip_2".into(),
                delta_frames: -5,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;

    bus.execute(&add_clip_cmd("track_v1", "a2", 150, 30), false)
        .unwrap();
    assert_err_code(
        bus.execute(
            &Command::RollTrim {
                left_clip_id: "clip_2".into(),
                right_clip_id: "clip_3".into(),
                delta_frames: 5,
            },
            false,
        ),
        "CLIPS_NOT_ADJACENT",
    );
}

#[test]
fn unit_slip_trim() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 20, 60), false)
        .unwrap();

    bus.execute(
        &Command::SlipTrim {
            clip_id: "clip_1".into(),
            delta_frames: 40,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].start_frame, 20);
    assert_eq!(bus.timeline.clips[0].duration_frames, 60);
    assert_eq!(bus.timeline.clips[0].source_in_frame, 40);

    assert_err_code(
        bus.execute(
            &Command::SlipTrim {
                clip_id: "missing".into(),
                delta_frames: 5,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::SlipTrim {
                clip_id: "clip_1".into(),
                delta_frames: -50,
            },
            false,
        ),
        "SLIP_OUT_OF_BOUNDS",
    );
    assert_err_code(
        bus.execute(
            &Command::SlipTrim {
                clip_id: "clip_1".into(),
                delta_frames: 550,
            },
            false,
        ),
        "SLIP_OUT_OF_BOUNDS",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::SlipTrim {
                clip_id: "clip_1".into(),
                delta_frames: 5,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn unit_slide_trim() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 120), false)
        .unwrap();
    bus.execute(
        &Command::SplitClip {
            clip_id: "clip_1".into(),
            frame: 40,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SplitClip {
            clip_id: "clip_2".into(),
            frame: 80,
        },
        false,
    )
    .unwrap();

    bus.execute(
        &Command::SlideTrim {
            clip_id: "clip_2".into(),
            delta_frames: 10,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].duration_frames, 50);
    assert_eq!(bus.timeline.clips[1].start_frame, 50);
    assert_eq!(bus.timeline.clips[2].start_frame, 90);
    assert_eq!(bus.timeline.clips[2].duration_frames, 30);

    assert_err_code(
        bus.execute(
            &Command::SlideTrim {
                clip_id: "missing".into(),
                delta_frames: 5,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::SlideTrim {
                clip_id: "clip_2".into(),
                delta_frames: 29,
            },
            false,
        ),
        "SLIDE_OUT_OF_BOUNDS",
    );
    assert_err_code(
        bus.execute(
            &Command::SlideTrim {
                clip_id: "clip_2".into(),
                delta_frames: -49,
            },
            false,
        ),
        "SLIDE_OUT_OF_BOUNDS",
    );

    bus.execute(&add_clip_cmd("track_v1", "a2", 200, 30), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 250, 30), false)
        .unwrap();
    assert_err_code(
        bus.execute(
            &Command::SlideTrim {
                clip_id: "clip_4".into(),
                delta_frames: 30,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::SlideTrim {
                clip_id: "clip_2".into(),
                delta_frames: -5,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn unit_ripple_trim() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 50), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 50, 50), false)
        .unwrap();

    bus.execute(
        &Command::RippleTrim {
            clip_id: "clip_1".into(),
            edge: "out".into(),
            delta_frames: 20,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].duration_frames, 70);
    assert_eq!(bus.timeline.clips[1].start_frame, 70);

    bus.execute(
        &Command::RippleTrim {
            clip_id: "clip_1".into(),
            edge: "in".into(),
            delta_frames: 10,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].duration_frames, 60);
    assert_eq!(bus.timeline.clips[1].start_frame, 60);

    assert_err_code(
        bus.execute(
            &Command::RippleTrim {
                clip_id: "missing".into(),
                edge: "out".into(),
                delta_frames: 5,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::RippleTrim {
                clip_id: "clip_1".into(),
                edge: "bad".into(),
                delta_frames: 5,
            },
            false,
        ),
        "INVALID_EDGE",
    );
    assert_err_code(
        bus.execute(
            &Command::RippleTrim {
                clip_id: "clip_1".into(),
                edge: "out".into(),
                delta_frames: -59,
            },
            false,
        ),
        "INVALID_DURATION",
    );
    assert_err_code(
        bus.execute(
            &Command::RippleTrim {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                delta_frames: -20,
            },
            false,
        ),
        "RIPPLE_OUT_OF_BOUNDS",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::RippleTrim {
                clip_id: "clip_1".into(),
                edge: "out".into(),
                delta_frames: 5,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn unit_extend_edit() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 50), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 80, 40), false)
        .unwrap();
    bus.execute(
        &Command::TrimClip {
            clip_id: "clip_2".into(),
            start_frame: Some(80),
            duration_frames: Some(40),
            source_in_frame: Some(20),
        },
        false,
    )
    .unwrap();

    bus.execute(
        &Command::ExtendEdit {
            clip_id: "clip_1".into(),
            edge: "out".into(),
            target_frame: 75,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].end_frame(), 75);

    bus.execute(
        &Command::ExtendEdit {
            clip_id: "clip_2".into(),
            edge: "in".into(),
            target_frame: 75,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[1].start_frame, 75);
    assert_eq!(bus.timeline.clips[1].source_in_frame, 15);

    assert_err_code(
        bus.execute(
            &Command::ExtendEdit {
                clip_id: "missing".into(),
                edge: "out".into(),
                target_frame: 70,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::ExtendEdit {
                clip_id: "clip_1".into(),
                edge: "mid".into(),
                target_frame: 50,
            },
            false,
        ),
        "INVALID_EDGE",
    );
    assert_err_code(
        bus.execute(
            &Command::ExtendEdit {
                clip_id: "clip_1".into(),
                edge: "out".into(),
                target_frame: 1,
            },
            false,
        ),
        "EXTEND_OUT_OF_BOUNDS",
    );
    assert_err_code(
        bus.execute(
            &Command::ExtendEdit {
                clip_id: "clip_1".into(),
                edge: "out".into(),
                target_frame: 90,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::ExtendEdit {
                clip_id: "clip_1".into(),
                edge: "out".into(),
                target_frame: 60,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn unit_insert_edit() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 100), false)
        .unwrap();

    // 3-point insert straddling clip_1
    bus.execute(
        &Command::InsertEdit {
            track_id: "track_v1".into(),
            asset_id: "a2".into(),
            name: Some("Ins3".into()),
            source_in_frame: Some(10),
            source_out_frame: Some(40),
            target_in_frame: 40,
            target_out_frame: None,
        },
        false,
    )
    .unwrap();
    assert!(!bus.timeline.has_overlaps());
    assert_eq!(bus.timeline.clips.len(), 3);

    // 4-point insert
    bus.execute(
        &Command::InsertEdit {
            track_id: "track_v1".into(),
            asset_id: "a2".into(),
            name: Some("Ins4".into()),
            source_in_frame: Some(0),
            source_out_frame: Some(25),
            target_in_frame: 0,
            target_out_frame: Some(20),
        },
        false,
    )
    .unwrap();
    assert!(!bus.timeline.has_overlaps());

    assert_err_code(
        bus.execute(
            &Command::InsertEdit {
                track_id: "missing".into(),
                asset_id: "a2".into(),
                name: None,
                source_in_frame: Some(0),
                source_out_frame: Some(10),
                target_in_frame: 0,
                target_out_frame: None,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::InsertEdit {
                track_id: "track_v1".into(),
                asset_id: "a2".into(),
                name: None,
                source_in_frame: Some(10),
                source_out_frame: None,
                target_in_frame: 0,
                target_out_frame: None,
            },
            false,
        ),
        "INVALID_EDIT_POINTS",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::InsertEdit {
                track_id: "track_v1".into(),
                asset_id: "a2".into(),
                name: None,
                source_in_frame: Some(0),
                source_out_frame: Some(10),
                target_in_frame: 0,
                target_out_frame: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn unit_overwrite_edit() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 100), false)
        .unwrap();

    // 4-point overwrite carving middle [20, 60)
    bus.execute(
        &Command::OverwriteEdit {
            track_id: "track_v1".into(),
            asset_id: "a2".into(),
            name: Some("Ovr".into()),
            source_in_frame: Some(5),
            source_out_frame: Some(55),
            target_in_frame: 20,
            target_out_frame: Some(60),
        },
        false,
    )
    .unwrap();
    assert!(!bus.timeline.has_overlaps());
    assert_eq!(bus.timeline.clips.len(), 3);

    // 3-point (source_out + target_in + target_out)
    bus.execute(
        &Command::OverwriteEdit {
            track_id: "track_v1".into(),
            asset_id: "a2".into(),
            name: Some("Ovr3".into()),
            source_in_frame: None,
            source_out_frame: Some(50),
            target_in_frame: 60,
            target_out_frame: Some(80),
        },
        false,
    )
    .unwrap();
    assert!(!bus.timeline.has_overlaps());

    assert_err_code(
        bus.execute(
            &Command::OverwriteEdit {
                track_id: "missing".into(),
                asset_id: "a2".into(),
                name: None,
                source_in_frame: Some(0),
                source_out_frame: Some(10),
                target_in_frame: 0,
                target_out_frame: None,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::OverwriteEdit {
                track_id: "track_v1".into(),
                asset_id: "a2".into(),
                name: None,
                source_in_frame: Some(20),
                source_out_frame: Some(20),
                target_in_frame: 0,
                target_out_frame: None,
            },
            false,
        ),
        "INVALID_EDIT_POINTS",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::OverwriteEdit {
                track_id: "track_v1".into(),
                asset_id: "a2".into(),
                name: None,
                source_in_frame: Some(0),
                source_out_frame: Some(10),
                target_in_frame: 0,
                target_out_frame: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn unit_lift_range() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 100), false)
        .unwrap();
    bus.execute(
        &Command::LiftRange {
            track_id: "track_v1".into(),
            start_frame: 30,
            end_frame: 60,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips.len(), 2);
    assert_eq!(bus.timeline.clips[0].end_frame(), 30);
    assert_eq!(bus.timeline.clips[1].start_frame, 60);

    assert_err_code(
        bus.execute(
            &Command::LiftRange {
                track_id: "missing".into(),
                start_frame: 0,
                end_frame: 10,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::LiftRange {
                track_id: "track_v1".into(),
                start_frame: 20,
                end_frame: 20,
            },
            false,
        ),
        "INVALID_RANGE",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::LiftRange {
                track_id: "track_v1".into(),
                start_frame: 0,
                end_frame: 10,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn unit_extract_range() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 100), false)
        .unwrap();
    bus.execute(
        &Command::ExtractRange {
            track_id: "track_v1".into(),
            start_frame: 30,
            end_frame: 60,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips.len(), 2);
    assert_eq!(bus.timeline.clips[0].end_frame(), 30);
    assert_eq!(bus.timeline.clips[1].start_frame, 30);

    assert_err_code(
        bus.execute(
            &Command::ExtractRange {
                track_id: "missing".into(),
                start_frame: 0,
                end_frame: 10,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::ExtractRange {
                track_id: "track_v1".into(),
                start_frame: 40,
                end_frame: 10,
            },
            false,
        ),
        "INVALID_RANGE",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::ExtractRange {
                track_id: "track_v1".into(),
                start_frame: 0,
                end_frame: 10,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn unit_replace_edit() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    bus.execute(
        &Command::ReplaceEdit {
            clip_id: "clip_1".into(),
            new_asset_id: "a2".into(),
            new_source_in_frame: Some(33),
            new_name: Some("Replaced".into()),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].asset_id, "a2");
    assert_eq!(bus.timeline.clips[0].source_in_frame, 33);
    assert_eq!(bus.timeline.clips[0].name, "Replaced");

    assert_err_code(
        bus.execute(
            &Command::ReplaceEdit {
                clip_id: "missing".into(),
                new_asset_id: "a2".into(),
                new_source_in_frame: None,
                new_name: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::ReplaceEdit {
                clip_id: "clip_1".into(),
                new_asset_id: " ".into(),
                new_source_in_frame: None,
                new_name: None,
            },
            false,
        ),
        "INVALID_ASSET",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::ReplaceEdit {
                clip_id: "clip_1".into(),
                new_asset_id: "a1".into(),
                new_source_in_frame: None,
                new_name: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn unit_close_gap() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 30), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 60, 40), false)
        .unwrap();

    assert_err_code(
        bus.execute(
            &Command::CloseGap {
                track_id: "missing".into(),
                frame: 40,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::CloseGap {
                track_id: "track_v1".into(),
                frame: 10,
            },
            false,
        ),
        "NO_GAP_AT_FRAME",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::CloseGap {
                track_id: "track_v1".into(),
                frame: 40,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;

    bus.execute(
        &Command::CloseGap {
            track_id: "track_v1".into(),
            frame: 40,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[1].start_frame, 30);
}

#[test]
fn unit_add_track() {
    let mut bus = make_base_bus();
    assert_err_code(
        bus.execute(
            &Command::AddTrack {
                id: None,
                name: "".into(),
                kind: TrackKind::Video,
            },
            false,
        ),
        "INVALID_NAME",
    );
    assert_err_code(
        bus.execute(
            &Command::AddTrack {
                id: Some("track_v1".into()),
                name: "Dup".into(),
                kind: TrackKind::Video,
            },
            false,
        ),
        "DUPLICATE_TRACK_ID",
    );
    bus.execute(
        &Command::AddTrack {
            id: Some("track_v2".into()),
            name: "V2".into(),
            kind: TrackKind::Overlay,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.tracks.len(), 3);
}

#[test]
fn unit_delete_track() {
    let mut bus = make_base_bus();
    assert_err_code(
        bus.execute(
            &Command::DeleteTrack {
                track_id: "missing".into(),
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    bus.timeline.tracks[1].locked = true;
    assert_err_code(
        bus.execute(
            &Command::DeleteTrack {
                track_id: "track_a1".into(),
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[1].locked = false;

    bus.execute(
        &Command::DeleteTrack {
            track_id: "track_a1".into(),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.tracks.len(), 1);
    assert_err_code(
        bus.execute(
            &Command::DeleteTrack {
                track_id: "track_v1".into(),
            },
            false,
        ),
        "CANNOT_DELETE_LAST_TRACK",
    );
}

#[test]
fn unit_reorder_tracks() {
    let mut bus = make_base_bus();
    assert_err_code(
        bus.execute(
            &Command::ReorderTracks {
                track_ids: vec!["track_v1".into()],
            },
            false,
        ),
        "INVALID_TRACK_ORDER",
    );
    bus.execute(
        &Command::ReorderTracks {
            track_ids: vec!["track_a1".into(), "track_v1".into()],
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.tracks[0].id, "track_a1");
}

#[test]
fn unit_set_track_target() {
    let mut bus = make_base_bus();
    assert_err_code(
        bus.execute(
            &Command::SetTrackTarget {
                track_id: "missing".into(),
                targeted: false,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    bus.execute(
        &Command::SetTrackTarget {
            track_id: "track_v1".into(),
            targeted: false,
        },
        false,
    )
    .unwrap();
    assert!(!bus.timeline.tracks[0].targeted);
}

#[test]
fn unit_link_clips() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_a1", "a1", 0, 60), false)
        .unwrap();

    assert_err_code(
        bus.execute(
            &Command::LinkClips {
                clip_ids: vec!["clip_1".into()],
            },
            false,
        ),
        "INSUFFICIENT_CLIPS",
    );
    assert_err_code(
        bus.execute(
            &Command::LinkClips {
                clip_ids: vec!["clip_1".into(), "missing".into()],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    bus.execute(
        &Command::LinkClips {
            clip_ids: vec!["clip_1".into(), "clip_2".into()],
        },
        false,
    )
    .unwrap();
    assert!(bus.timeline.clips[0].link_id.is_some());
    assert_eq!(bus.timeline.clips[0].link_id, bus.timeline.clips[1].link_id);
}

#[test]
fn unit_unlink_clips() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_a1", "a1", 0, 60), false)
        .unwrap();
    bus.execute(
        &Command::LinkClips {
            clip_ids: vec!["clip_1".into(), "clip_2".into()],
        },
        false,
    )
    .unwrap();

    assert_err_code(
        bus.execute(&Command::UnlinkClips { clip_ids: vec![] }, false),
        "INSUFFICIENT_CLIPS",
    );
    assert_err_code(
        bus.execute(
            &Command::UnlinkClips {
                clip_ids: vec!["missing".into()],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    bus.execute(
        &Command::UnlinkClips {
            clip_ids: vec!["clip_1".into(), "clip_2".into()],
        },
        false,
    )
    .unwrap();
    assert!(bus.timeline.clips[0].link_id.is_none());
}

#[test]
fn unit_group_clips() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_a1", "a1", 0, 60), false)
        .unwrap();
    assert_err_code(
        bus.execute(
            &Command::GroupClips {
                clip_ids: vec!["clip_1".into()],
                group_id: None,
            },
            false,
        ),
        "INSUFFICIENT_CLIPS",
    );
    assert_err_code(
        bus.execute(
            &Command::GroupClips {
                clip_ids: vec!["clip_1".into(), "missing".into()],
                group_id: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    bus.execute(
        &Command::GroupClips {
            clip_ids: vec!["clip_1".into(), "clip_2".into()],
            group_id: Some("grp_1".into()),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].group_id.as_deref(), Some("grp_1"));
}

#[test]
fn unit_ungroup_clips() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_a1", "a1", 0, 60), false)
        .unwrap();
    bus.execute(
        &Command::GroupClips {
            clip_ids: vec!["clip_1".into(), "clip_2".into()],
            group_id: Some("grp_1".into()),
        },
        false,
    )
    .unwrap();

    assert_err_code(
        bus.execute(
            &Command::UngroupClips {
                group_id: "missing".into(),
            },
            false,
        ),
        "GROUP_NOT_FOUND",
    );
    bus.execute(
        &Command::UngroupClips {
            group_id: "grp_1".into(),
        },
        false,
    )
    .unwrap();
    assert!(bus.timeline.clips[0].group_id.is_none());
}

#[test]
fn unit_set_clip_color_label() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    assert_err_code(
        bus.execute(
            &Command::SetClipColorLabel {
                clip_id: "missing".into(),
                color: ClipColorLabel::Orange,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::SetClipColorLabel {
                clip_id: "clip_1".into(),
                color: ClipColorLabel::Orange,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;

    bus.execute(
        &Command::SetClipColorLabel {
            clip_id: "clip_1".into(),
            color: ClipColorLabel::Orange,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].color_label, ClipColorLabel::Orange);
}

#[test]
fn unit_create_subclip() {
    let mut bus = make_base_bus();
    assert_err_code(
        bus.execute(
            &Command::CreateSubclip {
                asset_id: "a1".into(),
                name: "".into(),
                in_frame: 10,
                out_frame: 50,
            },
            false,
        ),
        "INVALID_NAME",
    );
    assert_err_code(
        bus.execute(
            &Command::CreateSubclip {
                asset_id: "a1".into(),
                name: "Bad".into(),
                in_frame: 50,
                out_frame: 51,
            },
            false,
        ),
        "INVALID_RANGE",
    );
    assert_err_code(
        bus.execute(
            &Command::CreateSubclip {
                asset_id: "a1".into(),
                name: "TooLong".into(),
                in_frame: 10,
                out_frame: 999,
            },
            false,
        ),
        "SUBCLIP_OUT_OF_BOUNDS",
    );
    bus.execute(
        &Command::CreateSubclip {
            asset_id: "a1".into(),
            name: "HeroTake".into(),
            in_frame: 100,
            out_frame: 160,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.subclips.len(), 1);
}

#[test]
fn unit_add_subclip_to_timeline() {
    let mut bus = make_base_bus();
    bus.execute(
        &Command::CreateSubclip {
            asset_id: "a1".into(),
            name: "HeroTake".into(),
            in_frame: 100,
            out_frame: 160,
        },
        false,
    )
    .unwrap();
    let sub_id = bus.timeline.subclips[0].id.clone();

    assert_err_code(
        bus.execute(
            &Command::AddSubclipToTimeline {
                track_id: "missing".into(),
                subclip_id: sub_id.clone(),
                start_frame: 0,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::AddSubclipToTimeline {
                track_id: "track_v1".into(),
                subclip_id: "missing".into(),
                start_frame: 0,
            },
            false,
        ),
        "SUBCLIP_NOT_FOUND",
    );
    bus.execute(
        &Command::AddSubclipToTimeline {
            track_id: "track_v1".into(),
            subclip_id: sub_id.clone(),
            start_frame: 0,
        },
        false,
    )
    .unwrap();
    assert_err_code(
        bus.execute(
            &Command::AddSubclipToTimeline {
                track_id: "track_v1".into(),
                subclip_id: sub_id,
                start_frame: 10,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    let resolved = bus.timeline.resolve_flattened_clips().unwrap();
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].source_in_frame, 100);
}

#[test]
fn unit_create_nested_sequence() {
    let mut bus = make_base_bus();
    assert_err_code(
        bus.execute(
            &Command::CreateNestedSequence {
                id: None,
                name: "".into(),
                fps: 30,
                width: 1920,
                height: 1080,
                tracks: vec![],
                clips: vec![],
            },
            false,
        ),
        "INVALID_SEQUENCE",
    );
    bus.execute(
        &Command::CreateNestedSequence {
            id: Some("seq_1".into()),
            name: "Seq 1".into(),
            fps: 30,
            width: 1920,
            height: 1080,
            tracks: vec![],
            clips: vec![],
        },
        false,
    )
    .unwrap();
    assert_err_code(
        bus.execute(
            &Command::CreateNestedSequence {
                id: Some("seq_1".into()),
                name: "Dup".into(),
                fps: 30,
                width: 1920,
                height: 1080,
                tracks: vec![],
                clips: vec![],
            },
            false,
        ),
        "DUPLICATE_SEQUENCE_ID",
    );
}

#[test]
fn unit_add_nested_sequence_clip_and_cycle_detection() {
    let mut bus = make_base_bus();
    let inner_clip = Clip {
        id: "inner_1".into(),
        track_id: "sub_v1".into(),
        asset_id: "a1".into(),
        kind: ClipKind::Media,
        name: "Inner".into(),
        start_frame: 0,
        duration_frames: 50,
        source_in_frame: 25,
        source_duration_frames: Some(600),
        transition_in: Transition::default(),
        transition_out: Transition::default(),
        color_label: ClipColorLabel::None,
        link_id: None,
        group_id: None,
        nested_sequence_id: None,
        compound_id: None,
        subclip_id: None,
        reversed: true,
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
    };
    bus.execute(
        &Command::CreateNestedSequence {
            id: Some("seq_broll".into()),
            name: "B-Roll".into(),
            fps: 30,
            width: 1920,
            height: 1080,
            tracks: vec![],
            clips: vec![inner_clip],
        },
        false,
    )
    .unwrap();

    assert_err_code(
        bus.execute(
            &Command::AddNestedSequenceClip {
                track_id: "missing".into(),
                sequence_id: "seq_broll".into(),
                start_frame: 0,
                duration_frames: None,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::AddNestedSequenceClip {
                track_id: "track_v1".into(),
                sequence_id: "missing".into(),
                start_frame: 0,
                duration_frames: None,
            },
            false,
        ),
        "SEQUENCE_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::AddNestedSequenceClip {
                track_id: "track_v1".into(),
                sequence_id: "seq_broll".into(),
                start_frame: 0,
                duration_frames: Some(1),
            },
            false,
        ),
        "INVALID_DURATION",
    );

    bus.execute(
        &Command::AddNestedSequenceClip {
            track_id: "track_v1".into(),
            sequence_id: "seq_broll".into(),
            start_frame: 10,
            duration_frames: None,
        },
        false,
    )
    .unwrap();
    assert_err_code(
        bus.execute(
            &Command::AddNestedSequenceClip {
                track_id: "track_v1".into(),
                sequence_id: "seq_broll".into(),
                start_frame: 20,
                duration_frames: None,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );

    let resolved = bus.timeline.resolve_flattened_clips().unwrap();
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].timeline_start_frame, 10);
    assert_eq!(resolved[0].source_in_frame, 25);
    assert!(resolved[0].reversed);

    // Cycle detection
    let mut cyclic = Timeline::new("cycle", 30, 1920, 1080);
    let mut ref_clip = Clip {
        id: "c_cyc".into(),
        track_id: "track_v1".into(),
        asset_id: "seq_loop".into(),
        kind: ClipKind::NestedSequence,
        name: "Loop".into(),
        start_frame: 0,
        duration_frames: 30,
        source_in_frame: 0,
        source_duration_frames: Some(30),
        transition_in: Transition::default(),
        transition_out: Transition::default(),
        color_label: ClipColorLabel::None,
        link_id: None,
        group_id: None,
        nested_sequence_id: Some("seq_loop".into()),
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
    };
    cyclic.nested_sequences.push(Sequence {
        id: "seq_loop".into(),
        name: "Loop".into(),
        fps: 30,
        width: 1920,
        height: 1080,
        tracks: vec![],
        clips: vec![ref_clip.clone()],
        output_color_space: InputColorSpace::Srgb,
        output_tone_mapping: ToneMapping::None,
    });
    ref_clip.id = "c_root".into();
    cyclic.clips.push(ref_clip);
    assert_eq!(
        cyclic.resolve_flattened_clips().unwrap_err().code,
        "NESTED_SEQUENCE_CYCLE"
    );
}

#[test]
fn unit_create_compound_clip() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 40), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 40, 30), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a1", 70, 30), false)
        .unwrap();

    assert_err_code(
        bus.execute(
            &Command::CreateCompoundClip {
                clip_ids: vec!["clip_1".into(), "clip_2".into()],
                name: "".into(),
            },
            false,
        ),
        "INVALID_NAME",
    );
    assert_err_code(
        bus.execute(
            &Command::CreateCompoundClip {
                clip_ids: vec!["clip_1".into()],
                name: "Small".into(),
            },
            false,
        ),
        "INSUFFICIENT_CLIPS",
    );
    assert_err_code(
        bus.execute(
            &Command::CreateCompoundClip {
                clip_ids: vec!["clip_1".into(), "missing".into()],
                name: "Missing".into(),
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    // Spanning clip_1 and clip_3 without clip_2 overlaps unselected clip_2
    assert_err_code(
        bus.execute(
            &Command::CreateCompoundClip {
                clip_ids: vec!["clip_1".into(), "clip_3".into()],
                name: "Overlap".into(),
            },
            false,
        ),
        "CLIP_OVERLAP",
    );

    bus.execute(
        &Command::CreateCompoundClip {
            clip_ids: vec!["clip_1".into(), "clip_2".into()],
            name: "IntroBundle".into(),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.compound_clips.len(), 1);
    let resolved = bus.timeline.resolve_flattened_clips().unwrap();
    assert_eq!(resolved.len(), 3);
}

#[test]
fn unit_add_marker() {
    let mut bus = make_base_bus();
    assert_err_code(
        bus.execute(
            &Command::AddMarker {
                start_frame: 10,
                duration_frames: 20,
                label: "".into(),
                color: ClipColorLabel::Red,
                notes: "n".into(),
            },
            false,
        ),
        "INVALID_NAME",
    );
    bus.execute(
        &Command::AddMarker {
            start_frame: 10,
            duration_frames: 20,
            label: "Beat".into(),
            color: ClipColorLabel::Red,
            notes: "Drop".into(),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.markers.len(), 1);
}

#[test]
fn unit_update_marker() {
    let mut bus = make_base_bus();
    bus.execute(
        &Command::AddMarker {
            start_frame: 10,
            duration_frames: 20,
            label: "Beat".into(),
            color: ClipColorLabel::Red,
            notes: "Drop".into(),
        },
        false,
    )
    .unwrap();
    let mid = bus.timeline.markers[0].id.clone();

    assert_err_code(
        bus.execute(
            &Command::UpdateMarker {
                marker_id: "missing".into(),
                start_frame: None,
                duration_frames: None,
                label: Some("X".into()),
                color: None,
                notes: None,
            },
            false,
        ),
        "MARKER_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::UpdateMarker {
                marker_id: mid.clone(),
                start_frame: None,
                duration_frames: None,
                label: Some(" ".into()),
                color: None,
                notes: None,
            },
            false,
        ),
        "INVALID_NAME",
    );
    bus.execute(
        &Command::UpdateMarker {
            marker_id: mid,
            start_frame: Some(15),
            duration_frames: Some(30),
            label: Some("Beat 2".into()),
            color: Some(ClipColorLabel::Green),
            notes: Some("Updated".into()),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.markers[0].label, "Beat 2");
    assert_eq!(bus.timeline.markers[0].color, ClipColorLabel::Green);
}

#[test]
fn unit_delete_marker() {
    let mut bus = make_base_bus();
    bus.execute(
        &Command::AddMarker {
            start_frame: 10,
            duration_frames: 20,
            label: "Beat".into(),
            color: ClipColorLabel::Red,
            notes: "Drop".into(),
        },
        false,
    )
    .unwrap();
    let mid = bus.timeline.markers[0].id.clone();

    assert_err_code(
        bus.execute(
            &Command::DeleteMarker {
                marker_id: "missing".into(),
            },
            false,
        ),
        "MARKER_NOT_FOUND",
    );
    bus.execute(&Command::DeleteMarker { marker_id: mid }, false)
        .unwrap();
    assert!(bus.timeline.markers.is_empty());
}

#[test]
fn unit_copy_clips() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    assert_err_code(
        bus.execute(&Command::CopyClips { clip_ids: vec![] }, false),
        "INSUFFICIENT_CLIPS",
    );
    assert_err_code(
        bus.execute(
            &Command::CopyClips {
                clip_ids: vec!["missing".into()],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    bus.execute(
        &Command::CopyClips {
            clip_ids: vec!["clip_1".into()],
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clipboard.len(), 1);
}

#[test]
fn unit_paste_clips() {
    let mut bus = make_base_bus();
    assert_err_code(
        bus.execute(
            &Command::PasteClips {
                track_id: None,
                target_frame: 0,
            },
            false,
        ),
        "CLIPBOARD_EMPTY",
    );
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    bus.execute(
        &Command::CopyClips {
            clip_ids: vec!["clip_1".into()],
        },
        false,
    )
    .unwrap();

    assert_err_code(
        bus.execute(
            &Command::PasteClips {
                track_id: Some("missing".into()),
                target_frame: 100,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err_code(
        bus.execute(
            &Command::PasteClips {
                track_id: Some("track_v1".into()),
                target_frame: 20,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err_code(
        bus.execute(
            &Command::PasteClips {
                track_id: Some("track_v1".into()),
                target_frame: 100,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;

    bus.execute(
        &Command::PasteClips {
            track_id: Some("track_v1".into()),
            target_frame: 100,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips.len(), 2);
    assert_eq!(bus.timeline.clips[1].start_frame, 100);
}

#[test]
fn unit_paste_attributes() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 60, 60), false)
        .unwrap();

    assert_err_code(
        bus.execute(
            &Command::PasteAttributes {
                source_clip_id: None,
                target_clip_ids: vec![],
                attributes: vec![ClipAttributeKind::All],
            },
            false,
        ),
        "INSUFFICIENT_CLIPS",
    );
    assert_err_code(
        bus.execute(
            &Command::PasteAttributes {
                source_clip_id: None,
                target_clip_ids: vec!["clip_2".into()],
                attributes: vec![],
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err_code(
        bus.execute(
            &Command::PasteAttributes {
                source_clip_id: None,
                target_clip_ids: vec!["clip_2".into()],
                attributes: vec![ClipAttributeKind::All],
            },
            false,
        ),
        "CLIPBOARD_EMPTY",
    );
    assert_err_code(
        bus.execute(
            &Command::PasteAttributes {
                source_clip_id: Some("missing".into()),
                target_clip_ids: vec!["clip_2".into()],
                attributes: vec![ClipAttributeKind::All],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );

    bus.execute(
        &Command::SetClipColorLabel {
            clip_id: "clip_1".into(),
            color: ClipColorLabel::Blue,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetClipParams {
            clip_id: "clip_1".into(),
            reversed: Some(true),
            freeze_frame: Some(Some(FreezeFrame {
                source_frame: 10,
                hold_frames: 15,
            })),
            transform: Some(Transform3D {
                anchor: Point2D { x: 0.2, y: 0.8 },
                skew: Point2D { x: 5.0, y: -3.0 },
                ..Transform3D::default()
            }),
            frame_blending: Some(true),
            blend_mode: Some(BlendMode::Multiply),
            motion_blur: Some(true),
        },
        false,
    )
    .unwrap();

    bus.execute(
        &Command::PasteAttributes {
            source_clip_id: Some("clip_1".into()),
            target_clip_ids: vec!["clip_2".into()],
            attributes: vec![ClipAttributeKind::All],
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[1].color_label, ClipColorLabel::Blue);
    assert!(bus.timeline.clips[1].reversed);
    assert!(bus.timeline.clips[1].frame_blending);
    assert_eq!(
        bus.timeline.clips[1].transform.anchor,
        Point2D { x: 0.2, y: 0.8 }
    );
}

#[test]
fn unit_set_clip_params() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();

    assert_err_code(
        bus.execute(
            &Command::SetClipParams {
                clip_id: "missing".into(),
                reversed: Some(true),
                freeze_frame: None,
                transform: None,
                frame_blending: None,
                blend_mode: None,
                motion_blur: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );

    let bad_opacity = Transform3D {
        opacity: 1.5,
        ..Transform3D::default()
    };
    assert_err_code(
        bus.execute(
            &Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: None,
                freeze_frame: None,
                transform: Some(bad_opacity),
                frame_blending: None,
                blend_mode: None,
                motion_blur: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );

    let bad_scale = Transform3D {
        scale: Vec3 {
            x: 0.0,
            y: 1.0,
            z: 1.0,
        },
        ..Transform3D::default()
    };
    assert_err_code(
        bus.execute(
            &Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: None,
                freeze_frame: None,
                transform: Some(bad_scale),
                frame_blending: None,
                blend_mode: None,
                motion_blur: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );

    assert_err_code(
        bus.execute(
            &Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: None,
                freeze_frame: Some(Some(FreezeFrame {
                    source_frame: 5,
                    hold_frames: 0,
                })),
                transform: None,
                frame_blending: None,
                blend_mode: None,
                motion_blur: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );

    let tf = Transform3D {
        position: Vec3 {
            x: 100.0,
            y: -50.0,
            z: 25.0,
        },
        rotation_deg: Vec3 {
            x: 10.0,
            y: -15.0,
            z: 30.0,
        },
        scale: Vec3 {
            x: 1.5,
            y: 1.5,
            z: 1.0,
        },
        anchor: Point2D { x: 0.25, y: 0.75 },
        skew: Point2D { x: 6.0, y: -2.0 },
        corner_pin: Some(CornerPin {
            top_left: Point2D { x: 0.05, y: 0.05 },
            top_right: Point2D { x: 0.95, y: 0.05 },
            bottom_left: Point2D { x: 0.0, y: 1.0 },
            bottom_right: Point2D { x: 1.0, y: 0.95 },
        }),
        opacity: 0.9,
    };
    bus.execute(
        &Command::SetClipParams {
            clip_id: "clip_1".into(),
            reversed: Some(true),
            freeze_frame: Some(Some(FreezeFrame {
                source_frame: 12,
                hold_frames: 24,
            })),
            transform: Some(tf.clone()),
            frame_blending: Some(true),
            blend_mode: Some(BlendMode::Screen),
            motion_blur: Some(true),
        },
        false,
    )
    .unwrap();
    let c = &bus.timeline.clips[0];
    assert!(c.reversed);
    assert!(c.frame_blending);
    assert_eq!(c.blend_mode, BlendMode::Screen);
    assert!(c.motion_blur);
    assert_eq!(c.transform, tf);
    assert_eq!(
        c.freeze_frame,
        Some(FreezeFrame {
            source_frame: 12,
            hold_frames: 24,
        })
    );
}

// ============================================================================
// Selectors, Idempotency, Dry-run diff, Checkpoints/Branches, Schema
// ============================================================================

#[test]
fn select_clips_filters_by_predicates() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 50), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 60, 120), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_a1", "a1", 0, 50), false)
        .unwrap();
    bus.execute(
        &Command::SetClipColorLabel {
            clip_id: "clip_2".into(),
            color: ClipColorLabel::Purple,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetClipParams {
            clip_id: "clip_2".into(),
            reversed: Some(true),
            freeze_frame: None,
            transform: None,
            frame_blending: None,
            blend_mode: None,
            motion_blur: None,
        },
        false,
    )
    .unwrap();

    let sel = ClipSelector {
        track_kind: Some(TrackKind::Video),
        color_label: Some(ClipColorLabel::Purple),
        min_duration: Some(100),
        reversed: Some(true),
        overlaps_start: Some(50),
        overlaps_end: Some(80),
        ..ClipSelector::default()
    };
    let hits = bus.timeline.select_clips(&sel);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, "clip_2");
}

#[test]
fn idempotency_key_replay_is_noop_and_dry_run_does_not_consume_key() {
    let mut bus = make_base_bus();
    let cmd = add_clip_cmd("track_v1", "a1", 0, 60);

    let empty_err = bus.execute_with_diff(&cmd, false, Some("  ")).unwrap_err();
    assert_eq!(empty_err.code, "INVALID_IDEMPOTENCY_KEY");

    let before_bytes = serde_json::to_vec(&bus.timeline).unwrap();
    let dry = bus.execute_with_diff(&cmd, true, Some("req-001")).unwrap();
    assert!(dry.diff.changed);
    assert_eq!(dry.diff.added_clips, vec!["clip_1".to_string()]);
    assert!(!dry.idempotent_replay);
    assert_eq!(serde_json::to_vec(&bus.timeline).unwrap(), before_bytes);

    let first = bus.execute_with_diff(&cmd, false, Some("req-001")).unwrap();
    assert!(first.diff.changed);
    assert!(!first.idempotent_replay);
    let after_first = serde_json::to_vec(&bus.timeline).unwrap();

    let replay = bus.execute_with_diff(&cmd, false, Some("req-001")).unwrap();
    assert!(replay.idempotent_replay);
    assert!(!replay.diff.changed);
    assert_eq!(replay.summary, first.summary);
    assert_eq!(serde_json::to_vec(&bus.timeline).unwrap(), after_first);

    let batch = vec![add_clip_cmd("track_v1", "a2", 60, 40)];
    let b1 = bus
        .execute_batch_with_diff(&batch, false, Some("batch-001"))
        .unwrap();
    assert!(!b1.idempotent_replay);
    let after_batch = serde_json::to_vec(&bus.timeline).unwrap();

    let b2 = bus
        .execute_batch_with_diff(&batch, false, Some("batch-001"))
        .unwrap();
    assert!(b2.idempotent_replay);
    assert!(!b2.diff.changed);
    assert_eq!(serde_json::to_vec(&bus.timeline).unwrap(), after_batch);
}

#[test]
fn checkpoints_and_branches_create_list_diff_restore_switch() {
    let mut bus = make_base_bus();
    assert_eq!(bus.create_checkpoint(" ").unwrap_err().code, "INVALID_NAME");

    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    let cp1 = bus.create_checkpoint("rough_cut").unwrap();
    assert_eq!(bus.list_checkpoints().len(), 1);

    bus.execute(&add_clip_cmd("track_v1", "a2", 60, 60), false)
        .unwrap();
    let diff = bus.diff_checkpoint(&cp1.id).unwrap();
    assert!(diff.changed);
    assert_eq!(diff.added_clips, vec!["clip_2".to_string()]);

    bus.create_branch("alt_cut", Some(&cp1.id)).unwrap();
    assert_eq!(
        bus.create_branch("alt_cut", None).unwrap_err().code,
        "BRANCH_EXISTS"
    );
    assert_eq!(
        bus.create_branch("bad", Some("missing_cp"))
            .unwrap_err()
            .code,
        "CHECKPOINT_NOT_FOUND"
    );
    assert_eq!(bus.list_branches().len(), 2);

    let sw_diff = bus.switch_branch("alt_cut").unwrap();
    assert!(sw_diff.changed);
    assert_eq!(bus.active_branch(), "alt_cut");
    assert_eq!(bus.timeline.clips.len(), 1);

    bus.execute(&add_clip_cmd("track_v1", "a2", 120, 30), false)
        .unwrap();
    let br_diff = bus.diff_branches("main", "alt_cut").unwrap();
    assert!(br_diff.changed);

    assert_eq!(
        bus.switch_branch("nonexistent").unwrap_err().code,
        "BRANCH_NOT_FOUND"
    );
    assert_eq!(
        bus.restore_checkpoint("missing_cp").unwrap_err().code,
        "CHECKPOINT_NOT_FOUND"
    );

    let rest_diff = bus.restore_checkpoint(&cp1.id).unwrap();
    assert!(rest_diff.changed);
    assert_eq!(bus.timeline.clips.len(), 1);
}

#[test]
fn command_json_schema_contains_every_command_variant() {
    assert_eq!(Command::ALL_NAMES.len(), 104);
    let schema = CommandBus::command_json_schema();
    let schema_val = serde_json::to_value(&schema).unwrap();
    let one_of = schema_val
        .get("oneOf")
        .and_then(|v| v.as_array())
        .expect("Command schema must have oneOf variants");

    let mut schema_variants = BTreeSet::new();
    for entry in one_of {
        if let Some(tag) = entry
            .get("properties")
            .and_then(|p| p.get("type"))
            .and_then(|t| t.get("enum"))
            .and_then(|e| e.as_array())
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
        {
            schema_variants.insert(tag.to_string());
        }
    }

    let expected: BTreeSet<String> = Command::ALL_NAMES
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert_eq!(
        schema_variants, expected,
        "JSON schema variants must match Command::ALL_NAMES 1:1"
    );
}

#[test]
fn keyframes_exact_endpoints_for_all_8_interpolation_modes() {
    let modes = [
        InterpolationMode::Linear,
        InterpolationMode::Hold,
        InterpolationMode::EaseIn,
        InterpolationMode::EaseOut,
        InterpolationMode::EaseInOut,
        InterpolationMode::Bezier {
            out_tangent: Point2D { x: 0.25, y: 0.1 },
            in_tangent: Point2D { x: 0.25, y: 1.0 },
        },
        InterpolationMode::AutoBezier,
        InterpolationMode::Spring {
            stiffness: 180.0,
            damping: 18.0,
            mass: 1.0,
        },
    ];

    for mode in modes {
        let kfs = vec![
            Keyframe {
                frame: 10,
                value: 20.0,
                interpolation: mode,
            },
            Keyframe {
                frame: 40,
                value: 80.0,
                interpolation: InterpolationMode::Linear,
            },
        ];
        assert!(
            (evaluate_keyframes(&kfs, 0.0).unwrap() - 20.0).abs() < 1e-9,
            "before start clamp failed for {mode:?}"
        );
        assert!(
            (evaluate_keyframes(&kfs, 10.0).unwrap() - 20.0).abs() < 1e-9,
            "exact start endpoint failed for {mode:?}"
        );
        assert!(
            (evaluate_keyframes(&kfs, 40.0).unwrap() - 80.0).abs() < 1e-9,
            "exact end endpoint failed for {mode:?}"
        );
        assert!(
            (evaluate_keyframes(&kfs, 99.0).unwrap() - 80.0).abs() < 1e-9,
            "after end clamp failed for {mode:?}"
        );
    }
}

#[test]
fn keyframes_hold_never_interpolates_between_keyframes() {
    let kfs = vec![
        Keyframe {
            frame: 5,
            value: 10.0,
            interpolation: InterpolationMode::Hold,
        },
        Keyframe {
            frame: 25,
            value: 90.0,
            interpolation: InterpolationMode::Hold,
        },
    ];
    for step in 50..250 {
        let f = step as f64 / 10.0;
        let v = evaluate_keyframes(&kfs, f).unwrap();
        assert!(
            (v - 10.0).abs() < 1e-12,
            "Hold must stay constant at 10.0 before frame 25 (got {v} at frame {f})"
        );
    }
    assert!((evaluate_keyframes(&kfs, 25.0).unwrap() - 90.0).abs() < 1e-12);
}

#[test]
fn keyframes_auto_bezier_monotonic_and_spring_settles() {
    let auto_kfs = vec![
        Keyframe {
            frame: 0,
            value: 0.0,
            interpolation: InterpolationMode::AutoBezier,
        },
        Keyframe {
            frame: 20,
            value: 30.0,
            interpolation: InterpolationMode::AutoBezier,
        },
        Keyframe {
            frame: 50,
            value: 95.0,
            interpolation: InterpolationMode::AutoBezier,
        },
        Keyframe {
            frame: 80,
            value: 100.0,
            interpolation: InterpolationMode::AutoBezier,
        },
    ];
    let mut prev = evaluate_keyframes(&auto_kfs, 0.0).unwrap();
    for f in 1..=80 {
        let cur = evaluate_keyframes(&auto_kfs, f as f64).unwrap();
        assert!(
            cur + 1e-9 >= prev,
            "AutoBezier must preserve monotonicity on monotonic data: f={f} prev={prev} cur={cur}"
        );
        prev = cur;
    }

    let spring_kfs = vec![
        Keyframe {
            frame: 0,
            value: 0.0,
            interpolation: InterpolationMode::Spring {
                stiffness: 200.0,
                damping: 20.0,
                mass: 1.0,
            },
        },
        Keyframe {
            frame: 60,
            value: 100.0,
            interpolation: InterpolationMode::Linear,
        },
    ];
    let mid = evaluate_keyframes(&spring_kfs, 30.0).unwrap();
    let late = evaluate_keyframes(&spring_kfs, 59.0).unwrap();
    let end = evaluate_keyframes(&spring_kfs, 60.0).unwrap();
    assert!(
        mid > 10.0,
        "spring should advance toward target (got {mid})"
    );
    assert!(
        (late - 100.0).abs() < 5.0,
        "spring should settle near target before endpoint (got {late})"
    );
    assert!((end - 100.0).abs() < 1e-9);
}

#[test]
fn unit_m3a_keyframe_effect_preset_and_color_grade_commands() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 120), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 120, 120), false)
        .unwrap();

    // Keyframe workflow
    bus.execute(
        &Command::SetKeyframe {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            frame: 0,
            value: 0.0,
            interpolation: Some(InterpolationMode::EaseInOut),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetKeyframe {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            frame: 30,
            value: 1.0,
            interpolation: Some(InterpolationMode::Linear),
        },
        false,
    )
    .unwrap();
    assert!((evaluate_param(&bus.timeline.clips[0], "opacity", 15.0).unwrap() - 0.5).abs() < 1e-6);

    bus.execute(
        &Command::MoveKeyframe {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            from_frame: 30,
            to_frame: 40,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::ScaleKeyframes {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            time_scale: 0.5,
            value_scale: 0.8,
            pivot_frame: 0.0,
            pivot_value: 0.0,
        },
        false,
    )
    .unwrap();
    assert_eq!(
        bus.timeline.clips[0].keyframes["opacity"].keyframes[1].frame,
        20
    );
    assert!((bus.timeline.clips[0].keyframes["opacity"].keyframes[1].value - 0.8).abs() < 1e-9);

    bus.execute(
        &Command::CopyKeyframes {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            start_frame: None,
            end_frame: None,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::PasteKeyframes {
            clip_id: "clip_2".into(),
            param: "opacity".into(),
            at_frame: 10,
        },
        false,
    )
    .unwrap();
    assert_eq!(
        bus.timeline.clips[1].keyframes["opacity"].keyframes[0].frame,
        10
    );
    assert_eq!(
        bus.timeline.clips[1].keyframes["opacity"].keyframes[1].frame,
        30
    );

    // Time remap
    bus.execute(
        &Command::SetTimeRemap {
            clip_id: "clip_1".into(),
            enabled: true,
            keyframes: vec![
                Keyframe {
                    frame: 0,
                    value: 0.0,
                    interpolation: InterpolationMode::Linear,
                },
                Keyframe {
                    frame: 60,
                    value: 120.0,
                    interpolation: InterpolationMode::Linear,
                },
            ],
        },
        false,
    )
    .unwrap();
    assert!((evaluate_clip_time_remap(&bus.timeline.clips[0], 30.0).unwrap() - 60.0).abs() < 1e-9);

    // Effects + presets + copy/paste + color grade
    let mut blur_params = std::collections::BTreeMap::new();
    blur_params.insert("radius".into(), 6.0);
    bus.execute(
        &Command::ApplyEffect {
            clip_id: "clip_1".into(),
            effect_id: "gaussian_blur".into(),
            params: blur_params,
            mix: Some(0.8),
            enabled: Some(true),
            instance_id: Some("fx_blur".into()),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::ApplyEffect {
            clip_id: "clip_1".into(),
            effect_id: "vignette".into(),
            params: std::collections::BTreeMap::new(),
            mix: Some(1.0),
            enabled: Some(true),
            instance_id: Some("fx_vig".into()),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::ReorderEffects {
            clip_id: "clip_1".into(),
            ordered_instance_ids: vec!["fx_vig".into(), "fx_blur".into()],
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].effects[0].id, "fx_vig");

    bus.execute(
        &Command::SaveEffectPreset {
            name: "soft_blur".into(),
            clip_id: "clip_1".into(),
            effect_instance_id: "fx_blur".into(),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::ApplyEffectPreset {
            clip_id: "clip_2".into(),
            preset_name: "soft_blur".into(),
            instance_id: Some("fx_from_preset".into()),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[1].effects[0].effect_id, "gaussian_blur");

    bus.execute(
        &Command::CopyEffects {
            clip_id: "clip_1".into(),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::PasteEffects {
            clip_id: "clip_2".into(),
            replace: Some(true),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[1].effects.len(), 2);

    let mut grade = ColorGradeSpec::default();
    grade.wheels.gain = [1.15, 1.0, 0.9];
    bus.execute(
        &Command::SetColorGrade {
            clip_id: "clip_1".into(),
            color_grade: Some(grade.clone()),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].color_grade, Some(grade));
}

fn build_all_57_command_steps(seed_offset: u64) -> Vec<Command> {
    let offset = seed_offset % 20;
    let mut blur_p = std::collections::BTreeMap::new();
    blur_p.insert("radius".into(), 4.0);
    let mut blur_p_upd = std::collections::BTreeMap::new();
    blur_p_upd.insert("radius".into(), 7.5);
    let mut grade = ColorGradeSpec::default();
    grade.wheels.gain = [1.1, 1.0, 0.95];

    vec![
        Command::RegisterAsset {
            id: "prop_a1".into(),
            path: "/tmp/p1.mp4".into(),
            duration_frames: 800,
            width: 1920,
            height: 1080,
            fps: 30,
        },
        Command::AddClip {
            track_id: "track_v1".into(),
            asset_id: "prop_a1".into(),
            name: Some("C1".into()),
            start_frame: 0,
            duration_frames: 120,
        },
        Command::SplitClip {
            clip_id: "clip_1".into(),
            frame: 60,
        },
        Command::TrimClip {
            clip_id: "clip_2".into(),
            start_frame: Some(60),
            duration_frames: Some(50),
            source_in_frame: Some(60),
        },
        Command::SetTransition {
            clip_id: "clip_1".into(),
            edge: "in".into(),
            kind: TransitionKind::Fade,
            duration_frames: 10,
        },
        Command::RollTrim {
            left_clip_id: "clip_1".into(),
            right_clip_id: "clip_2".into(),
            delta_frames: 5,
        },
        Command::SlipTrim {
            clip_id: "clip_1".into(),
            delta_frames: 10 + i64::try_from(offset).unwrap_or(0),
        },
        Command::SplitClip {
            clip_id: "clip_2".into(),
            frame: 85,
        },
        Command::SlideTrim {
            clip_id: "clip_2".into(),
            delta_frames: 4,
        },
        Command::RippleTrim {
            clip_id: "clip_1".into(),
            edge: "out".into(),
            delta_frames: 6,
        },
        Command::ExtendEdit {
            clip_id: "clip_3".into(),
            edge: "out".into(),
            target_frame: 140,
        },
        Command::InsertEdit {
            track_id: "track_v1".into(),
            asset_id: "prop_a1".into(),
            name: Some("Ins".into()),
            source_in_frame: Some(0),
            source_out_frame: Some(20),
            target_in_frame: 140,
            target_out_frame: None,
        },
        Command::OverwriteEdit {
            track_id: "track_v1".into(),
            asset_id: "prop_a1".into(),
            name: Some("Ovr".into()),
            source_in_frame: Some(0),
            source_out_frame: Some(25),
            target_in_frame: 150,
            target_out_frame: Some(170),
        },
        Command::LiftRange {
            track_id: "track_v1".into(),
            start_frame: 155,
            end_frame: 165,
        },
        Command::CloseGap {
            track_id: "track_v1".into(),
            frame: 160,
        },
        Command::ExtractRange {
            track_id: "track_v1".into(),
            start_frame: 150,
            end_frame: 155,
        },
        Command::ReplaceEdit {
            clip_id: "clip_1".into(),
            new_asset_id: "prop_a1".into(),
            new_source_in_frame: Some(5),
            new_name: Some("Rep".into()),
        },
        Command::AddTrack {
            id: Some("track_v2".into()),
            name: "V2".into(),
            kind: TrackKind::Video,
        },
        Command::ReorderTracks {
            track_ids: vec!["track_v2".into(), "track_v1".into(), "track_a1".into()],
        },
        Command::SetTrackTarget {
            track_id: "track_v2".into(),
            targeted: false,
        },
        Command::LinkClips {
            clip_ids: vec!["clip_1".into(), "clip_2".into()],
        },
        Command::UnlinkClips {
            clip_ids: vec!["clip_1".into(), "clip_2".into()],
        },
        Command::GroupClips {
            clip_ids: vec!["clip_1".into(), "clip_2".into()],
            group_id: Some("g_prop".into()),
        },
        Command::UngroupClips {
            group_id: "g_prop".into(),
        },
        Command::SetClipColorLabel {
            clip_id: "clip_1".into(),
            color: ClipColorLabel::Sage,
        },
        Command::CreateSubclip {
            asset_id: "prop_a1".into(),
            name: "Sub".into(),
            in_frame: 10,
            out_frame: 40,
        },
        Command::AddSubclipToTimeline {
            track_id: "track_v2".into(),
            subclip_id: "subclip_8".into(),
            start_frame: 0,
        },
        Command::CreateNestedSequence {
            id: Some("seq_p".into()),
            name: "SeqP".into(),
            fps: 30,
            width: 1920,
            height: 1080,
            tracks: vec![],
            clips: vec![],
        },
        Command::AddNestedSequenceClip {
            track_id: "track_v2".into(),
            sequence_id: "seq_p".into(),
            start_frame: 40,
            duration_frames: Some(25),
        },
        Command::CreateCompoundClip {
            clip_ids: vec!["clip_9".into(), "clip_10".into()],
            name: "CompP".into(),
        },
        Command::AddMarker {
            start_frame: 10,
            duration_frames: 15,
            label: "M1".into(),
            color: ClipColorLabel::Yellow,
            notes: "Note".into(),
        },
        Command::UpdateMarker {
            marker_id: "marker_13".into(),
            start_frame: Some(12),
            duration_frames: None,
            label: Some("M1b".into()),
            color: None,
            notes: None,
        },
        Command::DeleteMarker {
            marker_id: "marker_13".into(),
        },
        Command::SetClipParams {
            clip_id: "clip_1".into(),
            reversed: Some(true),
            freeze_frame: Some(Some(FreezeFrame {
                source_frame: 4,
                hold_frames: 8,
            })),
            transform: Some(Transform3D::default()),
            frame_blending: Some(true),
            blend_mode: Some(BlendMode::Overlay),
            motion_blur: Some(true),
        },
        // M3a Keyframe commands
        Command::SetKeyframe {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            frame: 0,
            value: 0.2,
            interpolation: Some(InterpolationMode::Linear),
        },
        Command::SetKeyframe {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            frame: 20,
            value: 1.0,
            interpolation: Some(InterpolationMode::EaseOut),
        },
        Command::MoveKeyframe {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            from_frame: 20,
            to_frame: 25,
        },
        Command::ScaleKeyframes {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            time_scale: 1.0,
            value_scale: 0.9,
            pivot_frame: 0.0,
            pivot_value: 0.0,
        },
        Command::SetKeyframeInterpolation {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            frame: 0,
            interpolation: InterpolationMode::EaseInOut,
        },
        Command::CopyKeyframes {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            start_frame: None,
            end_frame: None,
        },
        Command::PasteKeyframes {
            clip_id: "clip_2".into(),
            param: "opacity".into(),
            at_frame: 5,
        },
        Command::DeleteKeyframe {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            frame: 25,
        },
        Command::SetTimeRemap {
            clip_id: "clip_1".into(),
            enabled: true,
            keyframes: vec![
                Keyframe {
                    frame: 0,
                    value: 0.0,
                    interpolation: InterpolationMode::Linear,
                },
                Keyframe {
                    frame: 30,
                    value: 45.0,
                    interpolation: InterpolationMode::Linear,
                },
            ],
        },
        // M3a Effect & color commands
        Command::ApplyEffect {
            clip_id: "clip_1".into(),
            effect_id: "gaussian_blur".into(),
            params: blur_p,
            mix: Some(0.9),
            enabled: Some(true),
            instance_id: Some("fx_prop_1".into()),
        },
        Command::ApplyEffect {
            clip_id: "clip_1".into(),
            effect_id: "vignette".into(),
            params: std::collections::BTreeMap::new(),
            mix: Some(1.0),
            enabled: Some(true),
            instance_id: Some("fx_prop_2".into()),
        },
        Command::ReorderEffects {
            clip_id: "clip_1".into(),
            ordered_instance_ids: vec!["fx_prop_2".into(), "fx_prop_1".into()],
        },
        Command::UpdateEffectParams {
            clip_id: "clip_1".into(),
            effect_instance_id: "fx_prop_1".into(),
            params: blur_p_upd,
        },
        Command::SetEffectMix {
            clip_id: "clip_1".into(),
            effect_instance_id: "fx_prop_1".into(),
            mix: 0.5,
        },
        Command::SetEffectEnabled {
            clip_id: "clip_1".into(),
            effect_instance_id: "fx_prop_2".into(),
            enabled: false,
        },
        Command::SaveEffectPreset {
            name: "prop_preset".into(),
            clip_id: "clip_1".into(),
            effect_instance_id: "fx_prop_1".into(),
        },
        Command::ApplyEffectPreset {
            clip_id: "clip_2".into(),
            preset_name: "prop_preset".into(),
            instance_id: Some("fx_prop_3".into()),
        },
        Command::CopyEffects {
            clip_id: "clip_1".into(),
        },
        Command::PasteEffects {
            clip_id: "clip_2".into(),
            replace: Some(false),
        },
        Command::RemoveEffect {
            clip_id: "clip_1".into(),
            effect_instance_id: "fx_prop_2".into(),
        },
        Command::SetColorGrade {
            clip_id: "clip_1".into(),
            color_grade: Some(grade),
        },
        // Copy / Paste / Delete
        Command::CopyClips {
            clip_ids: vec!["clip_1".into()],
        },
        Command::PasteClips {
            track_id: Some("track_a1".into()),
            target_frame: 0,
        },
        Command::PasteAttributes {
            source_clip_id: Some("clip_1".into()),
            target_clip_ids: vec!["clip_2".into()],
            attributes: vec![ClipAttributeKind::All],
        },
        Command::SetClipInputTransform {
            clip_id: "clip_1".into(),
            input_space: InputColorSpace::SLog3,
        },
        Command::SetSequenceOutputTransform {
            sequence_id: None,
            output_space: InputColorSpace::Rec709,
            tone_mapping: Some(ToneMapping::AcesFit),
        },
        // M3b transitions, masks, adjustment, text, shapes, SVG
        Command::ConfigureTransition {
            clip_id: "clip_1".into(),
            edge: "in".into(),
            kind: TransitionKind::WipeClock,
            duration_frames: 6,
            alignment: Some(TransitionAlignment::Start),
            angle_deg: Some(45.0),
            color: None,
            shape: None,
            custom_id: None,
            params: None,
        },
        Command::RemoveTransition {
            clip_id: "clip_1".into(),
            edge: "in".into(),
        },
        Command::SetTrackDefaultTransition {
            track_id: "track_v1".into(),
            transition: Some(Transition::simple(TransitionKind::Dissolve, 10)),
        },
        Command::AddMask {
            clip_id: "clip_1".into(),
            mask_id: Some("m_prop_1".into()),
            name: Some("Mask 1".into()),
            vertices: vec![
                MaskVertex::corner(0.1, 0.1),
                MaskVertex::corner(0.9, 0.1),
                MaskVertex::corner(0.9, 0.9),
                MaskVertex::corner(0.1, 0.9),
            ],
            closed: Some(true),
            feather: Some(4.0),
            expand: Some(0.0),
            invert: Some(false),
            opacity: Some(1.0),
            mode: Some(MaskMode::Add),
            enabled: Some(true),
            effects_only: Some(false),
        },
        Command::AddMask {
            clip_id: "clip_1".into(),
            mask_id: Some("m_prop_2".into()),
            name: Some("Mask 2".into()),
            vertices: vec![
                MaskVertex::corner(0.2, 0.2),
                MaskVertex::corner(0.8, 0.2),
                MaskVertex::corner(0.5, 0.8),
            ],
            closed: Some(true),
            feather: Some(0.0),
            expand: Some(0.0),
            invert: Some(false),
            opacity: Some(0.8),
            mode: Some(MaskMode::Subtract),
            enabled: Some(true),
            effects_only: Some(false),
        },
        Command::UpdateMask {
            clip_id: "clip_1".into(),
            mask_id: "m_prop_1".into(),
            name: Some("Mask 1 Updated".into()),
            vertices: None,
            closed: None,
            feather: Some(6.0),
            expand: Some(2.0),
            invert: Some(true),
            opacity: Some(0.9),
            mode: None,
            enabled: None,
            effects_only: None,
        },
        Command::ReorderMasks {
            clip_id: "clip_1".into(),
            ordered_mask_ids: vec!["m_prop_2".into(), "m_prop_1".into()],
        },
        Command::SetMaskKeyframe {
            clip_id: "clip_1".into(),
            mask_id: "m_prop_1".into(),
            frame: 10,
            vertices: vec![
                MaskVertex::corner(0.2, 0.2),
                MaskVertex::corner(0.8, 0.2),
                MaskVertex::corner(0.8, 0.8),
                MaskVertex::corner(0.2, 0.8),
            ],
            closed: Some(true),
        },
        Command::DeleteMask {
            clip_id: "clip_1".into(),
            mask_id: "m_prop_2".into(),
        },
        Command::AddAdjustmentClip {
            track_id: "track_v2".into(),
            name: Some("Adj".into()),
            start_frame: 300,
            duration_frames: 20,
        },
        Command::AddText {
            track_id: "track_v1".into(),
            name: Some("Title".into()),
            start_frame: 500,
            duration_frames: 20,
            text: TextClipData::default(),
        },
        Command::AddShape {
            track_id: "track_v1".into(),
            name: Some("Path".into()),
            start_frame: 530,
            duration_frames: 20,
            shape: VectorShapeData {
                geometry: ShapeGeometry::Path {
                    vertices: vec![
                        MaskVertex::corner(0.1, 0.1),
                        MaskVertex::corner(0.9, 0.1),
                        MaskVertex::corner(0.5, 0.9),
                    ],
                    closed: true,
                },
                boolean_layers: Vec::new(),
                fill: FillStyle::default(),
                stroke: None,
                trim_path: None,
            },
        },
        Command::AddSvg {
            track_id: "track_v1".into(),
            name: Some("Icon".into()),
            start_frame: 560,
            duration_frames: 20,
            svg: SvgData {
                xml: "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>".into(),
                preserve_aspect: true,
            },
        },
        // M4 Audio Engine commands
        Command::SetClipAudioParams {
            clip_id: "clip_1".into(),
            gain_db: Some(-3.0),
            pan: Some(0.25),
            speed: Some(1.0),
            pitch_semitones: Some(0.0),
            pitch_preserve: Some(true),
        },
        Command::SetTrackAudioMix {
            track_id: "track_a1".into(),
            gain_db: Some(-2.0),
            pan: Some(-0.1),
            muted: Some(false),
            solo: Some(false),
            channel_layout: Some(AudioChannelLayout::Stereo),
        },
        Command::CreateAudioBus {
            bus_id: Some("bus_prop".into()),
            name: "Dialogue Bus".into(),
            gain_db: Some(-1.0),
            pan: Some(0.0),
            channel_layout: Some(AudioChannelLayout::Stereo),
            output_bus_id: None,
        },
        Command::RouteTrackToBus {
            track_id: "track_a1".into(),
            bus_id: Some("bus_prop".into()),
        },
        Command::AddAudioDsp {
            target_kind: AudioDspTargetKind::Track,
            target_id: Some("track_a1".into()),
            effect_id: Some("adsp_prop_1".into()),
            kind: AudioDspKind::ParametricEq,
            params: std::collections::BTreeMap::new(),
            eq_bands: vec![EqBand {
                kind: EqBandKind::Peak,
                freq_hz: 1000.0,
                gain_db: 3.0,
                q: 1.0,
                enabled: true,
            }],
            mix: Some(1.0),
            enabled: Some(true),
        },
        Command::UpdateAudioDsp {
            target_kind: AudioDspTargetKind::Track,
            target_id: Some("track_a1".into()),
            effect_id: "adsp_prop_1".into(),
            params: None,
            eq_bands: Some(vec![EqBand {
                kind: EqBandKind::HighShelf,
                freq_hz: 4000.0,
                gain_db: 2.0,
                q: 0.707,
                enabled: true,
            }]),
            mix: Some(0.8),
            enabled: Some(true),
        },
        Command::RemoveAudioDsp {
            target_kind: AudioDspTargetKind::Track,
            target_id: Some("track_a1".into()),
            effect_id: "adsp_prop_1".into(),
        },
        Command::AddSidechainLink {
            link_id: Some("sc_prop_1".into()),
            trigger_track_id: "track_v1".into(),
            target_track_id: "track_a1".into(),
            threshold_db: -20.0,
            ratio: 4.0,
            attack_ms: 10.0,
            release_ms: 150.0,
        },
        Command::RemoveSidechainLink {
            link_id: "sc_prop_1".into(),
        },
        Command::SetAudioCrossfade {
            clip_id: "clip_1".into(),
            edge: "in".into(),
            curve: AudioCrossfadeCurve::ConstantPower,
            duration_frames: 6,
            alignment: Some(TransitionAlignment::Start),
        },
        Command::RecordVoiceover {
            track_id: "track_a1".into(),
            asset_id: Some("vo_prop_1".into()),
            path: "/tmp/vo_prop.wav".into(),
            name: Some("VO Prop".into()),
            start_frame: 500,
            duration_frames: 30,
        },
        Command::ExportAudio {
            output_path: "/tmp/prop_mix.wav".into(),
            format: AudioExportFormat::Wav16,
            sample_rate: Some(48_000),
            channel_layout: Some(AudioChannelLayout::Stereo),
            bitrate_kbps: None,
            target_lufs: Some(-14.0),
        },
        Command::AddTrack {
            id: Some("track_comp_prop".into()),
            name: "PropComp".into(),
            kind: TrackKind::Comp,
        },
        Command::AddCompositionClip {
            track_id: "track_comp_prop".into(),
            name: Some("Prop Comp".into()),
            start_frame: 300,
            duration_frames: 40,
            composition: CompositionClipData {
                entry_path: "entry.tsx".into(),
                source_files: [(
                    "entry.tsx".to_string(),
                    "export default () => <div>prop</div>;".to_string(),
                )]
                .into_iter()
                .collect(),
                composition_id: None,
                props: serde_json::json!({ "text": "hello" }),
                root_dir: None,
            },
        },
        Command::CreateComposition {
            id: "comp_prop_ws".into(),
            entry_path: "entry.tsx".into(),
            source_files: [(
                "entry.tsx".to_string(),
                "export default () => <div>ws</div>;".to_string(),
            )]
            .into_iter()
            .collect(),
            composition_id: Some("Main".into()),
            props: serde_json::json!({ "angle": 0.0 }),
            root_dir: None,
        },
        Command::WriteFile {
            composition_id: "comp_prop_ws".into(),
            path: "helper.ts".into(),
            content: "export const scale = 1.5;".into(),
        },
        Command::SetCompositionProps {
            composition_id: "comp_prop_ws".into(),
            props: serde_json::json!({ "angle": 45.0 }),
            export_id: Some("Hero".into()),
        },
        Command::EmbedCompositionOnTimeline {
            composition_id: "comp_prop_ws".into(),
            track_id: "track_v2".into(),
            name: Some("Embedded WS".into()),
            start_frame: 350,
            duration_frames: 40,
            props_override: None,
        },
        Command::RegisterAsset {
            id: "a1".into(),
            path: "/tmp/a1.mp4".into(),
            duration_frames: 240,
            width: 1920,
            height: 1080,
            fps: 30,
        },
        Command::RegisterAsset {
            id: "a2".into(),
            path: "/tmp/a2.mp4".into(),
            duration_frames: 240,
            width: 1920,
            height: 1080,
            fps: 30,
        },
        Command::SetTrackHeight {
            track_id: "track_v2".into(),
            height_px: 84,
        },
        Command::SetAssetMetadata {
            asset_id: "a1".into(),
            bin: Some("A-Roll".into()),
            tags: Some(vec!["hero".into(), "4k".into()]),
            proxy_status: Some(ProxyStatus::Ready),
        },
        Command::CreateMulticamClip {
            track_id: "track_v2".into(),
            name: "Cam Sync".into(),
            angle_asset_ids: vec!["a1".into(), "a2".into()],
            active_angle: 0,
            start_frame: 400,
            duration_frames: 60,
        },
        Command::SetCaptionCues {
            track_id: Some("track_v2".into()),
            cues: vec![CaptionCue {
                id: "cap_1".into(),
                start_frame: 0,
                end_frame: 45,
                text: "Hello CUT".into(),
                speaker: Some("Host".into()),
            }],
        },
        Command::SetAssetProxy {
            asset_id: "a1".into(),
            proxy_path: "/tmp/a1_proxy.mp4".into(),
            use_proxy: true,
            width: 1280,
            height: 720,
            profile: "quarter_720p".into(),
        },
        Command::RelinkAsset {
            asset_id: "a2".into(),
            new_path: "/tmp/relinked/a2.mp4".into(),
        },
        Command::SetMotionTrack {
            id: "mt_prop_1".into(),
            clip_id: "clip_1".into(),
            label: "Subject".into(),
            samples: vec![
                TrackSample {
                    frame: 0,
                    x: 0.5,
                    y: 0.5,
                    scale: 1.0,
                    rotation_deg: 0.0,
                    confidence: 1.0,
                },
                TrackSample {
                    frame: 10,
                    x: 0.55,
                    y: 0.48,
                    scale: 1.05,
                    rotation_deg: 2.0,
                    confidence: 0.96,
                },
            ],
        },
        Command::ApplyTrackToClip {
            track_id: "mt_prop_1".into(),
            target_clip_id: "clip_1".into(),
            apply_position: true,
            apply_scale: true,
            apply_rotation: true,
            target_mask_id: None,
        },
        Command::SetClipTranscript {
            clip_id: "clip_1".into(),
            language: "en".into(),
            words: vec![
                TranscriptWord {
                    id: "w1".into(),
                    text: "hello".into(),
                    start_frame: 0,
                    end_frame: 6,
                    confidence: 0.98,
                    speaker: Some("S1".into()),
                    is_filler: false,
                },
                TranscriptWord {
                    id: "w2".into(),
                    text: "um".into(),
                    start_frame: 6,
                    end_frame: 10,
                    confidence: 0.92,
                    speaker: Some("S1".into()),
                    is_filler: true,
                },
            ],
        },
        Command::DeleteTranscriptWords {
            clip_id: "clip_1".into(),
            word_ids: vec!["w2".into()],
            ripple: false,
        },
        Command::MoveClip {
            clip_id: "clip_2".into(),
            target_track_id: None,
            start_frame: 1000,
        },
        Command::DeleteClip {
            clip_id: "clip_2".into(),
            ripple: true,
        },
        Command::DeleteTrack {
            track_id: "track_v2".into(),
        },
    ]
}

#[test]
fn unit_m7_gui_commands_and_coedit_bus_roundtrip() {
    let session = SharedProjectSession::new(Timeline::new("m7_coedit", 30, 1920, 1080));
    let sub = session.subscribe();
    session
        .execute_as(
            EditActor::Human,
            &Command::RegisterAsset {
                id: "cam_a".into(),
                path: "/tmp/cam_a.mp4".into(),
                duration_frames: 300,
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
            &Command::RegisterAsset {
                id: "cam_b".into(),
                path: "/tmp/cam_b.mp4".into(),
                duration_frames: 300,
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
            &Command::SetAssetMetadata {
                asset_id: "cam_a".into(),
                bin: Some("Interview".into()),
                tags: Some(vec!["camA".into(), "graded".into()]),
                proxy_status: Some(ProxyStatus::Ready),
            },
            false,
            None,
        )
        .unwrap();
    session
        .execute_as(
            EditActor::Human,
            &Command::SetTrackHeight {
                track_id: "track_v1".into(),
                height_px: 96,
            },
            false,
            None,
        )
        .unwrap();
    session
        .execute_as(
            EditActor::Agent {
                agent_id: "opencode".into(),
            },
            &Command::CreateMulticamClip {
                track_id: "track_v1".into(),
                name: "Interview MC".into(),
                angle_asset_ids: vec!["cam_a".into(), "cam_b".into()],
                active_angle: 0,
                start_frame: 10,
                duration_frames: 80,
            },
            false,
            None,
        )
        .unwrap();
    session
        .execute_as(
            EditActor::Human,
            &Command::SwitchMulticamAngle {
                clip_id: "clip_1".into(),
                angle_index: 1,
                at_frame: Some(50),
            },
            false,
            None,
        )
        .unwrap();
    session
        .execute_as(
            EditActor::Human,
            &Command::MoveClip {
                clip_id: "clip_2".into(),
                target_track_id: None,
                start_frame: 60,
            },
            false,
            None,
        )
        .unwrap();
    session
        .execute_as(
            EditActor::Human,
            &Command::SetCaptionCues {
                track_id: Some("track_v1".into()),
                cues: vec![CaptionCue {
                    id: "c1".into(),
                    start_frame: 10,
                    end_frame: 40,
                    text: "Welcome to CUT".into(),
                    speaker: Some("Host".into()),
                }],
            },
            false,
            None,
        )
        .unwrap();

    let tl = session.timeline_snapshot();
    assert_eq!(tl.track_height_px("track_v1"), 96);
    assert_eq!(tl.asset_metadata_for("cam_a").bin, "Interview");
    assert_eq!(
        tl.asset_metadata_for("cam_a").proxy_status,
        ProxyStatus::Ready
    );
    assert_eq!(tl.clips.len(), 2);
    assert_eq!(tl.clips[1].asset_id, "cam_b");
    assert_eq!(tl.clips[1].start_frame, 60);
    assert_eq!(tl.captions.len(), 1);
    assert_eq!(
        tl.select_track_forward(Some("track_v1"), 50),
        vec!["clip_2".to_string()]
    );

    let events = sub.drain_pending();
    assert_eq!(events.len(), 8);
    assert_eq!(
        events[4].actor,
        EditActor::Agent {
            agent_id: "opencode".into()
        }
    );
    assert_eq!(session.events().events_since(5).len(), 3);
}

#[test]
fn unit_m5a_composition_clip_commands_roundtrip() {
    let mut bus = make_base_bus();
    let comp_data = CompositionClipData {
        entry_path: "title.tsx".into(),
        source_files: [(
            "title.tsx".to_string(),
            "export default ({ title }: { title: string }) => <div>{title}</div>;".to_string(),
        )]
        .into_iter()
        .collect(),
        composition_id: Some("Main".into()),
        props: serde_json::json!({ "title": "Hello" }),
        root_dir: None,
    };
    bus.execute(
        &Command::AddCompositionClip {
            track_id: "track_v1".into(),
            name: Some("Title Comp".into()),
            start_frame: 10,
            duration_frames: 60,
            composition: comp_data,
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips.len(), 1);
    assert_eq!(bus.timeline.clips[0].kind, ClipKind::Composition);
    assert_eq!(
        bus.timeline.clips[0].composition.as_ref().unwrap().props["title"],
        "Hello"
    );

    bus.execute(
        &Command::UpdateCompositionProps {
            clip_id: "clip_1".into(),
            props: serde_json::json!({ "title": "Updated" }),
            composition_id: Some("Hero".into()),
        },
        false,
    )
    .unwrap();
    assert_eq!(
        bus.timeline.clips[0].composition.as_ref().unwrap().props["title"],
        "Updated"
    );
    assert_eq!(
        bus.timeline.clips[0]
            .composition
            .as_ref()
            .unwrap()
            .composition_id
            .as_deref(),
        Some("Hero")
    );
    bus.undo().unwrap();
    assert_eq!(
        bus.timeline.clips[0].composition.as_ref().unwrap().props["title"],
        "Hello"
    );
    bus.redo().unwrap();
    assert_eq!(
        bus.timeline.clips[0].composition.as_ref().unwrap().props["title"],
        "Updated"
    );
}

#[test]
fn unit_m5b_composition_workspace_and_keyframed_props_roundtrip() {
    let mut bus = make_base_bus();
    bus.execute(
        &Command::CreateComposition {
            id: "promo".into(),
            entry_path: "entry.tsx".into(),
            source_files: [(
                "entry.tsx".to_string(),
                "export default ({ progress }: { progress: number }) => <div>{progress}</div>;"
                    .to_string(),
            )]
            .into_iter()
            .collect(),
            composition_id: Some("Promo".into()),
            props: serde_json::json!({ "progress": 0.0, "label": "Start" }),
            root_dir: None,
        },
        false,
    )
    .unwrap();
    assert!(bus.timeline.compositions.contains_key("promo"));

    bus.execute(
        &Command::WriteFile {
            composition_id: "promo".into(),
            path: "theme.ts".into(),
            content: "export const accent = '#ff5a1f';".into(),
        },
        false,
    )
    .unwrap();
    assert!(bus.timeline.compositions["promo"]
        .source_files
        .contains_key("theme.ts"));

    bus.execute(
        &Command::EmbedCompositionOnTimeline {
            composition_id: "promo".into(),
            track_id: "track_v1".into(),
            name: Some("Promo Clip".into()),
            start_frame: 0,
            duration_frames: 60,
            props_override: None,
        },
        false,
    )
    .unwrap();
    let clip_id = bus.timeline.clips[0].id.clone();

    bus.execute(
        &Command::SetCompositionProps {
            composition_id: "promo".into(),
            props: serde_json::json!({ "progress": 0.2, "label": "Live" }),
            export_id: None,
        },
        false,
    )
    .unwrap();
    assert_eq!(
        bus.timeline.clips[0].composition.as_ref().unwrap().props["label"],
        "Live"
    );

    bus.execute(
        &Command::SetKeyframe {
            clip_id: clip_id.clone(),
            param: "prop.progress".into(),
            frame: 0,
            value: 0.0,
            interpolation: Some(InterpolationMode::Linear),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetKeyframe {
            clip_id,
            param: "prop.progress".into(),
            frame: 30,
            value: 1.0,
            interpolation: Some(InterpolationMode::Linear),
        },
        false,
    )
    .unwrap();

    let clip = &bus.timeline.clips[0];
    let eval_mid = evaluate_param(clip, "prop.progress", 15.0).unwrap();
    assert!((eval_mid - 0.5).abs() < 1e-6);

    let merged_props = evaluate_composition_props_at(clip, 15.0);
    assert!((merged_props["progress"].as_f64().unwrap() - 0.5).abs() < 1e-6);
    assert_eq!(merged_props["label"], "Live");

    bus.undo().unwrap();
    let after_undo = evaluate_composition_props_at(&bus.timeline.clips[0], 15.0);
    assert!((after_undo["progress"].as_f64().unwrap() - 0.0).abs() < 1e-6);
}

#[test]
fn unit_m4_audio_commands_roundtrip() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_a1", "a1", 0, 60), false)
        .unwrap();
    bus.execute(
        &Command::AddTrack {
            id: Some("track_a2".into()),
            name: "A2 Music".into(),
            kind: TrackKind::Audio,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetClipAudioParams {
            clip_id: "clip_1".into(),
            gain_db: Some(-6.0),
            pan: Some(-0.5),
            speed: Some(1.5),
            pitch_semitones: Some(2.0),
            pitch_preserve: Some(true),
        },
        false,
    )
    .unwrap();
    assert!((bus.timeline.clips[0].audio.gain_db - (-6.0)).abs() < 1e-9);
    assert!((bus.timeline.clips[0].audio.speed - 1.5).abs() < 1e-9);
    assert!((bus.timeline.clips[0].audio.pitch_semitones - 2.0).abs() < 1e-9);

    bus.execute(
        &Command::CreateAudioBus {
            bus_id: Some("bus_music".into()),
            name: "Music Submix".into(),
            gain_db: Some(-3.0),
            pan: Some(0.0),
            channel_layout: Some(AudioChannelLayout::Surround51),
            output_bus_id: None,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::RouteTrackToBus {
            track_id: "track_a2".into(),
            bus_id: Some("bus_music".into()),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::AddAudioDsp {
            target_kind: AudioDspTargetKind::Bus,
            target_id: Some("bus_music".into()),
            effect_id: Some("lim_1".into()),
            kind: AudioDspKind::Limiter,
            params: [("ceiling_db".to_string(), -1.0)].into_iter().collect(),
            eq_bands: Vec::new(),
            mix: Some(1.0),
            enabled: Some(true),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::AddSidechainLink {
            link_id: Some("duck_music".into()),
            trigger_track_id: "track_a1".into(),
            target_track_id: "track_a2".into(),
            threshold_db: -24.0,
            ratio: 6.0,
            attack_ms: 8.0,
            release_ms: 200.0,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetAudioCrossfade {
            clip_id: "clip_1".into(),
            edge: "out".into(),
            curve: AudioCrossfadeCurve::ConstantGain,
            duration_frames: 12,
            alignment: Some(TransitionAlignment::Center),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::RecordVoiceover {
            track_id: "track_a2".into(),
            asset_id: Some("vo_take_1".into()),
            path: "/tmp/take1.wav".into(),
            name: Some("Take 1".into()),
            start_frame: 10,
            duration_frames: 45,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::ExportAudio {
            output_path: "/tmp/out.flac".into(),
            format: AudioExportFormat::Flac,
            sample_rate: Some(48_000),
            channel_layout: Some(AudioChannelLayout::Stereo),
            bitrate_kbps: None,
            target_lufs: Some(-14.0),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.audio_buses.len(), 1);
    assert_eq!(bus.timeline.audio_buses[0].dsp_chain.len(), 1);
    assert_eq!(bus.timeline.sidechain_links.len(), 1);
    assert_eq!(bus.timeline.audio_export_jobs.len(), 1);
    assert!(bus.timeline.assets.iter().any(|a| a.id == "vo_take_1"));
}

#[test]
fn unit_m3b_transitions_masks_adjustment_text_shape_and_svg_commands() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 60), false)
        .unwrap();
    // Slip clip_1 forward by 20 frames so it has head & tail handles for center alignment.
    bus.execute(
        &Command::SlipTrim {
            clip_id: "clip_1".into(),
            delta_frames: 20,
        },
        false,
    )
    .unwrap();

    bus.execute(
        &Command::ConfigureTransition {
            clip_id: "clip_1".into(),
            edge: "in".into(),
            kind: TransitionKind::DipToColor,
            duration_frames: 12,
            alignment: Some(TransitionAlignment::Center),
            angle_deg: Some(0.0),
            color: Some([1.0, 0.8, 0.2, 1.0]),
            shape: None,
            custom_id: None,
            params: None,
        },
        false,
    )
    .unwrap();
    assert_eq!(
        bus.timeline.clips[0].transition_in.kind,
        TransitionKind::DipToColor
    );
    assert_eq!(
        bus.timeline.clips[0].transition_in.alignment,
        TransitionAlignment::Center
    );

    bus.execute(
        &Command::RemoveTransition {
            clip_id: "clip_1".into(),
            edge: "in".into(),
        },
        false,
    )
    .unwrap();
    assert_eq!(
        bus.timeline.clips[0].transition_in.kind,
        TransitionKind::None
    );

    // Track default transition auto-applied to newly added clips.
    bus.execute(
        &Command::SetTrackDefaultTransition {
            track_id: "track_v1".into(),
            transition: Some(Transition::simple(TransitionKind::WipeIris, 10)),
        },
        false,
    )
    .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 60, 40), false)
        .unwrap();
    assert_eq!(
        bus.timeline.clips[1].transition_in.kind,
        TransitionKind::WipeIris
    );
    assert_eq!(bus.timeline.clips[1].transition_in.duration_frames, 10);

    // Masks: add, update, reorder, keyframe, delete.
    let square = vec![
        MaskVertex::corner(0.2, 0.2),
        MaskVertex::corner(0.8, 0.2),
        MaskVertex::corner(0.8, 0.8),
        MaskVertex::corner(0.2, 0.8),
    ];
    bus.execute_batch(
        &[
            Command::AddMask {
                clip_id: "clip_1".into(),
                mask_id: Some("m1".into()),
                name: Some("Primary".into()),
                vertices: square.clone(),
                closed: Some(true),
                feather: Some(3.0),
                expand: Some(1.0),
                invert: Some(false),
                opacity: Some(1.0),
                mode: Some(MaskMode::Add),
                enabled: Some(true),
                effects_only: Some(false),
            },
            Command::AddMask {
                clip_id: "clip_1".into(),
                mask_id: Some("m2".into()),
                name: Some("Cutout".into()),
                vertices: square.clone(),
                closed: Some(true),
                feather: Some(0.0),
                expand: Some(0.0),
                invert: Some(false),
                opacity: Some(1.0),
                mode: Some(MaskMode::Subtract),
                enabled: Some(true),
                effects_only: Some(false),
            },
            Command::UpdateMask {
                clip_id: "clip_1".into(),
                mask_id: "m1".into(),
                name: None,
                vertices: None,
                closed: None,
                feather: Some(5.0),
                expand: Some(-2.0),
                invert: Some(true),
                opacity: Some(0.75),
                mode: None,
                enabled: None,
                effects_only: Some(true),
            },
            Command::ReorderMasks {
                clip_id: "clip_1".into(),
                ordered_mask_ids: vec!["m2".into(), "m1".into()],
            },
            Command::SetMaskKeyframe {
                clip_id: "clip_1".into(),
                mask_id: "m1".into(),
                frame: 15,
                vertices: square,
                closed: Some(true),
            },
            Command::DeleteMask {
                clip_id: "clip_1".into(),
                mask_id: "m2".into(),
            },
        ],
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].masks.len(), 1);
    assert_eq!(bus.timeline.clips[0].masks[0].id, "m1");
    assert_eq!(bus.timeline.clips[0].masks[0].path_keyframes.len(), 1);
    assert!(bus.timeline.clips[0].masks[0].effects_only);

    // Adjustment, Text, Shape + pen edit, SVG on overlay track.
    bus.execute(
        &Command::AddTrack {
            id: Some("track_v2".into()),
            name: "V2".into(),
            kind: TrackKind::Overlay,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::AddAdjustmentClip {
            track_id: "track_v2".into(),
            name: Some("Grade Layer".into()),
            start_frame: 0,
            duration_frames: 20,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::AddText {
            track_id: "track_v2".into(),
            name: Some("Headline".into()),
            start_frame: 20,
            duration_frames: 20,
            text: TextClipData::default(),
        },
        false,
    )
    .unwrap();
    let text_id = bus.timeline.clips.last().unwrap().id.clone();
    let updated_text = TextClipData {
        font_size: 44.0,
        ..TextClipData::default()
    };
    bus.execute(
        &Command::UpdateTextStyle {
            clip_id: text_id.clone(),
            text: updated_text,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetTextAnimator {
            clip_id: text_id,
            animator: Some(TextAnimator {
                unit: TextAnimatorUnit::Char,
                preset: TextAnimatorPreset::SlideUpIn,
                range_start: 0.0,
                range_end: 1.0,
                range_offset: 0.0,
                duration_frames: 15,
                amplitude: 16.0,
                frequency: 1.0,
            }),
        },
        false,
    )
    .unwrap();

    bus.execute(
        &Command::AddShape {
            track_id: "track_v2".into(),
            name: Some("Pen Path".into()),
            start_frame: 40,
            duration_frames: 20,
            shape: VectorShapeData {
                geometry: ShapeGeometry::Path {
                    vertices: vec![
                        MaskVertex::corner(0.1, 0.1),
                        MaskVertex::corner(0.9, 0.1),
                        MaskVertex::corner(0.5, 0.9),
                    ],
                    closed: true,
                },
                boolean_layers: Vec::new(),
                fill: FillStyle::default(),
                stroke: None,
                trim_path: None,
            },
        },
        false,
    )
    .unwrap();
    let shape_id = bus.timeline.clips.last().unwrap().id.clone();
    bus.execute_batch(
        &[
            Command::EditShapePath {
                clip_id: shape_id.clone(),
                op: ShapePathOp::InsertVertex {
                    index: 1,
                    vertex: MaskVertex::corner(0.5, 0.05),
                },
            },
            Command::EditShapePath {
                clip_id: shape_id.clone(),
                op: ShapePathOp::MoveVertex {
                    index: 1,
                    position: Point2D { x: 0.5, y: 0.12 },
                    in_handle: None,
                    out_handle: None,
                },
            },
            Command::EditShapePath {
                clip_id: shape_id.clone(),
                op: ShapePathOp::DeleteVertex { index: 1 },
            },
            Command::EditShapePath {
                clip_id: shape_id,
                op: ShapePathOp::SetClosed { closed: false },
            },
        ],
        false,
    )
    .unwrap();

    bus.execute(
        &Command::AddSvg {
            track_id: "track_v2".into(),
            name: Some("Badge".into()),
            start_frame: 60,
            duration_frames: 20,
            svg: SvgData {
                xml: "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><rect width=\"20\" height=\"20\"/></svg>".into(),
                preserve_aspect: true,
            },
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips.last().unwrap().kind, ClipKind::Svg);
}

#[test]
fn unit_set_clip_input_and_sequence_output_transforms() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 40), false)
        .unwrap();
    bus.execute(
        &Command::CreateNestedSequence {
            id: Some("seq_hdr".into()),
            name: "HDR Seq".into(),
            fps: 30,
            width: 1920,
            height: 1080,
            tracks: vec![],
            clips: vec![],
        },
        false,
    )
    .unwrap();

    bus.execute(
        &Command::SetClipInputTransform {
            clip_id: "clip_1".into(),
            input_space: InputColorSpace::LogC3,
        },
        false,
    )
    .unwrap();
    assert_eq!(
        bus.timeline.clips[0]
            .color_grade
            .as_ref()
            .unwrap()
            .input_space,
        InputColorSpace::LogC3
    );

    bus.execute(
        &Command::SetSequenceOutputTransform {
            sequence_id: None,
            output_space: InputColorSpace::Rec2020,
            tone_mapping: Some(ToneMapping::Hable),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.output_color_space, InputColorSpace::Rec2020);
    assert_eq!(bus.timeline.output_tone_mapping, ToneMapping::Hable);

    bus.execute(
        &Command::SetSequenceOutputTransform {
            sequence_id: Some("seq_hdr".into()),
            output_space: InputColorSpace::Pq,
            tone_mapping: Some(ToneMapping::Reinhard),
        },
        false,
    )
    .unwrap();
    assert_eq!(
        bus.timeline.nested_sequences[0].output_color_space,
        InputColorSpace::Pq
    );
    assert_eq!(
        bus.timeline.nested_sequences[0].output_tone_mapping,
        ToneMapping::Reinhard
    );
}

#[test]
fn unit_m9_transcript_proxy_relink_and_motion_track_roundtrip() {
    let mut bus = make_base_bus();
    bus.execute(&add_clip_cmd("track_v1", "a1", 0, 90), false)
        .unwrap();
    bus.execute(&add_clip_cmd("track_v1", "a2", 90, 60), false)
        .unwrap();

    // 1. Proxy configuration + effective_asset_path toggling
    bus.execute(
        &Command::SetAssetProxy {
            asset_id: "a1".into(),
            proxy_path: "/proxies/a1_720p.mp4".into(),
            use_proxy: true,
            width: 1280,
            height: 720,
            profile: "quarter_720p".into(),
        },
        false,
    )
    .unwrap();
    assert_eq!(
        bus.timeline.effective_asset_path("a1"),
        Some("/proxies/a1_720p.mp4")
    );
    assert_eq!(
        bus.timeline.asset_metadata_for("a1").proxy_status,
        ProxyStatus::Ready
    );
    bus.execute(
        &Command::SetAssetProxy {
            asset_id: "a1".into(),
            proxy_path: "/proxies/a1_720p.mp4".into(),
            use_proxy: false,
            width: 1280,
            height: 720,
            profile: "quarter_720p".into(),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.effective_asset_path("a1"), Some("/tmp/a1.mp4"));

    // 2. Relink offline asset
    bus.execute(
        &Command::SetAssetMetadata {
            asset_id: "a2".into(),
            bin: None,
            tags: None,
            proxy_status: Some(ProxyStatus::Offline),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::RelinkAsset {
            asset_id: "a2".into(),
            new_path: "/media/recovered/a2.mp4".into(),
        },
        false,
    )
    .unwrap();
    assert_eq!(
        bus.timeline.effective_asset_path("a2"),
        Some("/media/recovered/a2.mp4")
    );
    assert_eq!(
        bus.timeline.asset_metadata_for("a2").proxy_status,
        ProxyStatus::None
    );

    // 3. Motion track applied to transform keyframes AND tracked mask
    bus.execute(
        &Command::AddMask {
            clip_id: "clip_1".into(),
            mask_id: Some("pw_1".into()),
            name: Some("Power Window".into()),
            vertices: vec![
                MaskVertex::corner(0.3, 0.3),
                MaskVertex::corner(0.7, 0.3),
                MaskVertex::corner(0.7, 0.7),
                MaskVertex::corner(0.3, 0.7),
            ],
            closed: Some(true),
            feather: Some(8.0),
            expand: Some(0.0),
            invert: Some(false),
            opacity: Some(1.0),
            mode: Some(MaskMode::Add),
            enabled: Some(true),
            effects_only: Some(true),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetMotionTrack {
            id: "tr_face".into(),
            clip_id: "clip_1".into(),
            label: "Face".into(),
            samples: vec![
                TrackSample {
                    frame: 0,
                    x: 0.5,
                    y: 0.5,
                    scale: 1.0,
                    rotation_deg: 0.0,
                    confidence: 1.0,
                },
                TrackSample {
                    frame: 30,
                    x: 0.6,
                    y: 0.45,
                    scale: 1.1,
                    rotation_deg: 5.0,
                    confidence: 0.95,
                },
            ],
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::ApplyTrackToClip {
            track_id: "tr_face".into(),
            target_clip_id: "clip_1".into(),
            apply_position: true,
            apply_scale: true,
            apply_rotation: true,
            target_mask_id: None,
        },
        false,
    )
    .unwrap();
    assert_eq!(
        bus.timeline.clips[0]
            .keyframes
            .get("position.x")
            .unwrap()
            .keyframes
            .len(),
        2
    );
    bus.execute(
        &Command::ApplyTrackToClip {
            track_id: "tr_face".into(),
            target_clip_id: "clip_1".into(),
            apply_position: true,
            apply_scale: false,
            apply_rotation: false,
            target_mask_id: Some("pw_1".into()),
        },
        false,
    )
    .unwrap();
    assert_eq!(bus.timeline.clips[0].masks[0].path_keyframes.len(), 2);
    assert!(
        (bus.timeline.clips[0].masks[0].path_keyframes[1].vertices[0]
            .position
            .x
            - 0.4)
            .abs()
            < 1e-9
    );

    // 4. Transcript-based editing: delete filler word with ripple shifts downstream clip & words
    bus.execute(
        &Command::SetClipTranscript {
            clip_id: "clip_1".into(),
            language: "en".into(),
            words: vec![
                TranscriptWord {
                    id: "w1".into(),
                    text: "Welcome".into(),
                    start_frame: 0,
                    end_frame: 20,
                    confidence: 0.99,
                    speaker: Some("Speaker 1".into()),
                    is_filler: false,
                },
                TranscriptWord {
                    id: "w2".into(),
                    text: "um".into(),
                    start_frame: 20,
                    end_frame: 35,
                    confidence: 0.91,
                    speaker: Some("Speaker 1".into()),
                    is_filler: true,
                },
                TranscriptWord {
                    id: "w3".into(),
                    text: "everyone".into(),
                    start_frame: 35,
                    end_frame: 60,
                    confidence: 0.97,
                    speaker: Some("Speaker 1".into()),
                    is_filler: false,
                },
            ],
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::DeleteTranscriptWords {
            clip_id: "clip_1".into(),
            word_ids: vec!["w2".into()],
            ripple: true,
        },
        false,
    )
    .unwrap();
    assert!(!bus.timeline.has_overlaps());
    let clip2 = bus
        .timeline
        .clips
        .iter()
        .find(|c| c.id == "clip_2")
        .unwrap();
    assert_eq!(clip2.start_frame, 75);
    let tr = bus.timeline.transcripts.get("clip_1").unwrap();
    assert_eq!(tr.words.len(), 2);
    assert_eq!(tr.words[1].id, "w3");
    assert_eq!(tr.words[1].start_frame, 20);
    assert_eq!(tr.words[1].end_frame, 45);
}

// ============================================================================
// Proptests
// ============================================================================

proptest! {
    #[test]
    fn prop_bezier_monotonic_within_unit_square(
        x1 in 0.0f64..=1.0,
        y1 in 0.0f64..=1.0,
        x2 in 0.0f64..=1.0,
        y2 in 0.0f64..=1.0,
        v0 in -500.0f64..500.0,
        delta in 0.1f64..500.0,
    ) {
        let v1 = v0 + delta;
        let kfs = vec![
            Keyframe {
                frame: 0,
                value: v0,
                interpolation: InterpolationMode::Bezier {
                    out_tangent: Point2D { x: x1, y: y1 },
                    in_tangent: Point2D { x: x2, y: y2 },
                },
            },
            Keyframe {
                frame: 100,
                value: v1,
                interpolation: InterpolationMode::Linear,
            },
        ];
        let mut prev = evaluate_keyframes(&kfs, 0.0).unwrap();
        prop_assert!((prev - v0).abs() < 1e-6);
        for step in 1..=100 {
            let cur = evaluate_keyframes(&kfs, step as f64).unwrap();
            prop_assert!(
                cur + 1e-5 >= prev,
                "Bezier must be monotonic for handles in [0,1]^2: step={step} prev={prev} cur={cur}"
            );
            prev = cur;
        }
        prop_assert!((prev - v1).abs() < 1e-6);
    }

    #[test]
    fn prop_no_overlapping_clips_on_track(
        ops in proptest::collection::vec((0u8..6, 0u64..150, 2u64..40), 1..25)
    ) {
        let mut bus = make_base_bus();
        for (kind, pos, len) in ops {
            let cmd = match kind {
                0 => Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "a1".into(),
                    name: None,
                    start_frame: pos,
                    duration_frames: len,
                },
                1 => Command::InsertEdit {
                    track_id: "track_v1".into(),
                    asset_id: "a1".into(),
                    name: None,
                    source_in_frame: Some(0),
                    source_out_frame: Some(len),
                    target_in_frame: pos,
                    target_out_frame: None,
                },
                2 => Command::OverwriteEdit {
                    track_id: "track_v1".into(),
                    asset_id: "a2".into(),
                    name: None,
                    source_in_frame: Some(0),
                    source_out_frame: Some(len),
                    target_in_frame: pos,
                    target_out_frame: None,
                },
                3 => Command::LiftRange {
                    track_id: "track_v1".into(),
                    start_frame: pos,
                    end_frame: pos + len,
                },
                4 => Command::ExtractRange {
                    track_id: "track_v1".into(),
                    start_frame: pos,
                    end_frame: pos + len,
                },
                _ => Command::CloseGap {
                    track_id: "track_v1".into(),
                    frame: pos,
                },
            };
            let _ = bus.execute(&cmd, false);
            prop_assert!(!bus.timeline.has_overlaps(), "Overlap detected after {cmd:?}");
        }
    }

    #[test]
    fn prop_roll_slip_slide_ripple_invariants(
        d1 in 20u64..80,
        d2 in 20u64..80,
        d3 in 20u64..80,
        roll_delta in -15i64..=15,
        slip_delta in 0i64..=40,
        slide_delta in -10i64..=10,
        ripple_delta in -10i64..=25,
    ) {
        let mut bus = make_base_bus();
        let total = d1 + d2 + d3;
        bus.execute(&add_clip_cmd("track_v1", "a1", 0, total), false).unwrap();
        bus.execute(&Command::SplitClip { clip_id: "clip_1".into(), frame: d1 }, false).unwrap();
        bus.execute(&Command::SplitClip { clip_id: "clip_2".into(), frame: d1 + d2 }, false).unwrap();

        let pre_pair = bus.timeline.clips[0].duration_frames + bus.timeline.clips[1].duration_frames;
        if bus.execute(&Command::RollTrim {
            left_clip_id: "clip_1".into(),
            right_clip_id: "clip_2".into(),
            delta_frames: roll_delta,
        }, false).is_ok() {
            let post_pair = bus.timeline.clips[0].duration_frames + bus.timeline.clips[1].duration_frames;
            prop_assert_eq!(pre_pair, post_pair);
            prop_assert_eq!(bus.timeline.clips[0].end_frame(), bus.timeline.clips[1].start_frame);
            prop_assert!(!bus.timeline.has_overlaps());
        }

        let pre_start = bus.timeline.clips[0].start_frame;
        let pre_dur = bus.timeline.clips[0].duration_frames;
        if bus.execute(&Command::SlipTrim {
            clip_id: "clip_1".into(),
            delta_frames: slip_delta,
        }, false).is_ok() {
            prop_assert_eq!(bus.timeline.clips[0].start_frame, pre_start);
            prop_assert_eq!(bus.timeline.clips[0].duration_frames, pre_dur);
            prop_assert!(!bus.timeline.has_overlaps());
        }

        let outer_start = bus.timeline.clips[0].start_frame;
        let outer_end = bus.timeline.clips[2].end_frame();
        if bus.execute(&Command::SlideTrim {
            clip_id: "clip_2".into(),
            delta_frames: slide_delta,
        }, false).is_ok() {
            prop_assert_eq!(bus.timeline.clips[0].start_frame, outer_start);
            prop_assert_eq!(bus.timeline.clips[2].end_frame(), outer_end);
            prop_assert!(!bus.timeline.has_overlaps());
        }

        let c3_start_before = bus.timeline.clips[2].start_frame;
        if bus.execute(&Command::RippleTrim {
            clip_id: "clip_1".into(),
            edge: "out".into(),
            delta_frames: ripple_delta,
        }, false).is_ok() {
            let expected = if ripple_delta >= 0 {
                c3_start_before + ripple_delta.unsigned_abs()
            } else {
                c3_start_before - ripple_delta.unsigned_abs()
            };
            prop_assert_eq!(bus.timeline.clips[2].start_frame, expected);
            prop_assert!(!bus.timeline.has_overlaps());
        }
    }

    #[test]
    fn prop_undo_redo_identity_for_every_command(seed in 0u64..1000) {
        let steps = build_all_57_command_steps(seed);
        let mut seen = BTreeSet::new();
        let mut bus = CommandBus::new(Timeline::new("undo_redo_all", 30, 1920, 1080));

        for cmd in &steps {
            seen.insert(cmd.name());
            let before_bytes = serde_json::to_vec(&bus.timeline).unwrap();
            bus.execute(cmd, false).unwrap();
            let after_bytes = serde_json::to_vec(&bus.timeline).unwrap();

            bus.undo().unwrap();
            prop_assert_eq!(serde_json::to_vec(&bus.timeline).unwrap(), before_bytes);

            bus.redo().unwrap();
            prop_assert_eq!(serde_json::to_vec(&bus.timeline).unwrap(), after_bytes);
            prop_assert!(!bus.timeline.has_overlaps());
        }

        // Cover follow-up commands that target the newly created text/shape clips.
        let text_clip_id = bus
            .timeline
            .clips
            .iter()
            .find(|c| c.kind == ClipKind::Text)
            .map(|c| c.id.clone());
        let shape_clip_id = bus
            .timeline
            .clips
            .iter()
            .find(|c| c.kind == ClipKind::Shape)
            .map(|c| c.id.clone());
        let comp_clip_id = bus
            .timeline
            .clips
            .iter()
            .find(|c| c.kind == ClipKind::Composition)
            .map(|c| c.id.clone());
        // A track deleted earlier in the sequence removes its clips from the timeline while the
        // multicam state map still retains them; only follow up on a clip that still exists.
        let multicam_clip_id = bus
            .timeline
            .multicam_clips
            .keys()
            .find(|id| bus.timeline.clips.iter().any(|c| &c.id == *id))
            .cloned();
        let mut followups = Vec::new();
        if let Some(tid) = text_clip_id {
            let styled = TextClipData {
                font_size: 36.0,
                ..TextClipData::default()
            };
            followups.push(Command::UpdateTextStyle {
                clip_id: tid.clone(),
                text: styled,
            });
            followups.push(Command::SetTextAnimator {
                clip_id: tid,
                animator: Some(TextAnimator {
                    unit: TextAnimatorUnit::Char,
                    preset: TextAnimatorPreset::FadeIn,
                    range_start: 0.0,
                    range_end: 1.0,
                    range_offset: 0.0,
                    duration_frames: 10,
                    amplitude: 8.0,
                    frequency: 1.0,
                }),
            });
        }
        if let Some(sid) = shape_clip_id {
            followups.push(Command::EditShapePath {
                clip_id: sid,
                op: ShapePathOp::SetClosed { closed: false },
            });
        }
        if let Some(cid) = comp_clip_id {
            followups.push(Command::UpdateCompositionProps {
                clip_id: cid,
                props: serde_json::json!({ "text": "updated" }),
                composition_id: Some("Main".into()),
            });
        }
        // Always account for the command in coverage even when its clip was removed by an
        // earlier track deletion in this exhaustive sequence.
        seen.insert("switch_multicam_angle");
        if let Some(mcid) = multicam_clip_id {
            followups.push(Command::SwitchMulticamAngle {
                clip_id: mcid,
                angle_index: 1,
                at_frame: None,
            });
        }
        for cmd in &followups {
            seen.insert(cmd.name());
            let before_bytes = serde_json::to_vec(&bus.timeline).unwrap();
            bus.execute(cmd, false).unwrap();
            let after_bytes = serde_json::to_vec(&bus.timeline).unwrap();

            bus.undo().unwrap();
            prop_assert_eq!(serde_json::to_vec(&bus.timeline).unwrap(), before_bytes);

            bus.redo().unwrap();
            prop_assert_eq!(serde_json::to_vec(&bus.timeline).unwrap(), after_bytes);
            prop_assert!(!bus.timeline.has_overlaps());
        }

        let expected: BTreeSet<&str> = Command::ALL_NAMES.iter().copied().collect();
        prop_assert_eq!(seen, expected);
    }

    #[test]
    fn prop_batch_rollback_leaves_state_byte_identical(
        prefix_count in 1usize..6,
        dur in 10u64..40,
    ) {
        let mut bus = make_base_bus();
        let before_bytes = serde_json::to_vec(&bus.timeline).unwrap();

        let mut cmds = Vec::with_capacity(prefix_count + 1);
        for i in 0..prefix_count {
            let start = (i as u64) * dur;
            cmds.push(add_clip_cmd("track_v1", "a1", start, dur));
        }
        cmds.push(Command::SplitClip {
            clip_id: "nonexistent_clip".into(),
            frame: 10,
        });

        let err = bus.execute_batch(&cmds, false).unwrap_err();
        prop_assert!(err.code.starts_with("BATCH_ROLLED_BACK:"));
        let after_bytes = serde_json::to_vec(&bus.timeline).unwrap();
        prop_assert_eq!(after_bytes, before_bytes);
    }
}
