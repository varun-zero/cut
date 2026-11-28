use crate::batch::{
    merge_template_props, parse_csv_rows, parse_json_rows, run_batch_render_queue, BatchRenderSpec,
};
use crate::cache::{compute_chunk_cache_key, compute_frame_cache_key, sha256_hex, RenderCache};
use crate::formats::{
    chapters_from_timeline_markers, encode_apng_animation, encode_exr_rgba, encode_gif_animation,
    encode_png_rgba, encode_tiff_rgba, format_ffmetadata_chapters, parse_bitrate_bps,
    scale_rgba_bilinear, ExportPreset, FrameRangeSpec, HdrMetadataSpec, HwAccelMode,
    StillImageFormat, VideoExportCodec,
};
use crate::interchange::{
    export_edl, export_fcpxml, export_otio, frames_to_smpte, import_edl, import_fcpxml,
    import_otio, smpte_to_frames,
};
use crate::probe::{build_import_normalization_filters, parse_ffprobe_json, probe_media_detailed};
use crate::streaming::{
    build_streaming_ffmpeg_args, encode_still_rgba, stream_encode_frames, StreamEncodeConfig,
};
use crate::MediaError;
use cut_audio::{AudioBuffer, INTERNAL_SAMPLE_RATE};
use cut_core::{AudioChannelLayout, ClipColorLabel, Command, CommandBus, Timeline, TransitionKind};
use serde_json::json;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn synthetic_rgba(width: u32, height: u32, frame: u64, tint: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let r = ((x * 5 + frame as u32 * 13 + u32::from(tint)) % 256) as u8;
            let g = ((y * 7 + frame as u32 * 7) % 256) as u8;
            let b = ((x + y + u32::from(tint)) % 256) as u8;
            out.extend_from_slice(&[r, g, b, 255]);
        }
    }
    out
}

#[test]
fn m6_sha256_matches_nist_test_vector_and_render_cache_lru_and_disk() {
    // Standard FIPS 180-4 test vector: SHA-256("abc")
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    let tmp = tempfile::tempdir().unwrap();
    let cache = RenderCache::with_disk_dir(1200, tmp.path()).unwrap();
    let k1 = compute_frame_cache_key("scene_a", 0, 16, 16, 1.0f64.to_bits());
    let k2 = compute_frame_cache_key("scene_a", 1, 16, 16, 1.0f64.to_bits());
    let k3 = compute_frame_cache_key("scene_a", 2, 16, 16, 1.0f64.to_bits());
    assert_ne!(k1, k2);
    assert_eq!(
        compute_chunk_cache_key(&[k1.clone(), k2.clone()], "h264").len(),
        64
    );

    cache.insert(k1.clone(), vec![1u8; 512]);
    cache.insert(k2.clone(), vec![2u8; 512]);
    assert_eq!(cache.get(&k1).unwrap().len(), 512);
    // Inserting k3 forces eviction of k2 (since k1 was recently used)
    cache.insert(k3.clone(), vec![3u8; 512]);
    let st = cache.stats();
    assert!(st.evictions >= 1);
    assert!(st.hits >= 1);

    // Disk hit on a fresh cache pointing to the same directory
    let cold_cache = RenderCache::with_disk_dir(4096, tmp.path()).unwrap();
    assert_eq!(cold_cache.get(&k2).unwrap(), vec![2u8; 512]);
    assert_eq!(cold_cache.stats().disk_hits, 1);
}

#[test]
fn m6_probe_parses_vfr_rotation_hdr_10bit_alpha_and_interlaced() {
    let ffprobe_sample = json!({
        "streams": [
            {
                "codec_type": "video",
                "codec_name": "prores",
                "width": 1920,
                "height": 1080,
                "avg_frame_rate": "29500/1000",
                "r_frame_rate": "60000/1000",
                "pix_fmt": "yuva444p10le",
                "bits_per_raw_sample": "10",
                "color_primaries": "bt2020",
                "color_transfer": "smpte2084",
                "color_space": "bt2020nc",
                "field_order": "tt",
                "duration": "12.5",
                "tags": { "rotate": "90" }
            },
            {
                "codec_type": "audio",
                "codec_name": "pcm_s24le",
                "sample_rate": "48000",
                "channels": 2
            }
        ],
        "format": { "duration": "12.5" }
    })
    .to_string();

    let probe = parse_ffprobe_json(&ffprobe_sample).unwrap();
    assert!(probe.is_vfr);
    assert_eq!(probe.rotation_deg, 90);
    assert_eq!(probe.display_width, 1080);
    assert_eq!(probe.display_height, 1920);
    assert_eq!(probe.bit_depth, 10);
    assert!(probe.has_alpha);
    assert!(probe.is_hdr);
    assert!(probe.is_interlaced);
    assert!(probe.has_audio);
    assert_eq!(probe.audio_sample_rate, Some(48_000));

    let filters = build_import_normalization_filters(&probe, Some(30), true);
    assert!(filters.iter().any(|f| f.starts_with("bwdif=")));
    assert!(filters.iter().any(|f| f == "transpose=1"));
    assert!(filters.iter().any(|f| f == "fps=30"));
    assert!(filters.iter().any(|f| f.contains("tonemap=hable")));
}

#[test]
fn m6_pure_rust_still_and_animation_encoders_and_presets() {
    let rgba0 = synthetic_rgba(32, 24, 0, 10);
    let rgba1 = synthetic_rgba(32, 24, 1, 20);

    let png_bytes = encode_png_rgba(32, 24, &rgba0).unwrap();
    assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");

    let tiff_bytes = encode_tiff_rgba(32, 24, &rgba0).unwrap();
    assert_eq!(&tiff_bytes[..4], &[b'I', b'I', 42, 0]);

    let exr_bytes = encode_exr_rgba(32, 24, &rgba0).unwrap();
    assert_eq!(&exr_bytes[..4], &0x0131_2f76u32.to_le_bytes());

    let gif_bytes = encode_gif_animation(32, 24, 15, &[rgba0.clone(), rgba1.clone()]).unwrap();
    assert_eq!(&gif_bytes[..6], b"GIF89a");

    let apng_bytes = encode_apng_animation(32, 24, 15, &[rgba0.clone(), rgba1]).unwrap();
    assert_eq!(&apng_bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert!(apng_bytes.windows(4).any(|w| w == b"acTL"));

    let scaled = scale_rgba_bilinear(32, 24, &rgba0, 16, 12);
    assert_eq!(scaled.len(), 16 * 12 * 4);

    // Presets, HDR metadata, frame ranges, bitrate parser, chapters
    let mut cfg = StreamEncodeConfig::new(640, 360, 30, 60, VideoExportCodec::H264);
    cfg.apply_preset(ExportPreset::ShortsReelsTikTok);
    assert_eq!(cfg.width, 1080);
    assert_eq!(cfg.height, 1920);
    assert_eq!(parse_bitrate_bps("10M").unwrap(), 10_000_000);
    assert_eq!(
        FrameRangeSpec::parse("4-10").unwrap().frames_with_stride(2),
        vec![4, 6, 8, 10]
    );

    let hdr = HdrMetadataSpec::parse("pq:bt2020:1000:400").unwrap();
    cfg.hdr_metadata = Some(hdr);
    cfg.hwaccel = HwAccelMode::None;
    let args = build_streaming_ffmpeg_args(
        &cfg,
        "libopenh264",
        Path::new("/tmp/test.mp4"),
        false,
        Some((2, Path::new("/tmp/passlog"))),
    )
    .unwrap();
    assert!(args.iter().any(|a| a == "-color_trc"));
    assert!(args.iter().any(|a| a == "smpte2084"));
    assert!(args.iter().any(|a| a == "-pass"));
    assert!(args.iter().any(|a| a == "+faststart"));
    // Strict license check: never GPL encoders
    assert!(!args.iter().any(|a| a == "libx264" || a == "libx265"));

    let mut bus = CommandBus::new(Timeline::new("chapters", 30, 1280, 720));
    bus.execute(
        &Command::AddMarker {
            start_frame: 0,
            duration_frames: 30,
            label: "Intro".into(),
            color: ClipColorLabel::Orange,
            notes: "".into(),
        },
        false,
    )
    .unwrap();
    bus.execute(
        &Command::AddMarker {
            start_frame: 30,
            duration_frames: 60,
            label: "Main Demo".into(),
            color: ClipColorLabel::Blue,
            notes: "".into(),
        },
        false,
    )
    .unwrap();
    let ch = chapters_from_timeline_markers(&bus.timeline, 90);
    assert_eq!(ch.len(), 2);
    let ffmeta = format_ffmetadata_chapters(&ch);
    assert!(ffmeta.contains(";FFMETADATA1"));
    assert!(ffmeta.contains("title=Intro"));
    assert!(ffmeta.contains("title=Main Demo"));
}

#[test]
fn m6_parallel_streaming_encode_determinism_cache_and_ffprobe() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = RenderCache::in_memory(8 * 1024 * 1024);

    // 1. Pure-Rust parallel APNG & PNG sequence determinism + cache hits
    let mut cfg = StreamEncodeConfig::new(64, 48, 24, 12, VideoExportCodec::Apng);
    cfg.concurrency = 4;
    cfg.scene_fingerprint = "det_test_v1".into();

    let apng_a = tmp.path().join("out_a.apng");
    let apng_b = tmp.path().join("out_b.apng");

    let mut progress_count = 0usize;
    let rep_a = stream_encode_frames(
        &cfg,
        &apng_a,
        None,
        Some(&cache),
        None,
        |f| Ok(synthetic_rgba(64, 48, f, 42)),
        |_| progress_count += 1,
    )
    .unwrap();
    assert_eq!(rep_a.frames_rendered, 12);
    assert_eq!(progress_count, 12);
    assert_eq!(rep_a.cache_misses, 12);

    let rep_b = stream_encode_frames(
        &cfg,
        &apng_b,
        None,
        Some(&cache),
        None,
        |f| Ok(synthetic_rgba(64, 48, f, 42)),
        |_| {},
    )
    .unwrap();
    assert_eq!(rep_a.output_sha256, rep_b.output_sha256);
    assert_eq!(rep_a.frame_hashes, rep_b.frame_hashes);
    assert_eq!(rep_b.cache_hits, 12);
    assert_eq!(rep_b.cache_misses, 0);

    // Still image export checks
    let still_exr = tmp.path().join("still.exr");
    let h = encode_still_rgba(
        StillImageFormat::Exr,
        32,
        24,
        &synthetic_rgba(32, 24, 0, 5),
        &still_exr,
    )
    .unwrap();
    assert_eq!(h.len(), 64);

    // 2. Real streaming MP4 with audio (zero temp files) + ffprobe check when ffmpeg/ffprobe exist
    let ffmpeg_ok = std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let ffprobe_ok = std::process::Command::new("ffprobe")
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if ffmpeg_ok && ffprobe_ok {
        let mp4_path = tmp.path().join("stream_av.mp4");
        let mut mp4_cfg = StreamEncodeConfig::new(160, 120, 30, 15, VideoExportCodec::H264);
        mp4_cfg.concurrency = 4;
        mp4_cfg.scene_fingerprint = "mp4_stream_av".into();
        let samples = (INTERNAL_SAMPLE_RATE / 2) as usize;
        let tone = AudioBuffer::sine(
            440.0,
            INTERNAL_SAMPLE_RATE,
            AudioChannelLayout::Stereo,
            samples,
            0.25,
        );
        let rep = stream_encode_frames(
            &mp4_cfg,
            &mp4_path,
            Some(&tone),
            None,
            None,
            |f| Ok(synthetic_rgba(160, 120, f, 99)),
            |_| {},
        )
        .unwrap();
        assert_eq!(rep.frames_rendered, 15);
        assert!(mp4_path.exists());

        let probed = probe_media_detailed(&mp4_path).unwrap();
        assert_eq!(probed.width, 160);
        assert_eq!(probed.height, 120);
        assert!(probed.has_audio);
    }
}

#[test]
fn m6_batch_csv_determinism_and_cancellation() {
    let csv = "id,title,tint,active\nrow_alpha,\"Hello, World\",10,true\nrow_beta,Second Item,80,false\nrow_gamma,Third Item,160,true\n";
    let rows = parse_csv_rows(csv).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["title"], json!("Hello, World"));
    assert_eq!(rows[0]["tint"], json!(10));
    assert_eq!(rows[0]["active"], json!(true));

    let json_rows =
        parse_json_rows(r#"{"rows":[{"id":"a","tint":5},{"id":"b","tint":9}]}"#).unwrap();
    assert_eq!(json_rows.len(), 2);
    let merged = merge_template_props(&json!({"font":"Inter","tint":0}), &json_rows[0]);
    assert_eq!(merged["font"], json!("Inter"));
    assert_eq!(merged["tint"], json!(5));

    let tmp_a = tempfile::tempdir().unwrap();
    let tmp_b = tempfile::tempdir().unwrap();
    let mut cfg = StreamEncodeConfig::new(32, 24, 15, 4, VideoExportCodec::Gif);
    cfg.concurrency = 2;
    cfg.scene_fingerprint = "batch_template".into();

    let base_props = json!({"brand":"CUT"});
    let rep_a = run_batch_render_queue(
        &BatchRenderSpec {
            rows: &rows,
            base_props: &base_props,
            base_config: &cfg,
            output_dir: tmp_a.path(),
            file_prefix: "card",
            extension: "gif",
            cache: None,
            cancel: None,
        },
        |_row_idx, props, frame| {
            let tint = props["tint"].as_u64().unwrap_or(0) as u8;
            Ok(synthetic_rgba(32, 24, frame, tint))
        },
        |_| {},
    )
    .unwrap();

    let rep_b = run_batch_render_queue(
        &BatchRenderSpec {
            rows: &rows,
            base_props: &base_props,
            base_config: &cfg,
            output_dir: tmp_b.path(),
            file_prefix: "card",
            extension: "gif",
            cache: None,
            cancel: None,
        },
        |_row_idx, props, frame| {
            let tint = props["tint"].as_u64().unwrap_or(0) as u8;
            Ok(synthetic_rgba(32, 24, frame, tint))
        },
        |_| {},
    )
    .unwrap();

    assert_eq!(rep_a.completed_rows, 3);
    assert_eq!(rep_a.batch_sha256, rep_b.batch_sha256);
    assert_ne!(rep_a.items[0].output_sha256, rep_a.items[1].output_sha256);
    for item in &rep_a.items {
        assert!(item.output_path.exists());
    }

    // Cancellation stops queue deterministically
    let cancel = Arc::new(AtomicBool::new(true));
    let empty_props = json!({});
    let err = run_batch_render_queue(
        &BatchRenderSpec {
            rows: &rows,
            base_props: &empty_props,
            base_config: &cfg,
            output_dir: tmp_a.path(),
            file_prefix: "cancelled",
            extension: "gif",
            cache: None,
            cancel: Some(&cancel),
        },
        |_row_idx, _props, frame| Ok(synthetic_rgba(32, 24, frame, 0)),
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(err, MediaError::Cancelled));
}

#[test]
fn m6_interchange_otio_fcpxml_and_edl_roundtrips() {
    let mut bus = CommandBus::new(Timeline::new("interchange_demo", 30, 1920, 1080));
    bus.execute_batch(
        &[
            Command::RegisterAsset {
                id: "shot_a".into(),
                path: "/media/shot_a.mov".into(),
                duration_frames: 240,
                width: 1920,
                height: 1080,
                fps: 30,
            },
            Command::RegisterAsset {
                id: "shot_b".into(),
                path: "/media/shot_b.mov".into(),
                duration_frames: 240,
                width: 1920,
                height: 1080,
                fps: 30,
            },
            Command::OverwriteEdit {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: Some("Opening Shot".into()),
                source_in_frame: Some(15),
                source_out_frame: Some(75),
                target_in_frame: 0,
                target_out_frame: Some(60),
            },
            Command::OverwriteEdit {
                track_id: "track_v1".into(),
                asset_id: "shot_b".into(),
                name: Some("Cutaway".into()),
                source_in_frame: Some(30),
                source_out_frame: Some(120),
                target_in_frame: 75,
                target_out_frame: Some(165),
            },
            Command::AddMarker {
                start_frame: 60,
                duration_frames: 15,
                label: "Beat Drop".into(),
                color: ClipColorLabel::Orange,
                notes: "Sync cut".into(),
            },
        ],
        false,
    )
    .unwrap();
    let second_clip_id = bus.timeline.clips[1].id.clone();
    bus.execute(
        &Command::SetTransition {
            clip_id: second_clip_id,
            edge: "in".into(),
            kind: TransitionKind::Dissolve,
            duration_frames: 12,
        },
        false,
    )
    .unwrap();

    // 1. OTIO round-trip
    let otio_str = export_otio(&bus.timeline).unwrap();
    assert!(otio_str.contains("\"OTIO_SCHEMA\": \"Timeline.1\""));
    let from_otio = import_otio(&otio_str).unwrap();
    assert_eq!(from_otio.clips.len(), 2);
    assert_eq!(from_otio.clips[0].start_frame, 0);
    assert_eq!(from_otio.clips[0].duration_frames, 60);
    assert_eq!(from_otio.clips[0].source_in_frame, 15);
    assert_eq!(from_otio.clips[1].start_frame, 75);
    assert_eq!(from_otio.clips[1].duration_frames, 90);
    assert_eq!(
        from_otio.clips[1].transition_in.kind,
        TransitionKind::Dissolve
    );
    assert_eq!(from_otio.markers.len(), 1);
    assert_eq!(from_otio.markers[0].label, "Beat Drop");

    // 2. FCPXML round-trip
    let fcpxml_str = export_fcpxml(&bus.timeline).unwrap();
    assert!(fcpxml_str.contains("<fcpxml version=\"1.10\">"));
    let from_fcp = import_fcpxml(&fcpxml_str).unwrap();
    assert_eq!(from_fcp.clips.len(), 2);
    assert_eq!(from_fcp.clips[0].duration_frames, 60);
    assert_eq!(from_fcp.clips[1].start_frame, 75);
    assert_eq!(
        from_fcp.clips[1].transition_in.kind,
        TransitionKind::Dissolve
    );
    assert_eq!(from_fcp.markers.len(), 1);

    // 3. CMX3600 EDL round-trip
    assert_eq!(frames_to_smpte(3661 * 30 + 14, 30), "01:01:01:14");
    assert_eq!(smpte_to_frames("01:01:01:14", 30).unwrap(), 3661 * 30 + 14);
    let edl_str = export_edl(&bus.timeline).unwrap();
    assert!(edl_str.contains("TITLE: interchange_demo"));
    assert!(edl_str.contains("FCM: NON-DROP FRAME"));
    let from_edl = import_edl(&edl_str, 30, 1920, 1080).unwrap();
    assert_eq!(from_edl.clips.len(), 2);
    assert_eq!(from_edl.clips[0].start_frame, 0);
    assert_eq!(from_edl.clips[0].duration_frames, 60);
    assert_eq!(from_edl.clips[0].source_in_frame, 15);
    assert_eq!(from_edl.clips[1].start_frame, 75);
    assert_eq!(
        from_edl.clips[1].transition_in.kind,
        TransitionKind::Dissolve
    );
}
