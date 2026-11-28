use crate::fonts::{FontManager, BUNDLED_ARABIC_FONT_BYTES, BUNDLED_LATIN_FONT_BYTES};
use crate::{GfxError, RgbaBuffer};
use cut_core::SvgData;
use resvg::usvg::{Options, Tree};
use std::sync::Arc;
use tiny_skia::{Pixmap, Transform};

/// Renders an SVG document via `resvg` into a straight RGBA8 surface of `width x height`.
pub fn render_svg_clip(svg: &SvgData, width: u32, height: u32) -> Result<RgbaBuffer, GfxError> {
    let mut db = resvg::usvg::fontdb::Database::new();
    db.load_font_data(BUNDLED_LATIN_FONT_BYTES.to_vec());
    db.load_font_data(BUNDLED_ARABIC_FONT_BYTES.to_vec());
    db.set_sans_serif_family("JetBrains Mono");
    db.set_monospace_family("JetBrains Mono");
    let opts = Options {
        fontdb: Arc::new(db),
        font_family: "JetBrains Mono".to_string(),
        ..Options::default()
    };
    render_svg_with_options(svg, width, height, &opts)
}

/// Renders an SVG document via `resvg` using the shared `FontManager` font database so `<text>`
/// elements inside SVG render with full system/bundled/cached typography.
pub fn render_svg_clip_with_fonts(
    svg: &SvgData,
    width: u32,
    height: u32,
    fonts: &FontManager,
) -> Result<RgbaBuffer, GfxError> {
    let opts = Options {
        fontdb: fonts.svg_fontdb(),
        font_family: fonts.default_sans_family().to_string(),
        ..Options::default()
    };
    render_svg_with_options(svg, width, height, &opts)
}

fn render_svg_with_options(
    svg: &SvgData,
    width: u32,
    height: u32,
    opts: &Options<'_>,
) -> Result<RgbaBuffer, GfxError> {
    if width == 0 || height == 0 {
        return Err(GfxError::InvalidDimensions(width, height));
    }
    let tree = Tree::from_str(&svg.xml, opts).map_err(|e| GfxError::SvgParse(e.to_string()))?;
    let mut pixmap =
        Pixmap::new(width, height).ok_or(GfxError::InvalidDimensions(width, height))?;

    let svg_size = tree.size();
    let sw = svg_size.width().max(1e-3);
    let sh = svg_size.height().max(1e-3);
    let tw = width as f32;
    let th = height as f32;

    let transform = if svg.preserve_aspect {
        let scale = (tw / sw).min(th / sh);
        let dx = (tw - sw * scale) * 0.5;
        let dy = (th - sh * scale) * 0.5;
        Transform::from_translate(dx, dy).pre_scale(scale, scale)
    } else {
        Transform::from_scale(tw / sw, th / sh)
    };

    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Ok(RgbaBuffer::from_premultiplied_pixmap(&pixmap))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resvg_renders_valid_svg_and_rejects_malformed_svg() {
        let svg = SvgData {
            xml: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
                <rect x="10" y="10" width="80" height="80" rx="12" fill="#22aaee"/>
                <circle cx="50" cy="50" r="24" fill="#ff5533"/>
            </svg>"##
                .to_string(),
            preserve_aspect: true,
        };
        let buf = render_svg_clip(&svg, 128, 72).expect("valid SVG should render");
        assert_eq!(buf.rgba.len(), 128 * 72 * 4);
        // Center pixel should be orange-red from the circle.
        let center_idx = ((36 * 128) + 64) * 4;
        assert!(buf.rgba[center_idx] > 200);
        assert!(buf.rgba[center_idx + 3] > 240);

        let bad = SvgData {
            xml: "<svg><unclosed".to_string(),
            preserve_aspect: true,
        };
        assert!(render_svg_clip(&bad, 64, 64).is_err());
    }
}
