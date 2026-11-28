use crate::error::CompError;
use crate::runtime::{CompiledComposition, RuntimeConfig};
use crate::scene::{FrameEvaluation, VideoConfig};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

/// Result of a hot-reload check or explicit rebuild cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotReloadOutcome {
    /// No file change detected since the last poll.
    Unchanged,
    /// Recompiled cleanly and swapped active bundle while preserving `(frame, props)`.
    Reloaded { revision: u64 },
    /// Recompilation failed; the previous last-good bundle remains active and `error` holds the
    /// source-mapped error message.
    KeptLastGood { error: String },
}

/// Live filesystem hot-reloader for TSX/TS compositions backed by `notify::RecommendedWatcher`.
///
/// Preserves the current `(frame, props, composition_id)` across reloads and keeps the last known
/// good `CompiledComposition` active whenever an edited file fails to transpile or resolve.
pub struct CompositionHotReloader {
    root_dir: PathBuf,
    entry_path: String,
    runtime_config: RuntimeConfig,
    composition_id: Option<String>,
    current_frame: u64,
    current_props: Value,
    active_bundle: CompiledComposition,
    last_error: Option<String>,
    revision: u64,
    _watcher: RecommendedWatcher,
    rx: Receiver<notify::Result<Event>>,
}

impl CompositionHotReloader {
    /// Starts watching `root_dir` recursively and compiles `entry_path` immediately.
    pub fn watch(
        root_dir: impl Into<PathBuf>,
        entry_path: impl Into<String>,
        runtime_config: RuntimeConfig,
        initial_props: Value,
    ) -> Result<Self, CompError> {
        let root_dir = root_dir.into();
        let entry_path = entry_path.into();
        let active_bundle = CompiledComposition::from_virtual_files(
            &entry_path,
            &BTreeMap::new(),
            Some(&root_dir),
            runtime_config.clone(),
        )?;

        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res| {
            let _ = tx.send(res);
        })
        .map_err(|e| CompError::HotReload(format!("Failed to create filesystem watcher: {e}")))?;

        watcher
            .watch(&root_dir, RecursiveMode::Recursive)
            .map_err(|e| {
                CompError::HotReload(format!("Failed to watch '{}': {e}", root_dir.display()))
            })?;

        Ok(Self {
            root_dir,
            entry_path,
            runtime_config,
            composition_id: None,
            current_frame: 0,
            current_props: initial_props,
            active_bundle,
            last_error: None,
            revision: 1,
            _watcher: watcher,
            rx,
        })
    }

    pub fn set_frame(&mut self, frame: u64) {
        self.current_frame = frame;
    }

    pub fn current_frame(&self) -> u64 {
        self.current_frame
    }

    pub fn set_props(&mut self, props: Value) {
        self.current_props = props;
    }

    pub fn current_props(&self) -> &Value {
        &self.current_props
    }

    pub fn set_composition_id(&mut self, id: Option<String>) {
        self.composition_id = id;
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn active_composition(&self) -> &CompiledComposition {
        &self.active_bundle
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    /// Drains any pending `notify` events and rebuilds if a relevant source file changed.
    pub fn poll_reload(&mut self) -> HotReloadOutcome {
        let mut dirty = false;
        while let Ok(evt) = self.rx.try_recv() {
            if let Ok(event) = evt {
                if event.paths.iter().any(|p| is_comp_source_file(p)) {
                    dirty = true;
                }
            }
        }
        if !dirty {
            return HotReloadOutcome::Unchanged;
        }
        self.reload_now()
    }

    /// Forces a deterministic rebuild from disk right now (useful both for manual reload triggers
    /// and deterministic unit tests).
    pub fn reload_now(&mut self) -> HotReloadOutcome {
        match CompiledComposition::from_virtual_files(
            &self.entry_path,
            &BTreeMap::new(),
            Some(&self.root_dir),
            self.runtime_config.clone(),
        ) {
            Ok(compiled) => {
                // Verify the updated composition also evaluates cleanly at the preserved frame/props
                // before swapping out the last-good bundle.
                match compiled.evaluate_frame(
                    self.composition_id.as_deref(),
                    self.current_frame,
                    &self.current_props,
                    None,
                ) {
                    Ok(_) => {
                        self.active_bundle = compiled;
                        self.last_error = None;
                        self.revision = self.revision.saturating_add(1);
                        HotReloadOutcome::Reloaded {
                            revision: self.revision,
                        }
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        self.last_error = Some(msg.clone());
                        HotReloadOutcome::KeptLastGood { error: msg }
                    }
                }
            }
            Err(err) => {
                let msg = err.to_string();
                self.last_error = Some(msg.clone());
                HotReloadOutcome::KeptLastGood { error: msg }
            }
        }
    }

    /// Evaluates the currently active (last-good) composition at the preserved `(frame, props)`.
    pub fn evaluate_current(
        &self,
        config_override: Option<&VideoConfig>,
    ) -> Result<FrameEvaluation, CompError> {
        self.active_bundle.evaluate_frame(
            self.composition_id.as_deref(),
            self.current_frame,
            &self.current_props,
            config_override,
        )
    }
}

fn is_comp_source_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "tsx" | "ts" | "jsx" | "js" | "mjs" | "json" | "css"
    )
}
