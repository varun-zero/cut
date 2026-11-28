use crate::error::CompError;
use crate::math::parse_css_color;
use crate::scene::HtmlLayerNodeProps;
use cut_core::{TextAlign, TextClipData, TextSpan, TextSpanStyle};
use cut_gfx::{render_text_clip, FontManager, RgbaBuffer};

/// Trait for rendering full-CSS HTML/SVG snippets into straight RGBA8 frames.
///
/// The default pure-Rust `FallbackHtmlRenderer` parses inline styles/text deterministically with
/// zero external processes. When compiled with `--features html-layer`, `ChromiumHtmlRenderer`
/// invokes a headless Chromium binary (`chromium` / `google-chrome` / `CHROME_BIN`) to rasterize
/// full CSS3 layouts (grid, filters, web fonts) into PNG bytes.
pub trait HtmlLayerRenderer {
    fn render_html(
        &self,
        node: &HtmlLayerNodeProps,
        width: u32,
        height: u32,
        fonts: &mut FontManager,
    ) -> Result<RgbaBuffer, CompError>;
}

/// Deterministic pure-Rust HTML layer renderer used when `html-layer` is off or headless Chromium
/// is unavailable.
#[derive(Debug, Default, Clone, Copy)]
pub struct FallbackHtmlRenderer;

impl HtmlLayerRenderer for FallbackHtmlRenderer {
    fn render_html(
        &self,
        node: &HtmlLayerNodeProps,
        width: u32,
        height: u32,
        fonts: &mut FontManager,
    ) -> Result<RgbaBuffer, CompError> {
        let w = width.max(2);
        let h = height.max(2);
        let bg = extract_css_prop(node.css.as_deref().unwrap_or(""), "background")
            .or_else(|| extract_css_prop(node.css.as_deref().unwrap_or(""), "background-color"))
            .and_then(|c| parse_css_color(&c))
            .unwrap_or([0.08, 0.1, 0.14, 1.0]);
        let fg = extract_css_prop(node.css.as_deref().unwrap_or(""), "color")
            .and_then(|c| parse_css_color(&c))
            .unwrap_or([0.95, 0.96, 0.98, 1.0]);

        let mut rgba = vec![0u8; (w * h * 4) as usize];
        let bg_u8 = [
            (bg[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (bg[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (bg[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            (bg[3].clamp(0.0, 1.0) * 255.0).round() as u8,
        ];
        for px in rgba.as_chunks_mut::<4>().0 {
            *px = bg_u8;
        }

        let plain = strip_html_tags(&node.html);
        if !plain.is_empty() {
            let text_data = TextClipData {
                spans: vec![TextSpan {
                    text: plain,
                    style: TextSpanStyle::default(),
                }],
                font_family: "DejaVu Sans".to_string(),
                font_size: (f64::from(h) * 0.18).clamp(14.0, 48.0),
                weight: 600,
                italic: false,
                color: fg,
                tracking: 0.0,
                leading: 1.25,
                align: TextAlign::Center,
                box_width: Some(0.9),
                box_height: Some(0.85),
                auto_fit: false,
                stroke: None,
                shadow: None,
                background: None,
                gradient_fill: None,
                text_on_path: None,
                animator: None,
            };
            if let Ok(text_buf) = render_text_clip(&text_data, w, h, 0, fonts) {
                for (dst, src) in rgba
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(text_buf.rgba.as_chunks::<4>().0.iter())
                {
                    let sa = f32::from(src[3]) / 255.0;
                    if sa > 0.0 {
                        let da = f32::from(dst[3]) / 255.0;
                        let out_a = sa + da * (1.0 - sa);
                        if out_a > 1e-6 {
                            for c in 0..3 {
                                let sc = f32::from(src[c]) / 255.0;
                                let dc = f32::from(dst[c]) / 255.0;
                                let oc = (sc * sa + dc * da * (1.0 - sa)) / out_a;
                                dst[c] = (oc.clamp(0.0, 1.0) * 255.0).round() as u8;
                            }
                            dst[3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
                        }
                    }
                }
            }
        }

        Ok(RgbaBuffer {
            width: w,
            height: h,
            rgba,
        })
    }
}

/// Optional headless-Chromium HTML/CSS layer renderer compiled only when `--features html-layer`
/// is enabled.
#[cfg(feature = "html-layer")]
#[derive(Debug, Clone)]
pub struct ChromiumHtmlRenderer {
    pub binary: String,
}

#[cfg(feature = "html-layer")]
impl Default for ChromiumHtmlRenderer {
    fn default() -> Self {
        let binary = std::env::var("CHROME_BIN").unwrap_or_else(|_| "chromium".to_string());
        Self { binary }
    }
}

#[cfg(feature = "html-layer")]
impl HtmlLayerRenderer for ChromiumHtmlRenderer {
    fn render_html(
        &self,
        node: &HtmlLayerNodeProps,
        width: u32,
        height: u32,
        fonts: &mut FontManager,
    ) -> Result<RgbaBuffer, CompError> {
        let w = width.max(2);
        let h = height.max(2);
        let css = node.css.as_deref().unwrap_or("");
        let doc = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><style>html,body{{margin:0;padding:0;width:{w}px;height:{h}px;overflow:hidden;}}{css}</style></head><body>{}</body></html>",
            node.html
        );
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_dir = std::env::temp_dir();
        let html_path = tmp_dir.join(format!("cut_html_{stamp}.html"));
        let png_path = tmp_dir.join(format!("cut_html_{stamp}.png"));
        std::fs::write(&html_path, doc)
            .map_err(|e| CompError::Render(format!("Failed to write temp HTML: {e}")))?;

        let status = std::process::Command::new(&self.binary)
            .arg("--headless=new")
            .arg("--disable-gpu")
            .arg("--hide-scrollbars")
            .arg(format!("--window-size={w},{h}"))
            .arg(format!("--screenshot={}", png_path.display()))
            .arg(format!("file://{}", html_path.display()))
            .status();

        let _ = std::fs::remove_file(&html_path);
        let Ok(st) = status else {
            return FallbackHtmlRenderer.render_html(node, w, h, fonts);
        };
        if !st.success() || !png_path.exists() {
            let _ = std::fs::remove_file(&png_path);
            return FallbackHtmlRenderer.render_html(node, w, h, fonts);
        }

        let bytes = std::fs::read(&png_path)
            .map_err(|e| CompError::Render(format!("Failed to read Chromium screenshot: {e}")))?;
        let _ = std::fs::remove_file(&png_path);

        let mut decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder
            .read_info()
            .map_err(|e| CompError::Render(format!("Chromium PNG decode failed: {e}")))?;
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let info = reader
            .next_frame(&mut buf)
            .map_err(|e| CompError::Render(format!("Chromium PNG read failed: {e}")))?;
        let raw = &buf[..info.buffer_size()];
        let mut rgba = vec![0u8; (info.width * info.height * 4) as usize];
        match info.color_type {
            png::ColorType::Rgba => rgba.copy_from_slice(raw),
            png::ColorType::Rgb => {
                for (dst, src) in rgba
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(raw.as_chunks::<3>().0.iter())
                {
                    *dst = [src[0], src[1], src[2], 255];
                }
            }
            _ => {
                return FallbackHtmlRenderer.render_html(node, w, h, fonts);
            }
        }
        Ok(RgbaBuffer {
            width: info.width,
            height: info.height,
            rgba,
        })
    }
}

/// Renders an `HtmlLayerNodeProps` using the configured feature backend.
pub fn render_html_layer_node(
    node: &HtmlLayerNodeProps,
    width: u32,
    height: u32,
    fonts: &mut FontManager,
) -> Result<RgbaBuffer, CompError> {
    #[cfg(feature = "html-layer")]
    {
        ChromiumHtmlRenderer::default().render_html(node, width, height, fonts)
    }
    #[cfg(not(feature = "html-layer"))]
    {
        FallbackHtmlRenderer.render_html(node, width, height, fonts)
    }
}

fn strip_html_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                if !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_css_prop(css: &str, prop: &str) -> Option<String> {
    for decl in css.split(';') {
        let mut parts = decl.splitn(2, ':');
        let k = parts.next()?.trim().to_ascii_lowercase();
        let v = parts.next()?.trim();
        let key_tail = k.rsplit(['{', '}']).next().unwrap_or(&k).trim();
        if key_tail == prop && !v.is_empty() {
            return Some(v.to_string());
        }
    }
    None
}
