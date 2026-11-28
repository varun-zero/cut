use serde::{Deserialize, Serialize};

/// Rendered RGBA8 scope visualization image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Encodes a `ScopeImage` into an RGBA8 PNG byte vector.
pub fn encode_scope_png(img: &ScopeImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, img.width, img.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer
            .write_image_data(&img.rgba)
            .map_err(|e| e.to_string())?;
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WaveformStats {
    pub min_luma: f64,
    pub max_luma: f64,
    pub mean_luma: f64,
    pub column_means: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VectorscopeStats {
    pub mean_cb: f64,
    pub mean_cr: f64,
    pub max_chroma: f64,
    pub active_buckets: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistogramData {
    pub red: Vec<u32>,
    pub green: Vec<u32>,
    pub blue: Vec<u32>,
    pub luma: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParadeStats {
    pub mean_r: f64,
    pub mean_g: f64,
    pub mean_b: f64,
}

fn new_dark_canvas(width: u32, height: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for px in rgba.as_chunks_mut::<4>().0 {
        px[0] = 14;
        px[1] = 14;
        px[2] = 16;
        px[3] = 255;
    }
    rgba
}

fn plot_add(rgba: &mut [u8], w: u32, h: u32, x: u32, y: u32, add: [u8; 3]) {
    if x >= w || y >= h {
        return;
    }
    let idx = ((y * w + x) * 4) as usize;
    rgba[idx] = rgba[idx].saturating_add(add[0]);
    rgba[idx + 1] = rgba[idx + 1].saturating_add(add[1]);
    rgba[idx + 2] = rgba[idx + 2].saturating_add(add[2]);
    rgba[idx + 3] = 255;
}

/// Computes a luma waveform monitor image and numeric IRE statistics.
pub fn compute_waveform(
    rgba: &[u8],
    src_w: u32,
    src_h: u32,
    out_w: u32,
    out_h: u32,
) -> (ScopeImage, WaveformStats) {
    let out_w = out_w.max(16);
    let out_h = out_h.max(16);
    let mut canvas = new_dark_canvas(out_w, out_h);

    // Draw IRE reference graticule lines (0%, 25%, 50%, 75%, 100%).
    for pct in [0, 25, 50, 75, 100] {
        let gy = ((100 - pct) * (out_h - 1)) / 100;
        for gx in 0..out_w {
            plot_add(&mut canvas, out_w, out_h, gx, gy, [24, 24, 28]);
        }
    }

    let mut min_luma = 1.0f64;
    let mut max_luma = 0.0f64;
    let mut sum_luma = 0.0f64;
    let mut count = 0.0f64;
    let mut col_sum = vec![0.0f64; out_w as usize];
    let mut col_cnt = vec![0u64; out_w as usize];

    for y in 0..src_h {
        for x in 0..src_w {
            let idx = ((y * src_w + x) * 4) as usize;
            let r = f64::from(rgba[idx]) / 255.0;
            let g = f64::from(rgba[idx + 1]) / 255.0;
            let b = f64::from(rgba[idx + 2]) / 255.0;
            let luma = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0);
            min_luma = min_luma.min(luma);
            max_luma = max_luma.max(luma);
            sum_luma += luma;
            count += 1.0;

            let sx = ((x as u64 * out_w as u64) / u64::from(src_w.max(1))) as u32;
            let sx = sx.min(out_w - 1);
            let sy = ((1.0 - luma) * f64::from(out_h - 1)).round() as u32;
            col_sum[sx as usize] += luma;
            col_cnt[sx as usize] += 1;
            plot_add(&mut canvas, out_w, out_h, sx, sy, [16, 48, 28]);
        }
    }

    let column_means = col_sum
        .iter()
        .zip(col_cnt.iter())
        .map(|(&s, &c)| if c > 0 { s / c as f64 } else { 0.0 })
        .collect();

    let stats = WaveformStats {
        min_luma: if count > 0.0 { min_luma } else { 0.0 },
        max_luma: if count > 0.0 { max_luma } else { 0.0 },
        mean_luma: if count > 0.0 { sum_luma / count } else { 0.0 },
        column_means,
    };

    (
        ScopeImage {
            width: out_w,
            height: out_h,
            rgba: canvas,
        },
        stats,
    )
}

/// Computes a BT.709 Cb/Cr vectorscope image and chroma statistics.
pub fn compute_vectorscope(
    rgba: &[u8],
    src_w: u32,
    src_h: u32,
    size: u32,
) -> (ScopeImage, VectorscopeStats) {
    let size = size.max(32);
    let mut canvas = new_dark_canvas(size, size);
    let half = f64::from(size - 1) * 0.5;

    // Crosshair graticule
    let mid = size / 2;
    for i in 0..size {
        plot_add(&mut canvas, size, size, i, mid, [28, 28, 32]);
        plot_add(&mut canvas, size, size, mid, i, [28, 28, 32]);
    }

    let mut sum_cb = 0.0f64;
    let mut sum_cr = 0.0f64;
    let mut max_chroma = 0.0f64;
    let mut count = 0.0f64;
    let mut buckets = vec![false; (size * size) as usize];

    for y in 0..src_h {
        for x in 0..src_w {
            let idx = ((y * src_w + x) * 4) as usize;
            let r = f64::from(rgba[idx]) / 255.0;
            let g = f64::from(rgba[idx + 1]) / 255.0;
            let b = f64::from(rgba[idx + 2]) / 255.0;
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            // BT.709 Cb, Cr in [-0.5, 0.5]
            let cb = (b - luma) / 1.8556;
            let cr = (r - luma) / 1.5748;
            let chroma = (cb * cb + cr * cr).sqrt();

            sum_cb += cb;
            sum_cr += cr;
            max_chroma = max_chroma.max(chroma);
            count += 1.0;

            let sx = ((0.5 + cb) * 2.0 * half * 0.5 + half * 0.5)
                .round()
                .clamp(0.0, f64::from(size - 1)) as u32;
            let sy = ((0.5 - cr) * 2.0 * half * 0.5 + half * 0.5)
                .round()
                .clamp(0.0, f64::from(size - 1)) as u32;
            buckets[(sy * size + sx) as usize] = true;
            plot_add(
                &mut canvas,
                size,
                size,
                sx,
                sy,
                [
                    (rgba[idx] / 4).max(12),
                    (rgba[idx + 1] / 4).max(12),
                    (rgba[idx + 2] / 4).max(12),
                ],
            );
        }
    }

    let active_buckets = buckets.into_iter().filter(|&b| b).count();
    let stats = VectorscopeStats {
        mean_cb: if count > 0.0 { sum_cb / count } else { 0.0 },
        mean_cr: if count > 0.0 { sum_cr / count } else { 0.0 },
        max_chroma,
        active_buckets,
    };

    (
        ScopeImage {
            width: size,
            height: size,
            rgba: canvas,
        },
        stats,
    )
}

/// Computes 256-bin R, G, B, and Luma histograms plus an RGBA8 plot image.
pub fn compute_histogram(rgba: &[u8], out_w: u32, out_h: u32) -> (ScopeImage, HistogramData) {
    let out_w = out_w.max(64);
    let out_h = out_h.max(32);
    let mut red = vec![0u32; 256];
    let mut green = vec![0u32; 256];
    let mut blue = vec![0u32; 256];
    let mut luma = vec![0u32; 256];

    for px in rgba.as_chunks::<4>().0 {
        red[usize::from(px[0])] += 1;
        green[usize::from(px[1])] += 1;
        blue[usize::from(px[2])] += 1;
        let y = (0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]))
            .round()
            .clamp(0.0, 255.0) as usize;
        luma[y] += 1;
    }

    let peak = red
        .iter()
        .chain(green.iter())
        .chain(blue.iter())
        .chain(luma.iter())
        .copied()
        .max()
        .unwrap_or(1)
        .max(1);

    let mut canvas = new_dark_canvas(out_w, out_h);
    for x in 0..out_w {
        let bin = ((x as usize) * 255) / (out_w as usize - 1).max(1);
        let draw_bar = |canvas: &mut [u8], val: u32, color: [u8; 3]| {
            let h_px = ((u64::from(val) * u64::from(out_h - 1)) / u64::from(peak)) as u32;
            for dy in 0..h_px {
                let y = out_h - 1 - dy;
                plot_add(canvas, out_w, out_h, x, y, color);
            }
        };
        draw_bar(&mut canvas, red[bin], [140, 24, 24]);
        draw_bar(&mut canvas, green[bin], [24, 140, 24]);
        draw_bar(&mut canvas, blue[bin], [24, 24, 150]);
    }

    (
        ScopeImage {
            width: out_w,
            height: out_h,
            rgba: canvas,
        },
        HistogramData {
            red,
            green,
            blue,
            luma,
        },
    )
}

/// Computes a side-by-side RGB parade scope image and per-channel averages.
pub fn compute_rgb_parade(
    rgba: &[u8],
    src_w: u32,
    src_h: u32,
    out_w: u32,
    out_h: u32,
) -> (ScopeImage, ParadeStats) {
    let out_w = out_w.max(48);
    let out_h = out_h.max(16);
    let third = out_w / 3;
    let mut canvas = new_dark_canvas(out_w, out_h);

    // Channel divider lines
    for y in 0..out_h {
        plot_add(&mut canvas, out_w, out_h, third, y, [40, 40, 46]);
        plot_add(&mut canvas, out_w, out_h, third * 2, y, [40, 40, 46]);
    }

    let mut sums = [0.0f64; 3];
    let mut count = 0.0f64;

    for y in 0..src_h {
        for x in 0..src_w {
            let idx = ((y * src_w + x) * 4) as usize;
            let local_x = ((x as u64 * third as u64) / u64::from(src_w.max(1))) as u32;
            let local_x = local_x.min(third.saturating_sub(1));
            for ch in 0..3 {
                let v = f64::from(rgba[idx + ch]) / 255.0;
                sums[ch] += v;
                let sy = ((1.0 - v) * f64::from(out_h - 1)).round() as u32;
                let sx = (ch as u32) * third + local_x;
                let color = match ch {
                    0 => [64, 10, 10],
                    1 => [10, 64, 10],
                    _ => [14, 24, 72],
                };
                plot_add(&mut canvas, out_w, out_h, sx, sy, color);
            }
            count += 1.0;
        }
    }

    let denom = count.max(1.0);
    (
        ScopeImage {
            width: out_w,
            height: out_h,
            rgba: canvas,
        },
        ParadeStats {
            mean_r: sums[0] / denom,
            mean_g: sums[1] / denom,
            mean_b: sums[2] / denom,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_on_synthetic_gradient_ramp_match_expected_luma_and_zero_chroma() {
        let (w, h) = (128u32, 64u32);
        let mut grad = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let v = ((x * 255) / (w - 1)) as u8;
                let idx = ((y * w + x) * 4) as usize;
                grad[idx] = v;
                grad[idx + 1] = v;
                grad[idx + 2] = v;
                grad[idx + 3] = 255;
            }
        }
        let (wf_img, wf_stats) = compute_waveform(&grad, w, h, 128, 64);
        assert!(wf_stats.min_luma < 0.02);
        assert!(wf_stats.max_luma > 0.98);
        assert!(wf_stats.column_means[120] > wf_stats.column_means[8]);
        let wf_png = encode_scope_png(&wf_img).unwrap();
        assert_eq!(&wf_png[0..8], b"\x89PNG\r\n\x1a\n");

        let (vs_img, vs_grad) = compute_vectorscope(&grad, w, h, 128);
        assert!(vs_grad.max_chroma < 0.01);
        let vs_png = encode_scope_png(&vs_img).unwrap();
        assert_eq!(&vs_png[0..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn scopes_on_synthetic_color_bars_match_expected_clusters_and_bins() {
        let (w, h) = (128u32, 64u32);
        let bars: [[u8; 3]; 6] = [
            [235, 16, 16],
            [235, 235, 16],
            [16, 235, 16],
            [16, 235, 235],
            [16, 16, 235],
            [235, 16, 235],
        ];
        let mut bar_frame = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let b_idx = ((x as usize) * bars.len() / w as usize).min(bars.len() - 1);
                let c = bars[b_idx];
                let idx = ((y * w + x) * 4) as usize;
                bar_frame[idx] = c[0];
                bar_frame[idx + 1] = c[1];
                bar_frame[idx + 2] = c[2];
                bar_frame[idx + 3] = 255;
            }
        }
        let (vs_img, vs_stats) = compute_vectorscope(&bar_frame, w, h, 128);
        assert!(vs_stats.max_chroma > 0.35 && vs_stats.active_buckets >= 6);
        assert_eq!(
            &encode_scope_png(&vs_img).unwrap()[0..8],
            b"\x89PNG\r\n\x1a\n"
        );

        let (hist_img, hist) = compute_histogram(&bar_frame, 256, 64);
        assert_eq!(hist.red.len(), 256);
        assert!(hist.red[235] > 0 && hist.red[16] > 0);
        assert_eq!(
            &encode_scope_png(&hist_img).unwrap()[0..8],
            b"\x89PNG\r\n\x1a\n"
        );

        let (parade_img, parade) = compute_rgb_parade(&bar_frame, w, h, 192, 64);
        assert!(parade.mean_r > 0.35 && parade.mean_g > 0.35 && parade.mean_b > 0.35);
        assert_eq!(
            &encode_scope_png(&parade_img).unwrap()[0..8],
            b"\x89PNG\r\n\x1a\n"
        );
    }
}
