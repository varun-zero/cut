use crate::error::CompError;
use crate::scene::{CssLength, NodeStyle, RichTextSpan, SceneNode};
use cut_core::{TextAlign, TextClipData, TextSpan, TextSpanStyle};
use cut_gfx::{measure_text_clip, FontManager};
use serde::{Deserialize, Serialize};
use taffy::prelude::*;
use taffy::{LayoutOutput, ResolveOrZero};

/// Computed layout box in canvas pixel coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Scene node annotated with relative and absolute computed layout rects from `taffy`.
#[derive(Debug, Clone, PartialEq)]
pub struct LaidOutNode {
    pub node: SceneNode,
    pub rel_rect: LayoutRect,
    pub abs_rect: LayoutRect,
    pub children: Vec<LaidOutNode>,
}

#[derive(Debug, Clone)]
struct InheritedLayoutText {
    font_size: f32,
    line_height_mult: f32,
    letter_spacing: f32,
    font_family: String,
    font_weight: u16,
    italic: bool,
    text_transform: Option<String>,
    white_space: Option<String>,
}

impl Default for InheritedLayoutText {
    fn default() -> Self {
        Self {
            font_size: 24.0,
            line_height_mult: 1.25,
            letter_spacing: 0.0,
            font_family: "DejaVu Sans".to_string(),
            font_weight: 400,
            italic: false,
            text_transform: None,
            white_space: None,
        }
    }
}

impl InheritedLayoutText {
    fn merge(&self, style: &NodeStyle) -> Self {
        let mut next = self.clone();
        if let Some(px) = parse_px(&style.font_size) {
            next.font_size = px.max(6.0);
        }
        if let Some(ref lh) = style.line_height {
            next.line_height_mult = parse_line_height_mult(lh, next.font_size);
        }
        if let Some(px) = parse_px(&style.letter_spacing) {
            next.letter_spacing = px;
        }
        if let Some(ref fam) = style.font_family {
            if !fam.trim().is_empty() {
                next.font_family = fam.trim().to_string();
            }
        }
        if let Some(ref fw) = style.font_weight {
            next.font_weight = parse_layout_font_weight(fw);
        }
        if let Some(ref fs) = style.font_style {
            let lower = fs.trim().to_ascii_lowercase();
            next.italic = lower == "italic" || lower == "oblique";
        }
        if let Some(ref tt) = style.text_transform {
            next.text_transform = Some(tt.trim().to_ascii_lowercase());
        }
        if let Some(ref ws) = style.white_space {
            next.white_space = Some(ws.trim().to_ascii_lowercase());
        }
        next
    }

    fn line_height_px(&self) -> f32 {
        (self.font_size * self.line_height_mult.max(0.8)).max(self.font_size)
    }

    fn is_no_wrap(&self) -> bool {
        matches!(self.white_space.as_deref(), Some("nowrap" | "pre"))
    }
}

/// Optional intrinsic measure context for leaf nodes (e.g. text blocks, canvases, SVGs).
#[derive(Debug, Clone, Default)]
struct LeafMeasure {
    text: Option<String>,
    rich_spans: Vec<RichTextSpan>,
    text_ctx: InheritedLayoutText,
    canvas_size: Option<(f32, f32)>,
}

#[derive(Debug, Clone, Copy)]
enum GridTrack {
    Fr(f32),
    Px(f32),
    Percent(f32),
}

/// Computes deterministic flexbox layout via `taffy` for the given `SceneNode` tree inside a
/// `(canvas_width, canvas_height)` viewport.
pub fn compute_scene_layout(
    root: &SceneNode,
    canvas_width: u32,
    canvas_height: u32,
) -> Result<LaidOutNode, CompError> {
    compute_scene_layout_internal(root, canvas_width, canvas_height, None)
}

/// Computes deterministic layout via `taffy` using `cosmic-text` HarfBuzz shaping via `FontManager`
/// for pixel-accurate intrinsic text measurement.
pub fn compute_scene_layout_with_fonts(
    root: &SceneNode,
    canvas_width: u32,
    canvas_height: u32,
    fonts: &mut FontManager,
) -> Result<LaidOutNode, CompError> {
    compute_scene_layout_internal(root, canvas_width, canvas_height, Some(fonts))
}

fn compute_scene_layout_internal(
    root: &SceneNode,
    canvas_width: u32,
    canvas_height: u32,
    mut fonts: Option<&mut FontManager>,
) -> Result<LaidOutNode, CompError> {
    let mut tree: TaffyTree<LeafMeasure> = TaffyTree::new();
    let root_text = InheritedLayoutText::default();
    let root_id = build_taffy_subtree(
        &mut tree,
        root,
        true,
        canvas_width,
        canvas_height,
        &root_text,
        None,
    )?;

    tree.compute_layout_with_measure(
        root_id,
        Size {
            width: AvailableSpace::Definite(canvas_width as f32),
            height: AvailableSpace::Definite(canvas_height as f32),
        },
        |inputs, _node_id, node_context, style| {
            let pad_x = resolve_lp_px(style.padding.left, canvas_width as f32)
                + resolve_lp_px(style.padding.right, canvas_width as f32);
            let pad_y = resolve_lp_px(style.padding.top, canvas_height as f32)
                + resolve_lp_px(style.padding.bottom, canvas_height as f32);
            let inner_avail = Size {
                width: match inputs.available_space.width {
                    AvailableSpace::Definite(w) => AvailableSpace::Definite((w - pad_x).max(0.0)),
                    other => other,
                },
                height: match inputs.available_space.height {
                    AvailableSpace::Definite(h) => AvailableSpace::Definite((h - pad_y).max(0.0)),
                    other => other,
                },
            };
            let inner_known = Size {
                width: inputs.known_dimensions.width.map(|w| (w - pad_x).max(0.0)),
                height: inputs.known_dimensions.height.map(|h| (h - pad_y).max(0.0)),
            };
            let content = measure_leaf(
                inner_known,
                inner_avail,
                node_context,
                fonts.as_deref_mut(),
            );
            LayoutOutput::from_outer_size(Size {
                width: inputs
                    .known_dimensions
                    .width
                    .unwrap_or(content.width + pad_x),
                height: inputs
                    .known_dimensions
                    .height
                    .unwrap_or(content.height + pad_y),
            })
        },
    )
    .map_err(|e| CompError::Layout(format!("{e:?}")))?;

    extract_laid_out(&tree, root_id, root, 0.0, 0.0)
}

fn resolve_lp_px(lp: LengthPercentage, basis: f32) -> f32 {
    lp.resolve_or_zero(Some(basis), |_, _| 0.0)
}

#[derive(Debug, Clone, Copy)]
struct GridChildHint {
    track: GridTrack,
    total_fr: f32,
    single_row: bool,
    col_count: usize,
}

fn build_taffy_subtree(
    tree: &mut TaffyTree<LeafMeasure>,
    node: &SceneNode,
    is_root: bool,
    canvas_width: u32,
    canvas_height: u32,
    inherited_text: &InheritedLayoutText,
    grid_hint: Option<GridChildHint>,
) -> Result<NodeId, CompError> {
    let text_ctx = inherited_text.merge(&node.style);
    let mut style = node_style_to_taffy(&node.style, node.tag.as_deref());

    if let Some(hint) = grid_hint {
        if node.style.width.is_none() {
            match hint.track {
                GridTrack::Px(px) => {
                    style.size.width = Dimension::length(px);
                    style.flex_shrink = 0.0;
                }
                GridTrack::Percent(pct) => {
                    style.size.width = Dimension::percent(pct / 100.0);
                    style.flex_shrink = 0.0;
                }
                GridTrack::Fr(fr) => {
                    if hint.single_row {
                        style.flex_grow = fr.max(0.01);
                        style.flex_shrink = 1.0;
                        style.size.width = Dimension::length(0.0);
                        style.min_size.width = LengthPercentageAuto::length(0.0);
                    } else {
                        let frac = if hint.total_fr > 0.0 {
                            (fr / hint.total_fr).clamp(0.05, 1.0)
                        } else {
                            1.0 / (hint.col_count.max(1) as f32)
                        };
                        style.size.width = Dimension::percent(frac);
                        style.flex_grow = 0.0;
                        style.flex_shrink = 1.0;
                    }
                }
            }
        }
    }

    if is_root {
        if node.style.width.is_none() {
            style.size.width = Dimension::length(canvas_width as f32);
        }
        if node.style.height.is_none() {
            style.size.height = Dimension::length(canvas_height as f32);
        }
        if node.style.display.is_none() {
            style.display = Display::Flex;
        }
    }

    let grid_tracks = if matches!(
        node.style.display.as_deref(),
        Some("grid" | "inline-grid")
    ) {
        node.style
            .grid_template_columns
            .as_deref()
            .map(parse_grid_template_columns)
            .filter(|v| !v.is_empty())
    } else {
        None
    };

    if let Some(ref tracks) = grid_tracks {
        style.display = Display::Flex;
        style.flex_direction = FlexDirection::Row;
        let single_row = node.children.len() <= tracks.len();
        style.flex_wrap = if single_row {
            FlexWrap::NoWrap
        } else {
            FlexWrap::Wrap
        };
    }

    if node.children.is_empty() {
        let canvas_size = if node.kind == "canvas2d" {
            Some((
                node.canvas_width.unwrap_or(300) as f32,
                node.canvas_height.unwrap_or(150) as f32,
            ))
        } else if node.kind == "svg_path" {
            node.svg_path.as_ref().map(|sp| {
                (
                    sp.view_box_width.unwrap_or(100.0).max(1.0) as f32,
                    sp.view_box_height.unwrap_or(100.0).max(1.0) as f32,
                )
            })
        } else if node.kind == "svg" {
            node.svg_doc.as_ref().and_then(|doc| {
                match (doc.width, doc.height) {
                    (Some(w), Some(h)) if w > 0.0 && h > 0.0 => Some((w as f32, h as f32)),
                    _ => None,
                }
            })
        } else {
            None
        };
        let measure = LeafMeasure {
            text: node.text.clone(),
            rich_spans: node.rich_spans.clone(),
            text_ctx,
            canvas_size,
        };
        tree.new_leaf_with_context(style, measure)
            .map_err(|e| CompError::Layout(format!("{e:?}")))
    } else {
        let mut child_ids = Vec::with_capacity(node.children.len());
        let total_fr: f32 = grid_tracks
            .as_ref()
            .map(|tracks| {
                tracks
                    .iter()
                    .filter_map(|t| match t {
                        GridTrack::Fr(v) => Some(*v),
                        _ => None,
                    })
                    .sum()
            })
            .unwrap_or(0.0);
        let single_row = grid_tracks
            .as_ref()
            .is_some_and(|tracks| node.children.len() <= tracks.len());

        for (idx, child) in node.children.iter().enumerate() {
            let child_hint = grid_tracks.as_ref().map(|tracks| GridChildHint {
                track: tracks[idx % tracks.len()],
                total_fr,
                single_row,
                col_count: tracks.len(),
            });
            let cid = build_taffy_subtree(
                tree,
                child,
                false,
                canvas_width,
                canvas_height,
                &text_ctx,
                child_hint,
            )?;
            child_ids.push(cid);
        }
        tree.new_with_children(style, &child_ids)
            .map_err(|e| CompError::Layout(format!("{e:?}")))
    }
}

fn measure_leaf(
    known_dimensions: Size<Option<f32>>,
    available_space: Size<AvailableSpace>,
    ctx: Option<&mut LeafMeasure>,
    fonts: Option<&mut FontManager>,
) -> Size<f32> {
    let Some(leaf) = ctx else {
        return Size {
            width: known_dimensions.width.unwrap_or(0.0),
            height: known_dimensions.height.unwrap_or(0.0),
        };
    };

    if let Some((cw, ch)) = leaf.canvas_size {
        return Size {
            width: known_dimensions.width.unwrap_or(cw),
            height: known_dimensions.height.unwrap_or(ch),
        };
    }

    if let Some(ref raw_text) = leaf.text {
        let no_wrap = leaf.text_ctx.is_no_wrap();
        let max_avail_w = if no_wrap {
            f32::INFINITY
        } else {
            match available_space.width {
                AvailableSpace::Definite(w) => w.max(leaf.text_ctx.font_size * 0.6),
                AvailableSpace::MinContent => leaf.text_ctx.font_size * 0.6,
                AvailableSpace::MaxContent => f32::INFINITY,
            }
        };
        let target_w = known_dimensions.width.unwrap_or(max_avail_w);

        if let Some(fm) = fonts {
            let clip_data = build_measure_text_clip(raw_text, &leaf.rich_spans, &leaf.text_ctx);
            let wrap_w = if target_w.is_finite() && !no_wrap {
                Some(target_w)
            } else {
                None
            };
            let (mw, mh) = measure_text_clip(&clip_data, wrap_w, fm);
            // Small +2px breathing room guards against subpixel rounding clips on the final glyph.
            let padded_w = (mw + 2.0).min(if no_wrap { f32::INFINITY } else { max_avail_w });
            return Size {
                width: known_dimensions.width.unwrap_or(padded_w),
                height: known_dimensions.height.unwrap_or(mh),
            };
        }

        // Deterministic fallback estimation when `compute_scene_layout` is invoked without a FontManager.
        let text = apply_text_transform_str(raw_text, leaf.text_ctx.text_transform.as_deref());
        let char_w = leaf.text_ctx.font_size * 0.62;
        let track = leaf.text_ctx.letter_spacing.max(0.0);
        let step_w = (char_w + track).max(1.0);
        let line_h = leaf.text_ctx.line_height_px();
        let mut longest_line = 0.0f32;
        let mut total_lines = 0usize;
        for paragraph in text.split('\n') {
            let count = paragraph.chars().count();
            let raw_w = if count == 0 {
                0.0
            } else {
                count as f32 * char_w + (count.saturating_sub(1)) as f32 * track + 4.0
            };
            if target_w.is_finite() && !no_wrap && raw_w > target_w && target_w > step_w {
                let chars_per_line = (target_w / step_w).floor().max(1.0) as usize;
                let wrapped = count.div_ceil(chars_per_line).max(1);
                total_lines += wrapped;
                longest_line = longest_line.max(target_w);
            } else {
                total_lines += 1;
                longest_line = longest_line.max(raw_w);
            }
        }
        let width = known_dimensions
            .width
            .unwrap_or_else(|| longest_line.min(max_avail_w));
        let height = known_dimensions
            .height
            .unwrap_or_else(|| (total_lines.max(1) as f32) * line_h);
        return Size { width, height };
    }

    Size {
        width: known_dimensions.width.unwrap_or(0.0),
        height: known_dimensions.height.unwrap_or(0.0),
    }
}

fn build_measure_text_clip(
    raw_text: &str,
    rich_spans: &[RichTextSpan],
    ctx: &InheritedLayoutText,
) -> TextClipData {
    let spans = if rich_spans.is_empty() {
        vec![TextSpan {
            text: apply_text_transform_str(raw_text, ctx.text_transform.as_deref()),
            style: TextSpanStyle::default(),
        }]
    } else {
        rich_spans
            .iter()
            .map(|rs| {
                let span_ctx = ctx.merge(&rs.style);
                TextSpan {
                    text: apply_text_transform_str(&rs.text, span_ctx.text_transform.as_deref()),
                    style: TextSpanStyle {
                        font_family: rs.style.font_family.clone(),
                        font_size: parse_px(&rs.style.font_size).map(f64::from),
                        weight: rs.style.font_weight.as_ref().map(parse_layout_font_weight),
                        italic: rs.style.font_style.as_deref().map(|s| {
                            let l = s.trim().to_ascii_lowercase();
                            l == "italic" || l == "oblique"
                        }),
                        width_stretch: None,
                        color: None,
                        tracking: parse_px(&rs.style.letter_spacing).map(f64::from),
                        opentype_features: Vec::new(),
                    },
                }
            })
            .collect()
    };

    TextClipData {
        spans,
        font_family: ctx.font_family.clone(),
        font_size: f64::from(ctx.font_size),
        weight: ctx.font_weight,
        italic: ctx.italic,
        color: [1.0, 1.0, 1.0, 1.0],
        tracking: f64::from(ctx.letter_spacing),
        leading: f64::from(ctx.line_height_mult),
        align: TextAlign::Left,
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

pub(crate) fn apply_text_transform_str(text: &str, transform: Option<&str>) -> String {
    match transform {
        Some("uppercase") => text.to_uppercase(),
        Some("lowercase") => text.to_lowercase(),
        Some("capitalize") => {
            let mut out = String::with_capacity(text.len());
            let mut prev_ws = true;
            for ch in text.chars() {
                if prev_ws && ch.is_alphabetic() {
                    for up in ch.to_uppercase() {
                        out.push(up);
                    }
                } else {
                    out.push(ch);
                }
                prev_ws = ch.is_whitespace();
            }
            out
        }
        _ => text.to_string(),
    }
}

fn extract_laid_out(
    tree: &TaffyTree<LeafMeasure>,
    node_id: NodeId,
    node: &SceneNode,
    parent_x: f32,
    parent_y: f32,
) -> Result<LaidOutNode, CompError> {
    let layout = tree
        .layout(node_id)
        .map_err(|e| CompError::Layout(format!("{e:?}")))?;
    let rel_rect = LayoutRect {
        x: layout.location.x,
        y: layout.location.y,
        width: layout.size.width,
        height: layout.size.height,
    };
    let abs_rect = LayoutRect {
        x: parent_x + layout.location.x,
        y: parent_y + layout.location.y,
        width: layout.size.width,
        height: layout.size.height,
    };

    let taffy_children = tree
        .children(node_id)
        .map_err(|e| CompError::Layout(format!("{e:?}")))?;
    let mut children = Vec::with_capacity(node.children.len());
    for (cid, child_scene) in taffy_children.into_iter().zip(node.children.iter()) {
        children.push(extract_laid_out(
            tree,
            cid,
            child_scene,
            abs_rect.x,
            abs_rect.y,
        )?);
    }

    Ok(LaidOutNode {
        node: node.clone(),
        rel_rect,
        abs_rect,
        children,
    })
}

fn node_style_to_taffy(s: &NodeStyle, tag: Option<&str>) -> Style {
    let is_explicit_flex = matches!(s.display.as_deref(), Some("flex" | "inline-flex"));
    let is_inline_tag = matches!(
        tag,
        Some("span" | "a" | "strong" | "b" | "em" | "i" | "code" | "label" | "small")
    );
    let default_dir = if is_explicit_flex || is_inline_tag {
        FlexDirection::Row
    } else {
        FlexDirection::Column
    };

    let mut justify_content = parse_justify_content(s.justify_content.as_deref());
    let mut align_items = parse_align_items(s.align_items.as_deref());
    if let Some(ref pi) = s.place_items {
        let lower = pi.trim().to_ascii_lowercase();
        let parts: Vec<&str> = lower.split_whitespace().collect();
        let ai_tok = parts.first().copied().unwrap_or("");
        let ji_tok = parts.get(1).copied().unwrap_or(ai_tok);
        if s.align_items.is_none() {
            if let Some(ai) = parse_align_items_opt(ai_tok) {
                align_items = ai;
            }
        }
        if s.justify_content.is_none() {
            justify_content = parse_justify_content(Some(ji_tok));
        }
    }

    let mut t = Style {
        display: match s.display.as_deref() {
            Some("none") => Display::None,
            Some("block") => Display::Block,
            _ => Display::Flex,
        },
        position: match s.position.as_deref() {
            Some("absolute" | "fixed") => Position::Absolute,
            _ => Position::Relative,
        },
        flex_direction: match s.flex_direction.as_deref() {
            Some("row") => FlexDirection::Row,
            Some("row-reverse") => FlexDirection::RowReverse,
            Some("column") => FlexDirection::Column,
            Some("column-reverse") => FlexDirection::ColumnReverse,
            _ => default_dir,
        },
        flex_wrap: match s.flex_wrap.as_deref() {
            Some("wrap") => FlexWrap::Wrap,
            Some("wrap-reverse") => FlexWrap::WrapReverse,
            _ => FlexWrap::NoWrap,
        },
        justify_content,
        align_items,
        align_self: s.align_self.as_deref().and_then(parse_align_items_opt),
        ..Style::default()
    };

    if let Some(w) = parse_dimension(&s.width) {
        t.size.width = w;
    }
    if let Some(h) = parse_dimension(&s.height) {
        t.size.height = h;
    }
    if let Some(w) = parse_lpa(&s.min_width) {
        t.min_size.width = w;
    }
    if let Some(h) = parse_lpa(&s.min_height) {
        t.min_size.height = h;
    }
    if let Some(w) = parse_lpa(&s.max_width) {
        t.max_size.width = w;
    }
    if let Some(h) = parse_lpa(&s.max_height) {
        t.max_size.height = h;
    }

    if let Some(inset_quad) = parse_lpa_quad(&s.inset) {
        t.inset = inset_quad;
    }
    if let Some(v) = parse_lpa(&s.top) {
        t.inset.top = v;
    }
    if let Some(v) = parse_lpa(&s.right) {
        t.inset.right = v;
    }
    if let Some(v) = parse_lpa(&s.bottom) {
        t.inset.bottom = v;
    }
    if let Some(v) = parse_lpa(&s.left) {
        t.inset.left = v;
    }

    if let Some(m) = parse_lpa_quad(&s.margin) {
        t.margin = m;
    }
    if let Some(v) = parse_lpa(&s.margin_inline) {
        t.margin.left = v;
        t.margin.right = v;
    }
    if let Some(v) = parse_lpa(&s.margin_block) {
        t.margin.top = v;
        t.margin.bottom = v;
    }
    if let Some(v) = parse_lpa(&s.margin_top) {
        t.margin.top = v;
    }
    if let Some(v) = parse_lpa(&s.margin_right) {
        t.margin.right = v;
    }
    if let Some(v) = parse_lpa(&s.margin_bottom) {
        t.margin.bottom = v;
    }
    if let Some(v) = parse_lpa(&s.margin_left) {
        t.margin.left = v;
    }

    if let Some(p) = parse_lp_quad(&s.padding) {
        t.padding = p;
    }
    if let Some(v) = parse_lp(&s.padding_inline) {
        t.padding.left = v;
        t.padding.right = v;
    }
    if let Some(v) = parse_lp(&s.padding_block) {
        t.padding.top = v;
        t.padding.bottom = v;
    }
    if let Some(v) = parse_lp(&s.padding_top) {
        t.padding.top = v;
    }
    if let Some(v) = parse_lp(&s.padding_right) {
        t.padding.right = v;
    }
    if let Some(v) = parse_lp(&s.padding_bottom) {
        t.padding.bottom = v;
    }
    if let Some(v) = parse_lp(&s.padding_left) {
        t.padding.left = v;
    }

    if let Some(g) = parse_lp(&s.gap) {
        t.gap = Size {
            width: g,
            height: g,
        };
    }
    if let Some(rg) = parse_lp(&s.row_gap) {
        t.gap.height = rg;
    }
    if let Some(cg) = parse_lp(&s.column_gap) {
        t.gap.width = cg;
    }

    if let Some(ref flex_val) = s.flex {
        apply_flex_shorthand(&mut t, flex_val, s.width.is_none());
    }
    if let Some(fg) = s.flex_grow {
        t.flex_grow = fg as f32;
    }
    if let Some(fs) = s.flex_shrink {
        t.flex_shrink = fs as f32;
    }
    if let Some(fb) = parse_dimension(&s.flex_basis) {
        if s.width.is_none() {
            t.size.width = fb;
        }
    }

    t
}

fn apply_flex_shorthand(t: &mut Style, flex_val: &CssLength, width_unset: bool) {
    match flex_val {
        CssLength::Number(n) => {
            t.flex_grow = *n as f32;
            t.flex_shrink = 1.0;
        }
        CssLength::String(raw) => {
            let trimmed = raw.trim().to_ascii_lowercase();
            match trimmed.as_str() {
                "none" => {
                    t.flex_grow = 0.0;
                    t.flex_shrink = 0.0;
                }
                "auto" => {
                    t.flex_grow = 1.0;
                    t.flex_shrink = 1.0;
                }
                "initial" => {
                    t.flex_grow = 0.0;
                    t.flex_shrink = 1.0;
                }
                _ => {
                    let parts: Vec<&str> = trimmed.split_whitespace().collect();
                    if let Some(g) = parts.first().and_then(|p| p.parse::<f32>().ok()) {
                        t.flex_grow = g;
                        t.flex_shrink = 1.0;
                        if let Some(sh) = parts.get(1).and_then(|p| p.parse::<f32>().ok()) {
                            t.flex_shrink = sh;
                            if width_unset {
                                if let Some(basis_tok) = parts.get(2) {
                                    if let Some(d) = parse_dimension_str(basis_tok) {
                                        t.size.width = d;
                                    }
                                }
                            }
                        } else if width_unset {
                            if let Some(basis_tok) = parts.get(1) {
                                if let Some(d) = parse_dimension_str(basis_tok) {
                                    t.size.width = d;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn parse_grid_template_columns(spec: &str) -> Vec<GridTrack> {
    let mut tracks = Vec::new();
    let mut rest = spec.trim();
    while !rest.is_empty() {
        let lower = rest.to_ascii_lowercase();
        if lower.starts_with("repeat(") {
            if let Some(close) = find_matching_paren(rest, 6) {
                let inner = &rest[7..close];
                if let Some((count_str, body)) = inner.split_once(',') {
                    if let Ok(count) = count_str.trim().parse::<usize>() {
                        let repeated = parse_grid_template_columns(body.trim());
                        for _ in 0..count.min(24) {
                            tracks.extend(repeated.iter().copied());
                        }
                    }
                }
                rest = rest[close + 1..].trim();
                continue;
            }
        }
        if lower.starts_with("minmax(") {
            if let Some(close) = find_matching_paren(rest, 6) {
                let inner = &rest[7..close];
                if let Some((_, max_part)) = inner.split_once(',') {
                    if let Some(tr) = parse_single_grid_track(max_part.trim()) {
                        tracks.push(tr);
                    }
                }
                rest = rest[close + 1..].trim();
                continue;
            }
        }
        let end = rest
            .find(|c: char| c.is_whitespace())
            .unwrap_or(rest.len());
        let tok = &rest[..end];
        if let Some(tr) = parse_single_grid_track(tok) {
            tracks.push(tr);
        }
        rest = rest[end..].trim();
    }
    tracks
}

fn find_matching_paren(s: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (i, ch) in s.char_indices().skip_while(|(i, _)| *i < open_idx) {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_single_grid_track(tok: &str) -> Option<GridTrack> {
    let lower = tok.trim().to_ascii_lowercase();
    if let Some(fr) = lower.strip_suffix("fr") {
        fr.trim().parse::<f32>().ok().map(GridTrack::Fr)
    } else if let Some(pct) = lower.strip_suffix('%') {
        pct.trim().parse::<f32>().ok().map(GridTrack::Percent)
    } else if let Some(px) = lower.strip_suffix("px") {
        px.trim().parse::<f32>().ok().map(GridTrack::Px)
    } else if lower == "auto" {
        Some(GridTrack::Fr(1.0))
    } else {
        lower.parse::<f32>().ok().map(GridTrack::Px)
    }
}

fn parse_justify_content(raw: Option<&str>) -> JustifyContent {
    match raw {
        Some("flex-start" | "start" | "left") => JustifyContent::FLEX_START,
        Some("flex-end" | "end" | "right") => JustifyContent::FLEX_END,
        Some("center") => JustifyContent::CENTER,
        Some("space-between") => JustifyContent::SPACE_BETWEEN,
        Some("space-around") => JustifyContent::SPACE_AROUND,
        Some("space-evenly") => JustifyContent::SPACE_EVENLY,
        Some("stretch") => JustifyContent::STRETCH,
        _ => JustifyContent::NORMAL,
    }
}

fn parse_align_items_opt(raw: &str) -> Option<AlignItems> {
    match raw {
        "flex-start" | "start" => Some(AlignItems::FLEX_START),
        "flex-end" | "end" => Some(AlignItems::FLEX_END),
        "center" => Some(AlignItems::CENTER),
        "stretch" => Some(AlignItems::STRETCH),
        "baseline" => Some(AlignItems::BASELINE),
        _ => None,
    }
}

fn parse_align_items(raw: Option<&str>) -> AlignItems {
    raw.and_then(parse_align_items_opt)
        .unwrap_or(AlignItems::NORMAL)
}

fn parse_dimension(len: &Option<CssLength>) -> Option<Dimension> {
    match len.as_ref()? {
        CssLength::Number(n) => Some(Dimension::length(*n as f32)),
        CssLength::String(s) => parse_dimension_str(s),
    }
}

fn parse_dimension_str(s: &str) -> Option<Dimension> {
    let trimmed = s.trim();
    if trimmed == "auto" {
        Some(Dimension::auto())
    } else if let Some(pct) = trimmed.strip_suffix('%') {
        pct.trim()
            .parse::<f32>()
            .ok()
            .map(|p| Dimension::percent(p / 100.0))
    } else {
        trimmed
            .trim_end_matches("px")
            .trim()
            .parse::<f32>()
            .ok()
            .map(Dimension::length)
    }
}

fn parse_lp(len: &Option<CssLength>) -> Option<LengthPercentage> {
    match len.as_ref()? {
        CssLength::Number(n) => Some(LengthPercentage::length(*n as f32)),
        CssLength::String(s) => parse_lp_str(s),
    }
}

fn parse_lp_str(s: &str) -> Option<LengthPercentage> {
    let trimmed = s.trim();
    if let Some(pct) = trimmed.strip_suffix('%') {
        pct.trim()
            .parse::<f32>()
            .ok()
            .map(|p| LengthPercentage::percent(p / 100.0))
    } else {
        trimmed
            .trim_end_matches("px")
            .trim()
            .parse::<f32>()
            .ok()
            .map(LengthPercentage::length)
    }
}

fn parse_lpa(len: &Option<CssLength>) -> Option<LengthPercentageAuto> {
    match len.as_ref()? {
        CssLength::Number(n) => Some(LengthPercentageAuto::length(*n as f32)),
        CssLength::String(s) => parse_lpa_str(s),
    }
}

fn parse_lpa_str(s: &str) -> Option<LengthPercentageAuto> {
    let trimmed = s.trim();
    if trimmed == "auto" {
        Some(LengthPercentageAuto::auto())
    } else if let Some(pct) = trimmed.strip_suffix('%') {
        pct.trim()
            .parse::<f32>()
            .ok()
            .map(|p| LengthPercentageAuto::percent(p / 100.0))
    } else {
        trimmed
            .trim_end_matches("px")
            .trim()
            .parse::<f32>()
            .ok()
            .map(LengthPercentageAuto::length)
    }
}

fn parse_lp_quad(len: &Option<CssLength>) -> Option<Rect<LengthPercentage>> {
    match len.as_ref()? {
        CssLength::Number(n) => {
            let v = LengthPercentage::length(*n as f32);
            Some(Rect {
                left: v,
                right: v,
                top: v,
                bottom: v,
            })
        }
        CssLength::String(s) => {
            let parts: Vec<LengthPercentage> =
                s.split_whitespace().filter_map(parse_lp_str).collect();
            match parts.as_slice() {
                [a] => Some(Rect {
                    left: *a,
                    right: *a,
                    top: *a,
                    bottom: *a,
                }),
                [v, h] => Some(Rect {
                    left: *h,
                    right: *h,
                    top: *v,
                    bottom: *v,
                }),
                [t, h, b] => Some(Rect {
                    left: *h,
                    right: *h,
                    top: *t,
                    bottom: *b,
                }),
                [t, r, b, l] => Some(Rect {
                    left: *l,
                    right: *r,
                    top: *t,
                    bottom: *b,
                }),
                _ => None,
            }
        }
    }
}

fn parse_lpa_quad(len: &Option<CssLength>) -> Option<Rect<LengthPercentageAuto>> {
    match len.as_ref()? {
        CssLength::Number(n) => {
            let v = LengthPercentageAuto::length(*n as f32);
            Some(Rect {
                left: v,
                right: v,
                top: v,
                bottom: v,
            })
        }
        CssLength::String(s) => {
            let parts: Vec<LengthPercentageAuto> =
                s.split_whitespace().filter_map(parse_lpa_str).collect();
            match parts.as_slice() {
                [a] => Some(Rect {
                    left: *a,
                    right: *a,
                    top: *a,
                    bottom: *a,
                }),
                [v, h] => Some(Rect {
                    left: *h,
                    right: *h,
                    top: *v,
                    bottom: *v,
                }),
                [t, h, b] => Some(Rect {
                    left: *h,
                    right: *h,
                    top: *t,
                    bottom: *b,
                }),
                [t, r, b, l] => Some(Rect {
                    left: *l,
                    right: *r,
                    top: *t,
                    bottom: *b,
                }),
                _ => None,
            }
        }
    }
}

pub fn parse_px(len: &Option<CssLength>) -> Option<f32> {
    match len.as_ref()? {
        CssLength::Number(n) => Some(*n as f32),
        CssLength::String(s) => {
            let t = s.trim();
            if let Some(em) = t.strip_suffix("em") {
                em.trim().parse::<f32>().ok().map(|v| v * 16.0)
            } else {
                t.trim_end_matches("px").trim().parse::<f32>().ok()
            }
        }
    }
}

fn parse_line_height_mult(len: &CssLength, font_size: f32) -> f32 {
    match len {
        CssLength::Number(n) => {
            if *n <= 4.0 {
                (*n as f32).max(0.8)
            } else {
                (*n as f32 / font_size.max(6.0)).max(0.8)
            }
        }
        CssLength::String(s) => {
            let trimmed = s.trim();
            if let Some(px) = trimmed
                .strip_suffix("px")
                .and_then(|v| v.trim().parse::<f32>().ok())
            {
                (px / font_size.max(6.0)).max(0.8)
            } else {
                trimmed.parse::<f32>().unwrap_or(1.25).max(0.8)
            }
        }
    }
}

fn parse_layout_font_weight(len: &CssLength) -> u16 {
    match len {
        CssLength::Number(n) => (*n as u16).clamp(100, 900),
        CssLength::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "bold" => 700,
            "extrabold" | "extra-bold" => 800,
            "semibold" | "semi-bold" => 600,
            "medium" => 500,
            "normal" => 400,
            "light" => 300,
            other => other.parse::<u16>().unwrap_or(400).clamp(100, 900),
        },
    }
}
