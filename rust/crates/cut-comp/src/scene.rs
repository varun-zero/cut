use crate::error::{CompError, DeterminismWarning};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

/// Video configuration passed to `useVideoConfig()`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoConfig {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_in_frames: u64,
}

impl Default for VideoConfig {
    fn default() -> Self {
        Self {
            id: "Main".to_string(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            duration_in_frames: 150,
        }
    }
}

/// Metadata registered by `<Composition>` or `<Still>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompositionMeta {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_in_frames: u64,
    #[serde(default)]
    pub default_props: serde_json::Value,
    #[serde(default)]
    pub schema: Option<serde_json::Value>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub is_still: bool,
}

/// CSS value that may be a number (px) or string (`"50%"`, `"120px"`, `"auto"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CssLength {
    Number(f64),
    String(String),
}

/// CSS subset supported by `cut-comp`'s `taffy` layout and `cut-gfx`/`tiny-skia`/`resvg` renderer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeStyle {
    pub display: Option<String>,
    pub position: Option<String>,
    pub width: Option<CssLength>,
    pub height: Option<CssLength>,
    pub min_width: Option<CssLength>,
    pub min_height: Option<CssLength>,
    pub max_width: Option<CssLength>,
    pub max_height: Option<CssLength>,
    pub aspect_ratio: Option<CssLength>,
    pub inset: Option<CssLength>,
    pub top: Option<CssLength>,
    pub right: Option<CssLength>,
    pub bottom: Option<CssLength>,
    pub left: Option<CssLength>,
    pub margin: Option<CssLength>,
    pub margin_inline: Option<CssLength>,
    pub margin_block: Option<CssLength>,
    pub margin_top: Option<CssLength>,
    pub margin_right: Option<CssLength>,
    pub margin_bottom: Option<CssLength>,
    pub margin_left: Option<CssLength>,
    pub padding: Option<CssLength>,
    pub padding_inline: Option<CssLength>,
    pub padding_block: Option<CssLength>,
    pub padding_top: Option<CssLength>,
    pub padding_right: Option<CssLength>,
    pub padding_bottom: Option<CssLength>,
    pub padding_left: Option<CssLength>,
    pub flex_direction: Option<String>,
    pub flex_wrap: Option<String>,
    pub justify_content: Option<String>,
    pub align_items: Option<String>,
    pub align_content: Option<String>,
    pub align_self: Option<String>,
    pub justify_self: Option<String>,
    pub place_items: Option<String>,
    pub flex_grow: Option<f64>,
    pub flex_shrink: Option<f64>,
    pub flex_basis: Option<CssLength>,
    pub flex: Option<CssLength>,
    pub grid_template_columns: Option<String>,
    pub grid_template_rows: Option<String>,
    pub gap: Option<CssLength>,
    pub row_gap: Option<CssLength>,
    pub column_gap: Option<CssLength>,
    pub transform: Option<String>,
    pub transform_origin: Option<String>,
    pub clip_path: Option<String>,
    pub opacity: Option<f64>,
    pub filter: Option<String>,
    pub backdrop_filter: Option<String>,
    pub mix_blend_mode: Option<String>,
    pub border_radius: Option<CssLength>,
    pub border_top_left_radius: Option<CssLength>,
    pub border_top_right_radius: Option<CssLength>,
    pub border_bottom_right_radius: Option<CssLength>,
    pub border_bottom_left_radius: Option<CssLength>,
    pub overflow: Option<String>,
    pub background: Option<String>,
    pub background_image: Option<String>,
    pub background_color: Option<String>,
    pub background_size: Option<String>,
    pub background_position: Option<String>,
    pub background_clip: Option<String>,
    pub border: Option<String>,
    pub border_top: Option<String>,
    pub border_right: Option<String>,
    pub border_bottom: Option<String>,
    pub border_left: Option<String>,
    pub border_style: Option<String>,
    pub border_color: Option<String>,
    pub border_width: Option<CssLength>,
    pub border_top_width: Option<CssLength>,
    pub border_right_width: Option<CssLength>,
    pub border_bottom_width: Option<CssLength>,
    pub border_left_width: Option<CssLength>,
    pub border_top_color: Option<String>,
    pub border_right_color: Option<String>,
    pub border_bottom_color: Option<String>,
    pub border_left_color: Option<String>,
    pub box_shadow: Option<String>,
    pub color: Option<String>,
    pub font_size: Option<CssLength>,
    pub font_weight: Option<CssLength>,
    pub font_style: Option<String>,
    pub font_family: Option<String>,
    pub font_variant_numeric: Option<String>,
    pub line_height: Option<CssLength>,
    pub letter_spacing: Option<CssLength>,
    pub text_align: Option<String>,
    pub text_transform: Option<String>,
    pub text_shadow: Option<String>,
    pub text_decoration: Option<String>,
    pub white_space: Option<String>,
    pub object_fit: Option<String>,
    pub z_index: Option<i32>,
}

/// Imperative 2D canvas drawing instruction recorded by `<Canvas draw={(ctx) => ...} />`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum CanvasDrawOp {
    BeginPath,
    ClosePath,
    MoveTo {
        x: f64,
        y: f64,
    },
    LineTo {
        x: f64,
        y: f64,
    },
    QuadraticCurveTo {
        cpx: f64,
        cpy: f64,
        x: f64,
        y: f64,
    },
    BezierCurveTo {
        cp1x: f64,
        cp1y: f64,
        cp2x: f64,
        cp2y: f64,
        x: f64,
        y: f64,
    },
    #[serde(rename_all = "camelCase")]
    Arc {
        x: f64,
        y: f64,
        radius: f64,
        start_angle: f64,
        end_angle: f64,
        #[serde(default)]
        counterclockwise: bool,
    },
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    RoundRect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        #[serde(default)]
        radius: f64,
    },
    FillRect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    StrokeRect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    ClearRect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    SetFillStyle {
        color: String,
    },
    SetStrokeStyle {
        color: String,
    },
    SetLineWidth {
        width: f64,
    },
    SetLineCap {
        cap: String,
    },
    SetLineJoin {
        join: String,
    },
    SetLineDash {
        segments: Vec<f64>,
    },
    SetLineDashOffset {
        offset: f64,
    },
    SetGlobalAlpha {
        alpha: f64,
    },
    Save,
    Restore,
    Translate {
        x: f64,
        y: f64,
    },
    Scale {
        x: f64,
        y: f64,
    },
    Rotate {
        angle: f64,
    },
    #[serde(rename_all = "camelCase")]
    FillText {
        text: String,
        x: f64,
        y: f64,
        #[serde(default)]
        font: String,
        #[serde(default)]
        align: String,
    },
    Fill,
    Stroke,
}

/// Media primitive attributes for `Img`, `Video`, `OffthreadVideo`, `Audio`, `Gif`, and `Lottie`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaNodeProps {
    #[serde(default)]
    pub src: String,
    #[serde(default)]
    pub trim_before: u64,
    #[serde(default)]
    pub trim_after: Option<u64>,
    #[serde(default = "default_one")]
    pub playback_rate: f64,
    #[serde(default = "default_one")]
    pub volume: f64,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub loop_media: bool,
    #[serde(default)]
    pub object_fit: Option<String>,
    #[serde(default)]
    pub tone_mapping: Option<String>,
    #[serde(default)]
    pub media_frame: f64,
    #[serde(default)]
    pub lottie_data: Option<serde_json::Value>,
    #[serde(default)]
    pub offthread: bool,
}

/// Vector SVG path properties emitted by shape/path primitives (`Circle`, `Star`, `SvgPath`, etc.).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SvgPathNodeProps {
    pub path: String,
    #[serde(default)]
    pub fill: Option<String>,
    #[serde(default)]
    pub stroke: Option<String>,
    #[serde(default)]
    pub stroke_width: Option<f64>,
    #[serde(default)]
    pub stroke_dasharray: Option<String>,
    #[serde(default)]
    pub stroke_dashoffset: Option<f64>,
    #[serde(default)]
    pub stroke_linecap: Option<String>,
    #[serde(default)]
    pub view_box_width: Option<f64>,
    #[serde(default)]
    pub view_box_height: Option<f64>,
}

/// Transition presentation directive emitted by `TransitionSeries` during an overlap window.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionNodeProps {
    /// Presentation kind: `fade`, `slide`, `wipe`, `flip`, `clockWipe`, `iris`, `cube`, `custom`.
    pub presentation: String,
    /// Normalized transition progress in `[0, 1]`.
    pub progress: f64,
    /// Direction (`from-left`, `from-right`, `from-top`, `from-bottom`, `from-top-left`, etc.).
    #[serde(default)]
    pub direction: Option<String>,
    /// Whether this node is `"entering"` or `"exiting"`.
    #[serde(default)]
    pub phase: String,
}

/// Procedural optical light-leak overlay node properties.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightLeakNodeProps {
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub hue_shift: f64,
    #[serde(default)]
    pub progress: f64,
    #[serde(default = "default_one")]
    pub intensity: f64,
}

/// Camera configuration for a `Scene3D` / `ThreeCanvas` node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Camera3DProps {
    #[serde(default = "default_cam_pos")]
    pub position: [f64; 3],
    #[serde(default)]
    pub target: [f64; 3],
    #[serde(default = "default_cam_up")]
    pub up: [f64; 3],
    #[serde(default = "default_fov")]
    pub fov_deg: f64,
}

impl Default for Camera3DProps {
    fn default() -> Self {
        Self {
            position: default_cam_pos(),
            target: [0.0, 0.0, 0.0],
            up: default_cam_up(),
            fov_deg: default_fov(),
        }
    }
}

fn default_cam_pos() -> [f64; 3] {
    [0.0, 1.5, 4.5]
}

fn default_cam_up() -> [f64; 3] {
    [0.0, 1.0, 0.0]
}

fn default_fov() -> f64 {
    45.0
}

/// Directional or ambient light for a `Scene3D` node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Light3DProps {
    #[serde(default = "default_light_kind")]
    pub kind: String,
    #[serde(default = "default_light_dir")]
    pub direction: [f64; 3],
    #[serde(default = "default_white_rgb")]
    pub color: [f64; 3],
    #[serde(default = "default_one")]
    pub intensity: f64,
}

fn default_light_kind() -> String {
    "directional".to_string()
}

fn default_light_dir() -> [f64; 3] {
    [0.6, 0.8, 0.5]
}

fn default_white_rgb() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}

/// 3D mesh primitive or glTF 2.0 JSON asset inside a `Scene3D` node.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mesh3DProps {
    /// Primitive kind: `box`, `sphere`, `plane`, `pyramid`, or `gltf`.
    #[serde(default = "default_mesh_kind")]
    pub kind: String,
    #[serde(default)]
    pub position: [f64; 3],
    /// Euler XYZ rotation in degrees.
    #[serde(default)]
    pub rotation: [f64; 3],
    #[serde(default = "default_scale_one")]
    pub scale: [f64; 3],
    #[serde(default = "default_mesh_color")]
    pub color: String,
    /// Optional inline glTF 2.0 JSON object or asset path in `AssetPrefetchCache`.
    #[serde(default)]
    pub gltf_json: Option<serde_json::Value>,
    #[serde(default)]
    pub gltf_src: Option<String>,
}

fn default_mesh_kind() -> String {
    "box".to_string()
}

fn default_scale_one() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}

fn default_mesh_color() -> String {
    "#38bdf8".to_string()
}

/// Complete 3D scene specification rendered deterministically into the composition frame.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene3DNodeProps {
    #[serde(default)]
    pub camera: Camera3DProps,
    #[serde(default)]
    pub lights: Vec<Light3DProps>,
    #[serde(default)]
    pub meshes: Vec<Mesh3DProps>,
    #[serde(default)]
    pub background: Option<String>,
}

/// HTML layer node rendered via the optional `html-layer` Cargo feature.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HtmlLayerNodeProps {
    pub html: String,
    #[serde(default)]
    pub css: Option<String>,
}

/// Full inline SVG document serialized from JSX `<svg>...</svg>` elements and rendered via `resvg`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SvgDocNodeProps {
    pub xml: String,
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
    #[serde(default = "default_true")]
    pub preserve_aspect: bool,
}

/// Inline styled text span within a rich-text node (e.g. colored `<span>` syntax tokens).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RichTextSpan {
    pub text: String,
    #[serde(default)]
    pub style: NodeStyle,
}

fn default_one() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

/// Native cinematic post-processing pass (`<PostProcess />`) applied to the composited frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostProcessNodeProps {
    #[serde(default)]
    pub bloom_strength: f64,
    #[serde(default = "default_bloom_threshold")]
    pub bloom_threshold: f64,
    #[serde(default = "default_bloom_radius")]
    pub bloom_radius: f64,
    #[serde(default)]
    pub chromatic_aberration: f64,
    #[serde(default)]
    pub vignette: f64,
    #[serde(default)]
    pub grain: f64,
    #[serde(default)]
    pub scanlines: f64,
    #[serde(default)]
    pub exposure: f64,
    #[serde(default = "default_one_f64")]
    pub contrast: f64,
    #[serde(default = "default_one_f64")]
    pub saturation: f64,
    #[serde(default)]
    pub temperature: f64,
    #[serde(default)]
    pub seed: u64,
}

fn default_bloom_threshold() -> f64 {
    0.72
}

fn default_bloom_radius() -> f64 {
    10.0
}

fn default_one_f64() -> f64 {
    1.0
}

/// Deterministic scrubbable native particle field (`<Particles />`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticleFieldNodeProps {
    #[serde(default = "default_particle_count")]
    pub count: u32,
    #[serde(default = "default_particle_seed")]
    pub seed: String,
    #[serde(default = "default_particle_mode")]
    pub mode: String,
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default = "default_particle_min_size")]
    pub min_size: f64,
    #[serde(default = "default_particle_max_size")]
    pub max_size: f64,
    #[serde(default = "default_one_f64")]
    pub speed: f64,
    #[serde(default = "default_particle_glow")]
    pub glow: f64,
    #[serde(default)]
    pub frame: f64,
    #[serde(default = "default_particle_fps")]
    pub fps: f64,
}

fn default_particle_count() -> u32 {
    64
}

fn default_particle_seed() -> String {
    "cut-particles".to_string()
}

fn default_particle_mode() -> String {
    "ambient".to_string()
}

fn default_particle_min_size() -> f64 {
    2.0
}

fn default_particle_max_size() -> f64 {
    8.0
}

fn default_particle_glow() -> f64 {
    0.7
}

fn default_particle_fps() -> f64 {
    30.0
}

/// Declarative scene graph node returned from per-frame JS evaluation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneNode {
    pub kind: String,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub style: NodeStyle,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub rich_spans: Vec<RichTextSpan>,
    #[serde(default)]
    pub media: Option<MediaNodeProps>,
    #[serde(default)]
    pub svg_path: Option<SvgPathNodeProps>,
    #[serde(default)]
    pub svg_doc: Option<SvgDocNodeProps>,
    #[serde(default)]
    pub transition: Option<TransitionNodeProps>,
    #[serde(default)]
    pub light_leak: Option<LightLeakNodeProps>,
    #[serde(default)]
    pub scene3d: Option<Scene3DNodeProps>,
    #[serde(default)]
    pub html_layer: Option<HtmlLayerNodeProps>,
    #[serde(default)]
    pub post_process: Option<PostProcessNodeProps>,
    #[serde(default)]
    pub particles: Option<ParticleFieldNodeProps>,
    #[serde(default)]
    pub canvas_ops: Vec<CanvasDrawOp>,
    #[serde(default)]
    pub canvas_width: Option<u32>,
    #[serde(default)]
    pub canvas_height: Option<u32>,
    #[serde(default)]
    pub children: Vec<SceneNode>,
}

/// Active audio playback directive collected from `<Audio>` / `<Video>` nodes at a given frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDirective {
    pub src: String,
    pub media_frame: f64,
    pub playback_rate: f64,
    pub volume: f64,
    pub muted: bool,
    pub loop_media: bool,
}

/// Result of evaluating a composition for one frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameEvaluation {
    pub frame: u64,
    pub config: VideoConfig,
    pub root: SceneNode,
    pub audio_directives: Vec<AudioDirective>,
    pub warnings: Vec<DeterminismWarning>,
}

/// Bounded deterministic asset prefetch cache used by `Img`, `Gif`, `Lottie`, `glTF`, and `staticFile`.
#[derive(Debug, Clone)]
pub struct AssetPrefetchCache {
    max_bytes: usize,
    total_bytes: usize,
    static_root: Option<PathBuf>,
    entries: BTreeMap<String, Vec<u8>>,
    lru: VecDeque<String>,
}

impl Default for AssetPrefetchCache {
    fn default() -> Self {
        Self::new(32 * 1024 * 1024)
    }
}

impl AssetPrefetchCache {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(1024),
            total_bytes: 0,
            static_root: None,
            entries: BTreeMap::new(),
            lru: VecDeque::new(),
        }
    }

    pub fn with_static_root(mut self, root: impl Into<PathBuf>) -> Self {
        self.static_root = Some(root.into());
        self
    }

    pub fn register_bytes(&mut self, key: impl Into<String>, bytes: Vec<u8>) {
        let key = normalize_asset_key(&key.into());
        let len = bytes.len();
        if let Some(old) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.len());
            self.lru.retain(|k| k != &key);
        }
        while self.total_bytes.saturating_add(len) > self.max_bytes {
            if let Some(evicted_key) = self.lru.pop_front() {
                if let Some(evicted) = self.entries.remove(&evicted_key) {
                    self.total_bytes = self.total_bytes.saturating_sub(evicted.len());
                }
            } else {
                break;
            }
        }
        self.total_bytes = self.total_bytes.saturating_add(len);
        self.entries.insert(key.clone(), bytes);
        self.lru.push_back(key);
    }

    pub fn prefetch_file(&mut self, key: &str, path: &Path) -> Result<usize, CompError> {
        let bytes = std::fs::read(path).map_err(|e| CompError::Asset {
            path: path.display().to_string(),
            message: e.to_string(),
        })?;
        let len = bytes.len();
        self.register_bytes(key, bytes);
        Ok(len)
    }

    pub fn get_bytes(&self, key: &str) -> Option<&[u8]> {
        let norm = normalize_asset_key(key);
        if let Some(bytes) = self.entries.get(&norm) {
            return Some(bytes.as_slice());
        }
        if let Some(stripped) = norm.strip_prefix("static/") {
            if let Some(bytes) = self.entries.get(stripped) {
                return Some(bytes.as_slice());
            }
        }
        None
    }

    pub fn resolve_or_load(&mut self, key: &str) -> Result<Vec<u8>, CompError> {
        if let Some(bytes) = self.get_bytes(key) {
            return Ok(bytes.to_vec());
        }
        let norm = normalize_asset_key(key);
        let rel = norm.strip_prefix("static/").unwrap_or(&norm);
        if let Some(ref root) = self.static_root {
            let full = root.join(rel);
            if full.exists() {
                let bytes = std::fs::read(&full).map_err(|e| CompError::Asset {
                    path: full.display().to_string(),
                    message: e.to_string(),
                })?;
                self.register_bytes(norm, bytes.clone());
                return Ok(bytes);
            }
        }
        Err(CompError::Asset {
            path: key.to_string(),
            message: "Asset not found in prefetch cache or static root.".into(),
        })
    }

    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }
}

fn normalize_asset_key(raw: &str) -> String {
    raw.trim().trim_start_matches('/').to_string()
}
