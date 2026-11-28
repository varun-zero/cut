use crate::error::StructuredError;
use crate::keyframes::{Keyframe, KeyframeTrack, TimeRemapCurve};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Video,
    Overlay,
    Comp,
    Audio,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClipKind {
    #[default]
    Media,
    NestedSequence,
    Compound,
    Subclip,
    Adjustment,
    Text,
    Shape,
    Svg,
    Composition,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
    Darken,
    Lighten,
    Difference,
    Exclusion,
    ColorDodge,
    ColorBurn,
    SoftLight,
    HardLight,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClipColorLabel {
    #[default]
    None,
    Slate,
    Sage,
    Sand,
    Mauve,
    Red,
    Blue,
    Green,
    Yellow,
    Orange,
    Purple,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    #[default]
    None,
    Cut,
    Fade,
    Dissolve,
    Wipe,
    WipeLinear,
    WipeRadial,
    WipeClock,
    WipeIris,
    WipeBarn,
    Slide,
    Push,
    Zoom,
    Spin,
    Cube,
    PagePeel,
    DipToColor,
    Glitch,
    Flash,
    WhipPan,
    Blur,
    ShapeReveal,
    Custom,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TransitionAlignment {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShapeRevealKind {
    #[default]
    Circle,
    Diamond,
    Heart,
    Star,
}

fn default_dip_color() -> [f64; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration_frames: u64,
    #[serde(default)]
    pub alignment: TransitionAlignment,
    #[serde(default)]
    pub angle_deg: f64,
    #[serde(default = "default_dip_color")]
    pub color: [f64; 4],
    #[serde(default)]
    pub shape: ShapeRevealKind,
    #[serde(default)]
    pub custom_id: Option<String>,
    #[serde(default)]
    pub params: BTreeMap<String, f64>,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            kind: TransitionKind::None,
            duration_frames: 0,
            alignment: TransitionAlignment::Start,
            angle_deg: 0.0,
            color: default_dip_color(),
            shape: ShapeRevealKind::Circle,
            custom_id: None,
            params: BTreeMap::new(),
        }
    }
}

impl Transition {
    pub fn simple(kind: TransitionKind, duration_frames: u64) -> Self {
        Self {
            kind,
            duration_frames,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

impl Default for Point2D {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0 }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub const ONE: Self = Self {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    };
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct CornerPin {
    pub top_left: Point2D,
    pub top_right: Point2D,
    pub bottom_left: Point2D,
    pub bottom_right: Point2D,
}

impl Default for CornerPin {
    fn default() -> Self {
        Self {
            top_left: Point2D { x: 0.0, y: 0.0 },
            top_right: Point2D { x: 1.0, y: 0.0 },
            bottom_left: Point2D { x: 0.0, y: 1.0 },
            bottom_right: Point2D { x: 1.0, y: 1.0 },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Transform3D {
    pub position: Vec3,
    pub rotation_deg: Vec3,
    pub scale: Vec3,
    pub anchor: Point2D,
    pub skew: Point2D,
    #[serde(default)]
    pub corner_pin: Option<CornerPin>,
    pub opacity: f64,
}

impl Default for Transform3D {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation_deg: Vec3::ZERO,
            scale: Vec3::ONE,
            anchor: Point2D { x: 0.5, y: 0.5 },
            skew: Point2D::default(),
            corner_pin: None,
            opacity: 1.0,
        }
    }
}

impl Transform3D {
    pub fn validate(&self) -> Result<(), StructuredError> {
        let vals = [
            self.position.x,
            self.position.y,
            self.position.z,
            self.rotation_deg.x,
            self.rotation_deg.y,
            self.rotation_deg.z,
            self.scale.x,
            self.scale.y,
            self.scale.z,
            self.anchor.x,
            self.anchor.y,
            self.skew.x,
            self.skew.y,
            self.opacity,
        ];
        if vals.iter().any(|v| !v.is_finite()) {
            return Err(StructuredError::new(
                "INVALID_PARAM",
                "Transform contains non-finite floating-point values.",
                "Pass finite numeric values for all transform fields.",
            ));
        }
        if let Some(cp) = self.corner_pin {
            let cp_vals = [
                cp.top_left.x,
                cp.top_left.y,
                cp.top_right.x,
                cp.top_right.y,
                cp.bottom_left.x,
                cp.bottom_left.y,
                cp.bottom_right.x,
                cp.bottom_right.y,
            ];
            if cp_vals.iter().any(|v| !v.is_finite()) {
                return Err(StructuredError::new(
                    "INVALID_PARAM",
                    "Corner pin contains non-finite values.",
                    "Pass finite normalized coordinates for all four corners.",
                ));
            }
        }
        if !(0.0..=1.0).contains(&self.opacity) {
            return Err(StructuredError::new(
                "INVALID_PARAM",
                format!("Opacity {} is outside [0.0, 1.0].", self.opacity),
                "Provide opacity in the range 0.0..=1.0.",
            ));
        }
        if self.scale.x.abs() < 1e-6 || self.scale.y.abs() < 1e-6 || self.scale.z.abs() < 1e-6 {
            return Err(StructuredError::new(
                "INVALID_PARAM",
                "Scale components must be non-zero.",
                "Provide non-zero scale x/y/z values (e.g. 1.0).",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct FreezeFrame {
    pub source_frame: u64,
    pub hold_frames: u64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClipAttributeKind {
    Transform,
    Transitions,
    ColorLabel,
    PlaybackFlags,
    Effects,
    Keyframes,
    ColorGrade,
    Masks,
    All,
}

/// Single effect instance in a clip's ordered effect stack.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct EffectInstance {
    pub id: String,
    pub effect_id: String,
    #[serde(default = "default_effect_enabled")]
    pub enabled: bool,
    #[serde(default = "default_effect_mix")]
    pub mix: f64,
    #[serde(default)]
    pub params: BTreeMap<String, f64>,
}

fn default_effect_enabled() -> bool {
    true
}

fn default_effect_mix() -> f64 {
    1.0
}

/// Reusable saved preset for an effect configuration.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct EffectPreset {
    pub name: String,
    pub effect_id: String,
    pub mix: f64,
    pub params: BTreeMap<String, f64>,
}

/// Supported input color space / transfer function transforms into the linear Rec.709 FP16 working space.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum InputColorSpace {
    #[default]
    Srgb,
    Rec709,
    Rec2020,
    DisplayP3,
    Hlg,
    Pq,
    SLog3,
    VLog,
    LogC3,
    CLog,
}

/// Output display tone-mapping operator applied before final display encoding.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ToneMapping {
    #[default]
    None,
    Reinhard,
    AcesFit,
    Hable,
}

/// Primary 4-way color wheels (Lift / Gamma / Gain / Offset) in linear light.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct ColorWheels {
    pub lift: [f64; 3],
    pub gamma: [f64; 3],
    pub gain: [f64; 3],
    pub offset: [f64; 3],
}

impl Default for ColorWheels {
    fn default() -> Self {
        Self {
            lift: [0.0, 0.0, 0.0],
            gamma: [1.0, 1.0, 1.0],
            gain: [1.0, 1.0, 1.0],
            offset: [0.0, 0.0, 0.0],
        }
    }
}

/// Parametric RGB, luma, Hue-vs-Sat, and Hue-vs-Hue grading curves.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct ColorCurves {
    #[serde(default)]
    pub rgb: Vec<Point2D>,
    #[serde(default)]
    pub red: Vec<Point2D>,
    #[serde(default)]
    pub green: Vec<Point2D>,
    #[serde(default)]
    pub blue: Vec<Point2D>,
    #[serde(default)]
    pub luma: Vec<Point2D>,
    #[serde(default)]
    pub hue_vs_sat: Vec<Point2D>,
    #[serde(default)]
    pub hue_vs_hue: Vec<Point2D>,
}

/// Secondary HSL key qualifier isolating a hue/saturation/luma band for targeted adjustments.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct HslQualifier {
    pub enabled: bool,
    /// Target hue center in degrees [0, 360).
    pub hue_center: f64,
    /// Half-width in degrees (0..180].
    pub hue_width: f64,
    pub sat_min: f64,
    pub sat_max: f64,
    pub luma_min: f64,
    pub luma_max: f64,
    pub softness: f64,
    /// Secondary hue shift in degrees.
    pub hue_shift: f64,
    /// Secondary saturation multiplier.
    pub sat_scale: f64,
    /// Secondary luma offset.
    pub luma_offset: f64,
}

impl Default for HslQualifier {
    fn default() -> Self {
        Self {
            enabled: false,
            hue_center: 0.0,
            hue_width: 30.0,
            sat_min: 0.2,
            sat_max: 1.0,
            luma_min: 0.05,
            luma_max: 0.95,
            softness: 0.1,
            hue_shift: 0.0,
            sat_scale: 1.0,
            luma_offset: 0.0,
        }
    }
}

/// Complete clip-level color management and grading specification.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct ColorGradeSpec {
    #[serde(default)]
    pub input_space: InputColorSpace,
    #[serde(default)]
    pub tone_mapping: ToneMapping,
    #[serde(default)]
    pub wheels: ColorWheels,
    #[serde(default)]
    pub curves: ColorCurves,
    #[serde(default)]
    pub qualifier: Option<HslQualifier>,
    #[serde(default)]
    pub lut_cube: Option<String>,
}

/// Cubic bezier control vertex in normalized `[0, 1]` coordinates (handles are absolute points).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct MaskVertex {
    pub position: Point2D,
    pub in_handle: Point2D,
    pub out_handle: Point2D,
}

impl MaskVertex {
    pub fn corner(x: f64, y: f64) -> Self {
        let p = Point2D { x, y };
        Self {
            position: p,
            in_handle: p,
            out_handle: p,
        }
    }
}

/// Boolean combination mode for stacking multiple masks on a clip.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MaskMode {
    #[default]
    Add,
    Subtract,
    Intersect,
}

/// Keyframed bezier path snapshot for an animated clip mask.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct MaskKeyframe {
    pub frame: u64,
    pub vertices: Vec<MaskVertex>,
    #[serde(default = "default_mask_closed")]
    pub closed: bool,
}

fn default_mask_closed() -> bool {
    true
}

fn default_mask_enabled() -> bool {
    true
}

fn default_mask_opacity() -> f64 {
    1.0
}

/// Bezier vector mask attached to a clip, supporting feather, expand, invert, opacity,
/// stack combination modes, animated path keyframes, and mask-aware effect modulation.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct ClipMask {
    pub id: String,
    pub name: String,
    pub vertices: Vec<MaskVertex>,
    #[serde(default = "default_mask_closed")]
    pub closed: bool,
    #[serde(default)]
    pub feather: f64,
    #[serde(default)]
    pub expand: f64,
    #[serde(default)]
    pub invert: bool,
    #[serde(default = "default_mask_opacity")]
    pub opacity: f64,
    #[serde(default)]
    pub mode: MaskMode,
    #[serde(default = "default_mask_enabled")]
    pub enabled: bool,
    /// When true, the mask modulates effect processing on the clip without clipping clip alpha.
    #[serde(default)]
    pub effects_only: bool,
    #[serde(default)]
    pub path_keyframes: Vec<MaskKeyframe>,
}

/// Gradient color stop with normalized offset in `[0.0, 1.0]` and sRGB RGBA `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct GradientStop {
    pub offset: f64,
    pub color: [f64; 4],
}

/// Horizontal text alignment inside a layout box or canvas.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    Justified,
}

/// Per-span style override for rich multi-style text clips.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct TextSpanStyle {
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub font_size: Option<f64>,
    #[serde(default)]
    pub weight: Option<u16>,
    #[serde(default)]
    pub italic: Option<bool>,
    #[serde(default)]
    pub width_stretch: Option<f64>,
    #[serde(default)]
    pub color: Option<[f64; 4]>,
    #[serde(default)]
    pub tracking: Option<f64>,
    #[serde(default)]
    pub opentype_features: Vec<String>,
}

/// One styled text span inside a `TextClipData`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TextSpan {
    pub text: String,
    #[serde(default)]
    pub style: TextSpanStyle,
}

/// Outline stroke rendered around shaped text glyphs.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TextStroke {
    pub color: [f64; 4],
    pub width: f64,
}

/// Drop shadow rendered beneath shaped text glyphs.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TextShadow {
    pub color: [f64; 4],
    pub offset_x: f64,
    pub offset_y: f64,
    pub blur: f64,
}

/// Rounded background pill/box drawn behind text bounds.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TextBackground {
    pub color: [f64; 4],
    pub padding_x: f64,
    pub padding_y: f64,
    pub corner_radius: f64,
}

/// Linear gradient fill applied across text bounds.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TextGradient {
    pub angle_deg: f64,
    pub stops: Vec<GradientStop>,
}

/// Cubic bezier curve placement for text-on-path layout.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TextOnPath {
    pub vertices: Vec<MaskVertex>,
    #[serde(default)]
    pub offset: f64,
    #[serde(default = "default_mask_enabled")]
    pub align_to_tangent: bool,
}

/// Granularity unit for a text range animator.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAnimatorUnit {
    #[default]
    Char,
    Word,
    Line,
}

/// Built-in in/out/loop animation presets for per-unit text animators.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAnimatorPreset {
    #[default]
    FadeIn,
    SlideUpIn,
    ScaleIn,
    TypewriterIn,
    FadeOut,
    SlideDownOut,
    WaveLoop,
    PulseLoop,
}

/// Per-character / word / line text animator with range selector and preset.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TextAnimator {
    pub unit: TextAnimatorUnit,
    pub preset: TextAnimatorPreset,
    /// Range selector start in `[0.0, 1.0]`.
    pub range_start: f64,
    /// Range selector end in `[0.0, 1.0]`.
    pub range_end: f64,
    /// Range offset in `[-1.0, 1.0]`.
    #[serde(default)]
    pub range_offset: f64,
    /// Animation duration in frames (for in/out presets) or period (for loop presets).
    pub duration_frames: u64,
    #[serde(default = "default_animator_amp")]
    pub amplitude: f64,
    #[serde(default = "default_animator_freq")]
    pub frequency: f64,
}

fn default_animator_amp() -> f64 {
    12.0
}

fn default_animator_freq() -> f64 {
    1.0
}

fn default_font_family() -> String {
    "Noto Sans".to_string()
}

fn default_font_size() -> f64 {
    28.0
}

fn default_font_weight() -> u16 {
    400
}

fn default_text_color() -> [f64; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

fn default_leading() -> f64 {
    1.25
}

/// Complete rich text clip specification rendered by `cut-gfx` via `cosmic-text`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TextClipData {
    pub spans: Vec<TextSpan>,
    #[serde(default = "default_font_family")]
    pub font_family: String,
    #[serde(default = "default_font_size")]
    pub font_size: f64,
    #[serde(default = "default_font_weight")]
    pub weight: u16,
    #[serde(default)]
    pub italic: bool,
    #[serde(default = "default_text_color")]
    pub color: [f64; 4],
    #[serde(default)]
    pub tracking: f64,
    #[serde(default = "default_leading")]
    pub leading: f64,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub box_width: Option<f64>,
    #[serde(default)]
    pub box_height: Option<f64>,
    #[serde(default)]
    pub auto_fit: bool,
    #[serde(default)]
    pub stroke: Option<TextStroke>,
    #[serde(default)]
    pub shadow: Option<TextShadow>,
    #[serde(default)]
    pub background: Option<TextBackground>,
    #[serde(default)]
    pub gradient_fill: Option<TextGradient>,
    #[serde(default)]
    pub text_on_path: Option<TextOnPath>,
    #[serde(default)]
    pub animator: Option<TextAnimator>,
}

impl Default for TextClipData {
    fn default() -> Self {
        Self {
            spans: vec![TextSpan {
                text: "Title".to_string(),
                style: TextSpanStyle::default(),
            }],
            font_family: default_font_family(),
            font_size: default_font_size(),
            weight: default_font_weight(),
            italic: false,
            color: default_text_color(),
            tracking: 0.0,
            leading: default_leading(),
            align: TextAlign::Center,
            box_width: None,
            box_height: None,
            auto_fit: false,
            stroke: None,
            shadow: None,
            background: None,
            gradient_fill: None,
            text_on_path: None,
            animator: None,
        }
    }
}

/// Fill style for vector shape clips.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FillStyle {
    None,
    Solid {
        color: [f64; 4],
    },
    LinearGradient {
        start: Point2D,
        end: Point2D,
        stops: Vec<GradientStop>,
    },
    RadialGradient {
        center: Point2D,
        radius: f64,
        stops: Vec<GradientStop>,
    },
    ConicGradient {
        center: Point2D,
        start_angle_deg: f64,
        stops: Vec<GradientStop>,
    },
}

impl Default for FillStyle {
    fn default() -> Self {
        Self::Solid {
            color: [0.2, 0.65, 0.95, 1.0],
        }
    }
}

/// Stroke style (including dash pattern) for vector shape clips.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct StrokeStyle {
    pub color: [f64; 4],
    pub width: f64,
    #[serde(default)]
    pub dash_array: Vec<f64>,
    #[serde(default)]
    pub dash_offset: f64,
}

/// Normalized arc-length path trimmer (`start`, `end`, `offset` in `[0.0, 1.0]`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TrimPath {
    pub start: f64,
    pub end: f64,
    #[serde(default)]
    pub offset: f64,
}

/// Primitive or custom bezier vector shape geometry in normalized `[0, 1]` coordinates.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShapeGeometry {
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    RoundedRect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        corner_radius: f64,
    },
    Ellipse {
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
    },
    Polygon {
        cx: f64,
        cy: f64,
        radius: f64,
        sides: u32,
        #[serde(default)]
        rotation_deg: f64,
    },
    Star {
        cx: f64,
        cy: f64,
        outer_radius: f64,
        inner_radius: f64,
        points: u32,
        #[serde(default)]
        rotation_deg: f64,
    },
    Path {
        vertices: Vec<MaskVertex>,
        #[serde(default = "default_mask_closed")]
        closed: bool,
    },
}

/// Boolean path composition operator.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BooleanOp {
    Union,
    Subtract,
    Intersect,
    Xor,
}

/// Additional shape geometry combined with the base shape via a boolean operation.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct ShapeBooleanLayer {
    pub op: BooleanOp,
    pub geometry: ShapeGeometry,
}

/// Complete vector graphics clip specification rendered by `cut-gfx`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct VectorShapeData {
    pub geometry: ShapeGeometry,
    #[serde(default)]
    pub boolean_layers: Vec<ShapeBooleanLayer>,
    #[serde(default)]
    pub fill: FillStyle,
    #[serde(default)]
    pub stroke: Option<StrokeStyle>,
    #[serde(default)]
    pub trim_path: Option<TrimPath>,
}

/// Pen-tool bezier path edit operation applied to a `ShapeGeometry::Path` clip.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ShapePathOp {
    InsertVertex {
        index: usize,
        vertex: MaskVertex,
    },
    MoveVertex {
        index: usize,
        position: Point2D,
        #[serde(default)]
        in_handle: Option<Point2D>,
        #[serde(default)]
        out_handle: Option<Point2D>,
    },
    DeleteVertex {
        index: usize,
    },
    SetClosed {
        closed: bool,
    },
}

/// Embedded SVG document rendered via `resvg`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct SvgData {
    pub xml: String,
    #[serde(default = "default_mask_enabled")]
    pub preserve_aspect: bool,
}

/// Programmable TSX/JS composition embedded as a timeline clip and rendered via `cut-comp`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct CompositionClipData {
    pub entry_path: String,
    #[serde(default)]
    pub source_files: BTreeMap<String, String>,
    #[serde(default)]
    pub composition_id: Option<String>,
    #[serde(default)]
    pub props: serde_json::Value,
    #[serde(default)]
    pub root_dir: Option<String>,
}

/// Output channel layout supported by the multitrack audio mixer and export pipeline.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AudioChannelLayout {
    #[default]
    Stereo,
    Surround51,
}

impl AudioChannelLayout {
    pub fn channel_count(self) -> usize {
        match self {
            Self::Stereo => 2,
            Self::Surround51 => 6,
        }
    }
}

/// Audio crossfade gain law.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AudioCrossfadeCurve {
    #[default]
    ConstantPower,
    ConstantGain,
}

/// Audio crossfade attached to a clip's in or out boundary.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct AudioCrossfade {
    #[serde(default)]
    pub curve: AudioCrossfadeCurve,
    pub duration_frames: u64,
    #[serde(default)]
    pub alignment: TransitionAlignment,
}

/// Parametric EQ filter band topology.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum EqBandKind {
    LowShelf,
    HighShelf,
    #[default]
    Peak,
    LowPass,
    HighPass,
}

/// Single parametric biquad EQ band.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct EqBand {
    #[serde(default)]
    pub kind: EqBandKind,
    pub freq_hz: f64,
    #[serde(default)]
    pub gain_db: f64,
    #[serde(default = "default_eq_q")]
    pub q: f64,
    #[serde(default = "default_mask_enabled")]
    pub enabled: bool,
}

fn default_eq_q() -> f64 {
    1.0
}

fn default_audio_speed() -> f64 {
    1.0
}

fn default_audio_mix() -> f64 {
    1.0
}

fn default_audio_sample_rate() -> u32 {
    48_000
}

/// Deterministic audio DSP effect processors supported by `cut-audio`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AudioDspKind {
    ParametricEq,
    Compressor,
    Limiter,
    NoiseGate,
    DeEsser,
    Reverb,
    Delay,
    PitchShift,
    TimeStretch,
    NoiseReduction,
}

/// Target scope where an `AudioDspEffect` is inserted.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AudioDspTargetKind {
    Clip,
    Track,
    Bus,
    Master,
}

/// Single audio DSP effect instance in a clip, track, bus, or master chain.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct AudioDspEffect {
    pub id: String,
    pub kind: AudioDspKind,
    #[serde(default = "default_mask_enabled")]
    pub enabled: bool,
    #[serde(default = "default_audio_mix")]
    pub mix: f64,
    #[serde(default)]
    pub params: BTreeMap<String, f64>,
    #[serde(default)]
    pub eq_bands: Vec<EqBand>,
}

/// Per-clip audio mixing, time-stretch, crossfade, and DSP chain parameters.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct ClipAudioParams {
    #[serde(default)]
    pub gain_db: f64,
    #[serde(default)]
    pub pan: f64,
    #[serde(default = "default_audio_speed")]
    pub speed: f64,
    #[serde(default)]
    pub pitch_semitones: f64,
    #[serde(default = "default_mask_enabled")]
    pub pitch_preserve: bool,
    #[serde(default)]
    pub crossfade_in: Option<AudioCrossfade>,
    #[serde(default)]
    pub crossfade_out: Option<AudioCrossfade>,
    #[serde(default)]
    pub dsp_chain: Vec<AudioDspEffect>,
}

impl Default for ClipAudioParams {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            pan: 0.0,
            speed: 1.0,
            pitch_semitones: 0.0,
            pitch_preserve: true,
            crossfade_in: None,
            crossfade_out: None,
            dsp_chain: Vec::new(),
        }
    }
}

/// Per-track audio mixing, bus routing, channel layout, and DSP chain settings.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct TrackAudioSettings {
    #[serde(default)]
    pub gain_db: f64,
    #[serde(default)]
    pub pan: f64,
    #[serde(default)]
    pub bus_id: Option<String>,
    #[serde(default)]
    pub channel_layout: AudioChannelLayout,
    #[serde(default)]
    pub dsp_chain: Vec<AudioDspEffect>,
}

/// Submix audio bus that receives routed tracks/buses and outputs to another bus or master.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct AudioBus {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub gain_db: f64,
    #[serde(default)]
    pub pan: f64,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub channel_layout: AudioChannelLayout,
    #[serde(default)]
    pub output_bus_id: Option<String>,
    #[serde(default)]
    pub dsp_chain: Vec<AudioDspEffect>,
}

/// Sidechain ducking link: audio envelope on `trigger_track_id` compresses `target_track_id`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct SidechainLink {
    pub id: String,
    pub trigger_track_id: String,
    pub target_track_id: String,
    pub threshold_db: f64,
    pub ratio: f64,
    pub attack_ms: f64,
    pub release_ms: f64,
    #[serde(default = "default_mask_enabled")]
    pub enabled: bool,
}

/// Supported audio-only export formats.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AudioExportFormat {
    #[default]
    Wav16,
    Wav24,
    Wav32f,
    Flac,
    Aac,
    Opus,
    Mp3,
}

/// Validated audio export job specification recorded on the timeline.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct AudioExportSpec {
    pub id: String,
    pub output_path: String,
    pub format: AudioExportFormat,
    #[serde(default = "default_audio_sample_rate")]
    pub sample_rate: u32,
    #[serde(default)]
    pub channel_layout: AudioChannelLayout,
    #[serde(default)]
    pub bitrate_kbps: Option<u32>,
    #[serde(default)]
    pub target_lufs: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Clip {
    pub id: String,
    pub track_id: String,
    pub asset_id: String,
    #[serde(default)]
    pub kind: ClipKind,
    pub name: String,
    pub start_frame: u64,
    pub duration_frames: u64,
    pub source_in_frame: u64,
    #[serde(default)]
    pub source_duration_frames: Option<u64>,
    #[serde(default)]
    pub transition_in: Transition,
    #[serde(default)]
    pub transition_out: Transition,
    #[serde(default)]
    pub color_label: ClipColorLabel,
    #[serde(default)]
    pub link_id: Option<String>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub nested_sequence_id: Option<String>,
    #[serde(default)]
    pub compound_id: Option<String>,
    #[serde(default)]
    pub subclip_id: Option<String>,
    #[serde(default)]
    pub reversed: bool,
    #[serde(default)]
    pub freeze_frame: Option<FreezeFrame>,
    #[serde(default)]
    pub transform: Transform3D,
    #[serde(default)]
    pub frame_blending: bool,
    #[serde(default)]
    pub blend_mode: BlendMode,
    #[serde(default)]
    pub motion_blur: bool,
    #[serde(default)]
    pub keyframes: BTreeMap<String, KeyframeTrack>,
    #[serde(default)]
    pub time_remap: Option<TimeRemapCurve>,
    #[serde(default)]
    pub effects: Vec<EffectInstance>,
    #[serde(default)]
    pub color_grade: Option<ColorGradeSpec>,
    #[serde(default)]
    pub masks: Vec<ClipMask>,
    #[serde(default)]
    pub text: Option<TextClipData>,
    #[serde(default)]
    pub shape: Option<VectorShapeData>,
    #[serde(default)]
    pub svg: Option<SvgData>,
    #[serde(default)]
    pub composition: Option<CompositionClipData>,
    #[serde(default)]
    pub audio: ClipAudioParams,
}

impl Clip {
    pub fn end_frame(&self) -> u64 {
        self.start_frame.saturating_add(self.duration_frames)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub kind: TrackKind,
    pub muted: bool,
    pub solo: bool,
    pub locked: bool,
    #[serde(default = "default_targeted")]
    pub targeted: bool,
    #[serde(default)]
    pub default_transition: Option<Transition>,
    #[serde(default)]
    pub audio: TrackAudioSettings,
}

fn default_targeted() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct Asset {
    pub id: String,
    pub path: String,
    pub duration_frames: u64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct Subclip {
    pub id: String,
    pub asset_id: String,
    pub name: String,
    pub in_frame: u64,
    pub out_frame: u64,
}

impl Subclip {
    pub fn duration_frames(&self) -> u64 {
        self.out_frame.saturating_sub(self.in_frame)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Sequence {
    pub id: String,
    pub name: String,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub tracks: Vec<Track>,
    pub clips: Vec<Clip>,
    #[serde(default)]
    pub output_color_space: InputColorSpace,
    #[serde(default)]
    pub output_tone_mapping: ToneMapping,
}

impl Sequence {
    pub fn duration_frames(&self) -> u64 {
        self.clips.iter().map(Clip::end_frame).max().unwrap_or(0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct CompoundClipDef {
    pub id: String,
    pub name: String,
    pub clips: Vec<Clip>,
    pub duration_frames: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct RangeMarker {
    pub id: String,
    pub start_frame: u64,
    pub duration_frames: u64,
    pub label: String,
    pub color: ClipColorLabel,
    pub notes: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct ClipSelector {
    #[serde(default)]
    pub track_id: Option<String>,
    #[serde(default)]
    pub track_kind: Option<TrackKind>,
    #[serde(default)]
    pub clip_kind: Option<ClipKind>,
    #[serde(default)]
    pub asset_id: Option<String>,
    #[serde(default)]
    pub color_label: Option<ClipColorLabel>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub link_id: Option<String>,
    #[serde(default)]
    pub name_contains: Option<String>,
    #[serde(default)]
    pub overlaps_start: Option<u64>,
    #[serde(default)]
    pub overlaps_end: Option<u64>,
    #[serde(default)]
    pub min_duration: Option<u64>,
    #[serde(default)]
    pub max_duration: Option<u64>,
    #[serde(default)]
    pub reversed: Option<bool>,
    #[serde(default)]
    pub has_freeze_frame: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct ResolvedClipSegment {
    pub clip_id: String,
    pub source_asset_id: String,
    pub timeline_start_frame: u64,
    pub duration_frames: u64,
    pub source_in_frame: u64,
    pub reversed: bool,
    pub depth: usize,
}

/// Proxy generation status for an asset in the Media Bin.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProxyStatus {
    #[default]
    None,
    Generating,
    Ready,
    Offline,
}

/// Media Bin metadata (bin folder, tags, proxy status) keyed by `asset_id` on `Timeline`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
pub struct AssetMetadata {
    #[serde(default)]
    pub bin: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub proxy_status: ProxyStatus,
}

/// Multicam angle metadata keyed by `clip_id` on `Timeline`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct MulticamClipState {
    pub angle_asset_ids: Vec<String>,
    pub active_angle: usize,
}

/// Timed caption cue stored on `Timeline` for the Captions panel and MCP tools.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct CaptionCue {
    pub id: String,
    pub start_frame: u64,
    pub end_frame: u64,
    pub text: String,
    #[serde(default)]
    pub speaker: Option<String>,
}

/// Named TSX/JS composition workspace stored in a project timeline for Studio/MCP authoring.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct CompositionProject {
    pub id: String,
    pub entry_path: String,
    #[serde(default)]
    pub source_files: BTreeMap<String, String>,
    #[serde(default)]
    pub composition_id: Option<String>,
    #[serde(default)]
    pub props: serde_json::Value,
    #[serde(default)]
    pub root_dir: Option<String>,
}

fn default_confidence() -> f64 {
    1.0
}

fn default_transcript_language() -> String {
    "en".to_string()
}

fn default_unit_scale() -> f64 {
    1.0
}

fn default_use_proxy() -> bool {
    true
}

fn default_proxy_profile() -> String {
    "quarter_720p".to_string()
}

/// Single timed word inside a clip transcript with optional speaker diarization and filler tagging.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TranscriptWord {
    pub id: String,
    pub text: String,
    /// Clip-local start frame (inclusive).
    pub start_frame: u64,
    /// Clip-local end frame (exclusive, strictly > `start_frame`).
    pub end_frame: u64,
    #[serde(default = "default_confidence")]
    pub confidence: f64,
    #[serde(default)]
    pub speaker: Option<String>,
    #[serde(default)]
    pub is_filler: bool,
}

/// Word-level timed transcript attached to a clip for transcript-based editing and captions.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct ClipTranscript {
    pub clip_id: String,
    #[serde(default = "default_transcript_language")]
    pub language: String,
    #[serde(default)]
    pub words: Vec<TranscriptWord>,
}

/// One tracked transform sample at a clip-local frame (normalized `[0.0, 1.0]` position).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TrackSample {
    pub frame: u64,
    pub x: f64,
    pub y: f64,
    #[serde(default = "default_unit_scale")]
    pub scale: f64,
    #[serde(default)]
    pub rotation_deg: f64,
    #[serde(default = "default_confidence")]
    pub confidence: f64,
}

/// Point or planar motion track attached to a clip for match-moving, callouts, and tracked masks.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct MotionTrack {
    pub id: String,
    pub clip_id: String,
    pub label: String,
    pub samples: Vec<TrackSample>,
}

/// Proxy media mapping attached to an asset for seamless proxy/original toggling.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct AssetProxyConfig {
    pub proxy_path: String,
    #[serde(default = "default_use_proxy")]
    pub use_proxy: bool,
    pub width: u32,
    pub height: u32,
    #[serde(default = "default_proxy_profile")]
    pub profile: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Timeline {
    pub schema_version: String,
    pub name: String,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub tracks: Vec<Track>,
    pub clips: Vec<Clip>,
    pub assets: Vec<Asset>,
    #[serde(default)]
    pub subclips: Vec<Subclip>,
    #[serde(default)]
    pub nested_sequences: Vec<Sequence>,
    #[serde(default)]
    pub compound_clips: Vec<CompoundClipDef>,
    #[serde(default)]
    pub markers: Vec<RangeMarker>,
    #[serde(default)]
    pub clipboard: Vec<Clip>,
    #[serde(default)]
    pub keyframe_clipboard: Vec<Keyframe>,
    #[serde(default)]
    pub effect_clipboard: Vec<EffectInstance>,
    #[serde(default)]
    pub effect_presets: BTreeMap<String, EffectPreset>,
    #[serde(default)]
    pub output_color_space: InputColorSpace,
    #[serde(default)]
    pub output_tone_mapping: ToneMapping,
    #[serde(default = "default_audio_sample_rate")]
    pub audio_sample_rate: u32,
    #[serde(default)]
    pub audio_channel_layout: AudioChannelLayout,
    #[serde(default)]
    pub audio_buses: Vec<AudioBus>,
    #[serde(default)]
    pub sidechain_links: Vec<SidechainLink>,
    #[serde(default)]
    pub master_audio_dsp: Vec<AudioDspEffect>,
    #[serde(default)]
    pub audio_export_jobs: Vec<AudioExportSpec>,
    #[serde(default)]
    pub compositions: BTreeMap<String, CompositionProject>,
    #[serde(default)]
    pub track_heights: BTreeMap<String, u16>,
    #[serde(default)]
    pub asset_metadata: BTreeMap<String, AssetMetadata>,
    #[serde(default)]
    pub multicam_clips: BTreeMap<String, MulticamClipState>,
    #[serde(default)]
    pub captions: Vec<CaptionCue>,
    #[serde(default)]
    pub asset_proxies: BTreeMap<String, AssetProxyConfig>,
    #[serde(default)]
    pub transcripts: BTreeMap<String, ClipTranscript>,
    #[serde(default)]
    pub motion_tracks: BTreeMap<String, MotionTrack>,
    pub(crate) next_id: u64,
}

impl Timeline {
    pub fn new(name: impl Into<String>, fps: u32, width: u32, height: u32) -> Self {
        Self {
            schema_version: "1.4".to_string(),
            name: name.into(),
            fps,
            width,
            height,
            tracks: vec![
                Track {
                    id: "track_v1".to_string(),
                    name: "V1 Main".to_string(),
                    kind: TrackKind::Video,
                    muted: false,
                    solo: false,
                    locked: false,
                    targeted: true,
                    default_transition: None,
                    audio: TrackAudioSettings::default(),
                },
                Track {
                    id: "track_a1".to_string(),
                    name: "A1 Audio".to_string(),
                    kind: TrackKind::Audio,
                    muted: false,
                    solo: false,
                    locked: false,
                    targeted: true,
                    default_transition: None,
                    audio: TrackAudioSettings::default(),
                },
            ],
            clips: Vec::new(),
            assets: Vec::new(),
            subclips: Vec::new(),
            nested_sequences: Vec::new(),
            compound_clips: Vec::new(),
            markers: Vec::new(),
            clipboard: Vec::new(),
            keyframe_clipboard: Vec::new(),
            effect_clipboard: Vec::new(),
            effect_presets: BTreeMap::new(),
            output_color_space: InputColorSpace::Srgb,
            output_tone_mapping: ToneMapping::None,
            audio_sample_rate: 48_000,
            audio_channel_layout: AudioChannelLayout::Stereo,
            audio_buses: Vec::new(),
            sidechain_links: Vec::new(),
            master_audio_dsp: Vec::new(),
            audio_export_jobs: Vec::new(),
            compositions: BTreeMap::new(),
            track_heights: BTreeMap::new(),
            asset_metadata: BTreeMap::new(),
            multicam_clips: BTreeMap::new(),
            captions: Vec::new(),
            asset_proxies: BTreeMap::new(),
            transcripts: BTreeMap::new(),
            motion_tracks: BTreeMap::new(),
            next_id: 1,
        }
    }

    /// Returns the active filesystem path for an asset, honoring proxy mode when enabled.
    #[must_use]
    pub fn effective_asset_path(&self, asset_id: &str) -> Option<&str> {
        if let Some(proxy) = self.asset_proxies.get(asset_id) {
            if proxy.use_proxy && !proxy.proxy_path.trim().is_empty() {
                return Some(proxy.proxy_path.as_str());
            }
        }
        self.assets
            .iter()
            .find(|a| a.id == asset_id)
            .map(|a| a.path.as_str())
    }

    /// Returns the visual lane height in logical pixels for a track (default `56`).
    #[must_use]
    pub fn track_height_px(&self, track_id: &str) -> u16 {
        self.track_heights.get(track_id).copied().unwrap_or(56)
    }

    /// Returns bin/tags/proxy metadata for an asset.
    #[must_use]
    pub fn asset_metadata_for(&self, asset_id: &str) -> AssetMetadata {
        self.asset_metadata
            .get(asset_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Returns IDs of all clips on `track_id` (or all unlocked tracks if `None`) whose
    /// `start_frame >= from_frame` (Track Select Forward tool).
    #[must_use]
    pub fn select_track_forward(&self, track_id: Option<&str>, from_frame: u64) -> Vec<String> {
        let mut matched: Vec<&Clip> = self
            .clips
            .iter()
            .filter(|c| {
                if c.start_frame < from_frame {
                    return false;
                }
                if let Some(tid) = track_id {
                    c.track_id == tid
                } else {
                    self.tracks
                        .iter()
                        .find(|t| t.id == c.track_id)
                        .is_some_and(|t| !t.locked)
                }
            })
            .collect();
        matched.sort_by_key(|c| (c.start_frame, c.track_id.as_str(), c.id.as_str()));
        matched.into_iter().map(|c| c.id.clone()).collect()
    }

    pub fn scene_cuts(&self) -> Vec<u64> {
        let mut cuts: Vec<u64> = self
            .clips
            .iter()
            .flat_map(|c| [c.start_frame, c.end_frame()])
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        cuts
    }

    pub fn has_overlaps(&self) -> bool {
        for track in &self.tracks {
            let mut track_clips: Vec<&Clip> = self
                .clips
                .iter()
                .filter(|c| c.track_id == track.id)
                .collect();
            track_clips.sort_by_key(|c| (c.start_frame, c.end_frame()));
            for pair in track_clips.windows(2) {
                if pair[0].end_frame() > pair[1].start_frame {
                    return true;
                }
            }
        }
        false
    }

    pub fn track_has_overlap(
        &self,
        track_id: &str,
        start_frame: u64,
        end_frame: u64,
        ignore_ids: &[&str],
    ) -> bool {
        self.clips.iter().any(|c| {
            c.track_id == track_id
                && !ignore_ids.contains(&c.id.as_str())
                && start_frame < c.end_frame()
                && end_frame > c.start_frame
        })
    }

    pub fn select_clips(&self, selector: &ClipSelector) -> Vec<&Clip> {
        self.clips
            .iter()
            .filter(|clip| {
                if let Some(ref tid) = selector.track_id {
                    if &clip.track_id != tid {
                        return false;
                    }
                }
                if let Some(tk) = selector.track_kind {
                    let matches_kind = self
                        .tracks
                        .iter()
                        .find(|t| t.id == clip.track_id)
                        .is_some_and(|t| t.kind == tk);
                    if !matches_kind {
                        return false;
                    }
                }
                if let Some(ck) = selector.clip_kind {
                    if clip.kind != ck {
                        return false;
                    }
                }
                if let Some(ref aid) = selector.asset_id {
                    if &clip.asset_id != aid {
                        return false;
                    }
                }
                if let Some(color) = selector.color_label {
                    if clip.color_label != color {
                        return false;
                    }
                }
                if let Some(ref gid) = selector.group_id {
                    if clip.group_id.as_deref() != Some(gid.as_str()) {
                        return false;
                    }
                }
                if let Some(ref lid) = selector.link_id {
                    if clip.link_id.as_deref() != Some(lid.as_str()) {
                        return false;
                    }
                }
                if let Some(ref needle) = selector.name_contains {
                    if !clip.name.to_lowercase().contains(&needle.to_lowercase()) {
                        return false;
                    }
                }
                if let (Some(os), Some(oe)) = (selector.overlaps_start, selector.overlaps_end) {
                    if !(clip.start_frame < oe && clip.end_frame() > os) {
                        return false;
                    }
                }
                if let Some(min_d) = selector.min_duration {
                    if clip.duration_frames < min_d {
                        return false;
                    }
                }
                if let Some(max_d) = selector.max_duration {
                    if clip.duration_frames > max_d {
                        return false;
                    }
                }
                if let Some(rev) = selector.reversed {
                    if clip.reversed != rev {
                        return false;
                    }
                }
                if let Some(has_ff) = selector.has_freeze_frame {
                    if clip.freeze_frame.is_some() != has_ff {
                        return false;
                    }
                }
                true
            })
            .collect()
    }

    pub fn resolve_flattened_clips(&self) -> Result<Vec<ResolvedClipSegment>, StructuredError> {
        let mut out = Vec::new();
        let mut visited = BTreeSet::new();
        for clip in &self.clips {
            let ctx = ResolveContext {
                base_timeline_start: clip.start_frame,
                window_duration: clip.duration_frames,
                window_source_in: clip.source_in_frame,
                parent_reversed: clip.reversed,
                depth: 0,
            };
            self.resolve_clip_recursive(clip, ctx, &mut visited, &mut out)?;
        }
        out.sort_by_key(|s| (s.timeline_start_frame, s.depth));
        Ok(out)
    }

    fn resolve_clip_recursive(
        &self,
        clip: &Clip,
        ctx: ResolveContext,
        visited_sequences: &mut BTreeSet<String>,
        out: &mut Vec<ResolvedClipSegment>,
    ) -> Result<(), StructuredError> {
        if ctx.depth > 16 {
            return Err(StructuredError::new(
                "NESTED_SEQUENCE_CYCLE",
                "Maximum nesting depth exceeded while resolving clips.",
                "Remove cyclic nested sequence references.",
            ));
        }
        match clip.kind {
            ClipKind::Subclip => {
                let sub_id = clip.subclip_id.as_deref().unwrap_or("");
                let sub = self
                    .subclips
                    .iter()
                    .find(|s| s.id == sub_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "SUBCLIP_NOT_FOUND",
                            format!("Subclip '{sub_id}' not found during resolution."),
                            "Ensure the referenced subclip exists in timeline.subclips.",
                        )
                    })?;
                let max_dur = sub.duration_frames().saturating_sub(ctx.window_source_in);
                let dur = ctx.window_duration.min(max_dur);
                if dur > 0 {
                    out.push(ResolvedClipSegment {
                        clip_id: clip.id.clone(),
                        source_asset_id: sub.asset_id.clone(),
                        timeline_start_frame: ctx.base_timeline_start,
                        duration_frames: dur,
                        source_in_frame: sub.in_frame + ctx.window_source_in,
                        reversed: ctx.parent_reversed,
                        depth: ctx.depth,
                    });
                }
            }
            ClipKind::NestedSequence => {
                let seq_id = clip.nested_sequence_id.as_deref().unwrap_or("");
                if !visited_sequences.insert(seq_id.to_string()) {
                    return Err(StructuredError::new(
                        "NESTED_SEQUENCE_CYCLE",
                        format!("Detected cyclic nested sequence '{seq_id}'."),
                        "Break circular references between nested sequences.",
                    ));
                }
                let seq = self
                    .nested_sequences
                    .iter()
                    .find(|s| s.id == seq_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "SEQUENCE_NOT_FOUND",
                            format!("Nested sequence '{seq_id}' not found."),
                            "Create the nested sequence before referencing it.",
                        )
                    })?;
                let win_end = ctx.window_source_in.saturating_add(ctx.window_duration);
                for inner in &seq.clips {
                    let seg_start = inner.start_frame.max(ctx.window_source_in);
                    let seg_end = inner.end_frame().min(win_end);
                    if seg_end > seg_start {
                        let offset_in_inner = seg_start - inner.start_frame;
                        let tl_start = ctx.base_timeline_start + (seg_start - ctx.window_source_in);
                        let child_ctx = ResolveContext {
                            base_timeline_start: tl_start,
                            window_duration: seg_end - seg_start,
                            window_source_in: inner.source_in_frame + offset_in_inner,
                            parent_reversed: ctx.parent_reversed ^ inner.reversed,
                            depth: ctx.depth + 1,
                        };
                        self.resolve_clip_recursive(inner, child_ctx, visited_sequences, out)?;
                    }
                }
                visited_sequences.remove(seq_id);
            }
            ClipKind::Compound => {
                let comp_id = clip.compound_id.as_deref().unwrap_or("");
                let comp = self
                    .compound_clips
                    .iter()
                    .find(|c| c.id == comp_id)
                    .ok_or_else(|| {
                        StructuredError::new(
                            "COMPOUND_NOT_FOUND",
                            format!("Compound clip '{comp_id}' not found."),
                            "Create the compound clip before resolving it.",
                        )
                    })?;
                let win_end = ctx.window_source_in.saturating_add(ctx.window_duration);
                for inner in &comp.clips {
                    let seg_start = inner.start_frame.max(ctx.window_source_in);
                    let seg_end = inner.end_frame().min(win_end);
                    if seg_end > seg_start {
                        let offset_in_inner = seg_start - inner.start_frame;
                        let tl_start = ctx.base_timeline_start + (seg_start - ctx.window_source_in);
                        let child_ctx = ResolveContext {
                            base_timeline_start: tl_start,
                            window_duration: seg_end - seg_start,
                            window_source_in: inner.source_in_frame + offset_in_inner,
                            parent_reversed: ctx.parent_reversed ^ inner.reversed,
                            depth: ctx.depth + 1,
                        };
                        self.resolve_clip_recursive(inner, child_ctx, visited_sequences, out)?;
                    }
                }
            }
            ClipKind::Media
            | ClipKind::Adjustment
            | ClipKind::Text
            | ClipKind::Shape
            | ClipKind::Svg
            | ClipKind::Composition => {
                out.push(ResolvedClipSegment {
                    clip_id: clip.id.clone(),
                    source_asset_id: clip.asset_id.clone(),
                    timeline_start_frame: ctx.base_timeline_start,
                    duration_frames: ctx.window_duration,
                    source_in_frame: ctx.window_source_in,
                    reversed: ctx.parent_reversed,
                    depth: ctx.depth,
                });
            }
        }
        Ok(())
    }

    pub(crate) fn alloc_id(&mut self, prefix: &str) -> String {
        let id = format!("{prefix}_{}", self.next_id);
        self.next_id += 1;
        id
    }
}

#[derive(Debug, Clone, Copy)]
struct ResolveContext {
    base_timeline_start: u64,
    window_duration: u64,
    window_source_in: u64,
    parent_reversed: bool,
    depth: usize,
}
