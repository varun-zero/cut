use super::*;
use std::collections::BTreeMap;

fn bus_with_assets() -> CommandBus {
    let mut bus = CommandBus::new(Timeline::new("err_cov", 30, 1920, 1080));
    bus.execute(
        &Command::RegisterAsset {
            id: "a1".into(),
            path: "/tmp/a1.mp4".into(),
            duration_frames: 200,
            width: 1920,
            height: 1080,
            fps: 30,
        },
        false,
    )
    .unwrap();
    bus
}

fn add_clip(bus: &mut CommandBus, track: &str, start: u64, dur: u64) {
    bus.execute(
        &Command::AddClip {
            track_id: track.into(),
            asset_id: "a1".into(),
            name: None,
            start_frame: start,
            duration_frames: dur,
        },
        false,
    )
    .unwrap();
}

fn assert_err(res: Result<String, StructuredError>, code: &str) {
    let err = res.expect_err("expected structured error");
    assert_eq!(err.code, code, "unexpected error: {err:?}");
    assert!(
        !err.fix_hint.trim().is_empty(),
        "empty fix_hint for {code}: {err:?}"
    );
}

// 1. register_asset
#[test]
fn err_register_asset_invalid_asset() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::RegisterAsset {
                id: "".into(),
                path: "/tmp/x.mp4".into(),
                duration_frames: 30,
                width: 1920,
                height: 1080,
                fps: 30,
            },
            false,
        ),
        "INVALID_ASSET",
    );
}

// 2. add_clip
#[test]
fn err_add_clip_track_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddClip {
                track_id: "no_track".into(),
                asset_id: "a1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
}

#[test]
fn err_add_clip_track_locked() {
    let mut bus = bus_with_assets();
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "a1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_add_clip_invalid_duration() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "a1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 1,
            },
            false,
        ),
        "INVALID_DURATION",
    );
}

#[test]
fn err_add_clip_clip_overlap() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 50);
    assert_err(
        bus.execute(
            &Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "a1".into(),
                name: None,
                start_frame: 25,
                duration_frames: 40,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
}

// 3. split_clip
#[test]
fn err_split_clip_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SplitClip {
                clip_id: "missing".into(),
                frame: 10,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_split_clip_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 60);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SplitClip {
                clip_id: "clip_1".into(),
                frame: 30,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_split_clip_split_out_of_bounds() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 10, 40);
    assert_err(
        bus.execute(
            &Command::SplitClip {
                clip_id: "clip_1".into(),
                frame: 10,
            },
            false,
        ),
        "SPLIT_OUT_OF_BOUNDS",
    );
}

// 4. trim_clip
#[test]
fn err_trim_clip_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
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
}

#[test]
fn err_trim_clip_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 50);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::TrimClip {
                clip_id: "clip_1".into(),
                start_frame: None,
                duration_frames: Some(30),
                source_in_frame: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_trim_clip_invalid_duration() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 50);
    assert_err(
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
}

#[test]
fn err_trim_clip_clip_overlap() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 50);
    add_clip(&mut bus, "track_v1", 50, 50);
    assert_err(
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
}

// 5. delete_clip
#[test]
fn err_delete_clip_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::DeleteClip {
                clip_id: "missing".into(),
                ripple: false,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_delete_clip_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 50);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::DeleteClip {
                clip_id: "clip_1".into(),
                ripple: true,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 6. set_transition
#[test]
fn err_set_transition_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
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
}

#[test]
fn err_set_transition_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 50);
    bus.timeline.tracks[0].locked = true;
    assert_err(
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
}

#[test]
fn err_set_transition_invalid_edge() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 50);
    assert_err(
        bus.execute(
            &Command::SetTransition {
                clip_id: "clip_1".into(),
                edge: "middle".into(),
                kind: TransitionKind::Fade,
                duration_frames: 10,
            },
            false,
        ),
        "INVALID_EDGE",
    );
}

// 7. roll_trim
#[test]
fn err_roll_trim_clip_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 50);
    assert_err(
        bus.execute(
            &Command::RollTrim {
                left_clip_id: "clip_1".into(),
                right_clip_id: "missing".into(),
                delta_frames: 5,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_roll_trim_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 80);
    bus.execute(
        &Command::SplitClip {
            clip_id: "clip_1".into(),
            frame: 40,
        },
        false,
    )
    .unwrap();
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::RollTrim {
                left_clip_id: "clip_1".into(),
                right_clip_id: "clip_2".into(),
                delta_frames: 5,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_roll_trim_clips_not_adjacent() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    add_clip(&mut bus, "track_v1", 60, 40);
    assert_err(
        bus.execute(
            &Command::RollTrim {
                left_clip_id: "clip_1".into(),
                right_clip_id: "clip_2".into(),
                delta_frames: 5,
            },
            false,
        ),
        "CLIPS_NOT_ADJACENT",
    );
}

#[test]
fn err_roll_trim_roll_out_of_bounds() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    bus.execute(
        &Command::SplitClip {
            clip_id: "clip_1".into(),
            frame: 20,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::RollTrim {
                left_clip_id: "clip_1".into(),
                right_clip_id: "clip_2".into(),
                delta_frames: 19,
            },
            false,
        ),
        "ROLL_OUT_OF_BOUNDS",
    );
}

// 8. slip_trim
#[test]
fn err_slip_trim_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SlipTrim {
                clip_id: "missing".into(),
                delta_frames: 5,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_slip_trim_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    bus.timeline.tracks[0].locked = true;
    assert_err(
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
fn err_slip_trim_slip_out_of_bounds() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    assert_err(
        bus.execute(
            &Command::SlipTrim {
                clip_id: "clip_1".into(),
                delta_frames: -10,
            },
            false,
        ),
        "SLIP_OUT_OF_BOUNDS",
    );
}

// 9. slide_trim
#[test]
fn err_slide_trim_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SlideTrim {
                clip_id: "missing".into(),
                delta_frames: 5,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_slide_trim_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 20, 40);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SlideTrim {
                clip_id: "clip_1".into(),
                delta_frames: 5,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_slide_trim_slide_out_of_bounds() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 10, 40);
    assert_err(
        bus.execute(
            &Command::SlideTrim {
                clip_id: "clip_1".into(),
                delta_frames: -20,
            },
            false,
        ),
        "SLIDE_OUT_OF_BOUNDS",
    );
}

#[test]
fn err_slide_trim_clip_overlap() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    add_clip(&mut bus, "track_v1", 50, 30);
    assert_err(
        bus.execute(
            &Command::SlideTrim {
                clip_id: "clip_1".into(),
                delta_frames: 30,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
}

// 10. ripple_trim
#[test]
fn err_ripple_trim_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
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
}

#[test]
fn err_ripple_trim_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    bus.timeline.tracks[0].locked = true;
    assert_err(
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
fn err_ripple_trim_invalid_edge() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    assert_err(
        bus.execute(
            &Command::RippleTrim {
                clip_id: "clip_1".into(),
                edge: "center".into(),
                delta_frames: 5,
            },
            false,
        ),
        "INVALID_EDGE",
    );
}

#[test]
fn err_ripple_trim_invalid_duration() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    assert_err(
        bus.execute(
            &Command::RippleTrim {
                clip_id: "clip_1".into(),
                edge: "out".into(),
                delta_frames: -39,
            },
            false,
        ),
        "INVALID_DURATION",
    );
}

#[test]
fn err_ripple_trim_ripple_out_of_bounds() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    assert_err(
        bus.execute(
            &Command::RippleTrim {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                delta_frames: -10,
            },
            false,
        ),
        "RIPPLE_OUT_OF_BOUNDS",
    );
}

// 11. extend_edit
#[test]
fn err_extend_edit_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ExtendEdit {
                clip_id: "missing".into(),
                edge: "out".into(),
                target_frame: 60,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_extend_edit_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    bus.timeline.tracks[0].locked = true;
    assert_err(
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
fn err_extend_edit_invalid_edge() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    assert_err(
        bus.execute(
            &Command::ExtendEdit {
                clip_id: "clip_1".into(),
                edge: "both".into(),
                target_frame: 60,
            },
            false,
        ),
        "INVALID_EDGE",
    );
}

#[test]
fn err_extend_edit_extend_out_of_bounds() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 10, 40);
    assert_err(
        bus.execute(
            &Command::ExtendEdit {
                clip_id: "clip_1".into(),
                edge: "out".into(),
                target_frame: 11,
            },
            false,
        ),
        "EXTEND_OUT_OF_BOUNDS",
    );
}

#[test]
fn err_extend_edit_clip_overlap() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    add_clip(&mut bus, "track_v1", 50, 30);
    assert_err(
        bus.execute(
            &Command::ExtendEdit {
                clip_id: "clip_1".into(),
                edge: "out".into(),
                target_frame: 60,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
}

// 12. insert_edit
#[test]
fn err_insert_edit_track_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::InsertEdit {
                track_id: "missing".into(),
                asset_id: "a1".into(),
                name: None,
                source_in_frame: Some(0),
                source_out_frame: Some(20),
                target_in_frame: 0,
                target_out_frame: None,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
}

#[test]
fn err_insert_edit_track_locked() {
    let mut bus = bus_with_assets();
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::InsertEdit {
                track_id: "track_v1".into(),
                asset_id: "a1".into(),
                name: None,
                source_in_frame: Some(0),
                source_out_frame: Some(20),
                target_in_frame: 0,
                target_out_frame: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_insert_edit_invalid_edit_points() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::InsertEdit {
                track_id: "track_v1".into(),
                asset_id: "a1".into(),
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
}

// 13. overwrite_edit
#[test]
fn err_overwrite_edit_track_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::OverwriteEdit {
                track_id: "missing".into(),
                asset_id: "a1".into(),
                name: None,
                source_in_frame: Some(0),
                source_out_frame: Some(20),
                target_in_frame: 0,
                target_out_frame: None,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
}

#[test]
fn err_overwrite_edit_track_locked() {
    let mut bus = bus_with_assets();
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::OverwriteEdit {
                track_id: "track_v1".into(),
                asset_id: "a1".into(),
                name: None,
                source_in_frame: Some(0),
                source_out_frame: Some(20),
                target_in_frame: 0,
                target_out_frame: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_overwrite_edit_invalid_edit_points() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::OverwriteEdit {
                track_id: "track_v1".into(),
                asset_id: "a1".into(),
                name: None,
                source_in_frame: Some(10),
                source_out_frame: Some(10),
                target_in_frame: 0,
                target_out_frame: None,
            },
            false,
        ),
        "INVALID_EDIT_POINTS",
    );
}

// 14. lift_range
#[test]
fn err_lift_range_track_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::LiftRange {
                track_id: "missing".into(),
                start_frame: 0,
                end_frame: 20,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
}

#[test]
fn err_lift_range_track_locked() {
    let mut bus = bus_with_assets();
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::LiftRange {
                track_id: "track_v1".into(),
                start_frame: 0,
                end_frame: 20,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_lift_range_invalid_range() {
    let mut bus = bus_with_assets();
    assert_err(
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
}

// 15. extract_range
#[test]
fn err_extract_range_track_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ExtractRange {
                track_id: "missing".into(),
                start_frame: 0,
                end_frame: 20,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
}

#[test]
fn err_extract_range_track_locked() {
    let mut bus = bus_with_assets();
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::ExtractRange {
                track_id: "track_v1".into(),
                start_frame: 0,
                end_frame: 20,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_extract_range_invalid_range() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ExtractRange {
                track_id: "track_v1".into(),
                start_frame: 30,
                end_frame: 10,
            },
            false,
        ),
        "INVALID_RANGE",
    );
}

// 16. replace_edit
#[test]
fn err_replace_edit_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ReplaceEdit {
                clip_id: "missing".into(),
                new_asset_id: "a1".into(),
                new_source_in_frame: None,
                new_name: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_replace_edit_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    bus.timeline.tracks[0].locked = true;
    assert_err(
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
fn err_replace_edit_invalid_asset() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    assert_err(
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
}

// 17. close_gap
#[test]
fn err_close_gap_track_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::CloseGap {
                track_id: "missing".into(),
                frame: 10,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
}

#[test]
fn err_close_gap_track_locked() {
    let mut bus = bus_with_assets();
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::CloseGap {
                track_id: "track_v1".into(),
                frame: 10,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_close_gap_no_gap_at_frame() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    assert_err(
        bus.execute(
            &Command::CloseGap {
                track_id: "track_v1".into(),
                frame: 10,
            },
            false,
        ),
        "NO_GAP_AT_FRAME",
    );
}

// 18. add_track
#[test]
fn err_add_track_invalid_name() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddTrack {
                id: None,
                name: " ".into(),
                kind: TrackKind::Video,
            },
            false,
        ),
        "INVALID_NAME",
    );
}

#[test]
fn err_add_track_duplicate_track_id() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddTrack {
                id: Some("track_v1".into()),
                name: "V1 Dup".into(),
                kind: TrackKind::Video,
            },
            false,
        ),
        "DUPLICATE_TRACK_ID",
    );
}

// 19. delete_track
#[test]
fn err_delete_track_track_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::DeleteTrack {
                track_id: "missing".into(),
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
}

#[test]
fn err_delete_track_track_locked() {
    let mut bus = bus_with_assets();
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::DeleteTrack {
                track_id: "track_v1".into(),
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_delete_track_cannot_delete_last_track() {
    let mut bus = bus_with_assets();
    bus.execute(
        &Command::DeleteTrack {
            track_id: "track_a1".into(),
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::DeleteTrack {
                track_id: "track_v1".into(),
            },
            false,
        ),
        "CANNOT_DELETE_LAST_TRACK",
    );
}

// 20. reorder_tracks
#[test]
fn err_reorder_tracks_invalid_track_order() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ReorderTracks {
                track_ids: vec!["track_v1".into()],
            },
            false,
        ),
        "INVALID_TRACK_ORDER",
    );
}

// 21. set_track_target
#[test]
fn err_set_track_target_track_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetTrackTarget {
                track_id: "missing".into(),
                targeted: false,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
}

// 22. link_clips
#[test]
fn err_link_clips_insufficient_clips() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    assert_err(
        bus.execute(
            &Command::LinkClips {
                clip_ids: vec!["clip_1".into()],
            },
            false,
        ),
        "INSUFFICIENT_CLIPS",
    );
}

#[test]
fn err_link_clips_clip_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    assert_err(
        bus.execute(
            &Command::LinkClips {
                clip_ids: vec!["clip_1".into(), "missing".into()],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

// 23. unlink_clips
#[test]
fn err_unlink_clips_insufficient_clips() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(&Command::UnlinkClips { clip_ids: vec![] }, false),
        "INSUFFICIENT_CLIPS",
    );
}

#[test]
fn err_unlink_clips_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::UnlinkClips {
                clip_ids: vec!["missing".into()],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

// 24. group_clips
#[test]
fn err_group_clips_insufficient_clips() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    assert_err(
        bus.execute(
            &Command::GroupClips {
                clip_ids: vec!["clip_1".into()],
                group_id: None,
            },
            false,
        ),
        "INSUFFICIENT_CLIPS",
    );
}

#[test]
fn err_group_clips_clip_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    assert_err(
        bus.execute(
            &Command::GroupClips {
                clip_ids: vec!["clip_1".into(), "missing".into()],
                group_id: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

// 25. ungroup_clips
#[test]
fn err_ungroup_clips_group_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::UngroupClips {
                group_id: "missing_grp".into(),
            },
            false,
        ),
        "GROUP_NOT_FOUND",
    );
}

// 26. set_clip_color_label
#[test]
fn err_set_clip_color_label_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetClipColorLabel {
                clip_id: "missing".into(),
                color: ClipColorLabel::Red,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_set_clip_color_label_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 40);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetClipColorLabel {
                clip_id: "clip_1".into(),
                color: ClipColorLabel::Red,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 27. create_subclip
#[test]
fn err_create_subclip_invalid_name() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::CreateSubclip {
                asset_id: "a1".into(),
                name: "".into(),
                in_frame: 0,
                out_frame: 20,
            },
            false,
        ),
        "INVALID_NAME",
    );
}

#[test]
fn err_create_subclip_invalid_range() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::CreateSubclip {
                asset_id: "a1".into(),
                name: "S".into(),
                in_frame: 20,
                out_frame: 21,
            },
            false,
        ),
        "INVALID_RANGE",
    );
}

#[test]
fn err_create_subclip_subclip_out_of_bounds() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::CreateSubclip {
                asset_id: "a1".into(),
                name: "S".into(),
                in_frame: 10,
                out_frame: 500,
            },
            false,
        ),
        "SUBCLIP_OUT_OF_BOUNDS",
    );
}

// 28. add_subclip_to_timeline
#[test]
fn err_add_subclip_to_timeline_track_not_found() {
    let mut bus = bus_with_assets();
    bus.execute(
        &Command::CreateSubclip {
            asset_id: "a1".into(),
            name: "S".into(),
            in_frame: 0,
            out_frame: 30,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::AddSubclipToTimeline {
                track_id: "missing".into(),
                subclip_id: "subclip_1".into(),
                start_frame: 0,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
}

#[test]
fn err_add_subclip_to_timeline_track_locked() {
    let mut bus = bus_with_assets();
    bus.execute(
        &Command::CreateSubclip {
            asset_id: "a1".into(),
            name: "S".into(),
            in_frame: 0,
            out_frame: 30,
        },
        false,
    )
    .unwrap();
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::AddSubclipToTimeline {
                track_id: "track_v1".into(),
                subclip_id: "subclip_1".into(),
                start_frame: 0,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_add_subclip_to_timeline_subclip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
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
}

#[test]
fn err_add_subclip_to_timeline_clip_overlap() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 50);
    bus.execute(
        &Command::CreateSubclip {
            asset_id: "a1".into(),
            name: "S".into(),
            in_frame: 0,
            out_frame: 30,
        },
        false,
    )
    .unwrap();
    let sid = bus.timeline.subclips[0].id.clone();
    assert_err(
        bus.execute(
            &Command::AddSubclipToTimeline {
                track_id: "track_v1".into(),
                subclip_id: sid,
                start_frame: 10,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
}

// 29. create_nested_sequence
#[test]
fn err_create_nested_sequence_invalid_sequence() {
    let mut bus = bus_with_assets();
    assert_err(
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
}

#[test]
fn err_create_nested_sequence_duplicate_sequence_id() {
    let mut bus = bus_with_assets();
    bus.execute(
        &Command::CreateNestedSequence {
            id: Some("seq_1".into()),
            name: "S1".into(),
            fps: 30,
            width: 1920,
            height: 1080,
            tracks: vec![],
            clips: vec![],
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::CreateNestedSequence {
                id: Some("seq_1".into()),
                name: "S2".into(),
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

// 30. add_nested_sequence_clip
#[test]
fn err_add_nested_sequence_clip_track_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddNestedSequenceClip {
                track_id: "missing".into(),
                sequence_id: "seq_1".into(),
                start_frame: 0,
                duration_frames: Some(30),
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
}

#[test]
fn err_add_nested_sequence_clip_track_locked() {
    let mut bus = bus_with_assets();
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::AddNestedSequenceClip {
                track_id: "track_v1".into(),
                sequence_id: "seq_1".into(),
                start_frame: 0,
                duration_frames: Some(30),
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_add_nested_sequence_clip_sequence_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddNestedSequenceClip {
                track_id: "track_v1".into(),
                sequence_id: "missing".into(),
                start_frame: 0,
                duration_frames: Some(30),
            },
            false,
        ),
        "SEQUENCE_NOT_FOUND",
    );
}

#[test]
fn err_add_nested_sequence_clip_invalid_duration() {
    let mut bus = bus_with_assets();
    bus.execute(
        &Command::CreateNestedSequence {
            id: Some("seq_1".into()),
            name: "S1".into(),
            fps: 30,
            width: 1920,
            height: 1080,
            tracks: vec![],
            clips: vec![],
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::AddNestedSequenceClip {
                track_id: "track_v1".into(),
                sequence_id: "seq_1".into(),
                start_frame: 0,
                duration_frames: Some(1),
            },
            false,
        ),
        "INVALID_DURATION",
    );
}

#[test]
fn err_add_nested_sequence_clip_clip_overlap() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 50);
    bus.execute(
        &Command::CreateNestedSequence {
            id: Some("seq_1".into()),
            name: "S1".into(),
            fps: 30,
            width: 1920,
            height: 1080,
            tracks: vec![],
            clips: vec![],
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::AddNestedSequenceClip {
                track_id: "track_v1".into(),
                sequence_id: "seq_1".into(),
                start_frame: 10,
                duration_frames: Some(30),
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
}

// 31. create_compound_clip
#[test]
fn err_create_compound_clip_invalid_name() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    add_clip(&mut bus, "track_v1", 30, 30);
    assert_err(
        bus.execute(
            &Command::CreateCompoundClip {
                clip_ids: vec!["clip_1".into(), "clip_2".into()],
                name: "".into(),
            },
            false,
        ),
        "INVALID_NAME",
    );
}

#[test]
fn err_create_compound_clip_insufficient_clips() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::CreateCompoundClip {
                clip_ids: vec!["clip_1".into()],
                name: "C".into(),
            },
            false,
        ),
        "INSUFFICIENT_CLIPS",
    );
}

#[test]
fn err_create_compound_clip_clip_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::CreateCompoundClip {
                clip_ids: vec!["clip_1".into(), "missing".into()],
                name: "C".into(),
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_create_compound_clip_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    add_clip(&mut bus, "track_v1", 30, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::CreateCompoundClip {
                clip_ids: vec!["clip_1".into(), "clip_2".into()],
                name: "C".into(),
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_create_compound_clip_clip_overlap() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    add_clip(&mut bus, "track_v1", 30, 30);
    add_clip(&mut bus, "track_v1", 60, 30);
    assert_err(
        bus.execute(
            &Command::CreateCompoundClip {
                clip_ids: vec!["clip_1".into(), "clip_3".into()],
                name: "C".into(),
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
}

// 32. add_marker
#[test]
fn err_add_marker_invalid_name() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddMarker {
                start_frame: 0,
                duration_frames: 10,
                label: " ".into(),
                color: ClipColorLabel::Red,
                notes: "".into(),
            },
            false,
        ),
        "INVALID_NAME",
    );
}

// 33. update_marker
#[test]
fn err_update_marker_marker_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::UpdateMarker {
                marker_id: "missing".into(),
                start_frame: None,
                duration_frames: None,
                label: Some("Ok".into()),
                color: None,
                notes: None,
            },
            false,
        ),
        "MARKER_NOT_FOUND",
    );
}

#[test]
fn err_update_marker_invalid_name() {
    let mut bus = bus_with_assets();
    bus.execute(
        &Command::AddMarker {
            start_frame: 0,
            duration_frames: 10,
            label: "M".into(),
            color: ClipColorLabel::Red,
            notes: "".into(),
        },
        false,
    )
    .unwrap();
    let mid = bus.timeline.markers[0].id.clone();
    assert_err(
        bus.execute(
            &Command::UpdateMarker {
                marker_id: mid,
                start_frame: None,
                duration_frames: None,
                label: Some("".into()),
                color: None,
                notes: None,
            },
            false,
        ),
        "INVALID_NAME",
    );
}

// 34. delete_marker
#[test]
fn err_delete_marker_marker_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::DeleteMarker {
                marker_id: "missing".into(),
            },
            false,
        ),
        "MARKER_NOT_FOUND",
    );
}

// 35. copy_clips
#[test]
fn err_copy_clips_insufficient_clips() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(&Command::CopyClips { clip_ids: vec![] }, false),
        "INSUFFICIENT_CLIPS",
    );
}

#[test]
fn err_copy_clips_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::CopyClips {
                clip_ids: vec!["missing".into()],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

// 36. paste_clips
#[test]
fn err_paste_clips_clipboard_empty() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::PasteClips {
                track_id: None,
                target_frame: 0,
            },
            false,
        ),
        "CLIPBOARD_EMPTY",
    );
}

#[test]
fn err_paste_clips_track_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.execute(
        &Command::CopyClips {
            clip_ids: vec!["clip_1".into()],
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::PasteClips {
                track_id: Some("missing".into()),
                target_frame: 50,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
}

#[test]
fn err_paste_clips_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.execute(
        &Command::CopyClips {
            clip_ids: vec!["clip_1".into()],
        },
        false,
    )
    .unwrap();
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::PasteClips {
                track_id: Some("track_v1".into()),
                target_frame: 50,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_paste_clips_clip_overlap() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.execute(
        &Command::CopyClips {
            clip_ids: vec!["clip_1".into()],
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::PasteClips {
                track_id: Some("track_v1".into()),
                target_frame: 10,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
}

// 37. paste_attributes
#[test]
fn err_paste_attributes_insufficient_clips() {
    let mut bus = bus_with_assets();
    assert_err(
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
}

#[test]
fn err_paste_attributes_invalid_param() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::PasteAttributes {
                source_clip_id: Some("clip_1".into()),
                target_clip_ids: vec!["clip_1".into()],
                attributes: vec![],
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

#[test]
fn err_paste_attributes_clipboard_empty() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::PasteAttributes {
                source_clip_id: None,
                target_clip_ids: vec!["clip_1".into()],
                attributes: vec![ClipAttributeKind::All],
            },
            false,
        ),
        "CLIPBOARD_EMPTY",
    );
}

#[test]
fn err_paste_attributes_clip_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::PasteAttributes {
                source_clip_id: Some("missing".into()),
                target_clip_ids: vec!["clip_1".into()],
                attributes: vec![ClipAttributeKind::All],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_paste_attributes_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    add_clip(&mut bus, "track_v1", 30, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::PasteAttributes {
                source_clip_id: Some("clip_1".into()),
                target_clip_ids: vec!["clip_2".into()],
                attributes: vec![ClipAttributeKind::All],
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 38. set_clip_params
#[test]
fn err_set_clip_params_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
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
}

#[test]
fn err_set_clip_params_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: Some(true),
                freeze_frame: None,
                transform: None,
                frame_blending: None,
                blend_mode: None,
                motion_blur: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_set_clip_params_invalid_param() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    let bad_tf = Transform3D {
        opacity: 2.0,
        ..Transform3D::default()
    };
    assert_err(
        bus.execute(
            &Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: None,
                freeze_frame: None,
                transform: Some(bad_tf),
                frame_blending: None,
                blend_mode: None,
                motion_blur: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

// 39. set_keyframe
#[test]
fn err_set_keyframe_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetKeyframe {
                clip_id: "missing".into(),
                param: "opacity".into(),
                frame: 0,
                value: 1.0,
                interpolation: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_set_keyframe_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetKeyframe {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                frame: 0,
                value: 1.0,
                interpolation: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_set_keyframe_unknown_param() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetKeyframe {
                clip_id: "clip_1".into(),
                param: "does_not_exist".into(),
                frame: 0,
                value: 1.0,
                interpolation: None,
            },
            false,
        ),
        "UNKNOWN_PARAM",
    );
}

#[test]
fn err_set_keyframe_invalid_param() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetKeyframe {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                frame: 0,
                value: f64::NAN,
                interpolation: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

#[test]
fn err_set_keyframe_invalid_interpolation() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetKeyframe {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                frame: 0,
                value: 1.0,
                interpolation: Some(InterpolationMode::Bezier {
                    out_tangent: Point2D { x: 1.5, y: 0.5 },
                    in_tangent: Point2D { x: 0.5, y: 0.5 },
                }),
            },
            false,
        ),
        "INVALID_INTERPOLATION",
    );
}

// 40. delete_keyframe
#[test]
fn err_delete_keyframe_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::DeleteKeyframe {
                clip_id: "missing".into(),
                param: "opacity".into(),
                frame: 0,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_delete_keyframe_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::DeleteKeyframe {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                frame: 0,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_delete_keyframe_keyframe_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::DeleteKeyframe {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                frame: 10,
            },
            false,
        ),
        "KEYFRAME_NOT_FOUND",
    );
}

// 41. move_keyframe
#[test]
fn err_move_keyframe_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::MoveKeyframe {
                clip_id: "missing".into(),
                param: "opacity".into(),
                from_frame: 0,
                to_frame: 10,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_move_keyframe_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::MoveKeyframe {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                from_frame: 0,
                to_frame: 10,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_move_keyframe_keyframe_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::MoveKeyframe {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                from_frame: 5,
                to_frame: 10,
            },
            false,
        ),
        "KEYFRAME_NOT_FOUND",
    );
}

#[test]
fn err_move_keyframe_keyframe_collision() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.execute(
        &Command::SetKeyframe {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            frame: 0,
            value: 0.0,
            interpolation: None,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SetKeyframe {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            frame: 10,
            value: 1.0,
            interpolation: None,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::MoveKeyframe {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                from_frame: 0,
                to_frame: 10,
            },
            false,
        ),
        "KEYFRAME_COLLISION",
    );
}

// 42. scale_keyframes
#[test]
fn err_scale_keyframes_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ScaleKeyframes {
                clip_id: "missing".into(),
                param: "opacity".into(),
                time_scale: 1.0,
                value_scale: 1.0,
                pivot_frame: 0.0,
                pivot_value: 0.0,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_scale_keyframes_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::ScaleKeyframes {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                time_scale: 1.0,
                value_scale: 1.0,
                pivot_frame: 0.0,
                pivot_value: 0.0,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_scale_keyframes_invalid_param() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::ScaleKeyframes {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                time_scale: 0.0,
                value_scale: 1.0,
                pivot_frame: 0.0,
                pivot_value: 0.0,
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

#[test]
fn err_scale_keyframes_keyframe_track_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::ScaleKeyframes {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                time_scale: 2.0,
                value_scale: 1.0,
                pivot_frame: 0.0,
                pivot_value: 0.0,
            },
            false,
        ),
        "KEYFRAME_TRACK_NOT_FOUND",
    );
}

// 43. copy_keyframes
#[test]
fn err_copy_keyframes_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::CopyKeyframes {
                clip_id: "missing".into(),
                param: "opacity".into(),
                start_frame: None,
                end_frame: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_copy_keyframes_keyframe_track_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::CopyKeyframes {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                start_frame: None,
                end_frame: None,
            },
            false,
        ),
        "KEYFRAME_TRACK_NOT_FOUND",
    );
}

#[test]
fn err_copy_keyframes_keyframe_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.execute(
        &Command::SetKeyframe {
            clip_id: "clip_1".into(),
            param: "opacity".into(),
            frame: 0,
            value: 1.0,
            interpolation: None,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::CopyKeyframes {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                start_frame: Some(10),
                end_frame: Some(20),
            },
            false,
        ),
        "KEYFRAME_NOT_FOUND",
    );
}

// 44. paste_keyframes
#[test]
fn err_paste_keyframes_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::PasteKeyframes {
                clip_id: "missing".into(),
                param: "opacity".into(),
                at_frame: 0,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_paste_keyframes_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::PasteKeyframes {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                at_frame: 0,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_paste_keyframes_unknown_param() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::PasteKeyframes {
                clip_id: "clip_1".into(),
                param: "invalid_param".into(),
                at_frame: 0,
            },
            false,
        ),
        "UNKNOWN_PARAM",
    );
}

#[test]
fn err_paste_keyframes_clipboard_empty() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::PasteKeyframes {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                at_frame: 0,
            },
            false,
        ),
        "KEYFRAME_CLIPBOARD_EMPTY",
    );
}

// 45. set_keyframe_interpolation
#[test]
fn err_set_keyframe_interpolation_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetKeyframeInterpolation {
                clip_id: "missing".into(),
                param: "opacity".into(),
                frame: 0,
                interpolation: InterpolationMode::Linear,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_set_keyframe_interpolation_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetKeyframeInterpolation {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                frame: 0,
                interpolation: InterpolationMode::Linear,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_set_keyframe_interpolation_invalid_interpolation() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetKeyframeInterpolation {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                frame: 0,
                interpolation: InterpolationMode::Spring {
                    stiffness: -1.0,
                    damping: 5.0,
                    mass: 1.0,
                },
            },
            false,
        ),
        "INVALID_INTERPOLATION",
    );
}

#[test]
fn err_set_keyframe_interpolation_keyframe_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetKeyframeInterpolation {
                clip_id: "clip_1".into(),
                param: "opacity".into(),
                frame: 0,
                interpolation: InterpolationMode::EaseIn,
            },
            false,
        ),
        "KEYFRAME_NOT_FOUND",
    );
}

// 46. set_time_remap
#[test]
fn err_set_time_remap_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetTimeRemap {
                clip_id: "missing".into(),
                enabled: false,
                keyframes: vec![],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_set_time_remap_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetTimeRemap {
                clip_id: "clip_1".into(),
                enabled: false,
                keyframes: vec![],
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_set_time_remap_invalid_param() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetTimeRemap {
                clip_id: "clip_1".into(),
                enabled: true,
                keyframes: vec![Keyframe {
                    frame: 0,
                    value: 0.0,
                    interpolation: InterpolationMode::Linear,
                }],
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

#[test]
fn err_set_time_remap_invalid_interpolation() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetTimeRemap {
                clip_id: "clip_1".into(),
                enabled: true,
                keyframes: vec![
                    Keyframe {
                        frame: 0,
                        value: 0.0,
                        interpolation: InterpolationMode::Bezier {
                            out_tangent: Point2D { x: -0.2, y: 0.0 },
                            in_tangent: Point2D { x: 0.5, y: 0.5 },
                        },
                    },
                    Keyframe {
                        frame: 30,
                        value: 30.0,
                        interpolation: InterpolationMode::Linear,
                    },
                ],
            },
            false,
        ),
        "INVALID_INTERPOLATION",
    );
}

// 47. apply_effect
#[test]
fn err_apply_effect_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ApplyEffect {
                clip_id: "missing".into(),
                effect_id: "vignette".into(),
                params: Default::default(),
                mix: None,
                enabled: None,
                instance_id: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_apply_effect_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::ApplyEffect {
                clip_id: "clip_1".into(),
                effect_id: "vignette".into(),
                params: Default::default(),
                mix: None,
                enabled: None,
                instance_id: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_apply_effect_invalid_effect_id() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::ApplyEffect {
                clip_id: "clip_1".into(),
                effect_id: "  ".into(),
                params: Default::default(),
                mix: None,
                enabled: None,
                instance_id: None,
            },
            false,
        ),
        "INVALID_EFFECT_ID",
    );
}

#[test]
fn err_apply_effect_invalid_mix() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::ApplyEffect {
                clip_id: "clip_1".into(),
                effect_id: "vignette".into(),
                params: Default::default(),
                mix: Some(1.5),
                enabled: None,
                instance_id: None,
            },
            false,
        ),
        "INVALID_MIX",
    );
}

#[test]
fn err_apply_effect_invalid_param() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    let mut params = std::collections::BTreeMap::new();
    params.insert("strength".into(), f64::INFINITY);
    assert_err(
        bus.execute(
            &Command::ApplyEffect {
                clip_id: "clip_1".into(),
                effect_id: "vignette".into(),
                params,
                mix: Some(1.0),
                enabled: None,
                instance_id: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

#[test]
fn err_apply_effect_duplicate_instance_id() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.execute(
        &Command::ApplyEffect {
            clip_id: "clip_1".into(),
            effect_id: "vignette".into(),
            params: Default::default(),
            mix: None,
            enabled: None,
            instance_id: Some("fx_dup".into()),
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::ApplyEffect {
                clip_id: "clip_1".into(),
                effect_id: "vignette".into(),
                params: Default::default(),
                mix: None,
                enabled: None,
                instance_id: Some("fx_dup".into()),
            },
            false,
        ),
        "DUPLICATE_EFFECT_INSTANCE_ID",
    );
}

// 48. remove_effect
#[test]
fn err_remove_effect_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::RemoveEffect {
                clip_id: "missing".into(),
                effect_instance_id: "fx_1".into(),
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_remove_effect_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::RemoveEffect {
                clip_id: "clip_1".into(),
                effect_instance_id: "fx_1".into(),
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_remove_effect_effect_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::RemoveEffect {
                clip_id: "clip_1".into(),
                effect_instance_id: "missing_fx".into(),
            },
            false,
        ),
        "EFFECT_NOT_FOUND",
    );
}

// 49. reorder_effects
#[test]
fn err_reorder_effects_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ReorderEffects {
                clip_id: "missing".into(),
                ordered_instance_ids: vec![],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_reorder_effects_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::ReorderEffects {
                clip_id: "clip_1".into(),
                ordered_instance_ids: vec![],
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_reorder_effects_invalid_effect_order() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.execute(
        &Command::ApplyEffect {
            clip_id: "clip_1".into(),
            effect_id: "vignette".into(),
            params: Default::default(),
            mix: None,
            enabled: None,
            instance_id: Some("fx_a".into()),
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::ReorderEffects {
                clip_id: "clip_1".into(),
                ordered_instance_ids: vec!["wrong".into()],
            },
            false,
        ),
        "INVALID_EFFECT_ORDER",
    );
}

// 50. update_effect_params
#[test]
fn err_update_effect_params_clip_not_found() {
    let mut bus = bus_with_assets();
    let mut p = std::collections::BTreeMap::new();
    p.insert("radius".into(), 2.0);
    assert_err(
        bus.execute(
            &Command::UpdateEffectParams {
                clip_id: "missing".into(),
                effect_instance_id: "fx_1".into(),
                params: p,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_update_effect_params_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    let mut p = std::collections::BTreeMap::new();
    p.insert("radius".into(), 2.0);
    assert_err(
        bus.execute(
            &Command::UpdateEffectParams {
                clip_id: "clip_1".into(),
                effect_instance_id: "fx_1".into(),
                params: p,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_update_effect_params_invalid_param() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::UpdateEffectParams {
                clip_id: "clip_1".into(),
                effect_instance_id: "fx_1".into(),
                params: Default::default(),
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

#[test]
fn err_update_effect_params_effect_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    let mut p = std::collections::BTreeMap::new();
    p.insert("radius".into(), 2.0);
    assert_err(
        bus.execute(
            &Command::UpdateEffectParams {
                clip_id: "clip_1".into(),
                effect_instance_id: "missing_fx".into(),
                params: p,
            },
            false,
        ),
        "EFFECT_NOT_FOUND",
    );
}

// 51. set_effect_mix
#[test]
fn err_set_effect_mix_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetEffectMix {
                clip_id: "missing".into(),
                effect_instance_id: "fx_1".into(),
                mix: 0.5,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_set_effect_mix_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetEffectMix {
                clip_id: "clip_1".into(),
                effect_instance_id: "fx_1".into(),
                mix: 0.5,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_set_effect_mix_invalid_mix() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetEffectMix {
                clip_id: "clip_1".into(),
                effect_instance_id: "fx_1".into(),
                mix: -0.1,
            },
            false,
        ),
        "INVALID_MIX",
    );
}

#[test]
fn err_set_effect_mix_effect_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetEffectMix {
                clip_id: "clip_1".into(),
                effect_instance_id: "missing_fx".into(),
                mix: 0.5,
            },
            false,
        ),
        "EFFECT_NOT_FOUND",
    );
}

// 52. set_effect_enabled
#[test]
fn err_set_effect_enabled_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetEffectEnabled {
                clip_id: "missing".into(),
                effect_instance_id: "fx_1".into(),
                enabled: false,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_set_effect_enabled_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetEffectEnabled {
                clip_id: "clip_1".into(),
                effect_instance_id: "fx_1".into(),
                enabled: false,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_set_effect_enabled_effect_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetEffectEnabled {
                clip_id: "clip_1".into(),
                effect_instance_id: "missing_fx".into(),
                enabled: false,
            },
            false,
        ),
        "EFFECT_NOT_FOUND",
    );
}

// 53. save_effect_preset
#[test]
fn err_save_effect_preset_invalid_name() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SaveEffectPreset {
                name: " ".into(),
                clip_id: "clip_1".into(),
                effect_instance_id: "fx_1".into(),
            },
            false,
        ),
        "INVALID_NAME",
    );
}

#[test]
fn err_save_effect_preset_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SaveEffectPreset {
                name: "p1".into(),
                clip_id: "missing".into(),
                effect_instance_id: "fx_1".into(),
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_save_effect_preset_effect_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SaveEffectPreset {
                name: "p1".into(),
                clip_id: "clip_1".into(),
                effect_instance_id: "missing_fx".into(),
            },
            false,
        ),
        "EFFECT_NOT_FOUND",
    );
}

// 54. apply_effect_preset
#[test]
fn err_apply_effect_preset_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ApplyEffectPreset {
                clip_id: "missing".into(),
                preset_name: "p1".into(),
                instance_id: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_apply_effect_preset_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::ApplyEffectPreset {
                clip_id: "clip_1".into(),
                preset_name: "p1".into(),
                instance_id: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_apply_effect_preset_preset_not_found() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::ApplyEffectPreset {
                clip_id: "clip_1".into(),
                preset_name: "missing_preset".into(),
                instance_id: None,
            },
            false,
        ),
        "PRESET_NOT_FOUND",
    );
}

#[test]
fn err_apply_effect_preset_duplicate_instance_id() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.execute(
        &Command::ApplyEffect {
            clip_id: "clip_1".into(),
            effect_id: "vignette".into(),
            params: Default::default(),
            mix: None,
            enabled: None,
            instance_id: Some("fx_1".into()),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::SaveEffectPreset {
            name: "p1".into(),
            clip_id: "clip_1".into(),
            effect_instance_id: "fx_1".into(),
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::ApplyEffectPreset {
                clip_id: "clip_1".into(),
                preset_name: "p1".into(),
                instance_id: Some("fx_1".into()),
            },
            false,
        ),
        "DUPLICATE_EFFECT_INSTANCE_ID",
    );
}

// 55. copy_effects
#[test]
fn err_copy_effects_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::CopyEffects {
                clip_id: "missing".into(),
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_copy_effects_no_effects_on_clip() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::CopyEffects {
                clip_id: "clip_1".into(),
            },
            false,
        ),
        "NO_EFFECTS_ON_CLIP",
    );
}

// 56. paste_effects
#[test]
fn err_paste_effects_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::PasteEffects {
                clip_id: "missing".into(),
                replace: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_paste_effects_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::PasteEffects {
                clip_id: "clip_1".into(),
                replace: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_paste_effects_clipboard_empty() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::PasteEffects {
                clip_id: "clip_1".into(),
                replace: None,
            },
            false,
        ),
        "EFFECT_CLIPBOARD_EMPTY",
    );
}

// 57. set_color_grade
#[test]
fn err_set_color_grade_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetColorGrade {
                clip_id: "missing".into(),
                color_grade: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_set_color_grade_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetColorGrade {
                clip_id: "clip_1".into(),
                color_grade: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

#[test]
fn err_set_color_grade_invalid_param() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    let mut bad = ColorGradeSpec::default();
    bad.wheels.gamma = [0.0, 1.0, 1.0];
    assert_err(
        bus.execute(
            &Command::SetColorGrade {
                clip_id: "clip_1".into(),
                color_grade: Some(bad),
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

// 58. set_clip_input_transform
#[test]
fn err_set_clip_input_transform_clip_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetClipInputTransform {
                clip_id: "missing".into(),
                input_space: InputColorSpace::SLog3,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
}

#[test]
fn err_set_clip_input_transform_track_locked() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetClipInputTransform {
                clip_id: "clip_1".into(),
                input_space: InputColorSpace::LogC3,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 59. set_sequence_output_transform
#[test]
fn err_set_sequence_output_transform_sequence_not_found() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetSequenceOutputTransform {
                sequence_id: Some("missing_seq".into()),
                output_space: InputColorSpace::Rec709,
                tone_mapping: Some(ToneMapping::AcesFit),
            },
            false,
        ),
        "SEQUENCE_NOT_FOUND",
    );
}

fn sample_mask_verts() -> Vec<MaskVertex> {
    vec![
        MaskVertex::corner(0.1, 0.1),
        MaskVertex::corner(0.9, 0.1),
        MaskVertex::corner(0.9, 0.9),
        MaskVertex::corner(0.1, 0.9),
    ]
}

fn sample_shape_data() -> VectorShapeData {
    VectorShapeData {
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
    }
}

// 60. configure_transition
#[test]
fn err_configure_transition_invalid_edge_clip_locked_param_duration_handle() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ConfigureTransition {
                clip_id: "clip_1".into(),
                edge: "middle".into(),
                kind: TransitionKind::WipeLinear,
                duration_frames: 10,
                alignment: None,
                angle_deg: None,
                color: None,
                shape: None,
                custom_id: None,
                params: None,
            },
            false,
        ),
        "INVALID_EDGE",
    );
    assert_err(
        bus.execute(
            &Command::ConfigureTransition {
                clip_id: "missing".into(),
                edge: "in".into(),
                kind: TransitionKind::WipeLinear,
                duration_frames: 10,
                alignment: None,
                angle_deg: None,
                color: None,
                shape: None,
                custom_id: None,
                params: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::ConfigureTransition {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                kind: TransitionKind::WipeLinear,
                duration_frames: 10,
                alignment: None,
                angle_deg: None,
                color: None,
                shape: None,
                custom_id: None,
                params: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;
    assert_err(
        bus.execute(
            &Command::ConfigureTransition {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                kind: TransitionKind::Custom,
                duration_frames: 10,
                alignment: None,
                angle_deg: None,
                color: None,
                shape: None,
                custom_id: None,
                params: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::ConfigureTransition {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                kind: TransitionKind::WipeLinear,
                duration_frames: 0,
                alignment: None,
                angle_deg: None,
                color: None,
                shape: None,
                custom_id: None,
                params: None,
            },
            false,
        ),
        "INVALID_DURATION",
    );
    // source_in_frame == 0 cannot satisfy Center alignment head handle.
    assert_err(
        bus.execute(
            &Command::ConfigureTransition {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                kind: TransitionKind::WipeLinear,
                duration_frames: 10,
                alignment: Some(TransitionAlignment::Center),
                angle_deg: None,
                color: None,
                shape: None,
                custom_id: None,
                params: None,
            },
            false,
        ),
        "INSUFFICIENT_MEDIA_HANDLE",
    );
}

// 61. remove_transition
#[test]
fn err_remove_transition_invalid_edge_clip_locked() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::RemoveTransition {
                clip_id: "clip_1".into(),
                edge: "bad".into(),
            },
            false,
        ),
        "INVALID_EDGE",
    );
    assert_err(
        bus.execute(
            &Command::RemoveTransition {
                clip_id: "missing".into(),
                edge: "in".into(),
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::RemoveTransition {
                clip_id: "clip_1".into(),
                edge: "out".into(),
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 62. set_track_default_transition
#[test]
fn err_set_track_default_transition_track_locked_param_duration() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetTrackDefaultTransition {
                track_id: "missing".into(),
                transition: None,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetTrackDefaultTransition {
                track_id: "track_v1".into(),
                transition: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;
    assert_err(
        bus.execute(
            &Command::SetTrackDefaultTransition {
                track_id: "track_v1".into(),
                transition: Some(Transition::simple(TransitionKind::Fade, 0)),
            },
            false,
        ),
        "INVALID_DURATION",
    );
    let mut bad = Transition::simple(TransitionKind::DipToColor, 8);
    bad.color = [2.0, 0.0, 0.0, 1.0];
    assert_err(
        bus.execute(
            &Command::SetTrackDefaultTransition {
                track_id: "track_v1".into(),
                transition: Some(bad),
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

// 63. add_mask
#[test]
fn err_add_mask_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddMask {
                clip_id: "missing".into(),
                mask_id: None,
                name: None,
                vertices: sample_mask_verts(),
                closed: None,
                feather: None,
                expand: None,
                invert: None,
                opacity: None,
                mode: None,
                enabled: None,
                effects_only: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::AddMask {
                clip_id: "clip_1".into(),
                mask_id: None,
                name: None,
                vertices: sample_mask_verts(),
                closed: None,
                feather: None,
                expand: None,
                invert: None,
                opacity: None,
                mode: None,
                enabled: None,
                effects_only: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;
    assert_err(
        bus.execute(
            &Command::AddMask {
                clip_id: "clip_1".into(),
                mask_id: None,
                name: None,
                vertices: vec![MaskVertex::corner(0.0, 0.0)],
                closed: None,
                feather: None,
                expand: None,
                invert: None,
                opacity: None,
                mode: None,
                enabled: None,
                effects_only: None,
            },
            false,
        ),
        "INVALID_MASK_PATH",
    );
    assert_err(
        bus.execute(
            &Command::AddMask {
                clip_id: "clip_1".into(),
                mask_id: None,
                name: None,
                vertices: sample_mask_verts(),
                closed: None,
                feather: Some(-1.0),
                expand: None,
                invert: None,
                opacity: None,
                mode: None,
                enabled: None,
                effects_only: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    bus.execute(
        &Command::AddMask {
            clip_id: "clip_1".into(),
            mask_id: Some("dup".into()),
            name: None,
            vertices: sample_mask_verts(),
            closed: None,
            feather: None,
            expand: None,
            invert: None,
            opacity: None,
            mode: None,
            enabled: None,
            effects_only: None,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::AddMask {
                clip_id: "clip_1".into(),
                mask_id: Some("dup".into()),
                name: None,
                vertices: sample_mask_verts(),
                closed: None,
                feather: None,
                expand: None,
                invert: None,
                opacity: None,
                mode: None,
                enabled: None,
                effects_only: None,
            },
            false,
        ),
        "DUPLICATE_MASK_ID",
    );
}

// 64. update_mask
#[test]
fn err_update_mask_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::UpdateMask {
                clip_id: "missing".into(),
                mask_id: "m1".into(),
                name: None,
                vertices: None,
                closed: None,
                feather: None,
                expand: None,
                invert: None,
                opacity: None,
                mode: None,
                enabled: None,
                effects_only: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::UpdateMask {
                clip_id: "clip_1".into(),
                mask_id: "missing_mask".into(),
                name: None,
                vertices: None,
                closed: None,
                feather: None,
                expand: None,
                invert: None,
                opacity: None,
                mode: None,
                enabled: None,
                effects_only: None,
            },
            false,
        ),
        "MASK_NOT_FOUND",
    );
    bus.execute(
        &Command::AddMask {
            clip_id: "clip_1".into(),
            mask_id: Some("m1".into()),
            name: None,
            vertices: sample_mask_verts(),
            closed: None,
            feather: None,
            expand: None,
            invert: None,
            opacity: None,
            mode: None,
            enabled: None,
            effects_only: None,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::UpdateMask {
                clip_id: "clip_1".into(),
                mask_id: "m1".into(),
                name: Some("   ".into()),
                vertices: None,
                closed: None,
                feather: None,
                expand: None,
                invert: None,
                opacity: None,
                mode: None,
                enabled: None,
                effects_only: None,
            },
            false,
        ),
        "INVALID_NAME",
    );
    assert_err(
        bus.execute(
            &Command::UpdateMask {
                clip_id: "clip_1".into(),
                mask_id: "m1".into(),
                name: None,
                vertices: None,
                closed: None,
                feather: None,
                expand: None,
                invert: None,
                opacity: Some(1.5),
                mode: None,
                enabled: None,
                effects_only: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::UpdateMask {
                clip_id: "clip_1".into(),
                mask_id: "m1".into(),
                name: None,
                vertices: None,
                closed: None,
                feather: None,
                expand: None,
                invert: None,
                opacity: None,
                mode: None,
                enabled: None,
                effects_only: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 65. delete_mask
#[test]
fn err_delete_mask_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::DeleteMask {
                clip_id: "missing".into(),
                mask_id: "m1".into(),
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::DeleteMask {
                clip_id: "clip_1".into(),
                mask_id: "missing".into(),
            },
            false,
        ),
        "MASK_NOT_FOUND",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::DeleteMask {
                clip_id: "clip_1".into(),
                mask_id: "m1".into(),
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 66. reorder_masks
#[test]
fn err_reorder_masks_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ReorderMasks {
                clip_id: "missing".into(),
                ordered_mask_ids: vec![],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::ReorderMasks {
                clip_id: "clip_1".into(),
                ordered_mask_ids: vec!["nonexistent".into()],
            },
            false,
        ),
        "INVALID_MASK_ORDER",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::ReorderMasks {
                clip_id: "clip_1".into(),
                ordered_mask_ids: vec![],
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 67. set_mask_keyframe
#[test]
fn err_set_mask_keyframe_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetMaskKeyframe {
                clip_id: "missing".into(),
                mask_id: "m1".into(),
                frame: 5,
                vertices: sample_mask_verts(),
                closed: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetMaskKeyframe {
                clip_id: "clip_1".into(),
                mask_id: "m1".into(),
                frame: 5,
                vertices: vec![MaskVertex::corner(0.0, 0.0)],
                closed: None,
            },
            false,
        ),
        "INVALID_MASK_PATH",
    );
    assert_err(
        bus.execute(
            &Command::SetMaskKeyframe {
                clip_id: "clip_1".into(),
                mask_id: "missing".into(),
                frame: 5,
                vertices: sample_mask_verts(),
                closed: None,
            },
            false,
        ),
        "MASK_NOT_FOUND",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetMaskKeyframe {
                clip_id: "clip_1".into(),
                mask_id: "m1".into(),
                frame: 5,
                vertices: sample_mask_verts(),
                closed: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 68. add_adjustment_clip
#[test]
fn err_add_adjustment_clip_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddAdjustmentClip {
                track_id: "missing".into(),
                name: None,
                start_frame: 0,
                duration_frames: 20,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::AddAdjustmentClip {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 0,
            },
            false,
        ),
        "INVALID_DURATION",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::AddAdjustmentClip {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 10,
                duration_frames: 20,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::AddAdjustmentClip {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 50,
                duration_frames: 20,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 69. add_text
#[test]
fn err_add_text_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddText {
                track_id: "missing".into(),
                name: None,
                start_frame: 0,
                duration_frames: 20,
                text: TextClipData::default(),
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::AddText {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 0,
                text: TextClipData::default(),
            },
            false,
        ),
        "INVALID_DURATION",
    );
    let mut empty_text = TextClipData::default();
    empty_text.spans.clear();
    assert_err(
        bus.execute(
            &Command::AddText {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 20,
                text: empty_text,
            },
            false,
        ),
        "INVALID_TEXT",
    );
    let bad_size = TextClipData {
        font_size: -4.0,
        ..TextClipData::default()
    };
    assert_err(
        bus.execute(
            &Command::AddText {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 20,
                text: bad_size,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::AddText {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 5,
                duration_frames: 20,
                text: TextClipData::default(),
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::AddText {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 50,
                duration_frames: 20,
                text: TextClipData::default(),
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 70. update_text_style
#[test]
fn err_update_text_style_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::UpdateTextStyle {
                clip_id: "missing".into(),
                text: TextClipData::default(),
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::UpdateTextStyle {
                clip_id: "clip_1".into(),
                text: TextClipData::default(),
            },
            false,
        ),
        "NOT_A_TEXT_CLIP",
    );
    bus.execute(
        &Command::AddText {
            track_id: "track_v1".into(),
            name: None,
            start_frame: 40,
            duration_frames: 20,
            text: TextClipData::default(),
        },
        false,
    )
    .unwrap();
    let tid = bus.timeline.clips[1].id.clone();
    let mut empty = TextClipData::default();
    empty.spans.clear();
    assert_err(
        bus.execute(
            &Command::UpdateTextStyle {
                clip_id: tid.clone(),
                text: empty,
            },
            false,
        ),
        "INVALID_TEXT",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::UpdateTextStyle {
                clip_id: tid,
                text: TextClipData::default(),
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 71. set_text_animator
#[test]
fn err_set_text_animator_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetTextAnimator {
                clip_id: "missing".into(),
                animator: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SetTextAnimator {
                clip_id: "clip_1".into(),
                animator: None,
            },
            false,
        ),
        "NOT_A_TEXT_CLIP",
    );
    bus.execute(
        &Command::AddText {
            track_id: "track_v1".into(),
            name: None,
            start_frame: 40,
            duration_frames: 20,
            text: TextClipData::default(),
        },
        false,
    )
    .unwrap();
    let tid = bus.timeline.clips[1].id.clone();
    assert_err(
        bus.execute(
            &Command::SetTextAnimator {
                clip_id: tid.clone(),
                animator: Some(TextAnimator {
                    unit: TextAnimatorUnit::Char,
                    preset: TextAnimatorPreset::FadeIn,
                    range_start: 0.8,
                    range_end: 0.2,
                    range_offset: 0.0,
                    duration_frames: 10,
                    amplitude: 10.0,
                    frequency: 1.0,
                }),
            },
            false,
        ),
        "INVALID_PARAM",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SetTextAnimator {
                clip_id: tid,
                animator: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 72. add_shape
#[test]
fn err_add_shape_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddShape {
                track_id: "missing".into(),
                name: None,
                start_frame: 0,
                duration_frames: 20,
                shape: sample_shape_data(),
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::AddShape {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 0,
                shape: sample_shape_data(),
            },
            false,
        ),
        "INVALID_DURATION",
    );
    let mut bad_shape = sample_shape_data();
    bad_shape.geometry = ShapeGeometry::Polygon {
        cx: 0.5,
        cy: 0.5,
        radius: 0.3,
        sides: 2,
        rotation_deg: 0.0,
    };
    assert_err(
        bus.execute(
            &Command::AddShape {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 20,
                shape: bad_shape,
            },
            false,
        ),
        "INVALID_SHAPE",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::AddShape {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 5,
                duration_frames: 20,
                shape: sample_shape_data(),
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::AddShape {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 50,
                duration_frames: 20,
                shape: sample_shape_data(),
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 73. edit_shape_path
#[test]
fn err_edit_shape_path_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::EditShapePath {
                clip_id: "missing".into(),
                op: ShapePathOp::SetClosed { closed: false },
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::EditShapePath {
                clip_id: "clip_1".into(),
                op: ShapePathOp::SetClosed { closed: false },
            },
            false,
        ),
        "NOT_A_SHAPE_CLIP",
    );
    let rect_shape = VectorShapeData {
        geometry: ShapeGeometry::Rect {
            x: 0.1,
            y: 0.1,
            width: 0.5,
            height: 0.5,
        },
        boolean_layers: Vec::new(),
        fill: FillStyle::default(),
        stroke: None,
        trim_path: None,
    };
    bus.execute(
        &Command::AddShape {
            track_id: "track_v1".into(),
            name: None,
            start_frame: 40,
            duration_frames: 20,
            shape: rect_shape,
        },
        false,
    )
    .unwrap();
    let rect_id = bus.timeline.clips[1].id.clone();
    assert_err(
        bus.execute(
            &Command::EditShapePath {
                clip_id: rect_id,
                op: ShapePathOp::SetClosed { closed: false },
            },
            false,
        ),
        "NOT_A_PATH_SHAPE",
    );
    bus.execute(
        &Command::AddShape {
            track_id: "track_v1".into(),
            name: None,
            start_frame: 70,
            duration_frames: 20,
            shape: sample_shape_data(),
        },
        false,
    )
    .unwrap();
    let path_id = bus.timeline.clips[2].id.clone();
    assert_err(
        bus.execute(
            &Command::EditShapePath {
                clip_id: path_id.clone(),
                op: ShapePathOp::DeleteVertex { index: 99 },
            },
            false,
        ),
        "INDEX_OUT_OF_BOUNDS",
    );
    bus.execute(
        &Command::EditShapePath {
            clip_id: path_id.clone(),
            op: ShapePathOp::DeleteVertex { index: 2 },
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::EditShapePath {
                clip_id: path_id.clone(),
                op: ShapePathOp::DeleteVertex { index: 0 },
            },
            false,
        ),
        "INVALID_PATH",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::EditShapePath {
                clip_id: path_id,
                op: ShapePathOp::SetClosed { closed: true },
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 74. add_svg
#[test]
fn err_add_svg_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddSvg {
                track_id: "missing".into(),
                name: None,
                start_frame: 0,
                duration_frames: 20,
                svg: SvgData {
                    xml: "<svg/>".into(),
                    preserve_aspect: true,
                },
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::AddSvg {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 0,
                svg: SvgData {
                    xml: "<svg/>".into(),
                    preserve_aspect: true,
                },
            },
            false,
        ),
        "INVALID_DURATION",
    );
    assert_err(
        bus.execute(
            &Command::AddSvg {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 20,
                svg: SvgData {
                    xml: "not svg".into(),
                    preserve_aspect: true,
                },
            },
            false,
        ),
        "INVALID_SVG",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::AddSvg {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 5,
                duration_frames: 20,
                svg: SvgData {
                    xml: "<svg/>".into(),
                    preserve_aspect: true,
                },
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::AddSvg {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 50,
                duration_frames: 20,
                svg: SvgData {
                    xml: "<svg/>".into(),
                    preserve_aspect: true,
                },
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 75. set_clip_audio_params
#[test]
fn err_set_clip_audio_params_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetClipAudioParams {
                clip_id: "missing".into(),
                gain_db: Some(0.0),
                pan: None,
                speed: None,
                pitch_semitones: None,
                pitch_preserve: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_a1", 0, 40);
    assert_err(
        bus.execute(
            &Command::SetClipAudioParams {
                clip_id: "clip_1".into(),
                gain_db: Some(60.0),
                pan: None,
                speed: None,
                pitch_semitones: None,
                pitch_preserve: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::SetClipAudioParams {
                clip_id: "clip_1".into(),
                gain_db: None,
                pan: Some(1.5),
                speed: None,
                pitch_semitones: None,
                pitch_preserve: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::SetClipAudioParams {
                clip_id: "clip_1".into(),
                gain_db: None,
                pan: None,
                speed: Some(0.01),
                pitch_semitones: None,
                pitch_preserve: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::SetClipAudioParams {
                clip_id: "clip_1".into(),
                gain_db: None,
                pan: None,
                speed: None,
                pitch_semitones: Some(36.0),
                pitch_preserve: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    bus.timeline.tracks[1].locked = true;
    assert_err(
        bus.execute(
            &Command::SetClipAudioParams {
                clip_id: "clip_1".into(),
                gain_db: Some(-3.0),
                pan: None,
                speed: None,
                pitch_semitones: None,
                pitch_preserve: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 76. set_track_audio_mix
#[test]
fn err_set_track_audio_mix_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetTrackAudioMix {
                track_id: "missing".into(),
                gain_db: Some(0.0),
                pan: None,
                muted: None,
                solo: None,
                channel_layout: None,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::SetTrackAudioMix {
                track_id: "track_a1".into(),
                gain_db: Some(50.0),
                pan: None,
                muted: None,
                solo: None,
                channel_layout: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    bus.timeline.tracks[1].locked = true;
    assert_err(
        bus.execute(
            &Command::SetTrackAudioMix {
                track_id: "track_a1".into(),
                gain_db: Some(0.0),
                pan: None,
                muted: None,
                solo: None,
                channel_layout: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 77. create_audio_bus
#[test]
fn err_create_audio_bus_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::CreateAudioBus {
                bus_id: None,
                name: " ".into(),
                gain_db: None,
                pan: None,
                channel_layout: None,
                output_bus_id: None,
            },
            false,
        ),
        "INVALID_NAME",
    );
    assert_err(
        bus.execute(
            &Command::CreateAudioBus {
                bus_id: Some("master".into()),
                name: "Bad".into(),
                gain_db: None,
                pan: None,
                channel_layout: None,
                output_bus_id: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::CreateAudioBus {
                bus_id: Some("b_self".into()),
                name: "Cycle".into(),
                gain_db: None,
                pan: None,
                channel_layout: None,
                output_bus_id: Some("b_self".into()),
            },
            false,
        ),
        "BUS_CYCLE",
    );
    assert_err(
        bus.execute(
            &Command::CreateAudioBus {
                bus_id: Some("b1".into()),
                name: "B1".into(),
                gain_db: None,
                pan: None,
                channel_layout: None,
                output_bus_id: Some("missing_bus".into()),
            },
            false,
        ),
        "BUS_NOT_FOUND",
    );
    bus.execute(
        &Command::CreateAudioBus {
            bus_id: Some("b1".into()),
            name: "B1".into(),
            gain_db: None,
            pan: None,
            channel_layout: None,
            output_bus_id: None,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::CreateAudioBus {
                bus_id: Some("b1".into()),
                name: "B1 dup".into(),
                gain_db: None,
                pan: None,
                channel_layout: None,
                output_bus_id: None,
            },
            false,
        ),
        "DUPLICATE_BUS_ID",
    );
}

// 78. route_track_to_bus
#[test]
fn err_route_track_to_bus_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::RouteTrackToBus {
                track_id: "missing".into(),
                bus_id: None,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::RouteTrackToBus {
                track_id: "track_a1".into(),
                bus_id: Some("missing_bus".into()),
            },
            false,
        ),
        "BUS_NOT_FOUND",
    );
    bus.timeline.tracks[1].locked = true;
    assert_err(
        bus.execute(
            &Command::RouteTrackToBus {
                track_id: "track_a1".into(),
                bus_id: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 79. add_audio_dsp
#[test]
fn err_add_audio_dsp_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddAudioDsp {
                target_kind: AudioDspTargetKind::Master,
                target_id: None,
                effect_id: None,
                kind: AudioDspKind::Compressor,
                params: std::collections::BTreeMap::new(),
                eq_bands: Vec::new(),
                mix: Some(1.5),
                enabled: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::AddAudioDsp {
                target_kind: AudioDspTargetKind::Bus,
                target_id: Some("missing_bus".into()),
                effect_id: None,
                kind: AudioDspKind::Limiter,
                params: std::collections::BTreeMap::new(),
                eq_bands: Vec::new(),
                mix: Some(1.0),
                enabled: None,
            },
            false,
        ),
        "BUS_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::AddAudioDsp {
                target_kind: AudioDspTargetKind::Clip,
                target_id: Some("missing_clip".into()),
                effect_id: None,
                kind: AudioDspKind::Reverb,
                params: std::collections::BTreeMap::new(),
                eq_bands: Vec::new(),
                mix: Some(1.0),
                enabled: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    bus.execute(
        &Command::AddAudioDsp {
            target_kind: AudioDspTargetKind::Master,
            target_id: None,
            effect_id: Some("m_lim".into()),
            kind: AudioDspKind::Limiter,
            params: std::collections::BTreeMap::new(),
            eq_bands: Vec::new(),
            mix: Some(1.0),
            enabled: None,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::AddAudioDsp {
                target_kind: AudioDspTargetKind::Master,
                target_id: None,
                effect_id: Some("m_lim".into()),
                kind: AudioDspKind::Limiter,
                params: std::collections::BTreeMap::new(),
                eq_bands: Vec::new(),
                mix: Some(1.0),
                enabled: None,
            },
            false,
        ),
        "DUPLICATE_EFFECT_ID",
    );
}

// 80. update_audio_dsp & 81. remove_audio_dsp
#[test]
fn err_update_and_remove_audio_dsp_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::UpdateAudioDsp {
                target_kind: AudioDspTargetKind::Master,
                target_id: None,
                effect_id: "missing".into(),
                params: None,
                eq_bands: None,
                mix: None,
                enabled: None,
            },
            false,
        ),
        "EFFECT_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::UpdateAudioDsp {
                target_kind: AudioDspTargetKind::Master,
                target_id: None,
                effect_id: "missing".into(),
                params: None,
                eq_bands: None,
                mix: Some(-0.5),
                enabled: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::RemoveAudioDsp {
                target_kind: AudioDspTargetKind::Master,
                target_id: None,
                effect_id: "missing".into(),
            },
            false,
        ),
        "EFFECT_NOT_FOUND",
    );
}

// 82. add_sidechain_link & 83. remove_sidechain_link
#[test]
fn err_sidechain_link_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::AddSidechainLink {
                link_id: None,
                trigger_track_id: "track_a1".into(),
                target_track_id: "track_a1".into(),
                threshold_db: -20.0,
                ratio: 4.0,
                attack_ms: 10.0,
                release_ms: 150.0,
            },
            false,
        ),
        "INVALID_SIDECHAIN",
    );
    assert_err(
        bus.execute(
            &Command::AddSidechainLink {
                link_id: None,
                trigger_track_id: "missing".into(),
                target_track_id: "track_a1".into(),
                threshold_db: -20.0,
                ratio: 4.0,
                attack_ms: 10.0,
                release_ms: 150.0,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::AddSidechainLink {
                link_id: None,
                trigger_track_id: "track_v1".into(),
                target_track_id: "track_a1".into(),
                threshold_db: 5.0,
                ratio: 4.0,
                attack_ms: 10.0,
                release_ms: 150.0,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    bus.execute(
        &Command::AddSidechainLink {
            link_id: Some("sc1".into()),
            trigger_track_id: "track_v1".into(),
            target_track_id: "track_a1".into(),
            threshold_db: -20.0,
            ratio: 4.0,
            attack_ms: 10.0,
            release_ms: 150.0,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::AddSidechainLink {
                link_id: Some("sc1".into()),
                trigger_track_id: "track_v1".into(),
                target_track_id: "track_a1".into(),
                threshold_db: -20.0,
                ratio: 4.0,
                attack_ms: 10.0,
                release_ms: 150.0,
            },
            false,
        ),
        "DUPLICATE_SIDECHAIN_ID",
    );
    assert_err(
        bus.execute(
            &Command::RemoveSidechainLink {
                link_id: "missing".into(),
            },
            false,
        ),
        "SIDECHAIN_NOT_FOUND",
    );
}

// 84. set_audio_crossfade
#[test]
fn err_set_audio_crossfade_all_codes() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_a1", 0, 20);
    assert_err(
        bus.execute(
            &Command::SetAudioCrossfade {
                clip_id: "clip_1".into(),
                edge: "middle".into(),
                curve: AudioCrossfadeCurve::ConstantPower,
                duration_frames: 5,
                alignment: None,
            },
            false,
        ),
        "INVALID_EDGE",
    );
    assert_err(
        bus.execute(
            &Command::SetAudioCrossfade {
                clip_id: "missing".into(),
                edge: "in".into(),
                curve: AudioCrossfadeCurve::ConstantPower,
                duration_frames: 5,
                alignment: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::SetAudioCrossfade {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                curve: AudioCrossfadeCurve::ConstantPower,
                duration_frames: 30,
                alignment: None,
            },
            false,
        ),
        "INVALID_DURATION",
    );
    bus.timeline.tracks[1].locked = true;
    assert_err(
        bus.execute(
            &Command::SetAudioCrossfade {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                curve: AudioCrossfadeCurve::ConstantPower,
                duration_frames: 5,
                alignment: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 85. record_voiceover
#[test]
fn err_record_voiceover_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::RecordVoiceover {
                track_id: "missing".into(),
                asset_id: None,
                path: "/tmp/vo.wav".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::RecordVoiceover {
                track_id: "track_a1".into(),
                asset_id: None,
                path: "".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::RecordVoiceover {
                track_id: "track_a1".into(),
                asset_id: None,
                path: "/tmp/vo.wav".into(),
                name: None,
                start_frame: 0,
                duration_frames: 0,
            },
            false,
        ),
        "INVALID_DURATION",
    );
    add_clip(&mut bus, "track_a1", 0, 30);
    assert_err(
        bus.execute(
            &Command::RecordVoiceover {
                track_id: "track_a1".into(),
                asset_id: None,
                path: "/tmp/vo.wav".into(),
                name: None,
                start_frame: 10,
                duration_frames: 30,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    assert_err(
        bus.execute(
            &Command::RecordVoiceover {
                track_id: "track_a1".into(),
                asset_id: Some("a1".into()),
                path: "/tmp/vo.wav".into(),
                name: None,
                start_frame: 50,
                duration_frames: 30,
            },
            false,
        ),
        "DUPLICATE_ASSET_ID",
    );
}

// 86. export_audio
#[test]
fn err_export_audio_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::ExportAudio {
                output_path: " ".into(),
                format: AudioExportFormat::Wav16,
                sample_rate: Some(48_000),
                channel_layout: None,
                bitrate_kbps: None,
                target_lufs: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::ExportAudio {
                output_path: "/tmp/a.wav".into(),
                format: AudioExportFormat::Wav16,
                sample_rate: Some(12_345),
                channel_layout: None,
                bitrate_kbps: None,
                target_lufs: None,
            },
            false,
        ),
        "INVALID_SAMPLE_RATE",
    );
    assert_err(
        bus.execute(
            &Command::ExportAudio {
                output_path: "/tmp/a.aac".into(),
                format: AudioExportFormat::Aac,
                sample_rate: Some(48_000),
                channel_layout: None,
                bitrate_kbps: Some(1000),
                target_lufs: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::ExportAudio {
                output_path: "/tmp/a.wav".into(),
                format: AudioExportFormat::Wav16,
                sample_rate: Some(48_000),
                channel_layout: None,
                bitrate_kbps: None,
                target_lufs: Some(0.0),
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

// 87. add_composition_clip
#[test]
fn err_add_composition_clip_all_codes() {
    let mut bus = bus_with_assets();
    let valid_comp = CompositionClipData {
        entry_path: "entry.tsx".into(),
        source_files: [(
            "entry.tsx".to_string(),
            "export default () => <div />;".to_string(),
        )]
        .into_iter()
        .collect(),
        composition_id: None,
        props: serde_json::json!({}),
        root_dir: None,
    };

    assert_err(
        bus.execute(
            &Command::AddCompositionClip {
                track_id: "track_missing".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
                composition: valid_comp.clone(),
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::AddCompositionClip {
                track_id: "track_a1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
                composition: valid_comp.clone(),
            },
            false,
        ),
        "INVALID_TRACK_KIND",
    );
    assert_err(
        bus.execute(
            &Command::AddCompositionClip {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 1,
                composition: valid_comp.clone(),
            },
            false,
        ),
        "INVALID_DURATION",
    );
    assert_err(
        bus.execute(
            &Command::AddCompositionClip {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
                composition: CompositionClipData {
                    entry_path: " ".into(),
                    ..valid_comp.clone()
                },
            },
            false,
        ),
        "INVALID_COMPOSITION",
    );
    assert_err(
        bus.execute(
            &Command::AddCompositionClip {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
                composition: CompositionClipData {
                    entry_path: "entry.tsx".into(),
                    source_files: BTreeMap::new(),
                    composition_id: None,
                    props: serde_json::json!({}),
                    root_dir: None,
                },
            },
            false,
        ),
        "INVALID_COMPOSITION",
    );
    bus.execute(
        &Command::AddCompositionClip {
            track_id: "track_v1".into(),
            name: Some("Comp 1".into()),
            start_frame: 0,
            duration_frames: 30,
            composition: valid_comp.clone(),
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::AddCompositionClip {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 10,
                duration_frames: 30,
                composition: valid_comp.clone(),
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::AddCompositionClip {
                track_id: "track_v1".into(),
                name: None,
                start_frame: 60,
                duration_frames: 30,
                composition: valid_comp,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 88. update_composition_props
#[test]
fn err_update_composition_props_all_codes() {
    let mut bus = bus_with_assets();
    bus.execute(
        &Command::AddClip {
            track_id: "track_v1".into(),
            asset_id: "a1".into(),
            name: None,
            start_frame: 0,
            duration_frames: 30,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::UpdateCompositionProps {
                clip_id: "clip_missing".into(),
                props: serde_json::json!({ "title": "x" }),
                composition_id: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::UpdateCompositionProps {
                clip_id: "clip_1".into(),
                props: serde_json::json!({ "title": "x" }),
                composition_id: None,
            },
            false,
        ),
        "INVALID_CLIP_KIND",
    );
    bus.execute(
        &Command::AddCompositionClip {
            track_id: "track_v1".into(),
            name: Some("Comp".into()),
            start_frame: 40,
            duration_frames: 30,
            composition: CompositionClipData {
                entry_path: "entry.tsx".into(),
                source_files: [(
                    "entry.tsx".to_string(),
                    "export default () => <div />;".to_string(),
                )]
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
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::UpdateCompositionProps {
                clip_id: "clip_2".into(),
                props: serde_json::json!({ "title": "locked" }),
                composition_id: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 89. create_composition
#[test]
fn err_create_composition_all_codes() {
    let mut bus = bus_with_assets();
    let files: BTreeMap<String, String> = [(
        "entry.tsx".to_string(),
        "export default () => <div />;".to_string(),
    )]
    .into_iter()
    .collect();
    assert_err(
        bus.execute(
            &Command::CreateComposition {
                id: " ".into(),
                entry_path: "entry.tsx".into(),
                source_files: files.clone(),
                composition_id: None,
                props: serde_json::json!({}),
                root_dir: None,
            },
            false,
        ),
        "INVALID_COMPOSITION",
    );
    assert_err(
        bus.execute(
            &Command::CreateComposition {
                id: "hero".into(),
                entry_path: " ".into(),
                source_files: files.clone(),
                composition_id: None,
                props: serde_json::json!({}),
                root_dir: None,
            },
            false,
        ),
        "INVALID_COMPOSITION",
    );
    assert_err(
        bus.execute(
            &Command::CreateComposition {
                id: "hero".into(),
                entry_path: "entry.tsx".into(),
                source_files: BTreeMap::new(),
                composition_id: None,
                props: serde_json::json!({}),
                root_dir: None,
            },
            false,
        ),
        "INVALID_COMPOSITION",
    );
    bus.execute(
        &Command::CreateComposition {
            id: "hero".into(),
            entry_path: "entry.tsx".into(),
            source_files: files.clone(),
            composition_id: None,
            props: serde_json::json!({}),
            root_dir: None,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::CreateComposition {
                id: "hero".into(),
                entry_path: "entry.tsx".into(),
                source_files: files,
                composition_id: None,
                props: serde_json::json!({}),
                root_dir: None,
            },
            false,
        ),
        "DUPLICATE_COMPOSITION",
    );
}

// 90. write_file
#[test]
fn err_write_file_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::WriteFile {
                composition_id: "missing".into(),
                path: "entry.tsx".into(),
                content: "export default () => <div />;".into(),
            },
            false,
        ),
        "COMPOSITION_NOT_FOUND",
    );
    bus.execute(
        &Command::CreateComposition {
            id: "hero".into(),
            entry_path: "entry.tsx".into(),
            source_files: [(
                "entry.tsx".to_string(),
                "export default () => <div />;".to_string(),
            )]
            .into_iter()
            .collect(),
            composition_id: None,
            props: serde_json::json!({}),
            root_dir: None,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::WriteFile {
                composition_id: "hero".into(),
                path: "../escape.tsx".into(),
                content: "x".into(),
            },
            false,
        ),
        "INVALID_PATH",
    );
    assert_err(
        bus.execute(
            &Command::WriteFile {
                composition_id: "hero".into(),
                path: "/abs.tsx".into(),
                content: "x".into(),
            },
            false,
        ),
        "INVALID_PATH",
    );
}

// 91. set_composition_props
#[test]
fn err_set_composition_props_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetCompositionProps {
                composition_id: "missing".into(),
                props: serde_json::json!({ "title": "A" }),
                export_id: None,
            },
            false,
        ),
        "COMPOSITION_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::SetCompositionProps {
                composition_id: "missing".into(),
                props: serde_json::json!(42),
                export_id: None,
            },
            false,
        ),
        "INVALID_PROPS",
    );
}

// 92. embed_composition_on_timeline
#[test]
fn err_embed_composition_on_timeline_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::EmbedCompositionOnTimeline {
                composition_id: "missing".into(),
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
                props_override: None,
            },
            false,
        ),
        "COMPOSITION_NOT_FOUND",
    );
    bus.execute(
        &Command::CreateComposition {
            id: "hero".into(),
            entry_path: "entry.tsx".into(),
            source_files: [(
                "entry.tsx".to_string(),
                "export default () => <div />;".to_string(),
            )]
            .into_iter()
            .collect(),
            composition_id: None,
            props: serde_json::json!({}),
            root_dir: None,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::EmbedCompositionOnTimeline {
                composition_id: "hero".into(),
                track_id: "missing_track".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
                props_override: None,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::EmbedCompositionOnTimeline {
                composition_id: "hero".into(),
                track_id: "track_a1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
                props_override: None,
            },
            false,
        ),
        "INVALID_TRACK_KIND",
    );
    assert_err(
        bus.execute(
            &Command::EmbedCompositionOnTimeline {
                composition_id: "hero".into(),
                track_id: "track_v1".into(),
                name: None,
                start_frame: 0,
                duration_frames: 1,
                props_override: None,
            },
            false,
        ),
        "INVALID_DURATION",
    );
    bus.execute(
        &Command::EmbedCompositionOnTimeline {
            composition_id: "hero".into(),
            track_id: "track_v1".into(),
            name: None,
            start_frame: 0,
            duration_frames: 30,
            props_override: None,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::EmbedCompositionOnTimeline {
                composition_id: "hero".into(),
                track_id: "track_v1".into(),
                name: None,
                start_frame: 10,
                duration_frames: 30,
                props_override: None,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::EmbedCompositionOnTimeline {
                composition_id: "hero".into(),
                track_id: "track_v1".into(),
                name: None,
                start_frame: 60,
                duration_frames: 30,
                props_override: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 93. move_clip
#[test]
fn err_move_clip_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::MoveClip {
                clip_id: "missing".into(),
                target_track_id: None,
                start_frame: 10,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    add_clip(&mut bus, "track_v1", 50, 30);
    assert_err(
        bus.execute(
            &Command::MoveClip {
                clip_id: "clip_1".into(),
                target_track_id: Some("no_track".into()),
                start_frame: 0,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::MoveClip {
                clip_id: "clip_1".into(),
                target_track_id: None,
                start_frame: 40,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::MoveClip {
                clip_id: "clip_1".into(),
                target_track_id: None,
                start_frame: 100,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 94. set_track_height
#[test]
fn err_set_track_height_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetTrackHeight {
                track_id: "no_track".into(),
                height_px: 64,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::SetTrackHeight {
                track_id: "track_v1".into(),
                height_px: 12,
            },
            false,
        ),
        "INVALID_TRACK_HEIGHT",
    );
}

// 95. set_asset_metadata
#[test]
fn err_set_asset_metadata_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetAssetMetadata {
                asset_id: "missing".into(),
                bin: Some("B-Roll".into()),
                tags: None,
                proxy_status: None,
            },
            false,
        ),
        "ASSET_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::SetAssetMetadata {
                asset_id: "a1".into(),
                bin: None,
                tags: Some(vec![" ".into()]),
                proxy_status: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

// 96. create_multicam_clip
#[test]
fn err_create_multicam_clip_all_codes() {
    let mut bus = bus_with_assets();
    bus.execute(
        &Command::RegisterAsset {
            id: "a2".into(),
            path: "/tmp/a2.mp4".into(),
            duration_frames: 200,
            width: 1920,
            height: 1080,
            fps: 30,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::CreateMulticamClip {
                track_id: "missing".into(),
                name: "MC".into(),
                angle_asset_ids: vec!["a1".into(), "a2".into()],
                active_angle: 0,
                start_frame: 0,
                duration_frames: 40,
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::CreateMulticamClip {
                track_id: "track_v1".into(),
                name: " ".into(),
                angle_asset_ids: vec!["a1".into(), "a2".into()],
                active_angle: 0,
                start_frame: 0,
                duration_frames: 40,
            },
            false,
        ),
        "INVALID_NAME",
    );
    assert_err(
        bus.execute(
            &Command::CreateMulticamClip {
                track_id: "track_v1".into(),
                name: "MC".into(),
                angle_asset_ids: vec!["a1".into()],
                active_angle: 0,
                start_frame: 0,
                duration_frames: 40,
            },
            false,
        ),
        "INVALID_MULTICAM",
    );
    assert_err(
        bus.execute(
            &Command::CreateMulticamClip {
                track_id: "track_v1".into(),
                name: "MC".into(),
                angle_asset_ids: vec!["a1".into(), "missing_asset".into()],
                active_angle: 0,
                start_frame: 0,
                duration_frames: 40,
            },
            false,
        ),
        "ASSET_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::CreateMulticamClip {
                track_id: "track_v1".into(),
                name: "MC".into(),
                angle_asset_ids: vec!["a1".into(), "a2".into()],
                active_angle: 5,
                start_frame: 0,
                duration_frames: 40,
            },
            false,
        ),
        "INVALID_ANGLE",
    );
    assert_err(
        bus.execute(
            &Command::CreateMulticamClip {
                track_id: "track_v1".into(),
                name: "MC".into(),
                angle_asset_ids: vec!["a1".into(), "a2".into()],
                active_angle: 0,
                start_frame: 0,
                duration_frames: 1,
            },
            false,
        ),
        "INVALID_DURATION",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::CreateMulticamClip {
                track_id: "track_v1".into(),
                name: "MC".into(),
                angle_asset_ids: vec!["a1".into(), "a2".into()],
                active_angle: 0,
                start_frame: 10,
                duration_frames: 40,
            },
            false,
        ),
        "CLIP_OVERLAP",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::CreateMulticamClip {
                track_id: "track_v1".into(),
                name: "MC".into(),
                angle_asset_ids: vec!["a1".into(), "a2".into()],
                active_angle: 0,
                start_frame: 60,
                duration_frames: 40,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 97. switch_multicam_angle
#[test]
fn err_switch_multicam_angle_all_codes() {
    let mut bus = bus_with_assets();
    bus.execute(
        &Command::RegisterAsset {
            id: "a2".into(),
            path: "/tmp/a2.mp4".into(),
            duration_frames: 200,
            width: 1920,
            height: 1080,
            fps: 30,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::SwitchMulticamAngle {
                clip_id: "missing".into(),
                angle_index: 0,
                at_frame: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 30);
    assert_err(
        bus.execute(
            &Command::SwitchMulticamAngle {
                clip_id: "clip_1".into(),
                angle_index: 0,
                at_frame: None,
            },
            false,
        ),
        "NOT_MULTICAM_CLIP",
    );
    bus.execute(
        &Command::CreateMulticamClip {
            track_id: "track_v1".into(),
            name: "MC".into(),
            angle_asset_ids: vec!["a1".into(), "a2".into()],
            active_angle: 0,
            start_frame: 40,
            duration_frames: 40,
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::SwitchMulticamAngle {
                clip_id: "clip_2".into(),
                angle_index: 4,
                at_frame: None,
            },
            false,
        ),
        "INVALID_ANGLE",
    );
    assert_err(
        bus.execute(
            &Command::SwitchMulticamAngle {
                clip_id: "clip_2".into(),
                angle_index: 1,
                at_frame: Some(40),
            },
            false,
        ),
        "SPLIT_OUT_OF_BOUNDS",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::SwitchMulticamAngle {
                clip_id: "clip_2".into(),
                angle_index: 1,
                at_frame: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
}

// 98. set_caption_cues
#[test]
fn err_set_caption_cues_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetCaptionCues {
                track_id: Some("missing_track".into()),
                cues: vec![],
            },
            false,
        ),
        "TRACK_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::SetCaptionCues {
                track_id: None,
                cues: vec![CaptionCue {
                    id: "c1".into(),
                    start_frame: 30,
                    end_frame: 30,
                    text: "Invalid".into(),
                    speaker: None,
                }],
            },
            false,
        ),
        "INVALID_CAPTION",
    );
}

// 99. set_clip_transcript
#[test]
fn err_set_clip_transcript_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetClipTranscript {
                clip_id: "missing".into(),
                language: "en".into(),
                words: vec![],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 60);
    assert_err(
        bus.execute(
            &Command::SetClipTranscript {
                clip_id: "clip_1".into(),
                language: "  ".into(),
                words: vec![],
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::SetClipTranscript {
                clip_id: "clip_1".into(),
                language: "en".into(),
                words: vec![TranscriptWord {
                    id: "w1".into(),
                    text: "bad".into(),
                    start_frame: 10,
                    end_frame: 10,
                    confidence: 0.9,
                    speaker: None,
                    is_filler: false,
                }],
            },
            false,
        ),
        "INVALID_TRANSCRIPT",
    );
    assert_err(
        bus.execute(
            &Command::SetClipTranscript {
                clip_id: "clip_1".into(),
                language: "en".into(),
                words: vec![
                    TranscriptWord {
                        id: "dup".into(),
                        text: "one".into(),
                        start_frame: 0,
                        end_frame: 5,
                        confidence: 0.9,
                        speaker: None,
                        is_filler: false,
                    },
                    TranscriptWord {
                        id: "dup".into(),
                        text: "two".into(),
                        start_frame: 5,
                        end_frame: 10,
                        confidence: 0.9,
                        speaker: None,
                        is_filler: false,
                    },
                ],
            },
            false,
        ),
        "INVALID_TRANSCRIPT",
    );
}

// 100. delete_transcript_words
#[test]
fn err_delete_transcript_words_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::DeleteTranscriptWords {
                clip_id: "missing".into(),
                word_ids: vec!["w1".into()],
                ripple: true,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 60);
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::DeleteTranscriptWords {
                clip_id: "clip_1".into(),
                word_ids: vec!["w1".into()],
                ripple: true,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;
    assert_err(
        bus.execute(
            &Command::DeleteTranscriptWords {
                clip_id: "clip_1".into(),
                word_ids: vec![],
                ripple: true,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::DeleteTranscriptWords {
                clip_id: "clip_1".into(),
                word_ids: vec!["w1".into()],
                ripple: true,
            },
            false,
        ),
        "TRANSCRIPT_NOT_FOUND",
    );
    bus.execute(
        &Command::SetClipTranscript {
            clip_id: "clip_1".into(),
            language: "en".into(),
            words: vec![TranscriptWord {
                id: "w1".into(),
                text: "hi".into(),
                start_frame: 0,
                end_frame: 10,
                confidence: 0.95,
                speaker: None,
                is_filler: false,
            }],
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::DeleteTranscriptWords {
                clip_id: "clip_1".into(),
                word_ids: vec!["w_missing".into()],
                ripple: true,
            },
            false,
        ),
        "WORD_NOT_FOUND",
    );
}

// 101. set_asset_proxy
#[test]
fn err_set_asset_proxy_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::SetAssetProxy {
                asset_id: "missing".into(),
                proxy_path: "/tmp/p.mp4".into(),
                use_proxy: true,
                width: 1280,
                height: 720,
                profile: "quarter_720p".into(),
            },
            false,
        ),
        "ASSET_NOT_FOUND",
    );
    assert_err(
        bus.execute(
            &Command::SetAssetProxy {
                asset_id: "a1".into(),
                proxy_path: "  ".into(),
                use_proxy: true,
                width: 1280,
                height: 720,
                profile: "quarter_720p".into(),
            },
            false,
        ),
        "INVALID_PATH",
    );
    assert_err(
        bus.execute(
            &Command::SetAssetProxy {
                asset_id: "a1".into(),
                proxy_path: "/tmp/p.mp4".into(),
                use_proxy: true,
                width: 0,
                height: 720,
                profile: "quarter_720p".into(),
            },
            false,
        ),
        "INVALID_DIMENSIONS",
    );
    assert_err(
        bus.execute(
            &Command::SetAssetProxy {
                asset_id: "a1".into(),
                proxy_path: "/tmp/p.mp4".into(),
                use_proxy: true,
                width: 1280,
                height: 720,
                profile: "".into(),
            },
            false,
        ),
        "INVALID_PARAM",
    );
}

// 102. relink_asset
#[test]
fn err_relink_asset_all_codes() {
    let mut bus = bus_with_assets();
    assert_err(
        bus.execute(
            &Command::RelinkAsset {
                asset_id: "a1".into(),
                new_path: " ".into(),
            },
            false,
        ),
        "INVALID_PATH",
    );
    assert_err(
        bus.execute(
            &Command::RelinkAsset {
                asset_id: "missing".into(),
                new_path: "/tmp/new.mp4".into(),
            },
            false,
        ),
        "ASSET_NOT_FOUND",
    );
}

// 103. set_motion_track
#[test]
fn err_set_motion_track_all_codes() {
    let mut bus = bus_with_assets();
    let sample = TrackSample {
        frame: 0,
        x: 0.5,
        y: 0.5,
        scale: 1.0,
        rotation_deg: 0.0,
        confidence: 1.0,
    };
    assert_err(
        bus.execute(
            &Command::SetMotionTrack {
                id: "mt1".into(),
                clip_id: "missing".into(),
                label: "Obj".into(),
                samples: vec![sample],
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    add_clip(&mut bus, "track_v1", 0, 60);
    assert_err(
        bus.execute(
            &Command::SetMotionTrack {
                id: " ".into(),
                clip_id: "clip_1".into(),
                label: "Obj".into(),
                samples: vec![sample],
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::SetMotionTrack {
                id: "mt1".into(),
                clip_id: "clip_1".into(),
                label: "Obj".into(),
                samples: vec![],
            },
            false,
        ),
        "INVALID_TRACK_SAMPLES",
    );
    assert_err(
        bus.execute(
            &Command::SetMotionTrack {
                id: "mt1".into(),
                clip_id: "clip_1".into(),
                label: "Obj".into(),
                samples: vec![TrackSample {
                    frame: 0,
                    x: f64::NAN,
                    y: 0.5,
                    scale: 1.0,
                    rotation_deg: 0.0,
                    confidence: 1.0,
                }],
            },
            false,
        ),
        "INVALID_TRACK_SAMPLES",
    );
}

// 104. apply_track_to_clip
#[test]
fn err_apply_track_to_clip_all_codes() {
    let mut bus = bus_with_assets();
    add_clip(&mut bus, "track_v1", 0, 60);
    assert_err(
        bus.execute(
            &Command::ApplyTrackToClip {
                track_id: "missing_mt".into(),
                target_clip_id: "clip_1".into(),
                apply_position: true,
                apply_scale: false,
                apply_rotation: false,
                target_mask_id: None,
            },
            false,
        ),
        "MOTION_TRACK_NOT_FOUND",
    );
    bus.execute(
        &Command::SetMotionTrack {
            id: "mt1".into(),
            clip_id: "clip_1".into(),
            label: "Obj".into(),
            samples: vec![TrackSample {
                frame: 0,
                x: 0.5,
                y: 0.5,
                scale: 1.0,
                rotation_deg: 0.0,
                confidence: 1.0,
            }],
        },
        false,
    )
    .unwrap();
    assert_err(
        bus.execute(
            &Command::ApplyTrackToClip {
                track_id: "mt1".into(),
                target_clip_id: "missing_clip".into(),
                apply_position: true,
                apply_scale: false,
                apply_rotation: false,
                target_mask_id: None,
            },
            false,
        ),
        "CLIP_NOT_FOUND",
    );
    bus.timeline.tracks[0].locked = true;
    assert_err(
        bus.execute(
            &Command::ApplyTrackToClip {
                track_id: "mt1".into(),
                target_clip_id: "clip_1".into(),
                apply_position: true,
                apply_scale: false,
                apply_rotation: false,
                target_mask_id: None,
            },
            false,
        ),
        "TRACK_LOCKED",
    );
    bus.timeline.tracks[0].locked = false;
    assert_err(
        bus.execute(
            &Command::ApplyTrackToClip {
                track_id: "mt1".into(),
                target_clip_id: "clip_1".into(),
                apply_position: false,
                apply_scale: false,
                apply_rotation: false,
                target_mask_id: None,
            },
            false,
        ),
        "INVALID_PARAM",
    );
    assert_err(
        bus.execute(
            &Command::ApplyTrackToClip {
                track_id: "mt1".into(),
                target_clip_id: "clip_1".into(),
                apply_position: true,
                apply_scale: false,
                apply_rotation: false,
                target_mask_id: Some("missing_mask".into()),
            },
            false,
        ),
        "MASK_NOT_FOUND",
    );
}
