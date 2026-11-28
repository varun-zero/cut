//! Full `cut` CLI argument definitions, `.env` loader, project scaffolding templates,
//! toolchain/GPU/FFmpeg `doctor` diagnostics, `skills install`, and deterministic `benchmark`.

use clap::{Args, Parser, Subcommand};
use cut_ai::{ModelCache, ModelStatus};
use cut_core::{CommandBus, Timeline};
use cut_media::{
    collect_project_media, encode_png_rgba, generate_proxy_for_asset, relink_missing_media,
    sha256_hex, stream_encode_frames, CollectReport, ExportPreset, FrameRangeSpec,
    HdrMetadataSpec, HwAccelMode, ProxyBuildReport, ProxyProfile, RelinkMatch, RenderCache,
    StillImageFormat, StreamEncodeConfig, VideoExportCodec,
};
use cut_sdk::{bundle, select_composition, BundleOptions};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::time::Instant;

#[derive(Debug, Parser)]
#[command(
    name = "cut",
    version,
    about = "CUT — Local-first Rust video editor, programmable composition renderer, and MCP daemon"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Subcommands,
}

#[derive(Debug, Subcommand)]
pub enum Subcommands {
    /// Launch the native CUT Pro GUI desktop editor (`cut-ui`)
    Gui(GuiArgs),
    /// Launch local Studio live-preview server with file-watching hot reload
    Studio(StudioArgs),
    /// Render a TSX/JS composition, project timeline JSON, or batch CSV/JSON dataset
    Render(RenderArgs),
    /// Render a single deterministic still frame (PNG, JPEG, TIFF, EXR, WebP)
    Still(StillArgs),
    /// List all <Composition> and <Still> definitions exported by an entry file
    Compositions(CompositionsArgs),
    /// Run a deterministic multi-worker render benchmark
    Benchmark(BenchmarkArgs),
    /// Scaffold a new CUT composition project from a built-in template
    Init(InitArgs),
    /// Inspect toolchain, CPU, FFmpeg/ffprobe, LGPL codecs, and GPU/compositor health
    Doctor(DoctorArgs),
    /// Install agent skill definitions for Claude Code, OpenCode, and Antigravity
    Skills(SkillsArgs),
    /// Start the stdio MCP / JSON-RPC 2.0 server
    Mcp,
    /// Start the self-hosted HTTP render server (`cut-server`)
    Serve(ServeArgs),
    /// Manage proxies, relink missing media, and collect/consolidate project assets
    Media(MediaArgs),
    /// Inspect and verify on-demand local ONNX/AI models
    Models(ModelsArgs),
    /// Execute a JSON batch of cut-core commands and optionally export media headlessly
    Exec(ExecArgs),
    /// Print the typed JSON Schema for all cut-core commands
    Schema,
}

#[derive(Debug, Args)]
pub struct GuiArgs {
    /// Optional CUT timeline project JSON file to open
    pub project: Option<PathBuf>,
    /// Crash-safe autosave and snapshot directory
    #[arg(long, default_value = ".cut/autosave")]
    pub autosave_dir: PathBuf,
    /// Keymap preset: premiere, capcut, resolve
    #[arg(long, default_value = "premiere")]
    pub keymap: String,
    /// Workspace layout preset: edit, color, audio, effects, compact
    #[arg(long, default_value = "edit")]
    pub workspace: String,
}

#[derive(Debug, Args)]
pub struct StudioArgs {
    /// Composition entry file (e.g. src/index.tsx)
    #[arg(default_value = "src/index.tsx")]
    pub entry: PathBuf,
    /// Bind address for the Studio preview server
    #[arg(long, default_value = "127.0.0.1:3100")]
    pub bind: String,
    /// Optional inline JSON or path to props JSON file
    #[arg(long)]
    pub props: Option<String>,
    /// Launch native Remotion-style Studio desktop workbench (`cut-ui::studio`) instead of HTTP preview server
    #[arg(long)]
    pub native: bool,
}

#[derive(Debug, Args)]
pub struct RenderArgs {
    /// Entry TSX/JS composition file or CUT timeline project JSON file
    pub target: PathBuf,
    /// Output file path (or directory for image sequences / batch renders)
    #[arg(short, long, default_value = "out/render.mp4")]
    pub output: PathBuf,
    /// Composition ID to select from a multi-composition entry
    #[arg(long)]
    pub composition: Option<String>,
    /// Inline JSON object or path to JSON file with input props
    #[arg(long)]
    pub props: Option<String>,
    /// Video/image/audio export codec (h264, h265, av1, vp9, prores422, prores4444, dnxhr, gif, apng, webp, png, jpeg, tiff, exr, wav, mp3, aac, flac, opus)
    #[arg(long)]
    pub codec: Option<String>,
    /// Constant Rate Factor quality target (codec-dependent)
    #[arg(long)]
    pub crf: Option<u8>,
    /// Target video bitrate (e.g. 8M, 2500k)
    #[arg(long)]
    pub bitrate: Option<String>,
    /// Enable two-pass bitrate encoding
    #[arg(long)]
    pub two_pass: bool,
    /// Number of parallel frame render workers
    #[arg(long)]
    pub concurrency: Option<usize>,
    /// Inclusive frame range (e.g. 0-59 or 10..20)
    #[arg(long)]
    pub frames: Option<String>,
    /// Resolution scale multiplier (e.g. 0.5, 1.0, 2.0)
    #[arg(long, default_value_t = 1.0)]
    pub scale: f64,
    /// Strip audio from output container
    #[arg(long)]
    pub muted: bool,
    /// Audio codec for muxed output (aac, opus, flac, mp3)
    #[arg(long, default_value = "aac")]
    pub audio_codec: String,
    /// Image sequence format override (png, jpeg, tiff, exr)
    #[arg(long)]
    pub image_format: Option<String>,
    /// Explicit FFmpeg pixel format override (e.g. yuv420p, yuva420p, yuv422p10le)
    #[arg(long)]
    pub pixel_format: Option<String>,
    /// Render every Nth frame (default 1)
    #[arg(long, default_value_t = 1)]
    pub every_nth_frame: u64,
    /// Preserve alpha channel in codecs that support transparency (VP9, ProRes4444, WebP, PNG, APNG, GIF)
    #[arg(long)]
    pub transparent: bool,
    /// Hardware acceleration mode (none, auto, videotoolbox, nvenc, vaapi, qsv, amf)
    #[arg(long, default_value = "none")]
    pub hwaccel: String,
    /// Optional .env file loaded deterministically into props.env
    #[arg(long)]
    pub env_file: Option<PathBuf>,
    /// Platform delivery preset (youtube, shorts, reels, tiktok, 4k, prores, web-alpha)
    #[arg(long)]
    pub preset: Option<String>,
    /// Export timeline markers as container chapter metadata
    #[arg(long)]
    pub chapters_from_markers: bool,
    /// HDR container signaling metadata (pq, hlg, hdr10, pq:bt2020:1000:400)
    #[arg(long)]
    pub hdr_metadata: Option<String>,
    /// Optional CSV/JSON file or HTTP endpoint for batch rendering N outputs
    #[arg(long)]
    pub batch_data: Option<String>,
    /// Optional content-addressed on-disk render cache directory
    #[arg(long)]
    pub cache_dir: Option<PathBuf>,
    /// Optional output width override
    #[arg(long)]
    pub width: Option<u32>,
    /// Optional output height override
    #[arg(long)]
    pub height: Option<u32>,
    /// Optional FPS override
    #[arg(long)]
    pub fps: Option<u32>,
    /// Distributed worker adapter (docker, lambda, cloud-run, vercel, local)
    #[arg(long)]
    pub distributed: Option<String>,
    /// Frames per distributed worker chunk (default 30)
    #[arg(long, default_value_t = 30)]
    pub chunk_size: usize,
    /// Print deterministic distributed chunk plan and cost estimate without dispatching workers
    #[arg(long)]
    pub estimate_cost: bool,
    /// Cloud region for distributed worker adapters (e.g. us-east-1, us-central1, iad1)
    #[arg(long, default_value = "us-east-1")]
    pub region: String,
    /// Distributed worker target (Docker image, Lambda function name, Cloud Run URL, or Vercel project)
    #[arg(long)]
    pub worker_target: Option<String>,
}

#[derive(Debug, Args)]
pub struct StillArgs {
    /// Entry TSX/JS composition file
    pub target: PathBuf,
    /// Output image path
    #[arg(short, long, default_value = "out/still.png")]
    pub output: PathBuf,
    /// Composition ID to select
    #[arg(long)]
    pub composition: Option<String>,
    /// Frame index to render
    #[arg(long, default_value_t = 0)]
    pub frame: u64,
    /// Inline JSON object or path to props JSON file
    #[arg(long)]
    pub props: Option<String>,
    /// Output image format (png, jpeg, tiff, exr, webp)
    #[arg(long)]
    pub image_format: Option<String>,
    /// Scale multiplier
    #[arg(long, default_value_t = 1.0)]
    pub scale: f64,
    /// Optional .env file
    #[arg(long)]
    pub env_file: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct CompositionsArgs {
    /// Entry TSX/JS composition file
    pub entry: PathBuf,
    /// Inline JSON or path to props JSON file
    #[arg(long)]
    pub props: Option<String>,
    /// Emit machine-readable JSON output
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct BenchmarkArgs {
    /// Number of frames to render in the benchmark
    #[arg(long, default_value_t = 60)]
    pub frames: u64,
    /// Frame width
    #[arg(long, default_value_t = 640)]
    pub width: u32,
    /// Frame height
    #[arg(long, default_value_t = 360)]
    pub height: u32,
    /// Parallel worker concurrency
    #[arg(long)]
    pub concurrency: Option<usize>,
}

#[derive(Debug, Args)]
pub struct InitArgs {
    /// Target directory to initialize
    #[arg(default_value = ".")]
    pub dir: PathBuf,
    /// Template ID: product-promo, tiktok-captions, lower-thirds, subscribe-button, animated-charts, code-walkthrough, news-broadcast, tweet-to-video, slideshow, audiogram, music-visualizer, podcast-clip, metrics-dashboard, blank (plus aliases product-demo, shorts-captions, data-viz)
    #[arg(long, default_value = "product-promo")]
    pub template: String,
    /// Project name
    #[arg(long, default_value = "my-cut-video")]
    pub name: String,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Emit machine-readable JSON report
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct SkillsArgs {
    #[command(subcommand)]
    pub action: SkillsSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum SkillsSubcommand {
    /// Install CUT agent skill documentation into the workspace or agent config directory
    Install {
        /// Target installation root directory
        #[arg(long, default_value = ".cut/skills")]
        dir: PathBuf,
        /// Agent target: claude, opencode, antigravity, or all
        #[arg(long, default_value = "all")]
        agent: String,
    },
}

#[derive(Debug, Args)]
pub struct ServeArgs {
    /// Socket address to bind `cut-server`
    #[arg(long, default_value = "127.0.0.1:8080")]
    pub bind: String,
    /// Local scratch directory for active render workers
    #[arg(long, default_value = ".cut/work")]
    pub work_dir: PathBuf,
    /// Local object storage directory for completed artifacts
    #[arg(long, default_value = ".cut/storage")]
    pub storage_dir: PathBuf,
    /// Maximum concurrent render jobs
    #[arg(long, default_value_t = 2)]
    pub concurrency: usize,
    /// Optional Bearer token required on `/api/v1/*` routes
    #[arg(long)]
    pub api_token: Option<String>,
    /// HMAC-SHA256 secret used to sign outgoing webhooks
    #[arg(long, default_value = "cut-webhook-secret")]
    pub webhook_secret: String,
    /// Allow loopback/localhost webhook targets (for local development only)
    #[arg(long)]
    pub allow_loopback_webhooks: bool,
}

#[derive(Debug, Args)]
pub struct MediaArgs {
    #[command(subcommand)]
    pub action: MediaSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum MediaSubcommand {
    /// Generate downscaled proxy media for all assets in a project timeline JSON
    Proxy {
        /// Path to CUT timeline project JSON file
        project: PathBuf,
        /// Directory where proxy artifacts will be written
        output_dir: PathBuf,
        /// Proxy profile: quarter_720p, half_1080p, prores_proxy, h264_draft
        #[arg(long, default_value = "quarter_720p")]
        profile: String,
        /// Optional path to save updated timeline JSON with proxies enabled
        #[arg(long)]
        write_project: Option<PathBuf>,
    },
    /// Scan for offline/missing assets and relink them from one or more search directories
    Relink {
        /// Path to CUT timeline project JSON file
        project: PathBuf,
        /// Search directory (repeatable)
        #[arg(long = "search-dir")]
        search_dirs: Vec<PathBuf>,
        /// Optional path to save updated timeline JSON with relinked paths
        #[arg(long)]
        write_project: Option<PathBuf>,
    },
    /// Consolidate a project and its referenced media into a portable directory with SHA-256 manifest
    Collect {
        /// Path to CUT timeline project JSON file
        project: PathBuf,
        /// Destination folder for consolidated project.cut.json, manifest.json, and media/
        dest_dir: PathBuf,
        /// Copy media files into dest_dir/media (true by default)
        #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
        copy_files: bool,
    },
}

#[derive(Debug, Args)]
pub struct ModelsArgs {
    #[command(subcommand)]
    pub action: ModelsSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum ModelsSubcommand {
    /// List all supported on-demand local AI/ONNX models and their cache verification status
    List {
        /// Local model cache directory
        #[arg(long, default_value = ".cut/models")]
        cache_dir: PathBuf,
        /// Emit machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Verify presence and SHA-256 checksum for a specific local AI model
    Verify {
        /// Model catalog identifier (e.g. whisper-base-en, rmbg-1.4-fp16)
        model_id: String,
        /// Local model cache directory
        #[arg(long, default_value = ".cut/models")]
        cache_dir: PathBuf,
    },
}

#[derive(Debug, Args)]
pub struct ExecArgs {
    #[arg(long)]
    pub batch: PathBuf,
    #[arg(long)]
    pub dry_run: bool,
    #[arg(long)]
    pub export: Option<PathBuf>,
    #[arg(long)]
    pub audio_export: Option<PathBuf>,
    #[arg(long, default_value = "aac")]
    pub audio_codec: String,
    #[arg(long, default_value_t = 1280)]
    pub width: u32,
    #[arg(long, default_value_t = 720)]
    pub height: u32,
}

/// Parses a `.env` file (`KEY=VALUE`, supporting quotes and `#` comments) without mutating
/// global process environment state.
pub fn parse_env_file(path: &Path) -> Result<BTreeMap<String, String>, Box<dyn std::error::Error>> {
    let raw = std::fs::read_to_string(path)?;
    Ok(parse_env_str(&raw))
}

/// Parses `.env` text into a deterministic sorted key/value map.
#[must_use]
pub fn parse_env_str(raw: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cleaned = trimmed.strip_prefix("export ").unwrap_or(trimmed);
        if let Some((k, v)) = cleaned.split_once('=') {
            let key = k.trim();
            if key.is_empty() {
                continue;
            }
            let val = v.trim();
            let unquoted = if (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
                || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2)
            {
                &val[1..val.len() - 1]
            } else {
                val
            };
            map.insert(key.to_string(), unquoted.to_string());
        }
    }
    map
}

/// Loads `--props` (either inline JSON or a file path) and merges optional `--env-file` values
/// under `props.env`.
pub fn load_cli_props(
    props_arg: Option<&str>,
    env_file: Option<&Path>,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut base = match props_arg {
        None => Value::Object(Map::new()),
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.starts_with('{') || trimmed.starts_with('[') {
                serde_json::from_str(trimmed)?
            } else {
                let path_str = trimmed.strip_prefix('@').unwrap_or(trimmed);
                let content = std::fs::read_to_string(path_str)?;
                serde_json::from_str(&content)?
            }
        }
    };
    if let Some(env_path) = env_file {
        let env_map = parse_env_file(env_path)?;
        if let Value::Object(ref mut obj) = base {
            let env_obj: Map<String, Value> = env_map
                .into_iter()
                .map(|(k, v)| (k, Value::String(v)))
                .collect();
            obj.insert("env".to_string(), Value::Object(env_obj));
        }
    }
    Ok(base)
}

/// Builds a `StreamEncodeConfig` from parsed `RenderArgs` flags.
pub fn build_encode_config_from_args(
    args: &RenderArgs,
    default_width: u32,
    default_height: u32,
    default_fps: u32,
    default_total_frames: u64,
) -> Result<StreamEncodeConfig, Box<dyn std::error::Error>> {
    let codec = if let Some(ref img_fmt) = args.image_format {
        VideoExportCodec::parse(img_fmt)?
    } else if let Some(ref c) = args.codec {
        VideoExportCodec::parse(c)?
    } else {
        VideoExportCodec::infer_from_path(&args.output)
    };

    let mut cfg = StreamEncodeConfig::new(
        args.width.unwrap_or(default_width),
        args.height.unwrap_or(default_height),
        args.fps.unwrap_or(default_fps),
        default_total_frames,
        codec,
    );

    if let Some(ref preset_raw) = args.preset {
        let preset = ExportPreset::parse(preset_raw)?;
        cfg.apply_preset(preset);
        if let Some(w) = args.width {
            cfg.width = w;
        }
        if let Some(h) = args.height {
            cfg.height = h;
        }
        if let Some(ref c) = args.codec {
            cfg.codec = VideoExportCodec::parse(c)?;
        }
    }

    if let Some(ref range_raw) = args.frames {
        cfg.frame_range = Some(FrameRangeSpec::parse(range_raw)?);
    }
    cfg.every_nth_frame = args.every_nth_frame.max(1);
    cfg.scale = args.scale;
    cfg.crf = args.crf;
    if let Some(ref br) = args.bitrate {
        cfg.bitrate = Some(br.clone());
    }
    cfg.two_pass = args.two_pass;
    if let Some(c) = args.concurrency {
        cfg.concurrency = c.max(1);
    }
    cfg.muted = args.muted;
    cfg.audio_codec = args.audio_codec.clone();
    if let Some(ref pf) = args.pixel_format {
        cfg.pixel_format = Some(pf.clone());
    }
    if args.transparent {
        cfg.transparent = true;
    }
    cfg.hwaccel = HwAccelMode::parse(&args.hwaccel)?;
    if let Some(ref hdr_raw) = args.hdr_metadata {
        cfg.hdr_metadata = Some(HdrMetadataSpec::parse(hdr_raw)?);
    }

    Ok(cfg)
}

/// Resolves `StillImageFormat` from `--image-format` or output path extension.
pub fn resolve_still_format(
    image_format: Option<&str>,
    output_path: &Path,
) -> Result<StillImageFormat, Box<dyn std::error::Error>> {
    if let Some(raw) = image_format {
        return Ok(StillImageFormat::parse(raw)?);
    }
    let ext = output_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");
    Ok(StillImageFormat::parse(ext)?)
}

/// Scaffolds a runnable CUT TSX composition project from any of the 13 built-in templates or `blank`.
pub fn run_init_command(args: &InitArgs) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let src_dir = args.dir.join("src");
    let pub_dir = args.dir.join("public");
    std::fs::create_dir_all(&src_dir)?;
    std::fs::create_dir_all(&pub_dir)?;

    let mut written = Vec::new();
    if args.template.eq_ignore_ascii_case("blank") {
        let index_tsx = format!(
            r#"import {{ AbsoluteFill, Composition, Still, useCurrentFrame, interpolate }} from "cut";

const MainScene = (props: {{ title: string; subtitle: string }}) => {{
  const frame = useCurrentFrame();
  const progress = interpolate(frame, [0, 30], [0, 1], {{ extrapolateRight: "clamp" }});
  return (
    <AbsoluteFill style={{{{ backgroundColor: "#0B0B0B", justifyContent: "center", alignItems: "center", gap: 20 }}}}>
      <div style={{{{ color: "#EDEDED", fontSize: 64, fontWeight: 700, opacity: progress }}}}>{{props.title}}</div>
      <div style={{{{ color: "#8F8F8F", fontSize: 28 }}}}>{{props.subtitle}}</div>
    </AbsoluteFill>
  );
}};

export const Root = () => (
  <>
    <Composition
      id="Main"
      component={{MainScene}}
      durationInFrames={{90}}
      fps={{30}}
      width={{1920}}
      height={{1080}}
      defaultProps={{{{ title: "{name}", subtitle: "Built with CUT" }}}}
    />
    <Still
      id="Thumbnail"
      component={{MainScene}}
      width={{1920}}
      height={{1080}}
      defaultProps={{{{ title: "{name}", subtitle: "Thumbnail" }}}}
    />
  </>
);
"#,
            name = args.name
        );
        let index_path = src_dir.join("index.tsx");
        std::fs::write(&index_path, index_tsx)?;
        written.push(index_path);

        let config_path = args.dir.join("cut.project.json");
        let config_json = serde_json::to_string_pretty(&json!({
            "name": args.name,
            "template": "blank",
            "entry": "src/index.tsx",
            "defaultComposition": "Main"
        }))?;
        std::fs::write(&config_path, config_json)?;
        written.push(config_path);
        return Ok(written);
    }

    let tpl = cut_comp::get_template(&args.template).ok_or_else(|| {
        let valid: Vec<String> = cut_comp::list_template_summaries()
            .into_iter()
            .map(|t| t.id)
            .collect();
        format!(
            "Unknown template '{}'. Available templates: blank, {}",
            args.template,
            valid.join(", ")
        )
    })?;

    for (rel_path, content) in &tpl.source_files {
        let out_path = args.dir.join(rel_path);
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&out_path, content)?;
        written.push(out_path);
    }

    let config_path = args.dir.join("cut.project.json");
    let config_json = serde_json::to_string_pretty(&json!({
        "name": args.name,
        "template": tpl.id,
        "entry": tpl.entry_path,
        "defaultComposition": tpl.composition_id,
        "width": tpl.width,
        "height": tpl.height,
        "fps": tpl.fps,
        "durationInFrames": tpl.duration_in_frames
    }))?;
    std::fs::write(&config_path, config_json)?;
    written.push(config_path);

    Ok(written)
}

/// Target performance and footprint budget tracked by `cut doctor`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceBudgetReport {
    pub current_binary_bytes: Option<u64>,
    pub binary_budget_mb: u32,
    pub target_preview_fps_1080p: u32,
    pub target_cold_start_ms: u32,
    pub target_idle_ram_mb: u32,
    pub ai_models_on_demand: bool,
}

/// Diagnostic report emitted by `cut doctor`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub os: String,
    pub arch: String,
    pub cpu_threads: usize,
    pub ffmpeg_available: bool,
    pub ffmpeg_version: Option<String>,
    pub ffprobe_available: bool,
    pub lgpl_encoders_detected: Vec<String>,
    pub hw_encoders_detected: Vec<String>,
    pub gpu_compositor_feature: bool,
    pub ffmpeg_native_feature: bool,
    pub gui_native_feature: bool,
    pub performance_budget: PerformanceBudgetReport,
    pub healthy: bool,
}

/// Runs toolchain, CPU, FFmpeg/ffprobe, and LGPL/hardware encoder diagnostics.
#[must_use]
pub fn run_doctor() -> DoctorReport {
    let cpu_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    let ffmpeg_ver_out = ProcessCommand::new("ffmpeg").arg("-version").output().ok();
    let ffmpeg_available = ffmpeg_ver_out
        .as_ref()
        .is_some_and(|o| o.status.success());
    let ffmpeg_version = ffmpeg_ver_out.and_then(|o| {
        if o.status.success() {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .map(ToString::to_string)
        } else {
            None
        }
    });

    let ffprobe_available = ProcessCommand::new("ffprobe")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success());

    let mut lgpl_encoders_detected = Vec::new();
    let mut hw_encoders_detected = Vec::new();
    if let Ok(enc_out) = ProcessCommand::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
    {
        if enc_out.status.success() {
            let text = String::from_utf8_lossy(&enc_out.stdout);
            for name in [
                "libopenh264",
                "libvpx-vp9",
                "libsvtav1",
                "libaom-av1",
                "prores_ks",
                "dnxhd",
                "libwebp_anim",
                "aac",
                "libopus",
                "flac",
                "libmp3lame",
                "mpeg4",
            ] {
                if text.contains(name) {
                    lgpl_encoders_detected.push(name.to_string());
                }
            }
            for hw in [
                "h264_videotoolbox",
                "hevc_videotoolbox",
                "h264_nvenc",
                "hevc_nvenc",
                "h264_vaapi",
                "h264_qsv",
                "h264_amf",
            ] {
                if text.contains(hw) {
                    hw_encoders_detected.push(hw.to_string());
                }
            }
        }
    }

    let gpu_compositor_feature = cfg!(feature = "gpu");
    let ffmpeg_native_feature = cfg!(feature = "ffmpeg-native");
    let gui_native_feature = cfg!(feature = "gui");
    let current_binary_bytes = std::env::current_exe()
        .ok()
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| m.len());
    let performance_budget = PerformanceBudgetReport {
        current_binary_bytes,
        binary_budget_mb: 50,
        target_preview_fps_1080p: 60,
        target_cold_start_ms: 1000,
        target_idle_ram_mb: 200,
        ai_models_on_demand: true,
    };
    let healthy = cpu_threads >= 1;

    DoctorReport {
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        cpu_threads,
        ffmpeg_available,
        ffmpeg_version,
        ffprobe_available,
        lgpl_encoders_detected,
        hw_encoders_detected,
        gpu_compositor_feature,
        ffmpeg_native_feature,
        gui_native_feature,
        performance_budget,
        healthy,
    }
}

const EMBEDDED_SKILL_PACKS: &[(&str, &str)] = &[
    (
        "composition-authoring",
        include_str!("../../../../skills/composition-authoring/SKILL.md"),
    ),
    (
        "rendering-and-batch",
        include_str!("../../../../skills/rendering-and-batch/SKILL.md"),
    ),
    (
        "captions-and-audio",
        include_str!("../../../../skills/captions-and-audio/SKILL.md"),
    ),
    (
        "transitions-and-effects",
        include_str!("../../../../skills/transitions-and-effects/SKILL.md"),
    ),
    (
        "timeline-editing-mcp",
        include_str!("../../../../skills/timeline-editing-mcp/SKILL.md"),
    ),
];

/// Installs all 5 clean-room CUT agent skill packs (`SKILL.md`) for Claude Code, OpenCode, and Antigravity.
pub fn run_skills_install(
    dir: &Path,
    agent: &str,
) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let targets: Vec<&str> = match agent.to_ascii_lowercase().as_str() {
        "claude" => vec!["claude"],
        "opencode" => vec!["opencode"],
        "antigravity" => vec!["antigravity"],
        _ => vec!["claude", "opencode", "antigravity"],
    };

    let mut written = Vec::new();
    for target in targets {
        for &(pack_name, content) in EMBEDDED_SKILL_PACKS {
            let target_dir = dir.join(target).join(pack_name);
            std::fs::create_dir_all(&target_dir)?;
            let path = target_dir.join("SKILL.md");
            std::fs::write(&path, content)?;
            written.push(path);
        }
    }
    Ok(written)
}

/// Deterministic benchmark summary returned by `cut benchmark`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkReport {
    pub frames: u64,
    pub width: u32,
    pub height: u32,
    pub concurrency: usize,
    pub elapsed_ms: u64,
    pub fps: f64,
    pub output_sha256: String,
}

/// Runs a deterministic multi-worker in-memory frame + APNG streaming benchmark.
pub fn run_benchmark(args: &BenchmarkArgs) -> Result<BenchmarkReport, Box<dyn std::error::Error>> {
    let w = args.width.max(16);
    let h = args.height.max(16);
    let frames = args.frames.max(1);
    let concurrency = args
        .concurrency
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
        })
        .max(1);

    let out_dir = std::env::temp_dir().join(format!("cut_bench_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&out_dir);
    let out_path = out_dir.join("bench.apng");

    let mut cfg = StreamEncodeConfig::new(w, h, 30, frames, VideoExportCodec::Apng);
    cfg.concurrency = concurrency;
    cfg.scene_fingerprint = format!("bench_{w}x{h}_{frames}");

    let cache = RenderCache::in_memory(32 * 1024 * 1024);
    let started = Instant::now();
    let rep = stream_encode_frames(
        &cfg,
        &out_path,
        None,
        Some(&cache),
        None,
        |f| {
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    rgba.push(((x + f as u32 * 7) % 256) as u8);
                    rgba.push(((y + f as u32 * 3) % 256) as u8);
                    rgba.push(((x ^ y) % 256) as u8);
                    rgba.push(255);
                }
            }
            Ok(rgba)
        },
        |_| {},
    )?;
    let elapsed_ms = started.elapsed().as_millis().max(1) as u64;
    let _ = std::fs::remove_dir_all(&out_dir);

    let fps = (frames as f64) * 1000.0 / (elapsed_ms as f64);
    Ok(BenchmarkReport {
        frames,
        width: w,
        height: h,
        concurrency,
        elapsed_ms,
        fps,
        output_sha256: rep.output_sha256,
    })
}

/// Renders a single Studio preview PNG frame from an entry file on disk (used by `cut studio`).
pub fn render_studio_preview_png(
    entry: &Path,
    composition_id: Option<&str>,
    frame: u64,
    props: &Value,
) -> Result<(Vec<u8>, String), Box<dyn std::error::Error>> {
    let opts = BundleOptions::from_entry_file(entry)?;
    let project = bundle(&opts)?;
    let selected = select_composition(&project, composition_id, props)?;

    let tmp_path = std::env::temp_dir().join(format!(
        "cut_studio_{}_{}.png",
        std::process::id(),
        frame
    ));
    let still = cut_sdk::render_still(&cut_sdk::RenderStillOptions {
        project: &project,
        composition: &selected,
        frame,
        format: StillImageFormat::Png,
        output_path: &tmp_path,
        scale: 1.0,
    })?;
    let bytes = std::fs::read(&tmp_path).unwrap_or_else(|_| {
        encode_png_rgba(2, 2, &[0u8; 16]).unwrap_or_default()
    });
    let _ = std::fs::remove_file(&tmp_path);
    Ok((bytes, sha256_hex(still.output_sha256.as_bytes())))
}

/// Generates proxies for every asset in a timeline JSON project and applies `SetAssetProxy` via `CommandBus`.
pub fn run_media_proxy(
    project: &Path,
    output_dir: &Path,
    profile_raw: &str,
    write_project: Option<&Path>,
) -> Result<Vec<ProxyBuildReport>, Box<dyn std::error::Error>> {
    let raw = std::fs::read_to_string(project)?;
    let timeline: Timeline = serde_json::from_str(&raw)?;
    let profile = ProxyProfile::parse(profile_raw)?;
    let mut bus = CommandBus::new(timeline);
    let assets_snapshot = bus.timeline.assets.clone();
    let mut reports = Vec::with_capacity(assets_snapshot.len());
    for asset in &assets_snapshot {
        let rep = generate_proxy_for_asset(asset, output_dir, profile)?;
        bus.execute(&rep.command, false)?;
        reports.push(rep);
    }
    if let Some(dest) = write_project {
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(dest, serde_json::to_vec_pretty(&bus.timeline)?)?;
    }
    Ok(reports)
}

/// Scans a timeline JSON project for missing media, relinks matches from `search_dirs` via `CommandBus`,
/// and optionally saves the updated timeline JSON.
pub fn run_media_relink(
    project: &Path,
    search_dirs: &[PathBuf],
    write_project: Option<&Path>,
) -> Result<Vec<RelinkMatch>, Box<dyn std::error::Error>> {
    let raw = std::fs::read_to_string(project)?;
    let timeline: Timeline = serde_json::from_str(&raw)?;
    let (matches, cmds) = relink_missing_media(&timeline, search_dirs)?;
    let mut bus = CommandBus::new(timeline);
    if !cmds.is_empty() {
        bus.execute_batch(&cmds, false)?;
    }
    if let Some(dest) = write_project {
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(dest, serde_json::to_vec_pretty(&bus.timeline)?)?;
    }
    Ok(matches)
}

/// Consolidates a timeline JSON project and its referenced media into `dest_dir`.
pub fn run_media_collect(
    project: &Path,
    dest_dir: &Path,
    copy_files: bool,
) -> Result<CollectReport, Box<dyn std::error::Error>> {
    let raw = std::fs::read_to_string(project)?;
    let timeline: Timeline = serde_json::from_str(&raw)?;
    let report = collect_project_media(&timeline, dest_dir, copy_files)?;
    Ok(report)
}

/// Lists all built-in local AI/ONNX models and their cache verification state.
pub fn run_models_list(cache_dir: &Path) -> Result<Vec<ModelStatus>, Box<dyn std::error::Error>> {
    let cache = ModelCache::new(cache_dir);
    Ok(cache.list_models()?)
}

/// Verifies presence and SHA-256 checksum of one local AI/ONNX model in `cache_dir`.
pub fn run_models_verify(
    cache_dir: &Path,
    model_id: &str,
) -> Result<ModelStatus, Box<dyn std::error::Error>> {
    let cache = ModelCache::new(cache_dir);
    Ok(cache.verify_model(model_id)?)
}
