use crate::error::CompError;
use crate::scene::{CssLength, NodeStyle, SceneNode};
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

/// Optional intrinsic measure context for leaf nodes (e.g. text blocks).
#[derive(Debug, Clone, Default)]
struct LeafMeasure {
    text: Option<String>,
    font_size: f32,
    line_height: f32,
    canvas_size: Option<(f32, f32)>,
}

/// Computes deterministic flexbox layout via `taffy` for the given `SceneNode` tree inside a
/// `(canvas_width, canvas_height)` viewport.
pub fn compute_scene_layout(
    root: &SceneNode,
    canvas_width: u32,
    canvas_height: u32,
) -> Result<LaidOutNode, CompError> {
    let mut tree: TaffyTree<LeafMeasure> = TaffyTree::new();
    let root_id = build_taffy_subtree(&mut tree, root, true, canvas_width, canvas_height)?;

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
            let content = measure_leaf(inner_known, inner_avail, node_context);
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

fn build_taffy_subtree(
    tree: &mut TaffyTree<LeafMeasure>,
    node: &SceneNode,
    is_root: bool,
    canvas_width: u32,
    canvas_height: u32,
) -> Result<NodeId, CompError> {
    let mut style = node_style_to_taffy(&node.style);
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

    if node.children.is_empty() {
        let font_size = parse_px(&node.style.font_size).unwrap_or(24.0);
        let line_height = parse_line_height(&node.style.line_height, font_size);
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
        } else {
            None
        };
        let measure = LeafMeasure {
            text: node.text.clone(),
            font_size,
            line_height,
            canvas_size,
        };
        tree.new_leaf_with_context(style, measure)
            .map_err(|e| CompError::Layout(format!("{e:?}")))
    } else {
        let mut child_ids = Vec::with_capacity(node.children.len());
        for child in &node.children {
            let cid = build_taffy_subtree(tree, child, false, canvas_width, canvas_height)?;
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

    if let Some(ref text) = leaf.text {
        let char_w = leaf.font_size * 0.65;
        let max_avail_w = match available_space.width {
            AvailableSpace::Definite(w) => w.max(char_w),
            AvailableSpace::MinContent => char_w,
            AvailableSpace::MaxContent => f32::INFINITY,
        };
        let target_w = known_dimensions.width.unwrap_or(max_avail_w);
        let mut longest_line = 0.0f32;
        let mut total_lines = 0usize;
        for paragraph in text.split('\n') {
            let raw_w = paragraph.chars().count() as f32 * char_w + 4.0;
            if target_w.is_finite() && raw_w > target_w && target_w > char_w {
                let chars_per_line = (target_w / char_w).floor().max(1.0) as usize;
                let wrapped = paragraph.chars().count().div_ceil(chars_per_line).max(1);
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
            .unwrap_or_else(|| (total_lines.max(1) as f32) * leaf.line_height);
        return Size { width, height };
    }

    Size {
        width: known_dimensions.width.unwrap_or(0.0),
        height: known_dimensions.height.unwrap_or(0.0),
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

fn node_style_to_taffy(s: &NodeStyle) -> Style {
    let mut t = Style {
        display: match s.display.as_deref() {
            Some("none") => Display::None,
            Some("block") => Display::Block,
            _ => Display::Flex,
        },
        position: match s.position.as_deref() {
            Some("absolute") => Position::Absolute,
            _ => Position::Relative,
        },
        flex_direction: match s.flex_direction.as_deref() {
            Some("row") => FlexDirection::Row,
            Some("row-reverse") => FlexDirection::RowReverse,
            Some("column-reverse") => FlexDirection::ColumnReverse,
            _ => FlexDirection::Column,
        },
        flex_wrap: match s.flex_wrap.as_deref() {
            Some("wrap") => FlexWrap::Wrap,
            Some("wrap-reverse") => FlexWrap::WrapReverse,
            _ => FlexWrap::NoWrap,
        },
        justify_content: parse_justify_content(s.justify_content.as_deref()),
        align_items: parse_align_items(s.align_items.as_deref()),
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

    if let Some(flex) = s.flex {
        t.flex_grow = flex as f32;
        t.flex_shrink = 1.0;
    }
    if let Some(fg) = s.flex_grow {
        t.flex_grow = fg as f32;
    }
    if let Some(fs) = s.flex_shrink {
        t.flex_shrink = fs as f32;
    }

    t
}

fn parse_justify_content(raw: Option<&str>) -> JustifyContent {
    match raw {
        Some("flex-start" | "start") => JustifyContent::FLEX_START,
        Some("flex-end" | "end") => JustifyContent::FLEX_END,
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
        CssLength::String(s) => {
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
        CssLength::String(s) => s.trim().trim_end_matches("px").trim().parse::<f32>().ok(),
    }
}

fn parse_line_height(len: &Option<CssLength>, font_size: f32) -> f32 {
    match len {
        Some(CssLength::Number(n)) => {
            if *n <= 4.0 {
                font_size * (*n as f32)
            } else {
                *n as f32
            }
        }
        Some(CssLength::String(s)) => {
            let trimmed = s.trim();
            if let Some(px) = trimmed.strip_suffix("px") {
                px.trim().parse::<f32>().unwrap_or(font_size * 1.25)
            } else {
                let mult = trimmed.parse::<f32>().unwrap_or(1.25);
                font_size * mult
            }
        }
        None => font_size * 1.25,
    }
}
