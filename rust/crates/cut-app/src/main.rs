#![forbid(unsafe_code)]

mod cli;

use axum::extract::Query;
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use clap::Parser;
use cli::{
    build_encode_config_from_args, load_cli_props, render_studio_preview_png, resolve_still_format,
    run_benchmark, run_doctor, run_init_command, run_media_collect, run_media_proxy,
    run_media_relink, run_models_list, run_models_verify, run_skills_install, Cli, MediaSubcommand,
    ModelsSubcommand, RenderArgs, SkillsSubcommand, Subcommands,
};
use cut_agent::run_stdio_mcp;
use cut_audio::analysis::measure_loudness;
use cut_audio::mixer::{mix_timeline, FileAudioSource};
use cut_audio::{pcm_hash, AudioBuffer, INTERNAL_SAMPLE_RATE};
use cut_core::{
    AudioChannelLayout, AudioExportFormat, AudioExportSpec, Command, CommandBus,
    SharedProjectSession, Timeline, TrackKind,
};
#[cfg(not(feature = "ffmpeg-native"))]
use cut_media::export_mp4_headless;
use cut_media::{
    export_audio_file, load_batch_rows, run_batch_render_queue, BatchRenderSpec, RenderCache,
    VideoExportCodec,
};
#[cfg(feature = "ffmpeg-native")]
use cut_media::{export_mp4_native, export_mp4_with_audio_native, AudioMuxCodec, AvExportSpec};
use cut_render::{
    frame_hash, Compositor, ProceduralFrameSource, RenderBackendPreference, RenderConfig,
    RenderQuality,
};
use cut_sdk::{
    bundle, get_compositions, render_media, render_still, render_timeline, select_composition,
    BundleOptions, RenderMediaOptions, RenderStillOptions, RenderTimelineOptions,
};
use cut_server::{LocalFsObjectStorage, ObjectStorage, RenderJobQueue, RenderServerConfig};
use serde::Deserialize;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn infer_audio_format(path: &Path) -> AudioExportFormat {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("wav")
        .to_ascii_lowercase()
        .as_str()
    {
        "flac" => AudioExportFormat::Flac,
        "m4a" | "aac" => AudioExportFormat::Aac,
        "opus" => AudioExportFormat::Opus,
        "mp3" => AudioExportFormat::Mp3,
        _ => AudioExportFormat::Wav24,
    }
}

fn timeline_has_audio_clips(timeline: &Timeline) -> bool {
    timeline
        .tracks
        .iter()
        .any(|t| t.kind == TrackKind::Audio && timeline.clips.iter().any(|c| c.track_id == t.id))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        Subcommands::Mcp => {
            let mut bus = CommandBus::new(Timeline::new("headless_project", 30, 1920, 1080));
            run_stdio_mcp(&mut bus)?;
        }
        Subcommands::Schema => {
            println!(
                "{}",
                serde_json::to_string_pretty(&CommandBus::command_json_schema())?
            );
        }
        Subcommands::Init(args) => {
            let files = run_init_command(&args)?;
            println!(
                "Initialized CUT project '{}' ({}) in {}:",
                args.name,
                args.template,
                args.dir.display()
            );
            for f in files {
                println!("  + {}", f.display());
            }
        }
        Subcommands::Doctor(args) => {
            let report = run_doctor();
            if args.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("CUT Doctor ({} / {})", report.os, report.arch);
                println!("  CPU threads:       {}", report.cpu_threads);
                println!(
                    "  FFmpeg CLI:        {} ({})",
                    report.ffmpeg_available,
                    report.ffmpeg_version.as_deref().unwrap_or("not found")
                );
                println!("  ffprobe CLI:       {}", report.ffprobe_available);
                println!(
                    "  LGPL/BSD codecs:   {}",
                    if report.lgpl_encoders_detected.is_empty() {
                        "none detected".to_string()
                    } else {
                        report.lgpl_encoders_detected.join(", ")
                    }
                );
                println!(
                    "  HW encoders:       {}",
                    if report.hw_encoders_detected.is_empty() {
                        "none detected".to_string()
                    } else {
                        report.hw_encoders_detected.join(", ")
                    }
                );
                println!("  GPU compositor:    {}", report.gpu_compositor_feature);
                println!("  Native FFmpeg:     {}", report.ffmpeg_native_feature);
                println!("  Native Pro GUI:    {}", report.gui_native_feature);
            }
        }
        Subcommands::Skills(args) => match args.action {
            SkillsSubcommand::Install { dir, agent } => {
                let installed = run_skills_install(&dir, &agent)?;
                for path in installed {
                    println!("Installed skill: {}", path.display());
                }
            }
        },
        Subcommands::Compositions(args) => {
            let props = load_cli_props(args.props.as_deref(), None)?;
            let opts = BundleOptions::from_entry_file(&args.entry)?;
            let project = bundle(&opts)?;
            let comps = get_compositions(&project, &props)?;
            if args.json {
                println!("{}", serde_json::to_string_pretty(&comps)?);
            } else {
                for c in comps {
                    let kind = if c.is_still { "Still" } else { "Composition" };
                    println!(
                        "{kind:<11} {:<24} {}x{} @ {:.2}fps ({} frames)",
                        c.id, c.width, c.height, c.fps, c.duration_in_frames
                    );
                }
            }
        }
        Subcommands::Benchmark(args) => {
            let rep = run_benchmark(&args)?;
            println!("{}", serde_json::to_string_pretty(&rep)?);
        }
        Subcommands::Still(args) => {
            let props = load_cli_props(args.props.as_deref(), args.env_file.as_deref())?;
            let opts = BundleOptions::from_entry_file(&args.target)?;
            let project = bundle(&opts)?;
            let selected = select_composition(&project, args.composition.as_deref(), &props)?;
            let fmt = resolve_still_format(args.image_format.as_deref(), &args.output)?;
            let res = render_still(&RenderStillOptions {
                project: &project,
                composition: &selected,
                frame: args.frame,
                format: fmt,
                output_path: &args.output,
                scale: args.scale,
            })?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Subcommands::Render(args) => {
            handle_render_command(&args)?;
        }
        Subcommands::Gui(args) => {
            handle_gui_command(&args)?;
        }
        Subcommands::Studio(args) => {
            let props = load_cli_props(args.props.as_deref(), None)?;
            if args.native {
                #[cfg(feature = "gui")]
                {
                    let session = SharedProjectSession::new(Timeline::new(
                        "CUT Studio Project",
                        30,
                        1920,
                        1080,
                    ));
                    cut_ui::launch_native_studio(session, &args.entry, props)
                        .map_err(|e| format!("Failed to launch native CUT Studio: {e}"))?;
                }
                #[cfg(not(feature = "gui"))]
                {
                    let _ = props;
                    return Err(
                        "cut-app was built without the 'gui' feature; rebuild with `--features gui` to run `cut studio --native`."
                            .into(),
                    );
                }
            } else {
                let rt = tokio::runtime::Runtime::new()?;
                rt.block_on(run_studio_server(args.entry, args.bind, props))?;
            }
        }
        Subcommands::Serve(args) => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(async move {
                let storage = Arc::new(LocalFsObjectStorage::new(
                    &args.storage_dir,
                    "renders",
                    format!("http://{}/storage", args.bind),
                )?);
                let mut cfg = RenderServerConfig::new(&args.work_dir);
                cfg.max_concurrent_jobs = args.concurrency.max(1);
                cfg.api_token = args.api_token;
                cfg.default_webhook_secret = args.webhook_secret;
                cfg.allow_loopback_webhooks = args.allow_loopback_webhooks;
                let queue = RenderJobQueue::new(cfg, storage as Arc<dyn ObjectStorage>);
                let listener = tokio::net::TcpListener::bind(&args.bind).await?;
                println!("CUT render server listening on http://{}", args.bind);
                cut_server::serve(listener, queue).await?;
                Ok::<(), Box<dyn std::error::Error>>(())
            })?;
        }
        Subcommands::Media(args) => match args.action {
            MediaSubcommand::Proxy {
                project,
                output_dir,
                profile,
                write_project,
            } => {
                let reports =
                    run_media_proxy(&project, &output_dir, &profile, write_project.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&reports)?);
            }
            MediaSubcommand::Relink {
                project,
                search_dirs,
                write_project,
            } => {
                let matches = run_media_relink(&project, &search_dirs, write_project.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&matches)?);
            }
            MediaSubcommand::Collect {
                project,
                dest_dir,
                copy_files,
            } => {
                let report = run_media_collect(&project, &dest_dir, copy_files)?;
                println!("{}", serde_json::to_string_pretty(&report)?);
            }
        },
        Subcommands::Models(args) => match args.action {
            ModelsSubcommand::List { cache_dir, json } => {
                let models = run_models_list(&cache_dir)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&models)?);
                } else {
                    for m in models {
                        let state = if m.verified {
                            "verified"
                        } else if m.installed {
                            "checksum-mismatch"
                        } else {
                            "not-installed"
                        };
                        println!(
                            "{:<22} {:<18} ~{:>3} MB  [{}]  {}",
                            m.spec.id, m.spec.license, m.spec.approx_size_mb, state, m.local_path
                        );
                    }
                }
            }
            ModelsSubcommand::Verify {
                model_id,
                cache_dir,
            } => {
                let status = run_models_verify(&cache_dir, &model_id)?;
                println!("{}", serde_json::to_string_pretty(&status)?);
            }
        },
        Subcommands::Exec(args) => {
            handle_exec_command(args)?;
        }
    }

    Ok(())
}

fn handle_gui_command(args: &cli::GuiArgs) -> Result<(), Box<dyn std::error::Error>> {
    let timeline = if let Some(ref project_path) = args.project {
        let raw = fs::read_to_string(project_path)?;
        serde_json::from_str(&raw)?
    } else {
        Timeline::new("CUT Project", 30, 1920, 1080)
    };
    let session = SharedProjectSession::new(timeline);
    let keymap = match args.keymap.to_ascii_lowercase().as_str() {
        "capcut" => cut_ui::KeymapPreset::CapCut,
        "resolve" | "davinci" => cut_ui::KeymapPreset::Resolve,
        _ => cut_ui::KeymapPreset::Premiere,
    };
    let workspace = match args.workspace.to_ascii_lowercase().as_str() {
        "color" => cut_ui::WorkspacePreset::Color,
        "audio" => cut_ui::WorkspacePreset::Audio,
        "effects" => cut_ui::WorkspacePreset::Effects,
        "compact" => cut_ui::WorkspacePreset::Compact,
        _ => cut_ui::WorkspacePreset::Edit,
    };

    #[cfg(feature = "gui")]
    {
        cut_ui::launch_native_editor(session, Some(args.autosave_dir.clone()), keymap, workspace)
            .map_err(|e| format!("Failed to launch native CUT Pro GUI: {e}"))?;
        Ok(())
    }
    #[cfg(not(feature = "gui"))]
    {
        let _ = (session, keymap, workspace);
        Err("cut-app was built without the 'gui' feature; rebuild with `--features gui`.".into())
    }
}

fn handle_render_command(args: &RenderArgs) -> Result<(), Box<dyn std::error::Error>> {
    let props = load_cli_props(args.props.as_deref(), args.env_file.as_deref())?;
    let cache = match args.cache_dir.as_deref() {
        Some(dir) => Some(RenderCache::with_disk_dir(128 * 1024 * 1024, dir)?),
        None => Some(RenderCache::in_memory(64 * 1024 * 1024)),
    };

    let is_json_timeline = args
        .target
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));

    if is_json_timeline {
        let raw = fs::read_to_string(&args.target)?;
        let timeline: Timeline = serde_json::from_str(&raw)?;
        let total = timeline
            .clips
            .iter()
            .map(cut_core::Clip::end_frame)
            .max()
            .unwrap_or(0);
        let encode = build_encode_config_from_args(
            args,
            timeline.width,
            timeline.height,
            timeline.fps,
            total,
        )?;
        let rep = render_timeline(
            &RenderTimelineOptions {
                timeline: &timeline,
                output_path: &args.output,
                encode,
                chapters_from_markers: args.chapters_from_markers,
                cache: cache.as_ref(),
                cancel: None,
            },
            |_| {},
        )?;
        println!("{}", serde_json::to_string_pretty(&rep)?);
        return Ok(());
    }

    let bundle_opts = BundleOptions::from_entry_file(&args.target)?;
    let project = bundle(&bundle_opts)?;
    let selected = select_composition(&project, args.composition.as_deref(), &props)?;
    let encode = build_encode_config_from_args(
        args,
        selected.width,
        selected.height,
        selected.fps.round().max(1.0) as u32,
        selected.duration_in_frames,
    )?;

    if let Some(ref batch_src) = args.batch_data {
        let rows = load_batch_rows(batch_src)?;
        let ext = match encode.codec {
            VideoExportCodec::Gif => "gif",
            VideoExportCodec::Apng => "apng",
            VideoExportCodec::Vp9 => "webm",
            VideoExportCodec::ProRes422 | VideoExportCodec::ProRes4444 => "mov",
            VideoExportCodec::DnxHr => "mxf",
            VideoExportCodec::PngSequence => "png",
            _ => "mp4",
        };
        let compiled = &project.compiled;
        let comp_id = selected.id.clone();
        let root_dir = project.root_dir.clone();
        let base_w = encode.width;
        let base_h = encode.height;
        let base_fps = f64::from(encode.fps);
        let base_dur = encode.total_frames;

        let report = run_batch_render_queue(
            &BatchRenderSpec {
                rows: &rows,
                base_props: &selected.props,
                base_config: &encode,
                output_dir: &args.output,
                file_prefix: &comp_id,
                extension: ext,
                cache: cache.as_ref(),
                cancel: None,
            },
            |_row_idx, row_props, frame_idx| {
                let mut fonts = cut_gfx::FontManager::new(false, None);
                let mut assets = cut_comp::AssetPrefetchCache::default();
                if let Some(ref root) = root_dir {
                    assets = assets.with_static_root(root);
                }
                let cfg_ov = cut_comp::VideoConfig {
                    id: comp_id.clone(),
                    width: base_w,
                    height: base_h,
                    fps: base_fps,
                    duration_in_frames: base_dur,
                };
                let rendered = cut_comp::render_compiled_frame(
                    compiled,
                    &cut_comp::CompiledFrameParams {
                        composition_id: Some(&comp_id),
                        frame: frame_idx,
                        input_props: row_props,
                        config_override: Some(&cfg_ov),
                    },
                    &mut fonts,
                    &mut assets,
                    None,
                )
                .map_err(|e| cut_media::MediaError::Batch(e.to_string()))?;
                Ok(rendered.image.rgba)
            },
            |_| {},
        )?;
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    if args.distributed.is_some() || args.estimate_cost {
        let adapter_raw = args.distributed.as_deref().unwrap_or("docker");
        let adapter = cut_sdk::DistributedAdapterKind::parse(adapter_raw)?;
        let mut dist_cfg = cut_sdk::DistributedRenderConfig {
            adapter,
            chunk_size: args.chunk_size.max(1),
            max_parallel_chunks: args.concurrency.unwrap_or(4).max(1),
            region: args.region.clone(),
            ..cut_sdk::DistributedRenderConfig::default()
        };
        if let Some(ref target) = args.worker_target {
            dist_cfg.target = target.clone();
        }
        if args.estimate_cost || adapter != cut_sdk::DistributedAdapterKind::LocalInProcess {
            let plan = cut_sdk::plan_distributed_render(&project, &selected, &encode, &dist_cfg)?;
            println!("{}", serde_json::to_string_pretty(&plan)?);
            return Ok(());
        }
        let shared = Arc::new(project);
        let worker = cut_sdk::LocalInProcessWorker::new(Arc::clone(&shared), "cli-local-0");
        let report = cut_sdk::render_media_distributed(
            &cut_sdk::DistributedRenderOptions {
                project: &shared,
                composition: &selected,
                output_path: &args.output,
                encode,
                distributed: dist_cfg,
                cache: cache.as_ref(),
                cancel: None,
            },
            &worker,
            |_| {},
        )?;
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    let result = render_media(
        &RenderMediaOptions {
            project: &project,
            composition: &selected,
            output_path: &args.output,
            encode,
            cache: cache.as_ref(),
            cancel: None,
        },
        |_| {},
    )?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

#[derive(Debug, Deserialize)]
struct StudioFrameQuery {
    composition: Option<String>,
    #[serde(default)]
    frame: u64,
}

async fn run_studio_server(
    entry: PathBuf,
    bind: String,
    props: serde_json::Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let shared_entry = Arc::new(entry);
    let shared_props = Arc::new(props);

    let entry_for_list = Arc::clone(&shared_entry);
    let props_for_list = Arc::clone(&shared_props);
    let entry_for_frame = Arc::clone(&shared_entry);
    let props_for_frame = Arc::clone(&shared_props);

    let app = Router::new()
        .route(
            "/api/compositions",
            get(move || {
                let entry = Arc::clone(&entry_for_list);
                let props = Arc::clone(&props_for_list);
                async move {
                    match BundleOptions::from_entry_file(entry.as_ref())
                        .and_then(|o| bundle(&o))
                        .and_then(|p| get_compositions(&p, &props))
                    {
                        Ok(list) => (
                            StatusCode::OK,
                            Json(json!({ "ok": true, "compositions": list })),
                        )
                            .into_response(),
                        Err(e) => (
                            StatusCode::BAD_REQUEST,
                            Json(json!({ "ok": false, "error": e.to_string() })),
                        )
                            .into_response(),
                    }
                }
            }),
        )
        .route(
            "/api/frame.png",
            get(move |Query(q): Query<StudioFrameQuery>| {
                let entry = Arc::clone(&entry_for_frame);
                let props = Arc::clone(&props_for_frame);
                async move {
                    match render_studio_preview_png(
                        entry.as_ref(),
                        q.composition.as_deref(),
                        q.frame,
                        &props,
                    ) {
                        Ok((png, hash)) => (
                            StatusCode::OK,
                            [
                                (header::CONTENT_TYPE, "image/png".to_string()),
                                (header::ETAG, hash),
                            ],
                            png,
                        )
                            .into_response(),
                        Err(e) => (
                            StatusCode::BAD_REQUEST,
                            Json(json!({ "ok": false, "error": e.to_string() })),
                        )
                            .into_response(),
                    }
                }
            }),
        );

    let listener = tokio::net::TcpListener::bind(&bind).await?;
    println!(
        "CUT Studio preview server listening on http://{bind} (entry: {})",
        shared_entry.display()
    );
    axum::serve(listener, app).await?;
    Ok(())
}

fn handle_exec_command(args: cli::ExecArgs) -> Result<(), Box<dyn std::error::Error>> {
    let mut bus = CommandBus::new(Timeline::new(
        "headless_project",
        30,
        args.width,
        args.height,
    ));
    let raw = fs::read_to_string(&args.batch)?;
    let commands: Vec<Command> = serde_json::from_str(&raw)?;
    let summaries = bus.execute_batch(&commands, args.dry_run)?;
    for line in &summaries {
        println!("{line}");
    }

    let mut compositor = Compositor::new(RenderConfig {
        quality: RenderQuality::Full,
        backend: RenderBackendPreference::default(),
        ..RenderConfig::default()
    })?;
    let mut source = ProceduralFrameSource;
    let frame0 = compositor.render_frame(&bus.timeline, 0, &mut source)?;
    let h0 = frame_hash(&frame0.frame);
    println!(
        "Frame 0 render hash ({}x{}) [{:?}]: 0x{h0:016x}",
        frame0.frame.width, frame0.frame.height, frame0.backend_used
    );

    let needs_audio_mix = timeline_has_audio_clips(&bus.timeline)
        || !bus.timeline.audio_export_jobs.is_empty()
        || args.audio_export.is_some();

    let mixed_audio: Option<AudioBuffer> = if needs_audio_mix && !args.dry_run {
        let mut audio_src = FileAudioSource::default();
        let mixed = mix_timeline(&bus.timeline, &mut audio_src)?;
        let levels = measure_loudness(&mixed);
        let a_hash = pcm_hash(&mixed);
        println!(
            "Audio mixdown ({} Hz, {} ch, {:.3}s): hash=0x{a_hash:016x}, integrated={:.2} LUFS, true_peak={:.2} dBTP",
            mixed.sample_rate,
            mixed.num_channels(),
            mixed.duration_secs(),
            levels.integrated_lufs,
            levels.true_peak_dbtp
        );
        Some(mixed)
    } else {
        None
    };

    if !args.dry_run {
        if let Some(ref mixed) = mixed_audio {
            for job in &bus.timeline.audio_export_jobs {
                let rep = export_audio_file(mixed, job)?;
                println!(
                    "Exported queued audio ({}, {} Hz, {} ch, {:.2} LUFS, {:.2} dBTP) -> {}",
                    rep.codec_name,
                    rep.sample_rate,
                    rep.channels,
                    rep.integrated_lufs,
                    rep.true_peak_dbtp,
                    job.output_path
                );
            }
            if let Some(ref a_path) = args.audio_export {
                let spec = AudioExportSpec {
                    id: "cli_audio_export".into(),
                    output_path: a_path.to_string_lossy().into_owned(),
                    format: infer_audio_format(a_path),
                    sample_rate: INTERNAL_SAMPLE_RATE,
                    channel_layout: AudioChannelLayout::Stereo,
                    bitrate_kbps: Some(192),
                    target_lufs: None,
                };
                let rep = export_audio_file(mixed, &spec)?;
                println!(
                    "Exported audio ({}, {} Hz, {} ch, {:.2} LUFS, {:.2} dBTP) -> {}",
                    rep.codec_name,
                    rep.sample_rate,
                    rep.channels,
                    rep.integrated_lufs,
                    rep.true_peak_dbtp,
                    a_path.display()
                );
            }
        }
    }

    if let Some(out_path) = args.export {
        if !args.dry_run {
            #[cfg(feature = "ffmpeg-native")]
            {
                let total_frames = bus
                    .timeline
                    .clips
                    .iter()
                    .map(cut_core::Clip::end_frame)
                    .max()
                    .unwrap_or(0);
                let timeline = &bus.timeline;
                if let Some(ref mixed) = mixed_audio {
                    let mux_codec = if args.audio_codec.eq_ignore_ascii_case("opus") {
                        AudioMuxCodec::Opus
                    } else {
                        AudioMuxCodec::Aac
                    };
                    let av_spec = AvExportSpec {
                        width: args.width,
                        height: args.height,
                        fps: timeline.fps,
                        total_frames,
                        audio_codec: mux_codec,
                        audio_bitrate_kbps: 192,
                        output_path: &out_path,
                    };
                    let report = export_mp4_with_audio_native(&av_spec, mixed, &mut |frame_idx| {
                        compositor
                            .render_frame(timeline, frame_idx, &mut source)
                            .expect("compositor render should succeed during export")
                            .frame
                            .rgba
                    })?;
                    println!(
                        "Exported native A/V ({}x{}, video={}, audio={} @ {} Hz, frames={}, {:.2} LUFS) -> {}",
                        report.video.width,
                        report.video.height,
                        report.video.codec_name,
                        report.audio_codec,
                        report.audio_sample_rate,
                        report.video.frames_encoded,
                        report.audio_integrated_lufs,
                        out_path.display()
                    );
                } else {
                    let report = export_mp4_native(
                        args.width,
                        args.height,
                        timeline.fps,
                        total_frames,
                        &out_path,
                        &mut |frame_idx| {
                            compositor
                                .render_frame(timeline, frame_idx, &mut source)
                                .expect("compositor render should succeed during export")
                                .frame
                                .rgba
                        },
                    )?;
                    println!(
                        "Exported native MP4 ({}x{}, codec={}, encoder='{}', frames={}) -> {}",
                        report.width,
                        report.height,
                        report.codec_name,
                        report.encoder_used,
                        report.frames_encoded,
                        out_path.display()
                    );
                }
            }
            #[cfg(not(feature = "ffmpeg-native"))]
            {
                let _ = &args.audio_codec;
                export_mp4_headless(&bus.timeline, &out_path)?;
                println!(
                    "Exported MP4 ({}x{}) -> {}",
                    args.width,
                    args.height,
                    out_path.display()
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::cli::{
        build_encode_config_from_args, load_cli_props, parse_env_str, run_benchmark, run_doctor,
        run_init_command, run_skills_install, BenchmarkArgs, Cli, InitArgs, Subcommands,
    };
    use clap::Parser;
    use cut_media::VideoExportCodec;
    use cut_sdk::{bundle, get_compositions, BundleOptions};
    use serde_json::json;

    #[test]
    fn cli_parses_all_m6_render_flags_and_subcommands() {
        let parsed = Cli::try_parse_from([
            "cut",
            "render",
            "src/index.tsx",
            "--output",
            "out/demo.webm",
            "--props",
            r#"{"title":"Hi"}"#,
            "--codec",
            "vp9",
            "--crf",
            "24",
            "--bitrate",
            "8M",
            "--two-pass",
            "--concurrency",
            "4",
            "--frames",
            "0-59",
            "--scale",
            "0.5",
            "--muted",
            "--audio-codec",
            "opus",
            "--pixel-format",
            "yuva420p",
            "--every-nth-frame",
            "2",
            "--transparent",
            "--hwaccel",
            "auto",
            "--preset",
            "web-alpha",
            "--chapters-from-markers",
            "--hdr-metadata",
            "pq:bt2020:1000:400",
        ])
        .unwrap();

        match parsed.command {
            Subcommands::Render(r) => {
                assert!(r.two_pass);
                assert!(r.muted);
                assert!(r.transparent);
                assert!(r.chapters_from_markers);
                assert_eq!(r.every_nth_frame, 2);
                let cfg = build_encode_config_from_args(&r, 1920, 1080, 30, 120).unwrap();
                assert_eq!(cfg.codec, VideoExportCodec::Vp9);
                assert_eq!(cfg.output_dimensions(), (960, 540));
                assert_eq!(cfg.resolved_pixel_format(), "yuva420p");
                assert!(cfg.hdr_metadata.is_some());
            }
            _ => panic!("expected Render subcommand"),
        }

        assert!(Cli::try_parse_from(
            ["cut", "gui", "--keymap", "resolve", "--workspace", "color",]
        )
        .is_ok());
        assert!(Cli::try_parse_from(["cut", "studio", "src/index.tsx"]).is_ok());
        assert!(Cli::try_parse_from(["cut", "studio", "src/index.tsx", "--native"]).is_ok());
        assert!(Cli::try_parse_from(["cut", "still", "src/index.tsx", "--frame", "5"]).is_ok());
        assert!(Cli::try_parse_from(["cut", "compositions", "src/index.tsx", "--json"]).is_ok());
        assert!(Cli::try_parse_from(["cut", "benchmark", "--frames", "10"]).is_ok());
        assert!(Cli::try_parse_from(["cut", "doctor", "--json"]).is_ok());
        assert!(Cli::try_parse_from(["cut", "skills", "install", "--agent", "opencode"]).is_ok());
        assert!(Cli::try_parse_from(["cut", "serve", "--bind", "127.0.0.1:9090"]).is_ok());
        assert!(Cli::try_parse_from(["cut", "mcp"]).is_ok());
    }

    #[test]
    fn cli_env_file_init_template_doctor_skills_and_benchmark() {
        let env_map = parse_env_str("# comment\nAPI_HOST=render.local\nexport THEME=\"orange\"\n");
        assert_eq!(
            env_map.get("API_HOST").map(String::as_str),
            Some("render.local")
        );
        assert_eq!(env_map.get("THEME").map(String::as_str), Some("orange"));

        let tmp = tempfile::tempdir().unwrap();
        let env_path = tmp.path().join(".env");
        std::fs::write(&env_path, "BRAND=CUT\n").unwrap();
        let props = load_cli_props(Some(r#"{"title":"Launch"}"#), Some(&env_path)).unwrap();
        assert_eq!(props["title"], json!("Launch"));
        assert_eq!(props["env"]["BRAND"], json!("CUT"));

        // `cut init` scaffolds runnable built-in templates (including alias `product-demo` & `tiktok-captions`)!
        let proj_dir = tmp.path().join("demo_proj");
        let created = run_init_command(&InitArgs {
            dir: proj_dir.clone(),
            template: "product-demo".into(),
            name: "demo_proj".into(),
        })
        .unwrap();
        assert_eq!(created.len(), 2);
        let opts = BundleOptions::from_entry_file(proj_dir.join("src/index.tsx")).unwrap();
        let bundled = bundle(&opts).unwrap();
        let comps = get_compositions(&bundled, &json!({})).unwrap();
        assert!(!comps.is_empty());
        assert_eq!(comps[0].id, "ProductPromo");

        let tiktok_dir = tmp.path().join("tiktok_proj");
        let created_tt = run_init_command(&InitArgs {
            dir: tiktok_dir.clone(),
            template: "tiktok-captions".into(),
            name: "tiktok_proj".into(),
        })
        .unwrap();
        assert_eq!(created_tt.len(), 2);
        let tt_opts = BundleOptions::from_entry_file(tiktok_dir.join("src/index.tsx")).unwrap();
        let tt_bundled = bundle(&tt_opts).unwrap();
        let tt_comps = get_compositions(&tt_bundled, &json!({})).unwrap();
        assert_eq!(tt_comps[0].id, "TikTokCaptions");

        // `cut doctor` returns structured diagnostics
        let doc = run_doctor();
        assert!(doc.cpu_threads >= 1);
        assert!(doc.healthy);

        // `cut skills install` writes all 5 clean-room SKILL.md packs x 3 agents = 15 files
        let skills_dir = tmp.path().join("skills");
        let installed = run_skills_install(&skills_dir, "all").unwrap();
        assert_eq!(installed.len(), 15);
        for p in installed {
            let text = std::fs::read_to_string(p).unwrap();
            assert!(
                text.starts_with("---\nname:") || text.starts_with("---\r\nname:"),
                "installed SKILL.md must begin with YAML frontmatter"
            );
        }

        // `cut benchmark` produces deterministic hashes
        let b1 = run_benchmark(&BenchmarkArgs {
            frames: 4,
            width: 32,
            height: 24,
            concurrency: Some(2),
        })
        .unwrap();
        let b2 = run_benchmark(&BenchmarkArgs {
            frames: 4,
            width: 32,
            height: 24,
            concurrency: Some(2),
        })
        .unwrap();
        assert_eq!(b1.output_sha256, b2.output_sha256);
    }

    #[test]
    fn cli_m9_media_proxy_relink_collect_and_models_commands() {
        use super::cli::{
            run_media_collect, run_media_proxy, run_media_relink, run_models_list,
            run_models_verify,
        };
        use cut_core::{Command, CommandBus, Timeline};

        assert!(Cli::try_parse_from([
            "cut",
            "media",
            "proxy",
            "project.json",
            "proxies",
            "--profile",
            "half_1080p",
        ])
        .is_ok());
        assert!(Cli::try_parse_from([
            "cut",
            "media",
            "relink",
            "project.json",
            "--search-dir",
            "footage",
        ])
        .is_ok());
        assert!(Cli::try_parse_from([
            "cut",
            "media",
            "collect",
            "project.json",
            "bundle_out",
            "--copy-files",
            "true",
        ])
        .is_ok());
        assert!(Cli::try_parse_from(["cut", "models", "list", "--json"]).is_ok());
        assert!(Cli::try_parse_from(["cut", "models", "verify", "whisper-base-en"]).is_ok());

        let tmp = tempfile::tempdir().unwrap();
        let src_dir = tmp.path().join("src_media");
        let alt_dir = tmp.path().join("alt_media");
        let proxy_dir = tmp.path().join("proxies");
        let collect_dir = tmp.path().join("collected");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&alt_dir).unwrap();

        let existing = src_dir.join("cam_a.mp4");
        let missing_orig = src_dir.join("cam_b.mp4");
        let recovered = alt_dir.join("cam_b.mp4");
        std::fs::write(&existing, b"cam-a-media-bytes").unwrap();
        std::fs::write(&recovered, b"cam-b-media-bytes").unwrap();

        let mut bus = CommandBus::new(Timeline::new("m9_cli", 30, 3840, 2160));
        bus.execute(
            &Command::RegisterAsset {
                id: "a1".into(),
                path: existing.display().to_string(),
                duration_frames: 90,
                width: 3840,
                height: 2160,
                fps: 30,
            },
            false,
        )
        .unwrap();
        bus.execute(
            &Command::RegisterAsset {
                id: "a2".into(),
                path: missing_orig.display().to_string(),
                duration_frames: 60,
                width: 1920,
                height: 1080,
                fps: 30,
            },
            false,
        )
        .unwrap();

        let project_path = tmp.path().join("project.json");
        std::fs::write(
            &project_path,
            serde_json::to_vec_pretty(&bus.timeline).unwrap(),
        )
        .unwrap();

        let relinked_path = tmp.path().join("project_relinked.json");
        let matches = run_media_relink(&project_path, &[alt_dir], Some(&relinked_path)).unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].asset_id, "a2");

        let proxied_path = tmp.path().join("project_proxied.json");
        let proxy_reports = run_media_proxy(
            &relinked_path,
            &proxy_dir,
            "quarter_720p",
            Some(&proxied_path),
        )
        .unwrap();
        assert_eq!(proxy_reports.len(), 2);
        let proxied_tl: Timeline =
            serde_json::from_str(&std::fs::read_to_string(&proxied_path).unwrap()).unwrap();
        assert_eq!(proxied_tl.asset_proxies.len(), 2);

        let collect_rep = run_media_collect(&relinked_path, &collect_dir, true).unwrap();
        assert_eq!(collect_rep.assets_copied, 2);
        assert!(collect_rep.missing_assets.is_empty());

        let models_dir = tmp.path().join("models");
        let listed = run_models_list(&models_dir).unwrap();
        assert_eq!(listed.len(), 7);
        let status = run_models_verify(&models_dir, "whisper-base-en").unwrap();
        assert!(!status.installed);
        assert_eq!(status.spec.id, "whisper-base-en");
    }

    #[test]
    fn cli_m10_distributed_render_flags_and_cost_estimate() {
        let parsed = Cli::try_parse_from([
            "cut",
            "render",
            "src/index.tsx",
            "-o",
            "out/dist.mp4",
            "--distributed",
            "lambda",
            "--chunk-size",
            "45",
            "--region",
            "us-east-1",
            "--worker-target",
            "cut-lambda-fn",
            "--estimate-cost",
        ])
        .unwrap();
        match parsed.command {
            Subcommands::Render(r) => {
                assert_eq!(r.distributed.as_deref(), Some("lambda"));
                assert_eq!(r.chunk_size, 45);
                assert!(r.estimate_cost);
                assert_eq!(r.region, "us-east-1");
                assert_eq!(r.worker_target.as_deref(), Some("cut-lambda-fn"));
            }
            other => panic!("Expected Render subcommand, got {other:?}"),
        }

        let doctor = run_doctor();
        assert_eq!(doctor.performance_budget.binary_budget_mb, 50);
        assert_eq!(doctor.performance_budget.target_preview_fps_1080p, 60);
        assert_eq!(doctor.performance_budget.target_cold_start_ms, 1000);
        assert_eq!(doctor.performance_budget.target_idle_ram_mb, 200);
        assert!(doctor.performance_budget.ai_models_on_demand);
    }
}
