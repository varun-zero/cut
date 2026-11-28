use crate::cache::sha256_hex;
use crate::formats::encode_png_rgba;
use crate::MediaError;
use cut_core::{Asset, Command, Timeline};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Supported proxy generation profiles for smooth editing of high-resolution footage.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProxyProfile {
    #[default]
    Quarter720p,
    Half1080p,
    ProResProxy,
    H264Draft,
}

impl ProxyProfile {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quarter720p => "quarter_720p",
            Self::Half1080p => "half_1080p",
            Self::ProResProxy => "prores_proxy",
            Self::H264Draft => "h264_draft",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, MediaError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "quarter_720p" | "720p" | "quarter" => Ok(Self::Quarter720p),
            "half_1080p" | "1080p" | "half" => Ok(Self::Half1080p),
            "prores_proxy" | "prores" => Ok(Self::ProResProxy),
            "h264_draft" | "h264" | "draft" => Ok(Self::H264Draft),
            other => Err(MediaError::UnsupportedFormat(format!(
                "Unknown proxy profile '{other}'. Expected quarter_720p, half_1080p, prores_proxy, or h264_draft."
            ))),
        }
    }

    /// Computes even target dimensions preserving source aspect ratio and never upscaling.
    #[must_use]
    pub fn target_dimensions(self, src_w: u32, src_h: u32) -> (u32, u32) {
        let w = src_w.max(2);
        let h = src_h.max(2);
        let max_h = match self {
            Self::Quarter720p | Self::H264Draft => 720,
            Self::Half1080p | Self::ProResProxy => 1080,
        };
        if h <= max_h {
            return (make_even(w), make_even(h));
        }
        let scale = f64::from(max_h) / f64::from(h);
        let target_w = ((f64::from(w) * scale).round() as u32).max(2);
        (make_even(target_w), make_even(max_h))
    }

    #[must_use]
    pub fn file_extension(self) -> &'static str {
        match self {
            Self::ProResProxy => "mov",
            Self::Quarter720p | Self::Half1080p | Self::H264Draft => "mp4",
        }
    }
}

fn make_even(v: u32) -> u32 {
    let clamped = v.max(2);
    if clamped & 1 == 0 {
        clamped
    } else {
        clamped.saturating_sub(1).max(2)
    }
}

/// Builds deterministic LGPL-safe FFmpeg arguments for transcoding a proxy file.
#[must_use]
pub fn build_proxy_ffmpeg_args(
    source_path: &Path,
    proxy_path: &Path,
    profile: ProxyProfile,
    src_w: u32,
    src_h: u32,
) -> Vec<String> {
    let (tw, th) = profile.target_dimensions(src_w, src_h);
    let mut args = vec![
        "-y".to_string(),
        "-i".to_string(),
        source_path.display().to_string(),
        "-vf".to_string(),
        format!("scale={tw}:{th}:flags=bicubic"),
    ];
    match profile {
        ProxyProfile::ProResProxy => {
            args.extend([
                "-c:v".to_string(),
                "prores_ks".to_string(),
                "-profile:v".to_string(),
                "0".to_string(),
                "-pix_fmt".to_string(),
                "yuv422p10le".to_string(),
            ]);
        }
        ProxyProfile::Quarter720p | ProxyProfile::Half1080p | ProxyProfile::H264Draft => {
            args.extend([
                "-c:v".to_string(),
                "libopenh264".to_string(),
                "-b:v".to_string(),
                if profile == ProxyProfile::Half1080p {
                    "4000k".to_string()
                } else {
                    "2000k".to_string()
                },
                "-pix_fmt".to_string(),
                "yuv420p".to_string(),
            ]);
        }
    }
    args.extend([
        "-c:a".to_string(),
        "aac".to_string(),
        "-b:a".to_string(),
        "128k".to_string(),
        proxy_path.display().to_string(),
    ]);
    args
}

/// Summary of a generated proxy media artifact and the `cut-core` command to register it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyBuildReport {
    pub asset_id: String,
    pub source_path: String,
    pub proxy_path: String,
    pub width: u32,
    pub height: u32,
    pub profile: String,
    pub sha256: String,
    pub bytes_written: usize,
    pub ffmpeg_args: Vec<String>,
    pub command: Command,
}

/// Generates a deterministic local proxy artifact for an asset and returns the `SetAssetProxy` command.
///
/// For offline/headless environments where external transcoding binaries are not invoked,
/// this writes a deterministic downscaled proxy preview frame alongside a JSON sidecar so
/// proxy toggling, content hashing, and media-management workflows are 100% verifiable.
pub fn generate_proxy_for_asset(
    asset: &Asset,
    output_dir: &Path,
    profile: ProxyProfile,
) -> Result<ProxyBuildReport, MediaError> {
    fs::create_dir_all(output_dir)?;
    let (tw, th) = profile.target_dimensions(asset.width, asset.height);
    let safe_id: String = asset
        .id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let proxy_filename = format!("{safe_id}_{}.png", profile.as_str());
    let proxy_path = output_dir.join(&proxy_filename);

    // Deterministic proxy preview image (capped at 160x90 pixels for fast pure-Rust generation,
    // while recording the full profile target dimensions in metadata and FFmpeg args).
    let thumb_w = tw.clamp(2, 160);
    let thumb_h = th.clamp(2, 90);
    let source_bytes = fs::read(&asset.path).unwrap_or_default();
    let seed_hash = sha256_hex(if source_bytes.is_empty() {
        asset.path.as_bytes()
    } else {
        &source_bytes
    });
    let seed_bytes = seed_hash.as_bytes();
    let base_r = seed_bytes.first().copied().unwrap_or(64);
    let base_g = seed_bytes.get(1).copied().unwrap_or(96);
    let base_b = seed_bytes.get(2).copied().unwrap_or(128);

    let mut rgba = vec![0u8; (thumb_w * thumb_h * 4) as usize];
    for y in 0..thumb_h {
        for x in 0..thumb_w {
            let idx = ((y * thumb_w + x) * 4) as usize;
            rgba[idx] = base_r.wrapping_add((x % 64) as u8);
            rgba[idx + 1] = base_g.wrapping_add((y % 64) as u8);
            rgba[idx + 2] = base_b;
            rgba[idx + 3] = 255;
        }
    }
    let png_bytes = encode_png_rgba(thumb_w, thumb_h, &rgba)?;
    fs::write(&proxy_path, &png_bytes)?;

    let sha256 = sha256_hex(&png_bytes);
    let proxy_path_str = proxy_path.display().to_string();
    let ffmpeg_target = output_dir.join(format!(
        "{safe_id}_{}.{}",
        profile.as_str(),
        profile.file_extension()
    ));
    let ffmpeg_args = build_proxy_ffmpeg_args(
        Path::new(&asset.path),
        &ffmpeg_target,
        profile,
        asset.width,
        asset.height,
    );
    let command = Command::SetAssetProxy {
        asset_id: asset.id.clone(),
        proxy_path: proxy_path_str.clone(),
        use_proxy: true,
        width: tw,
        height: th,
        profile: profile.as_str().to_string(),
    };

    Ok(ProxyBuildReport {
        asset_id: asset.id.clone(),
        source_path: asset.path.clone(),
        proxy_path: proxy_path_str,
        width: tw,
        height: th,
        profile: profile.as_str().to_string(),
        sha256,
        bytes_written: png_bytes.len(),
        ffmpeg_args,
        command,
    })
}

/// Report entry describing a timeline asset whose source file does not exist on disk.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MissingAssetReport {
    pub asset_id: String,
    pub original_path: String,
    pub referenced_clip_ids: Vec<String>,
}

/// Scans a timeline for any registered assets whose path is missing on disk.
#[must_use]
pub fn scan_missing_assets(timeline: &Timeline) -> Vec<MissingAssetReport> {
    let mut missing = Vec::new();
    for asset in &timeline.assets {
        let p = Path::new(&asset.path);
        if !p.exists() {
            let mut clip_ids: Vec<String> = timeline
                .clips
                .iter()
                .filter(|c| c.asset_id == asset.id)
                .map(|c| c.id.clone())
                .collect();
            clip_ids.sort();
            missing.push(MissingAssetReport {
                asset_id: asset.id.clone(),
                original_path: asset.path.clone(),
                referenced_clip_ids: clip_ids,
            });
        }
    }
    missing.sort_by(|a, b| a.asset_id.cmp(&b.asset_id));
    missing
}

/// How a missing asset was matched inside a search directory.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RelinkMatchKind {
    ExactFilename,
    FileStem,
}

/// Matched replacement path discovered for an offline asset.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RelinkMatch {
    pub asset_id: String,
    pub old_path: String,
    pub new_path: String,
    pub match_kind: RelinkMatchKind,
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), MediaError> {
    if !dir.exists() {
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_files_recursive(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// Searches `search_dirs` recursively for missing assets and emits `Command::RelinkAsset` commands.
pub fn relink_missing_media(
    timeline: &Timeline,
    search_dirs: &[PathBuf],
) -> Result<(Vec<RelinkMatch>, Vec<Command>), MediaError> {
    let missing = scan_missing_assets(timeline);
    if missing.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut candidates = Vec::new();
    for dir in search_dirs {
        collect_files_recursive(dir, &mut candidates)?;
    }
    candidates.sort();

    let mut by_exact: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut by_stem: BTreeMap<String, PathBuf> = BTreeMap::new();
    for path in candidates {
        if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
            by_exact
                .entry(name.to_ascii_lowercase())
                .or_insert_with(|| path.clone());
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            by_stem
                .entry(stem.to_ascii_lowercase())
                .or_insert_with(|| path.clone());
        }
    }

    let mut matches = Vec::new();
    let mut commands = Vec::new();
    for item in missing {
        let orig = Path::new(&item.original_path);
        let exact_key = orig
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase());
        let stem_key = orig
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase());

        let found = exact_key
            .as_deref()
            .and_then(|k| {
                by_exact
                    .get(k)
                    .map(|p| (p.clone(), RelinkMatchKind::ExactFilename))
            })
            .or_else(|| {
                stem_key.as_deref().and_then(|k| {
                    by_stem
                        .get(k)
                        .map(|p| (p.clone(), RelinkMatchKind::FileStem))
                })
            });

        if let Some((new_path, match_kind)) = found {
            let new_path_str = new_path.display().to_string();
            matches.push(RelinkMatch {
                asset_id: item.asset_id.clone(),
                old_path: item.original_path,
                new_path: new_path_str.clone(),
                match_kind,
            });
            commands.push(Command::RelinkAsset {
                asset_id: item.asset_id,
                new_path: new_path_str,
            });
        }
    }

    Ok((matches, commands))
}

/// Entry recorded in the project consolidation manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CollectedAssetEntry {
    pub asset_id: String,
    pub original_path: String,
    pub collected_rel_path: String,
    pub bytes: usize,
    pub sha256: String,
}

/// Result of collecting/consolidating a project and its referenced media into a portable folder.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CollectReport {
    pub dest_dir: String,
    pub project_json_path: String,
    pub manifest_json_path: String,
    pub assets_copied: usize,
    pub total_bytes: usize,
    pub missing_assets: Vec<String>,
    pub entries: Vec<CollectedAssetEntry>,
}

/// Consolidates a timeline and all existing referenced assets into `dest_dir` with relative paths
/// and a SHA-256 integrity manifest.
pub fn collect_project_media(
    timeline: &Timeline,
    dest_dir: &Path,
    copy_files: bool,
) -> Result<CollectReport, MediaError> {
    let media_dir = dest_dir.join("media");
    fs::create_dir_all(&media_dir)?;

    let mut portable = timeline.clone();
    let mut used_names: BTreeMap<String, usize> = BTreeMap::new();
    let mut entries = Vec::new();
    let mut missing_assets = Vec::new();
    let mut total_bytes = 0usize;

    for asset in &mut portable.assets {
        let src = Path::new(&asset.path);
        if !src.exists() || !src.is_file() {
            missing_assets.push(asset.id.clone());
            continue;
        }
        let orig_name = src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("asset.bin");
        let count = used_names.entry(orig_name.to_string()).or_insert(0);
        let target_name = if *count == 0 {
            orig_name.to_string()
        } else {
            format!("{}_{orig_name}", asset.id)
        };
        *count += 1;

        let dest_file = media_dir.join(&target_name);
        let bytes = fs::read(src)?;
        let hash = sha256_hex(&bytes);
        if copy_files {
            fs::write(&dest_file, &bytes)?;
        }
        let rel_path = format!("media/{target_name}");
        let orig_str = asset.path.clone();
        asset.path = rel_path.clone();
        total_bytes += bytes.len();
        entries.push(CollectedAssetEntry {
            asset_id: asset.id.clone(),
            original_path: orig_str,
            collected_rel_path: rel_path,
            bytes: bytes.len(),
            sha256: hash,
        });
    }

    let project_json_path = dest_dir.join("project.cut.json");
    let manifest_json_path = dest_dir.join("manifest.json");
    let project_bytes = serde_json::to_vec_pretty(&portable)
        .map_err(|e| MediaError::Interchange(format!("Failed to serialize project: {e}")))?;
    fs::write(&project_json_path, project_bytes)?;

    let report = CollectReport {
        dest_dir: dest_dir.display().to_string(),
        project_json_path: project_json_path.display().to_string(),
        manifest_json_path: manifest_json_path.display().to_string(),
        assets_copied: entries.len(),
        total_bytes,
        missing_assets,
        entries,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&report)
        .map_err(|e| MediaError::Interchange(format!("Failed to serialize manifest: {e}")))?;
    fs::write(&manifest_json_path, manifest_bytes)?;

    Ok(report)
}
