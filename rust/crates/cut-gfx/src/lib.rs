#![forbid(unsafe_code)]

//! Rich text (`cosmic-text`), vector graphics (`lyon` + `tiny-skia`), and SVG (`resvg`) rasterizer.
//!
//! Renderer choice (`lyon` + `tiny-skia` over `vello`): pure safe CPU Rust guarantees pixel-identical
//! determinism across GPU and `--no-default-features` headless CI runners without `vello`'s strict
//! `wgpu` version lock or software Vulkan compute-shader instability, uploading cleanly as RGBA
//! surfaces into `cut-render`'s linear FP16 GPU compositor.

pub mod fonts;
pub mod shapes;
pub mod svg;
pub mod text;

pub use fonts::FontManager;
pub use shapes::render_shape_clip;
pub use svg::{render_svg_clip, render_svg_clip_with_fonts};
pub use text::{measure_text_clip, render_text_clip};

use thiserror::Error;

/// Straight (non-premultiplied) sRGB RGBA8 raster surface produced by `cut-gfx`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaBuffer {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl RgbaBuffer {
    pub fn transparent(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            rgba: vec![0u8; (width as usize) * (height as usize) * 4],
        }
    }

    pub fn from_premultiplied_pixmap(pixmap: &tiny_skia::Pixmap) -> Self {
        let width = pixmap.width();
        let height = pixmap.height();
        let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
        for (dst, src) in rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(pixmap.data().as_chunks::<4>().0.iter())
        {
            let a = src[3];
            if a == 0 {
                *dst = [0, 0, 0, 0];
            } else if a == 255 {
                *dst = *src;
            } else {
                let af = f32::from(a) / 255.0;
                dst[0] = ((f32::from(src[0]) / af).round().clamp(0.0, 255.0)) as u8;
                dst[1] = ((f32::from(src[1]) / af).round().clamp(0.0, 255.0)) as u8;
                dst[2] = ((f32::from(src[2]) / af).round().clamp(0.0, 255.0)) as u8;
                dst[3] = a;
            }
        }
        Self {
            width,
            height,
            rgba,
        }
    }
}

#[derive(Debug, Error)]
pub enum GfxError {
    #[error("Invalid canvas dimensions {0}x{1}.")]
    InvalidDimensions(u32, u32),
    #[error("Failed to parse SVG document: {0}")]
    SvgParse(String),
    #[error("Failed to build vector path: {0}")]
    InvalidPath(String),
}
