//! Crash-safe atomic autosave (`write temp -> flush -> sync_all -> rename`) with SHA-256
//! integrity verification, dirty-session lock recovery, and named snapshot restore.

use cut_core::Timeline;
use cut_media::sha256_hex;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AutosaveError {
    #[error("Autosave I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Autosave JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Autosave integrity checksum mismatch (expected {expected}, got {actual})")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("Invalid snapshot identifier '{0}'")]
    InvalidSnapshotId(String),
    #[error("Snapshot '{0}' not found")]
    SnapshotNotFound(String),
}

/// On-disk integrity-checked envelope around a serialized `Timeline`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutosaveEnvelope {
    pub version: u32,
    pub saved_epoch_ms: u64,
    pub revision: u64,
    pub label: String,
    pub sha256: String,
    pub timeline_json: String,
}

/// Metadata summary for a saved snapshot on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotSummary {
    pub id: String,
    pub label: String,
    pub saved_epoch_ms: u64,
    pub revision: u64,
    pub path: PathBuf,
}

/// Recovery state detected when opening a workspace directory.
#[derive(Debug, Clone)]
pub struct CrashRecoveryReport {
    pub unclean_shutdown_detected: bool,
    pub recovered_timeline: Option<Timeline>,
    pub recovered_revision: u64,
    pub source_label: String,
}

/// Manages crash-safe autosaves, dirty session lockfiles, and named snapshots inside a confined root directory.
#[derive(Debug, Clone)]
pub struct AutosaveManager {
    root_dir: PathBuf,
    snapshots_dir: PathBuf,
    latest_path: PathBuf,
    previous_path: PathBuf,
    lock_path: PathBuf,
    last_saved_revision: u64,
    snapshot_counter: u64,
}

impl AutosaveManager {
    pub fn new(root_dir: impl Into<PathBuf>) -> Result<Self, AutosaveError> {
        let root_dir = root_dir.into();
        let snapshots_dir = root_dir.join("snapshots");
        fs::create_dir_all(&snapshots_dir)?;
        let latest_path = root_dir.join("autosave.latest.json");
        let previous_path = root_dir.join("autosave.prev.json");
        let lock_path = root_dir.join("session.lock");
        Ok(Self {
            root_dir,
            snapshots_dir,
            latest_path,
            previous_path,
            lock_path,
            last_saved_revision: 0,
            snapshot_counter: 0,
        })
    }

    #[must_use]
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    #[must_use]
    pub fn latest_path(&self) -> &Path {
        &self.latest_path
    }

    #[must_use]
    pub fn last_saved_revision(&self) -> u64 {
        self.last_saved_revision
    }

    /// Marks the active session as open by writing `session.lock` atomically.
    pub fn begin_session(&self) -> Result<(), AutosaveError> {
        let content = format!(
            "pid={}\nstarted_ms={}\n",
            std::process::id(),
            now_epoch_ms()
        );
        atomic_write_bytes(&self.lock_path, content.as_bytes())
    }

    /// Removes `session.lock` on clean shutdown so the next launch knows no crash occurred.
    pub fn end_session_cleanly(&self) -> Result<(), AutosaveError> {
        if self.lock_path.exists() {
            fs::remove_file(&self.lock_path)?;
        }
        Ok(())
    }

    /// Checks whether a previous session crashed (`session.lock` still present) and attempts
    /// integrity-verified recovery from `autosave.latest.json`, falling back to `autosave.prev.json`
    /// or the newest valid named snapshot if the latest file was corrupted.
    pub fn check_crash_recovery(&self) -> Result<CrashRecoveryReport, AutosaveError> {
        let unclean = self.lock_path.exists();
        if !unclean {
            return Ok(CrashRecoveryReport {
                unclean_shutdown_detected: false,
                recovered_timeline: None,
                recovered_revision: 0,
                source_label: String::new(),
            });
        }

        if let Ok((tl, env)) = load_verified_envelope(&self.latest_path) {
            return Ok(CrashRecoveryReport {
                unclean_shutdown_detected: true,
                recovered_timeline: Some(tl),
                recovered_revision: env.revision,
                source_label: format!("autosave.latest (rev {})", env.revision),
            });
        }

        if let Ok((tl, env)) = load_verified_envelope(&self.previous_path) {
            return Ok(CrashRecoveryReport {
                unclean_shutdown_detected: true,
                recovered_timeline: Some(tl),
                recovered_revision: env.revision,
                source_label: format!("autosave.prev fallback (rev {})", env.revision),
            });
        }

        let mut snaps = self.list_snapshots()?;
        snaps.sort_by(|a, b| {
            b.saved_epoch_ms
                .cmp(&a.saved_epoch_ms)
                .then_with(|| b.revision.cmp(&a.revision))
        });
        for snap in snaps {
            if let Ok((tl, env)) = load_verified_envelope(&snap.path) {
                return Ok(CrashRecoveryReport {
                    unclean_shutdown_detected: true,
                    recovered_timeline: Some(tl),
                    recovered_revision: env.revision,
                    source_label: format!("snapshot '{}' fallback", snap.id),
                });
            }
        }

        Ok(CrashRecoveryReport {
            unclean_shutdown_detected: true,
            recovered_timeline: None,
            recovered_revision: 0,
            source_label: "no valid autosave found".to_string(),
        })
    }

    /// Atomically writes an integrity-checked autosave, rotating the prior valid autosave to `autosave.prev.json`.
    pub fn write_autosave(
        &mut self,
        timeline: &Timeline,
        revision: u64,
    ) -> Result<AutosaveEnvelope, AutosaveError> {
        if self.latest_path.exists() {
            let _ = fs::copy(&self.latest_path, &self.previous_path);
        }
        let env = build_envelope(timeline, revision, "autosave")?;
        let bytes = serde_json::to_vec_pretty(&env)?;
        atomic_write_bytes(&self.latest_path, &bytes)?;
        self.last_saved_revision = revision;
        Ok(env)
    }

    /// Creates a named snapshot file safely confined within `snapshots/`.
    pub fn save_snapshot(
        &mut self,
        timeline: &Timeline,
        revision: u64,
        label: &str,
    ) -> Result<SnapshotSummary, AutosaveError> {
        self.snapshot_counter += 1;
        let slug = sanitize_id(label);
        let id = format!("snap_{:04}_{slug}", self.snapshot_counter);
        let path = self.snapshots_dir.join(format!("{id}.json"));
        let env = build_envelope(timeline, revision, label)?;
        let bytes = serde_json::to_vec_pretty(&env)?;
        atomic_write_bytes(&path, &bytes)?;
        Ok(SnapshotSummary {
            id,
            label: env.label,
            saved_epoch_ms: env.saved_epoch_ms,
            revision: env.revision,
            path,
        })
    }

    /// Lists all valid named snapshots stored on disk.
    pub fn list_snapshots(&self) -> Result<Vec<SnapshotSummary>, AutosaveError> {
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.snapshots_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Ok((_, env)) = load_verified_envelope(&path) {
                out.push(SnapshotSummary {
                    id: stem.to_string(),
                    label: env.label,
                    saved_epoch_ms: env.saved_epoch_ms,
                    revision: env.revision,
                    path,
                });
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    /// Restores a verified `Timeline` from a named snapshot ID (rejecting path traversal).
    pub fn restore_snapshot(&self, snapshot_id: &str) -> Result<Timeline, AutosaveError> {
        if snapshot_id.is_empty()
            || snapshot_id.contains('/')
            || snapshot_id.contains('\\')
            || snapshot_id.contains("..")
            || !snapshot_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(AutosaveError::InvalidSnapshotId(snapshot_id.to_string()));
        }
        let path = self.snapshots_dir.join(format!("{snapshot_id}.json"));
        if !path.exists() {
            return Err(AutosaveError::SnapshotNotFound(snapshot_id.to_string()));
        }
        let (tl, _) = load_verified_envelope(&path)?;
        Ok(tl)
    }
}

fn build_envelope(
    timeline: &Timeline,
    revision: u64,
    label: &str,
) -> Result<AutosaveEnvelope, AutosaveError> {
    let timeline_json = serde_json::to_string(timeline)?;
    let sha256 = sha256_hex(timeline_json.as_bytes());
    Ok(AutosaveEnvelope {
        version: 1,
        saved_epoch_ms: now_epoch_ms(),
        revision,
        label: label.to_string(),
        sha256,
        timeline_json,
    })
}

fn load_verified_envelope(path: &Path) -> Result<(Timeline, AutosaveEnvelope), AutosaveError> {
    let raw = fs::read(path)?;
    let env: AutosaveEnvelope = serde_json::from_slice(&raw)?;
    let actual = sha256_hex(env.timeline_json.as_bytes());
    if actual != env.sha256 {
        return Err(AutosaveError::ChecksumMismatch {
            expected: env.sha256,
            actual,
        });
    }
    let timeline: Timeline = serde_json::from_str(&env.timeline_json)?;
    Ok((timeline, env))
}

fn atomic_write_bytes(target: &Path, data: &[u8]) -> Result<(), AutosaveError> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_name = format!(
        ".{}.{}.tmp",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("autosave"),
        std::process::id()
    );
    let tmp_path = target.with_file_name(tmp_name);
    {
        let mut f = File::create(&tmp_path)?;
        f.write_all(data)?;
        f.flush()?;
        f.sync_all()?;
    }
    fs::rename(&tmp_path, target)?;
    Ok(())
}

fn sanitize_id(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(24)
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "snapshot".to_string()
    } else {
        trimmed.to_string()
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
