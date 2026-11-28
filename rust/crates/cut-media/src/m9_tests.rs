use crate::media_mgmt::{
    collect_project_media, generate_proxy_for_asset, relink_missing_media, scan_missing_assets,
    ProxyProfile, RelinkMatchKind,
};
use crate::subtitles::{
    build_soft_subtitle_mux_args, caption_cues_to_subtitles, cues_to_caption_cues, parse_subtitles,
    serialize_subtitles, SubtitleCue, SubtitleFormat,
};
use cut_core::{Command, CommandBus, ProxyStatus, Timeline};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

#[test]
fn m9_proxy_generation_relink_and_project_collect_roundtrip() {
    let dir = tempdir().unwrap();
    let media_dir = dir.path().join("originals");
    let alt_dir = dir.path().join("recovered");
    let proxy_dir = dir.path().join("proxies");
    let collect_dir = dir.path().join("consolidated");
    fs::create_dir_all(&media_dir).unwrap();
    fs::create_dir_all(&alt_dir).unwrap();

    let clip_a = media_dir.join("hero_shot.mp4");
    let clip_b_missing = media_dir.join("broll_shot.mp4");
    let clip_b_found = alt_dir.join("broll_shot.mp4");
    fs::write(&clip_a, b"deterministic-hero-payload-v1").unwrap();
    fs::write(&clip_b_found, b"deterministic-broll-payload-v1").unwrap();

    let mut bus = CommandBus::new(Timeline::new("m9_media_mgmt", 30, 3840, 2160));
    bus.execute(
        &Command::RegisterAsset {
            id: "a_hero".into(),
            path: clip_a.display().to_string(),
            duration_frames: 180,
            width: 3840,
            height: 2160,
            fps: 30,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::RegisterAsset {
            id: "a_broll".into(),
            path: clip_b_missing.display().to_string(),
            duration_frames: 120,
            width: 1920,
            height: 1080,
            fps: 30,
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::AddClip {
            track_id: "track_v1".into(),
            asset_id: "a_hero".into(),
            name: Some("Hero".into()),
            start_frame: 0,
            duration_frames: 90,
        },
        false,
    )
    .unwrap();

    // 1. Generate proxy for 4K hero asset and apply emitted SetAssetProxy command
    let report = generate_proxy_for_asset(
        &bus.timeline.assets[0],
        &proxy_dir,
        ProxyProfile::Quarter720p,
    )
    .unwrap();
    assert_eq!((report.width, report.height), (1280, 720));
    assert!(Path::new(&report.proxy_path).exists());
    assert!(report.bytes_written > 0);
    assert_eq!(report.sha256.len(), 64);
    bus.execute(&report.command, false).unwrap();
    assert_eq!(
        bus.timeline.effective_asset_path("a_hero"),
        Some(report.proxy_path.as_str())
    );
    assert_eq!(
        bus.timeline.asset_metadata_for("a_hero").proxy_status,
        ProxyStatus::Ready
    );

    // 2. Scan missing media & auto-relink from alternate search directory
    let missing = scan_missing_assets(&bus.timeline);
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].asset_id, "a_broll");

    let (matches, relink_cmds) = relink_missing_media(&bus.timeline, &[alt_dir]).unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].match_kind, RelinkMatchKind::ExactFilename);
    bus.execute_batch(&relink_cmds, false).unwrap();
    assert!(scan_missing_assets(&bus.timeline).is_empty());

    // 3. Collect/consolidate project media into portable directory with SHA-256 manifest
    let collected = collect_project_media(&bus.timeline, &collect_dir, true).unwrap();
    assert_eq!(collected.assets_copied, 2);
    assert!(collected.missing_assets.is_empty());
    assert!(Path::new(&collected.project_json_path).exists());
    assert!(Path::new(&collected.manifest_json_path).exists());
    let portable: Timeline =
        serde_json::from_str(&fs::read_to_string(&collected.project_json_path).unwrap()).unwrap();
    assert!(portable.assets.iter().all(|a| a.path.starts_with("media/")));
}

#[test]
fn m9_subtitles_srt_vtt_ass_ssa_lrc_roundtrip_and_soft_mux_args() {
    let original = vec![
        SubtitleCue {
            index: 1,
            start_ms: 1_250,
            end_ms: 3_500,
            text: "Hello CUT".to_string(),
            speaker: Some("Host".to_string()),
            style: Some("Default".to_string()),
        },
        SubtitleCue {
            index: 2,
            start_ms: 4_000,
            end_ms: 7_200,
            text: "Line one\nLine two".to_string(),
            speaker: None,
            style: None,
        },
    ];

    for fmt in [
        SubtitleFormat::Srt,
        SubtitleFormat::Vtt,
        SubtitleFormat::Ass,
        SubtitleFormat::Ssa,
    ] {
        let encoded = serialize_subtitles(&original, fmt);
        let decoded = parse_subtitles(&encoded, fmt).unwrap();
        assert_eq!(decoded.len(), 2, "roundtrip count mismatch for {fmt:?}");
        assert_eq!(decoded[0].text, "Hello CUT");
        assert_eq!(decoded[1].text, "Line one\nLine two");
        assert!(decoded[0].start_ms.abs_diff(original[0].start_ms) <= 10);
        assert!(decoded[0].end_ms.abs_diff(original[0].end_ms) <= 10);
    }

    // LRC roundtrip (single-line lyric timestamps)
    let lrc_text = serialize_subtitles(&original, SubtitleFormat::Lrc);
    let lrc_parsed = parse_subtitles(&lrc_text, SubtitleFormat::Lrc).unwrap();
    assert_eq!(lrc_parsed.len(), 2);
    assert_eq!(lrc_parsed[0].text, "Hello CUT");
    assert_eq!(lrc_parsed[0].end_ms, lrc_parsed[1].start_ms);

    // CaptionCue <-> SubtitleCue frame conversion
    let caption_cues = cues_to_caption_cues(&original, 30);
    assert_eq!(caption_cues.len(), 2);
    assert_eq!(caption_cues[0].start_frame, 38);
    let back = caption_cues_to_subtitles(&caption_cues, 30);
    assert_eq!(back.len(), 2);

    // Soft-subtitle mux arguments for MP4 and MKV
    let mp4_args = build_soft_subtitle_mux_args(
        Path::new("in.mp4"),
        Path::new("subs.srt"),
        Path::new("out.mp4"),
        "eng",
    )
    .unwrap();
    assert!(mp4_args.contains(&"mov_text".to_string()));
    let mkv_args = build_soft_subtitle_mux_args(
        Path::new("in.mkv"),
        Path::new("subs.ass"),
        Path::new("out.mkv"),
        "eng",
    )
    .unwrap();
    assert!(mkv_args.contains(&"ass".to_string()));
}
