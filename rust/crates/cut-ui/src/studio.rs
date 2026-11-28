//! Remotion-style Studio Mode inside `cut-ui` (`cut studio --native`).
//!
//! Features:
//! - Composition sidebar with collapsible `Folder` tree + built-in 13-template gallery browser
//! - In-composition timeline displaying `<Sequence>` spans with drag/nudge write-back to TSX source
//! - Auto-generated Props Editor from JSON Schema (`string`, `number`, `integer`, `boolean`,
//!   `color`, `enum`, `array`, `object`, `matrix2d`, `matrix3d`) with safe `defaultProps` write-back
//! - Visual canvas handles bound directly to numeric position/scale props (`x`/`y`, `offsetX`/`offsetY`, `scale`)
//! - `public/` assets panel with search, drag-drop/import copy, `staticFile(...)` copy snippet, and
//!   `Command::RegisterAsset` integration
//! - Hot reload (`CompositionHotReloader`) preserving `(frame, props)` with source-mapped error overlay
//! - Zoom/pan, in/out frame range, loop, playback rate, rulers/guides, and Studio render queue UI
//! - 100% routed through `SharedProjectSession` (`cut-core` commands) — zero GUI-only state mutations

use crate::theme::{
    accent_action_button, accent_slider, apply_cut_theme, clip_border_color, clip_fill_color,
    floating_panel_frame, paint_playhead_pill, root_canvas_frame, tab_button, ACCENT, BG,
    CLIP_COMP, CLIP_RADIUS, CONTROL_RADIUS, GUTTER_F32, LINE, PANEL, RAISED, RAISED_2, TEXT,
    TEXT_DIM, TEXT_MUTE,
};
use cut_comp::{
    builtin_templates, extract_sequence_spans, get_template, render_compiled_frame,
    validate_props_against_schema, write_back_default_props, write_back_sequence_timing,
    AssetPrefetchCache, CompiledComposition, CompiledFrameParams, CompositionHotReloader,
    CompositionMeta, HotReloadOutcome, RuntimeConfig, SequenceSpan, VideoConfig,
};
use cut_core::{Command, EditActor, SharedProjectSession};
use cut_gfx::FontManager;
use egui::{
    Color32, ColorImage, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, TextureHandle,
    TextureOptions, Ui, Vec2,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// An asset discovered inside the Studio project's `public/` directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicAssetEntry {
    /// Relative path inside `public/` using forward slashes (ready for `staticFile("...")`).
    pub relative_path: String,
    /// Absolute path on disk.
    pub full_path: PathBuf,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Lowercase extension (e.g. `png`, `mp4`, `wav`, `ttf`).
    pub extension: String,
}

/// An entry in the Studio render queue UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioRenderJob {
    pub id: String,
    pub composition_id: String,
    pub output_path: String,
    pub codec: String,
    pub frame_range: (u64, u64),
    pub status: String,
    pub progress: f32,
}

/// Right-hand Studio inspector tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioRightTab {
    Props,
    Assets,
    Templates,
    RenderQueue,
}

/// Complete Studio Mode state and live preview controller backed by `SharedProjectSession`.
pub struct CutStudioApp {
    pub session: SharedProjectSession,
    pub project_composition_id: String,
    pub entry_path: String,
    pub root_dir: Option<PathBuf>,
    pub compositions: Vec<CompositionMeta>,
    pub active_export_id: Option<String>,
    pub collapsed_folders: BTreeSet<String>,
    pub current_frame: u64,
    pub in_frame: u64,
    pub out_frame: u64,
    pub is_playing: bool,
    pub looping: bool,
    pub playback_rate: f64,
    pub fractional_frame_accum: f64,
    pub zoom: f32,
    pub pan_offset: Vec2,
    pub show_rulers: bool,
    pub show_guides: bool,
    pub active_props: Value,
    pub sequence_spans: Vec<SequenceSpan>,
    pub selected_sequence_index: Option<usize>,
    pub right_tab: StudioRightTab,
    pub asset_search: String,
    pub public_assets: Vec<PublicAssetEntry>,
    pub last_static_file_snippet: Option<String>,
    pub render_queue: Vec<StudioRenderJob>,
    pub hot_reloader: Option<CompositionHotReloader>,
    pub last_error_overlay: Option<String>,
    pub last_status_message: Option<String>,
    pub last_rendered_rgba: Option<(u32, u32, Vec<u8>)>,
    pub last_rendered_key: Option<String>,
    preview_texture: Option<TextureHandle>,
    compiled_cache: Option<CompiledComposition>,
    fonts: FontManager,
    prefetch_cache: AssetPrefetchCache,
}

impl CutStudioApp {
    /// Creates a Studio Mode instance from an existing `SharedProjectSession` and composition workspace ID.
    #[must_use]
    pub fn from_session(
        session: SharedProjectSession,
        project_composition_id: impl Into<String>,
    ) -> Self {
        let project_composition_id = project_composition_id.into();
        let tl = session.timeline_snapshot();
        let (entry_path, root_dir, initial_props) = tl
            .compositions
            .get(&project_composition_id)
            .map(|c| {
                (
                    c.entry_path.clone(),
                    c.root_dir.as_ref().map(PathBuf::from),
                    c.props.clone(),
                )
            })
            .unwrap_or_else(|| ("src/index.tsx".to_string(), None, json!({})));

        let mut app = Self {
            session,
            project_composition_id,
            entry_path,
            root_dir,
            compositions: Vec::new(),
            active_export_id: None,
            collapsed_folders: BTreeSet::new(),
            current_frame: 0,
            in_frame: 0,
            out_frame: 89,
            is_playing: false,
            looping: true,
            playback_rate: 1.0,
            fractional_frame_accum: 0.0,
            zoom: 1.0,
            pan_offset: Vec2::ZERO,
            show_rulers: true,
            show_guides: true,
            active_props: initial_props,
            sequence_spans: Vec::new(),
            selected_sequence_index: None,
            right_tab: StudioRightTab::Props,
            asset_search: String::new(),
            public_assets: Vec::new(),
            last_static_file_snippet: None,
            render_queue: Vec::new(),
            hot_reloader: None,
            last_error_overlay: None,
            last_status_message: None,
            last_rendered_rgba: None,
            last_rendered_key: None,
            preview_texture: None,
            compiled_cache: None,
            fonts: FontManager::new(false, None),
            prefetch_cache: AssetPrefetchCache::default(),
        };

        if let Some(ref root) = app.root_dir {
            app.prefetch_cache = AssetPrefetchCache::default().with_static_root(root);
        }
        app.refresh_public_assets();
        app.recompile_from_session();
        app
    }

    /// Creates a Studio Mode instance watching a composition entry file on disk with `notify` hot reload.
    pub fn from_entry_file(
        session: SharedProjectSession,
        entry_file: &Path,
        initial_props: Value,
    ) -> Result<Self, String> {
        let canonical = entry_file
            .canonicalize()
            .unwrap_or_else(|_| entry_file.to_path_buf());
        let parent = canonical
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let root_dir = if parent.file_name().and_then(|s| s.to_str()) == Some("src") {
            parent
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| parent.clone())
        } else {
            parent.clone()
        };
        let rel_entry = canonical
            .strip_prefix(&root_dir)
            .unwrap_or(&canonical)
            .to_string_lossy()
            .replace('\\', "/");
        let source = std::fs::read_to_string(&canonical)
            .map_err(|e| format!("Failed reading '{}': {e}", canonical.display()))?;

        let mut source_files = BTreeMap::new();
        source_files.insert(rel_entry.clone(), source);
        let project_id = "studio_main".to_string();

        session
            .execute_as(
                EditActor::Human,
                &Command::CreateComposition {
                    id: project_id.clone(),
                    entry_path: rel_entry.clone(),
                    source_files,
                    composition_id: None,
                    props: initial_props.clone(),
                    root_dir: Some(root_dir.to_string_lossy().to_string()),
                },
                false,
                None,
            )
            .map_err(|e| e.message)?;

        let mut app = Self::from_session(session, project_id);
        match CompositionHotReloader::watch(
            &root_dir,
            &rel_entry,
            RuntimeConfig::default(),
            app.active_props.clone(),
        ) {
            Ok(reloader) => {
                app.hot_reloader = Some(reloader);
            }
            Err(err) => {
                app.last_error_overlay = Some(err.to_string());
            }
        }
        Ok(app)
    }

    /// Scans `<root_dir>/public/` recursively for project assets usable via `staticFile(...)`.
    pub fn refresh_public_assets(&mut self) {
        self.public_assets.clear();
        let Some(ref root) = self.root_dir else {
            return;
        };
        let public_dir = root.join("public");
        if !public_dir.is_dir() {
            return;
        }
        let mut stack = vec![public_dir.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.is_file() {
                    let rel = path
                        .strip_prefix(&public_dir)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    let extension = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    self.public_assets.push(PublicAssetEntry {
                        relative_path: rel,
                        full_path: path,
                        size_bytes,
                        extension,
                    });
                }
            }
        }
        self.public_assets
            .sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    }

    /// Copies a dropped or chosen external file into `<root_dir>/public/`, refreshes the asset
    /// list, and registers it via `Command::RegisterAsset` on `SharedProjectSession`.
    pub fn import_public_asset(&mut self, source_file: &Path) -> Result<PublicAssetEntry, String> {
        let root = self.root_dir.clone().ok_or_else(|| {
            "Studio project has no root_dir configured for public/ assets.".to_string()
        })?;
        let public_dir = root.join("public");
        std::fs::create_dir_all(&public_dir)
            .map_err(|e| format!("Failed creating public/ directory: {e}"))?;

        let file_name = source_file
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "Invalid asset filename.".to_string())?;
        if file_name.contains("..") || file_name.contains('/') || file_name.contains('\\') {
            return Err("Asset filename must not contain path separators or '..'.".to_string());
        }
        let dest = public_dir.join(file_name);
        std::fs::copy(source_file, &dest)
            .map_err(|e| format!("Failed copying asset into public/: {e}"))?;

        let size_bytes = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
        let extension = dest
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let entry = PublicAssetEntry {
            relative_path: file_name.to_string(),
            full_path: dest.clone(),
            size_bytes,
            extension,
        };

        let asset_id = format!(
            "public_{}",
            file_name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect::<String>()
        );
        let _ = self.session.execute_as(
            EditActor::Human,
            &Command::RegisterAsset {
                id: asset_id,
                path: dest.to_string_lossy().to_string(),
                duration_frames: self.out_frame.saturating_add(1).max(30),
                width: self.active_meta().map_or(1920, |m| m.width),
                height: self.active_meta().map_or(1080, |m| m.height),
                fps: self
                    .active_meta()
                    .map_or(30, |m| m.fps.round().max(1.0) as u32),
            },
            false,
            None,
        );

        self.refresh_public_assets();
        self.last_static_file_snippet = Some(format!("staticFile(\"{}\")", entry.relative_path));
        self.last_status_message = Some(format!("Imported public/{}", entry.relative_path));
        Ok(entry)
    }

    /// Recompiles the active composition workspace from `SharedProjectSession`, preserving frame
    /// and props and retaining the last-good bundle + error overlay on compilation error.
    pub fn recompile_from_session(&mut self) {
        let tl = self.session.timeline_snapshot();
        let Some(proj) = tl.compositions.get(&self.project_composition_id) else {
            return;
        };
        self.entry_path = proj.entry_path.clone();
        if let Some(entry_src) = proj.source_files.get(&proj.entry_path) {
            self.sequence_spans = extract_sequence_spans(entry_src);
        }

        match CompiledComposition::from_virtual_files(
            &proj.entry_path,
            &proj.source_files,
            proj.root_dir.as_deref().map(Path::new),
            RuntimeConfig::default(),
        ) {
            Ok(compiled) => match compiled.list_compositions(&self.active_props) {
                Ok(list) => {
                    self.compositions = list;
                    if self.active_export_id.is_none()
                        || !self
                            .compositions
                            .iter()
                            .any(|m| Some(m.id.as_str()) == self.active_export_id.as_deref())
                    {
                        self.active_export_id = self.compositions.first().map(|m| m.id.clone());
                    }
                    if let Some(meta) = self.active_meta().cloned() {
                        self.out_frame = meta.duration_in_frames.saturating_sub(1);
                        self.in_frame = self.in_frame.min(self.out_frame);
                        self.current_frame = self.current_frame.min(self.out_frame);
                        if self.active_props.as_object().is_some_and(Map::is_empty) {
                            self.active_props = meta.default_props.clone();
                        }
                    }
                    self.compiled_cache = Some(compiled);
                    self.last_error_overlay = None;
                    self.last_rendered_key = None;
                }
                Err(err) => {
                    self.last_error_overlay = Some(err.to_string());
                }
            },
            Err(err) => {
                self.last_error_overlay = Some(err.to_string());
            }
        }
    }

    /// Polls the live filesystem watcher (`notify`) and hot-reloads while preserving frame and
    /// props; keeps the last-good bundle active and displays the source-mapped error overlay on failure.
    pub fn poll_hot_reload(&mut self) -> HotReloadOutcome {
        let outcome = match self.hot_reloader.as_mut() {
            Some(reloader) => {
                reloader.set_frame(self.current_frame);
                reloader.set_props(self.active_props.clone());
                reloader.set_composition_id(self.active_export_id.clone());
                reloader.poll_reload()
            }
            None => return HotReloadOutcome::Unchanged,
        };
        self.apply_hot_reload_outcome(outcome)
    }

    /// Triggers an immediate deterministic reload from disk (used both for manual Reload and tests).
    pub fn force_hot_reload_now(&mut self) -> HotReloadOutcome {
        let outcome = match self.hot_reloader.as_mut() {
            Some(reloader) => {
                reloader.set_frame(self.current_frame);
                reloader.set_props(self.active_props.clone());
                reloader.set_composition_id(self.active_export_id.clone());
                reloader.reload_now()
            }
            None => {
                self.recompile_from_session();
                return match &self.last_error_overlay {
                    Some(err) => HotReloadOutcome::KeptLastGood { error: err.clone() },
                    None => HotReloadOutcome::Reloaded { revision: 1 },
                };
            }
        };
        self.apply_hot_reload_outcome(outcome)
    }

    fn apply_hot_reload_outcome(&mut self, outcome: HotReloadOutcome) -> HotReloadOutcome {
        match &outcome {
            HotReloadOutcome::Reloaded { revision } => {
                if let Some(ref reloader) = self.hot_reloader {
                    let compiled = reloader.active_composition().clone();
                    if let Ok(list) = compiled.list_compositions(&self.active_props) {
                        self.compositions = list;
                    }
                    self.compiled_cache = Some(compiled);
                    if let Some(ref root) = self.root_dir {
                        let entry_disk = root.join(&self.entry_path);
                        if let Ok(src) = std::fs::read_to_string(&entry_disk) {
                            self.sequence_spans = extract_sequence_spans(&src);
                            let _ = self.session.execute_as(
                                EditActor::Human,
                                &Command::WriteFile {
                                    composition_id: self.project_composition_id.clone(),
                                    path: self.entry_path.clone(),
                                    content: src,
                                },
                                false,
                                None,
                            );
                        }
                    }
                }
                self.last_error_overlay = None;
                self.last_rendered_key = None;
                self.last_status_message = Some(format!("Hot reloaded rev {revision}"));
            }
            HotReloadOutcome::KeptLastGood { error } => {
                self.last_error_overlay = Some(error.clone());
            }
            HotReloadOutcome::Unchanged => {}
        }
        outcome
    }

    /// Returns the currently selected `CompositionMeta`, if any.
    #[must_use]
    pub fn active_meta(&self) -> Option<&CompositionMeta> {
        let target = self.active_export_id.as_deref();
        self.compositions
            .iter()
            .find(|c| Some(c.id.as_str()) == target)
            .or_else(|| self.compositions.first())
    }

    /// Selects a composition by export ID and resets props/in-out range to that composition's defaults.
    pub fn select_composition(&mut self, export_id: &str) {
        if let Some(meta) = self
            .compositions
            .iter()
            .find(|c| c.id == export_id)
            .cloned()
        {
            self.active_export_id = Some(meta.id.clone());
            self.active_props = meta.default_props.clone();
            self.in_frame = 0;
            self.out_frame = meta.duration_in_frames.saturating_sub(1);
            self.current_frame = self.current_frame.min(self.out_frame);
            self.last_rendered_key = None;
            let _ = self.commit_props_to_session();
        }
    }

    /// Commits `self.active_props` through `Command::SetCompositionProps` on `SharedProjectSession`.
    pub fn commit_props_to_session(&mut self) -> Result<(), String> {
        if let Some(schema) = self.active_meta().and_then(|m| m.schema.as_ref()) {
            if let Err(err) = validate_props_against_schema(&self.active_props, schema) {
                self.last_status_message = Some(format!("Schema validation: {err}"));
                return Err(err.to_string());
            }
        }
        self.session
            .execute_as(
                EditActor::Human,
                &Command::SetCompositionProps {
                    composition_id: self.project_composition_id.clone(),
                    props: self.active_props.clone(),
                    export_id: self.active_export_id.clone(),
                },
                false,
                None,
            )
            .map_err(|e| e.message)?;
        self.last_rendered_key = None;
        Ok(())
    }

    /// Safely writes the current `active_props` back into `defaultProps={{...}}` inside the entry
    /// TSX source via `cut_comp::write_back_default_props`, commits through `Command::WriteFile`,
    /// and syncs to disk if `root_dir` is set.
    pub fn write_back_props_to_source(&mut self) -> Result<String, String> {
        let tl = self.session.timeline_snapshot();
        let src = tl
            .compositions
            .get(&self.project_composition_id)
            .and_then(|c| c.source_files.get(&self.entry_path))
            .cloned()
            .ok_or_else(|| "Entry source file not found in session.".to_string())?;
        let updated =
            write_back_default_props(&src, self.active_export_id.as_deref(), &self.active_props)
                .map_err(|e| e.to_string())?;
        self.commit_entry_source_update(updated.clone())?;
        self.last_status_message = Some("Wrote active props back to defaultProps in source".into());
        Ok(updated)
    }

    /// Rewrites a `<Sequence>` tag's `from` and `durationInFrames` attributes back to TSX source
    /// and commits through `Command::WriteFile` (undoable & MCP-synced).
    pub fn update_sequence_timing(
        &mut self,
        sequence_index: usize,
        new_from: i64,
        new_duration_in_frames: Option<u64>,
    ) -> Result<String, String> {
        let tl = self.session.timeline_snapshot();
        let src = tl
            .compositions
            .get(&self.project_composition_id)
            .and_then(|c| c.source_files.get(&self.entry_path))
            .cloned()
            .ok_or_else(|| "Entry source file not found in session.".to_string())?;
        let updated =
            write_back_sequence_timing(&src, sequence_index, new_from, new_duration_in_frames)
                .map_err(|e| e.to_string())?;
        self.commit_entry_source_update(updated.clone())?;
        self.last_status_message = Some(format!(
            "Updated Sequence #{sequence_index}: from={new_from}, duration={new_duration_in_frames:?}"
        ));
        Ok(updated)
    }

    /// Instantiates one of the 13 built-in templates into the active Studio session via
    /// `Command::CreateComposition`.
    pub fn load_template(&mut self, template_id: &str) -> Result<(), String> {
        let tpl = get_template(template_id)
            .ok_or_else(|| format!("Unknown template '{template_id}'."))?;
        let new_id = format!("tpl_{}", tpl.id.replace('-', "_"));
        self.session
            .execute_as(
                EditActor::Human,
                &Command::CreateComposition {
                    id: new_id.clone(),
                    entry_path: tpl.entry_path.clone(),
                    source_files: tpl.source_files.clone(),
                    composition_id: Some(tpl.composition_id.clone()),
                    props: tpl.default_props.clone(),
                    root_dir: self
                        .root_dir
                        .as_ref()
                        .map(|p| p.to_string_lossy().to_string()),
                },
                false,
                None,
            )
            .map_err(|e| e.message)?;
        self.project_composition_id = new_id;
        self.entry_path = tpl.entry_path;
        self.active_export_id = Some(tpl.composition_id);
        self.active_props = json!({});
        self.current_frame = 0;
        self.recompile_from_session();
        self.last_status_message = Some(format!("Loaded template '{}'", tpl.name));
        Ok(())
    }

    fn commit_entry_source_update(&mut self, updated: String) -> Result<(), String> {
        self.session
            .execute_as(
                EditActor::Human,
                &Command::WriteFile {
                    composition_id: self.project_composition_id.clone(),
                    path: self.entry_path.clone(),
                    content: updated.clone(),
                },
                false,
                None,
            )
            .map_err(|e| e.message)?;
        if let Some(ref root) = self.root_dir {
            let disk_path = root.join(&self.entry_path);
            if let Some(parent) = disk_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&disk_path, &updated);
        }
        self.recompile_from_session();
        Ok(())
    }

    /// Advances playback by `dt_secs` respecting `playback_rate`, `[in_frame, out_frame]`, and `looping`.
    pub fn step_playback(&mut self, dt_secs: f64) {
        if !self.is_playing || !dt_secs.is_finite() || dt_secs <= 0.0 {
            return;
        }
        let fps = self.active_meta().map_or(30.0, |m| m.fps.max(1.0));
        self.fractional_frame_accum += dt_secs * fps * self.playback_rate.max(0.05);
        let delta = self.fractional_frame_accum.floor() as u64;
        if delta == 0 {
            return;
        }
        self.fractional_frame_accum -= delta as f64;
        let span = self
            .out_frame
            .saturating_sub(self.in_frame)
            .saturating_add(1)
            .max(1);
        let next = self.current_frame.saturating_add(delta);
        if next > self.out_frame {
            if self.looping {
                let offset = (next - self.in_frame) % span;
                self.current_frame = self.in_frame + offset;
            } else {
                self.current_frame = self.out_frame;
                self.is_playing = false;
            }
        } else {
            self.current_frame = next;
        }
    }

    /// Renders the active composition frame into `self.last_rendered_rgba` (cached by frame + props key).
    pub fn ensure_preview_rendered(&mut self, max_preview_dim: u32) {
        let Some(ref compiled) = self.compiled_cache else {
            return;
        };
        let meta = self.active_meta().cloned().unwrap_or(CompositionMeta {
            id: "Main".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            duration_in_frames: 90,
            default_props: json!({}),
            schema: None,
            folder: None,
            is_still: false,
        });
        let props_str = serde_json::to_string(&self.active_props).unwrap_or_default();
        let key = format!(
            "{}:{}:{}:{}",
            self.project_composition_id, meta.id, self.current_frame, props_str
        );
        if self.last_rendered_key.as_deref() == Some(key.as_str()) {
            return;
        }

        let max_side = meta.width.max(meta.height).max(1);
        let scale = if max_side > max_preview_dim {
            f64::from(max_preview_dim) / f64::from(max_side)
        } else {
            1.0
        };
        let pw = ((f64::from(meta.width) * scale).round() as u32).max(16);
        let ph = ((f64::from(meta.height) * scale).round() as u32).max(16);
        let cfg = VideoConfig {
            id: meta.id.clone(),
            width: pw,
            height: ph,
            fps: meta.fps,
            duration_in_frames: meta.duration_in_frames,
        };
        match render_compiled_frame(
            compiled,
            &CompiledFrameParams {
                composition_id: Some(&meta.id),
                frame: self.current_frame,
                input_props: &self.active_props,
                config_override: Some(&cfg),
            },
            &mut self.fonts,
            &mut self.prefetch_cache,
            None,
        ) {
            Ok(rendered) => {
                self.last_rendered_rgba = Some((
                    rendered.image.width,
                    rendered.image.height,
                    rendered.image.rgba,
                ));
                self.last_rendered_key = Some(key);
            }
            Err(err) => {
                self.last_error_overlay = Some(err.to_string());
            }
        }
    }

    /// Renders the complete Remotion-style Studio Mode UI onto an `egui::Context`.
    pub fn render_ui(&mut self, ctx: &egui::Context) {
        apply_cut_theme(ctx);
        self.poll_hot_reload();
        self.ensure_preview_rendered(480);

        // Top Studio bar
        egui::TopBottomPanel::top("studio_top_bar")
            .frame(root_canvas_frame())
            .show(ctx, |ui| {
                floating_panel_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("CUT STUDIO").strong().color(TEXT));
                        ui.separator();
                        let active_label =
                            self.active_export_id.as_deref().unwrap_or("No Composition");
                        ui.label(RichText::new(active_label).color(TEXT_DIM));
                        ui.separator();

                        let play_label = if self.is_playing { "Pause" } else { "Play" };
                        if accent_action_button(ui, play_label).clicked() {
                            self.is_playing = !self.is_playing;
                        }
                        if ui.selectable_label(self.looping, "Loop").clicked() {
                            self.looping = !self.looping;
                        }
                        for rate in [0.25, 0.5, 1.0, 1.5, 2.0] {
                            let sel = (self.playback_rate - rate).abs() < 0.01;
                            if ui.selectable_label(sel, format!("{rate}x")).clicked() {
                                self.playback_rate = rate;
                            }
                        }
                        ui.separator();
                        if ui.selectable_label(self.show_rulers, "Rulers").clicked() {
                            self.show_rulers = !self.show_rulers;
                        }
                        if ui.selectable_label(self.show_guides, "Guides").clicked() {
                            self.show_guides = !self.show_guides;
                        }
                        if ui.button("Reload").clicked() {
                            let _ = self.force_hot_reload_now();
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if accent_action_button(ui, "Export").clicked() {
                                let comp_id = self
                                    .active_export_id
                                    .clone()
                                    .unwrap_or_else(|| "Main".into());
                                let idx = self.render_queue.len() + 1;
                                self.render_queue.push(StudioRenderJob {
                                    id: format!("studio_job_{idx}"),
                                    composition_id: comp_id.clone(),
                                    output_path: format!("out/{comp_id}.mp4"),
                                    codec: "h264".into(),
                                    frame_range: (self.in_frame, self.out_frame),
                                    status: "Queued".into(),
                                    progress: 0.0,
                                });
                                self.right_tab = StudioRightTab::RenderQueue;
                            }
                            if let Some(ref msg) = self.last_status_message {
                                ui.label(RichText::new(msg).color(TEXT_DIM));
                            }
                        });
                    });
                });
            });

        // Left Composition & Folder Tree Sidebar
        egui::SidePanel::left("studio_comp_sidebar")
            .default_width(240.0)
            .resizable(true)
            .frame(root_canvas_frame())
            .show(ctx, |ui| {
                floating_panel_frame().show(ui, |ui| {
                    self.render_composition_sidebar(ui);
                });
            });

        // Right Props / Assets / Templates / Render Queue Panel
        egui::SidePanel::right("studio_right_panel")
            .default_width(320.0)
            .resizable(true)
            .frame(root_canvas_frame())
            .show(ctx, |ui| {
                floating_panel_frame().show(ui, |ui| {
                    self.render_right_inspector(ui);
                });
            });

        // Bottom In-Composition Sequence Timeline
        egui::TopBottomPanel::bottom("studio_sequence_timeline")
            .default_height(210.0)
            .resizable(true)
            .frame(root_canvas_frame())
            .show(ctx, |ui| {
                floating_panel_frame().show(ui, |ui| {
                    self.render_in_composition_timeline(ui);
                });
            });

        // Center Studio Canvas Viewport (with direct prop handles + rulers/guides + error overlay)
        egui::CentralPanel::default()
            .frame(root_canvas_frame())
            .show(ctx, |ui| {
                floating_panel_frame().show(ui, |ui| {
                    self.render_studio_viewport(ctx, ui);
                });
            });
    }

    fn render_composition_sidebar(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Compositions").strong().color(TEXT));
        ui.separator();

        // Group compositions by Folder path
        let mut by_folder: BTreeMap<String, Vec<CompositionMeta>> = BTreeMap::new();
        for comp in &self.compositions {
            let folder = comp.folder.clone().unwrap_or_else(|| "Root".to_string());
            by_folder.entry(folder).or_default().push(comp.clone());
        }

        let mut select_target: Option<String> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (folder, items) in by_folder {
                let collapsed = self.collapsed_folders.contains(&folder);
                let header = if collapsed {
                    format!("▸ {folder}")
                } else {
                    format!("▾ {folder}")
                };
                if ui.button(RichText::new(header).color(TEXT_DIM)).clicked() {
                    if collapsed {
                        self.collapsed_folders.remove(&folder);
                    } else {
                        self.collapsed_folders.insert(folder.clone());
                    }
                }
                if !collapsed {
                    for comp in items {
                        let is_selected =
                            self.active_export_id.as_deref() == Some(comp.id.as_str());
                        let tag = if comp.is_still { "Still" } else { "Comp" };
                        let label = format!(
                            "  [{tag}] {} ({}x{}, {}f)",
                            comp.id, comp.width, comp.height, comp.duration_in_frames
                        );
                        let text =
                            RichText::new(label).color(if is_selected { TEXT } else { TEXT_DIM });
                        let resp = ui.selectable_label(is_selected, text);
                        if resp.clicked() {
                            select_target = Some(comp.id.clone());
                        }
                    }
                }
            }
        });

        if let Some(id) = select_target {
            self.select_composition(&id);
        }
    }

    fn render_studio_viewport(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Studio Preview").strong().color(TEXT));
            ui.separator();
            ui.label(RichText::new(format!("Zoom: {:.0}%", self.zoom * 100.0)).color(TEXT_DIM));
            if ui.button("-").clicked() {
                self.zoom = (self.zoom - 0.15).clamp(0.25, 4.0);
            }
            if ui.button("100%").clicked() {
                self.zoom = 1.0;
                self.pan_offset = Vec2::ZERO;
            }
            if ui.button("+").clicked() {
                self.zoom = (self.zoom + 0.15).clamp(0.25, 4.0);
            }
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "Frame {} / [{}-{}]",
                    self.current_frame, self.in_frame, self.out_frame
                ))
                .monospace()
                .color(TEXT_DIM),
            );
        });
        ui.add_space(4.0);

        let avail = ui.available_size().max(Vec2::new(240.0, 180.0));
        let (viewport_rect, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let painter = ui.painter_at(viewport_rect);
        painter.rect_filled(viewport_rect, CornerRadius::same(CONTROL_RADIUS), BG);

        if resp.dragged_by(egui::PointerButton::Middle) {
            self.pan_offset += resp.drag_delta();
        }

        // Compute letterboxed composition canvas rect
        let (comp_w, comp_h) = self.active_meta().map_or((1920.0f32, 1080.0f32), |m| {
            (m.width as f32, m.height as f32)
        });
        let pad = if self.show_rulers { 24.0 } else { 8.0 };
        let inner = viewport_rect.shrink(pad);
        let fit = (inner.width() / comp_w.max(1.0)).min(inner.height() / comp_h.max(1.0));
        let draw_size = Vec2::new(comp_w * fit * self.zoom, comp_h * fit * self.zoom);
        let canvas_rect = Rect::from_center_size(inner.center() + self.pan_offset, draw_size);

        // Upload RGBA preview image to egui texture
        if let Some((w, h, ref rgba)) = self.last_rendered_rgba {
            let color_image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba);
            match self.preview_texture.as_mut() {
                Some(tex) => tex.set(color_image, TextureOptions::LINEAR),
                None => {
                    self.preview_texture = Some(ctx.load_texture(
                        "studio_preview_tex",
                        color_image,
                        TextureOptions::LINEAR,
                    ));
                }
            }
        }
        if let Some(ref tex) = self.preview_texture {
            painter.image(
                tex.id(),
                canvas_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        painter.rect_stroke(
            canvas_rect,
            CornerRadius::same(2),
            Stroke::new(1.0_f32, LINE),
            egui::StrokeKind::Outside,
        );

        // Rulers & Guides
        if self.show_rulers {
            let top_ruler = Rect::from_min_max(
                viewport_rect.min,
                Pos2::new(viewport_rect.right(), viewport_rect.top() + 18.0),
            );
            painter.rect_filled(top_ruler, CornerRadius::ZERO, PANEL);
            let left_ruler = Rect::from_min_max(
                Pos2::new(viewport_rect.left(), viewport_rect.top() + 18.0),
                Pos2::new(viewport_rect.left() + 18.0, viewport_rect.bottom()),
            );
            painter.rect_filled(left_ruler, CornerRadius::ZERO, PANEL);
        }
        if self.show_guides {
            let c = canvas_rect.center();
            painter.line_segment(
                [
                    Pos2::new(c.x, canvas_rect.top()),
                    Pos2::new(c.x, canvas_rect.bottom()),
                ],
                Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(0x8F, 0x8F, 0x8F, 80),
                ),
            );
            painter.line_segment(
                [
                    Pos2::new(canvas_rect.left(), c.y),
                    Pos2::new(canvas_rect.right(), c.y),
                ],
                Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(0x8F, 0x8F, 0x8F, 80),
                ),
            );
        }

        // Visual canvas handle bound directly to numeric `x`/`y` (or `offsetX`/`offsetY`) props
        let prop_pair = self.active_props.as_object().and_then(|map| {
            if let (Some(x), Some(y)) = (
                map.get("x").and_then(Value::as_f64),
                map.get("y").and_then(Value::as_f64),
            ) {
                Some(("x", "y", x, y))
            } else if let (Some(x), Some(y)) = (
                map.get("offsetX").and_then(Value::as_f64),
                map.get("offsetY").and_then(Value::as_f64),
            ) {
                Some(("offsetX", "offsetY", x, y))
            } else {
                None
            }
        });
        if let Some((kx, ky, px, py)) = prop_pair {
            let hx = canvas_rect.left() + (px as f32 / comp_w.max(1.0)) * canvas_rect.width();
            let hy = canvas_rect.top() + (py as f32 / comp_h.max(1.0)) * canvas_rect.height();
            let handle_pos = Pos2::new(hx, hy);
            let handle_rect = Rect::from_center_size(handle_pos, Vec2::splat(16.0));
            let handle_resp = ui.interact(
                handle_rect,
                egui::Id::new("studio_prop_xy_handle"),
                Sense::drag(),
            );
            painter.circle_filled(handle_pos, 6.5, ACCENT);
            painter.circle_stroke(handle_pos, 6.5, Stroke::new(1.5_f32, TEXT));
            if handle_resp.dragged() {
                let d = handle_resp.drag_delta();
                let new_x = (px
                    + f64::from(d.x) / f64::from(canvas_rect.width().max(1.0)) * f64::from(comp_w))
                .round();
                let new_y = (py
                    + f64::from(d.y) / f64::from(canvas_rect.height().max(1.0))
                        * f64::from(comp_h))
                .round();
                if let Some(obj) = self.active_props.as_object_mut() {
                    obj.insert(kx.to_string(), json!(new_x));
                    obj.insert(ky.to_string(), json!(new_y));
                }
                let _ = self.commit_props_to_session();
            }
        }

        // Source-mapped Hot-Reload Error Overlay (non-blocking over last-good frame)
        if let Some(ref err_msg) = self.last_error_overlay {
            let overlay_rect = Rect::from_min_max(
                Pos2::new(viewport_rect.left() + 16.0, viewport_rect.bottom() - 108.0),
                Pos2::new(viewport_rect.right() - 16.0, viewport_rect.bottom() - 16.0),
            );
            painter.rect_filled(overlay_rect, CornerRadius::same(CONTROL_RADIUS), PANEL);
            painter.rect_stroke(
                overlay_rect,
                CornerRadius::same(CONTROL_RADIUS),
                Stroke::new(1.5_f32, ACCENT),
                egui::StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(overlay_rect.left() + 12.0, overlay_rect.top() + 16.0),
                egui::Align2::LEFT_TOP,
                "Compile / Runtime Error (showing last-good frame)",
                egui::FontId::proportional(13.0),
                ACCENT,
            );
            painter.text(
                Pos2::new(overlay_rect.left() + 12.0, overlay_rect.top() + 38.0),
                egui::Align2::LEFT_TOP,
                err_msg,
                egui::FontId::monospace(11.5),
                TEXT,
            );
        }
    }

    fn render_in_composition_timeline(&mut self, ui: &mut Ui) {
        let total = self
            .active_meta()
            .map_or(90u64, |m| m.duration_in_frames.max(1));
        let fps = self
            .active_meta()
            .map_or(30u32, |m| m.fps.round().max(1.0) as u32);

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("In-Composition Timeline")
                    .strong()
                    .color(TEXT),
            );
            ui.separator();
            ui.label(RichText::new("In:").color(TEXT_DIM));
            let mut in_f = self.in_frame as i64;
            if ui
                .add(egui::DragValue::new(&mut in_f).range(0..=(total.saturating_sub(1) as i64)))
                .changed()
            {
                self.in_frame = (in_f.max(0) as u64).min(self.out_frame);
            }
            ui.label(RichText::new("Out:").color(TEXT_DIM));
            let mut out_f = self.out_frame as i64;
            if ui
                .add(egui::DragValue::new(&mut out_f).range(0..=(total.saturating_sub(1) as i64)))
                .changed()
            {
                self.out_frame = (out_f.max(0) as u64).max(self.in_frame);
            }
            ui.separator();
            let mut frame_f64 = self.current_frame as f64;
            if accent_slider(ui, &mut frame_f64, 0.0, (total - 1) as f64, 220.0).changed() {
                self.current_frame = frame_f64.round() as u64;
            }
        });
        ui.add_space(4.0);

        let width = ui.available_width().max(320.0);
        let row_h = 26.0f32;
        let ruler_h = 22.0f32;
        let lane_count = self.sequence_spans.len().max(1) as f32;
        let total_h = (ruler_h + lane_count * (row_h + 4.0) + 12.0).max(96.0);
        let (tl_rect, tl_resp) =
            ui.allocate_exact_size(Vec2::new(width, total_h), Sense::click_and_drag());
        let painter = ui.painter_at(tl_rect);
        painter.rect_filled(tl_rect, CornerRadius::same(CONTROL_RADIUS), BG);

        let label_col_w = 140.0f32;
        let track_left = tl_rect.left() + label_col_w;
        let track_w = (tl_rect.width() - label_col_w - 8.0).max(64.0);
        let px_per_frame = track_w / (total as f32);

        // Scrub playhead on click/drag in ruler
        if (tl_resp.clicked() || tl_resp.dragged()) && tl_resp.interact_pointer_pos().is_some() {
            if let Some(pos) = tl_resp.interact_pointer_pos() {
                if pos.x >= track_left {
                    let f = ((pos.x - track_left) / px_per_frame.max(0.01)).round() as i64;
                    self.current_frame = f.clamp(0, (total - 1) as i64) as u64;
                }
            }
        }

        // In/Out shaded range bar
        let in_x = track_left + self.in_frame as f32 * px_per_frame;
        let out_x = track_left + (self.out_frame + 1) as f32 * px_per_frame;
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(in_x, tl_rect.top()),
                Pos2::new(out_x, tl_rect.top() + ruler_h),
            ),
            CornerRadius::ZERO,
            RAISED,
        );

        let mut pending_seq_edit: Option<(usize, i64, Option<u64>)> = None;
        for (i, span) in self.sequence_spans.iter().enumerate() {
            let y = tl_rect.top() + ruler_h + 4.0 + i as f32 * (row_h + 4.0);
            let label = span
                .name
                .clone()
                .unwrap_or_else(|| format!("Sequence {}", span.index));
            painter.text(
                Pos2::new(tl_rect.left() + 8.0, y + row_h * 0.5),
                egui::Align2::LEFT_CENTER,
                &label,
                egui::FontId::proportional(12.0),
                TEXT_DIM,
            );

            let dur = span.duration_in_frames.unwrap_or(total);
            let x0 = track_left + (span.from.max(0) as f32) * px_per_frame;
            let x1 = (x0 + (dur as f32) * px_per_frame).max(x0 + 18.0);
            let bar_rect = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + row_h));
            let selected = self.selected_sequence_index == Some(span.index);
            painter.rect_filled(
                bar_rect,
                CornerRadius::same(CLIP_RADIUS),
                clip_fill_color(CLIP_COMP),
            );
            painter.rect_stroke(
                bar_rect,
                CornerRadius::same(CLIP_RADIUS),
                Stroke::new(
                    if selected { 1.5_f32 } else { 1.0_f32 },
                    if selected {
                        ACCENT
                    } else {
                        clip_border_color(CLIP_COMP)
                    },
                ),
                egui::StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(bar_rect.left() + 6.0, bar_rect.center().y),
                egui::Align2::LEFT_CENTER,
                format!("from:{} dur:{}", span.from, dur),
                egui::FontId::monospace(10.5),
                TEXT,
            );

            let bar_resp = ui.interact(
                bar_rect,
                egui::Id::new(("studio_seq_bar", span.index)),
                Sense::click_and_drag(),
            );
            if bar_resp.clicked() {
                self.selected_sequence_index = Some(span.index);
            }
            if bar_resp.drag_stopped() {
                let delta_frames =
                    (bar_resp.drag_delta().x / px_per_frame.max(0.01)).round() as i64;
                if delta_frames != 0 {
                    pending_seq_edit = Some((
                        span.index,
                        (span.from + delta_frames).max(0),
                        span.duration_in_frames,
                    ));
                }
            }
        }

        // Playhead pill + vertical line
        let ph_x = track_left + self.current_frame as f32 * px_per_frame;
        let secs = self.current_frame / u64::from(fps);
        let rem_f = self.current_frame % u64::from(fps);
        let tc = format!("00:{:02}:{:02}:{:02}", secs / 60, secs % 60, rem_f);
        paint_playhead_pill(&painter, ph_x, tl_rect.top(), tl_rect.bottom(), &tc);

        // Numeric nudge controls for the selected Sequence (deterministic write-back to TSX source)
        if let Some(sel_idx) = self.selected_sequence_index {
            if let Some(span) = self.sequence_spans.get(sel_idx).cloned() {
                ui.add_space(GUTTER_F32 * 0.5);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Selected Sequence #{}:", span.index))
                            .color(TEXT_DIM),
                    );
                    let mut from_val = span.from;
                    let mut dur_val = span.duration_in_frames.unwrap_or(total) as i64;
                    let mut changed = false;
                    ui.label("from");
                    changed |= ui
                        .add(egui::DragValue::new(&mut from_val).range(0..=100_000))
                        .changed();
                    ui.label("durationInFrames");
                    changed |= ui
                        .add(egui::DragValue::new(&mut dur_val).range(1..=100_000))
                        .changed();
                    if changed {
                        pending_seq_edit =
                            Some((span.index, from_val, Some(dur_val.max(1) as u64)));
                    }
                });
            }
        }

        if let Some((idx, new_from, new_dur)) = pending_seq_edit {
            let _ = self.update_sequence_timing(idx, new_from, new_dur);
        }
    }

    fn render_right_inspector(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if tab_button(ui, "Props", self.right_tab == StudioRightTab::Props).clicked() {
                self.right_tab = StudioRightTab::Props;
            }
            if tab_button(ui, "Assets", self.right_tab == StudioRightTab::Assets).clicked() {
                self.right_tab = StudioRightTab::Assets;
            }
            if tab_button(ui, "Templates", self.right_tab == StudioRightTab::Templates).clicked() {
                self.right_tab = StudioRightTab::Templates;
            }
            if tab_button(ui, "Queue", self.right_tab == StudioRightTab::RenderQueue).clicked() {
                self.right_tab = StudioRightTab::RenderQueue;
            }
        });
        ui.separator();

        match self.right_tab {
            StudioRightTab::Props => self.render_schema_props_editor(ui),
            StudioRightTab::Assets => self.render_public_assets_panel(ui),
            StudioRightTab::Templates => self.render_template_gallery(ui),
            StudioRightTab::RenderQueue => self.render_queue_panel(ui),
        }
    }

    fn render_schema_props_editor(&mut self, ui: &mut Ui) {
        let schema = self.active_meta().and_then(|m| m.schema.clone());
        let mut changed = false;

        egui::ScrollArea::vertical()
            .max_height(420.0)
            .show(ui, |ui| {
                if let Some(ref sch) = schema {
                    if let Some(props_obj) = sch.get("properties").and_then(Value::as_object) {
                        if !self.active_props.is_object() {
                            self.active_props = Value::Object(Map::new());
                        }
                        if let Some(map) = self.active_props.as_object_mut() {
                            for (key, field_schema) in props_obj {
                                let val = map
                                    .entry(key.clone())
                                    .or_insert_with(|| default_value_for_schema(field_schema));
                                if render_schema_field_control(ui, key, val, field_schema) {
                                    changed = true;
                                }
                            }
                        }
                    }
                } else if let Some(map) = self.active_props.as_object_mut() {
                    for (key, val) in map.iter_mut() {
                        if render_untyped_prop_control(ui, key, val) {
                            changed = true;
                        }
                    }
                }
            });

        if changed {
            let _ = self.commit_props_to_session();
        }

        ui.separator();
        ui.horizontal(|ui| {
            if accent_action_button(ui, "Save defaultProps").clicked() {
                let _ = self.write_back_props_to_source();
            }
            if ui.button("Reset").clicked() {
                if let Some(meta) = self.active_meta().cloned() {
                    self.active_props = meta.default_props;
                    let _ = self.commit_props_to_session();
                }
            }
        });
    }

    fn render_public_assets_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("public/").strong().color(TEXT));
            ui.text_edit_singleline(&mut self.asset_search);
            if ui.button("Scan").clicked() {
                self.refresh_public_assets();
            }
        });
        if let Some(ref snippet) = self.last_static_file_snippet {
            ui.label(RichText::new(snippet).monospace().color(ACCENT));
        }
        ui.separator();
        let query = self.asset_search.to_ascii_lowercase();
        let assets_snapshot = self.public_assets.clone();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if assets_snapshot.is_empty() {
                ui.label(
                    RichText::new("Drop files into public/ to reference via staticFile(\"...\").")
                        .color(TEXT_MUTE),
                );
            }
            for item in assets_snapshot {
                if !query.is_empty() && !item.relative_path.to_ascii_lowercase().contains(&query) {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&item.relative_path).color(TEXT));
                    ui.label(RichText::new(format!("{} B", item.size_bytes)).color(TEXT_DIM));
                    if ui.button("Use").clicked() {
                        self.last_static_file_snippet =
                            Some(format!("staticFile(\"{}\")", item.relative_path));
                    }
                });
            }
        });
    }

    fn render_template_gallery(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Built-in Template Gallery (13)")
                .strong()
                .color(TEXT),
        );
        ui.separator();
        let mut to_load: Option<String> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for tpl in builtin_templates() {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&tpl.name).strong().color(TEXT));
                        ui.label(
                            RichText::new(format!(
                                "[{}] {}x{}",
                                tpl.category, tpl.width, tpl.height
                            ))
                            .color(TEXT_DIM),
                        );
                    });
                    ui.label(RichText::new(&tpl.description).small().color(TEXT_DIM));
                    if ui.button("Open in Studio").clicked() {
                        to_load = Some(tpl.id.clone());
                    }
                });
            }
        });
        if let Some(id) = to_load {
            let _ = self.load_template(&id);
        }
    }

    fn render_queue_panel(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Studio Render Queue").strong().color(TEXT));
        ui.separator();
        if self.render_queue.is_empty() {
            ui.label(RichText::new("Click Export to enqueue a render job.").color(TEXT_MUTE));
            return;
        }
        for job in &self.render_queue {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&job.composition_id).strong().color(TEXT));
                ui.label(
                    RichText::new(format!(
                        "{} ({}..={}) [{}]",
                        job.codec, job.frame_range.0, job.frame_range.1, job.status
                    ))
                    .color(TEXT_DIM),
                );
            });
        }
    }
}

fn default_value_for_schema(schema: &Value) -> Value {
    if let Some(first) = schema
        .get("enum")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
    {
        return first.clone();
    }
    let custom = schema
        .get("x-cut-type")
        .and_then(Value::as_str)
        .or_else(|| schema.get("format").and_then(Value::as_str));
    if custom == Some("matrix2d") {
        return json!([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    }
    if custom == Some("matrix3d") {
        return json!([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0
        ]);
    }
    match schema.get("type").and_then(Value::as_str).unwrap_or("") {
        "color" => json!("#FF5A1F"),
        "string" => json!(""),
        "number" | "integer" => json!(0),
        "boolean" => json!(false),
        "array" => json!([]),
        "object" => json!({}),
        "matrix2d" => json!([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
        "matrix3d" => {
            json!([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0])
        }
        _ => Value::Null,
    }
}

fn render_schema_field_control(
    ui: &mut Ui,
    label: &str,
    value: &mut Value,
    schema: &Value,
) -> bool {
    let mut changed = false;
    if let Some(enum_vals) = schema.get("enum").and_then(Value::as_array) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).color(TEXT_DIM));
            for opt in enum_vals {
                let text = opt
                    .as_str()
                    .map_or_else(|| opt.to_string(), ToString::to_string);
                if ui.selectable_label(value == opt, text).clicked() {
                    *value = opt.clone();
                    changed = true;
                }
            }
        });
        return changed;
    }

    let custom = schema
        .get("x-cut-type")
        .and_then(Value::as_str)
        .or_else(|| schema.get("format").and_then(Value::as_str));
    let kind = schema.get("type").and_then(Value::as_str).unwrap_or("");

    if kind == "color" || custom == Some("color") {
        let mut s = value.as_str().unwrap_or("#FF5A1F").to_string();
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).color(TEXT_DIM));
            if ui.text_edit_singleline(&mut s).changed() {
                *value = Value::String(s);
                changed = true;
            }
        });
        return changed;
    }

    if kind == "matrix2d"
        || custom == Some("matrix2d")
        || kind == "matrix3d"
        || custom == Some("matrix3d")
    {
        ui.label(RichText::new(format!("{label} (matrix)")).color(TEXT_DIM));
        if let Some(arr) = value.as_array_mut() {
            ui.horizontal_wrapped(|ui| {
                for item in arr.iter_mut() {
                    let mut n = item.as_f64().unwrap_or(0.0);
                    if ui.add(egui::DragValue::new(&mut n).speed(0.05)).changed() {
                        *item = json!(n);
                        changed = true;
                    }
                }
            });
        }
        return changed;
    }

    match kind {
        "string" => {
            let mut s = value.as_str().unwrap_or("").to_string();
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).color(TEXT_DIM));
                if ui.text_edit_singleline(&mut s).changed() {
                    *value = Value::String(s);
                    changed = true;
                }
            });
        }
        "number" => {
            let min = schema
                .get("minimum")
                .and_then(Value::as_f64)
                .unwrap_or(-10_000.0);
            let max = schema
                .get("maximum")
                .and_then(Value::as_f64)
                .unwrap_or(10_000.0);
            let mut n = value.as_f64().unwrap_or(0.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).color(TEXT_DIM));
                if ui
                    .add(egui::DragValue::new(&mut n).range(min..=max).speed(1.0))
                    .changed()
                {
                    *value = json!(n);
                    changed = true;
                }
            });
        }
        "integer" => {
            let min = schema
                .get("minimum")
                .and_then(Value::as_i64)
                .unwrap_or(-10_000);
            let max = schema
                .get("maximum")
                .and_then(Value::as_i64)
                .unwrap_or(10_000);
            let mut n = value.as_i64().unwrap_or(0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).color(TEXT_DIM));
                if ui
                    .add(egui::DragValue::new(&mut n).range(min..=max))
                    .changed()
                {
                    *value = json!(n);
                    changed = true;
                }
            });
        }
        "boolean" => {
            let mut b = value.as_bool().unwrap_or(false);
            if ui.checkbox(&mut b, label).changed() {
                *value = Value::Bool(b);
                changed = true;
            }
        }
        "array" => {
            ui.label(RichText::new(format!("{label} []")).color(TEXT_DIM));
            if let Some(arr) = value.as_array_mut() {
                let item_schema = schema.get("items").cloned().unwrap_or_else(|| json!({}));
                for (i, item) in arr.iter_mut().enumerate() {
                    let sub_label = format!("  [{i}]");
                    if render_schema_field_control(ui, &sub_label, item, &item_schema) {
                        changed = true;
                    }
                }
            }
        }
        "object" => {
            ui.label(RichText::new(label).strong().color(TEXT_DIM));
            if let (Some(obj), Some(props)) = (
                value.as_object_mut(),
                schema.get("properties").and_then(Value::as_object),
            ) {
                for (k, sub_schema) in props {
                    let entry = obj
                        .entry(k.clone())
                        .or_insert_with(|| default_value_for_schema(sub_schema));
                    if render_schema_field_control(ui, k, entry, sub_schema) {
                        changed = true;
                    }
                }
            }
        }
        _ => {
            changed |= render_untyped_prop_control(ui, label, value);
        }
    }
    changed
}

fn render_untyped_prop_control(ui: &mut Ui, label: &str, value: &mut Value) -> bool {
    let mut changed = false;
    match value {
        Value::String(ref mut s) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).color(TEXT_DIM));
                if ui.text_edit_singleline(s).changed() {
                    changed = true;
                }
            });
        }
        Value::Bool(ref mut b) => {
            if ui.checkbox(b, label).changed() {
                changed = true;
            }
        }
        Value::Number(_) => {
            let mut n = value.as_f64().unwrap_or(0.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).color(TEXT_DIM));
                if ui.add(egui::DragValue::new(&mut n).speed(1.0)).changed() {
                    *value = json!(n);
                    changed = true;
                }
            });
        }
        _ => {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).color(TEXT_DIM));
                ui.label(RichText::new(value.to_string()).monospace().color(RAISED_2));
            });
        }
    }
    changed
}

#[cfg(feature = "native-window")]
impl eframe::App for CutStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dt = f64::from(ctx.input(|i| i.stable_dt).clamp(0.0, 0.1));
        self.step_playback(dt);
        self.render_ui(ctx);
        if self.is_playing {
            ctx.request_repaint();
        }
    }
}

/// Launches the native Remotion-style Studio window (`cut studio --native`).
#[cfg(feature = "native-window")]
pub fn launch_native_studio(
    session: SharedProjectSession,
    entry_file: &Path,
    initial_props: Value,
) -> Result<(), String> {
    let studio_app = CutStudioApp::from_entry_file(session, entry_file, initial_props)?;
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("CUT Studio — Composition Workbench")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "CUT Studio — Composition Workbench",
        options,
        Box::new(move |cc| {
            apply_cut_theme(&cc.egui_ctx);
            Ok(Box::new(studio_app))
        }),
    )
    .map_err(|e| format!("Failed launching native CUT Studio: {e}"))
}
