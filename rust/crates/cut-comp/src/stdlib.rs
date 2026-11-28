use crate::error::CompError;
use crate::scene::AssetPrefetchCache;
use cut_audio::analysis::{compute_spectrum, extract_waveform};
use cut_audio::decode::AudioDecoder;
use cut_audio::{AudioBuffer, INTERNAL_SAMPLE_RATE};
use cut_core::AudioChannelLayout;
use cut_gfx::FontManager;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// 1. Shapes Library (@remotion/shapes clean-room)
// ---------------------------------------------------------------------------

/// Generated SVG path geometry with intrinsic bounding dimensions and transform origin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeGeometry {
    pub path: String,
    pub width: f64,
    pub height: f64,
    pub transform_origin: String,
}

pub fn make_circle(radius: f64) -> ShapeGeometry {
    let r = radius.max(0.5);
    let d = r * 2.0;
    let path =
        format!("M {r:.3} 0 A {r:.3} {r:.3} 0 1 0 {r:.3} {d:.3} A {r:.3} {r:.3} 0 1 0 {r:.3} 0 Z");
    ShapeGeometry {
        path,
        width: d,
        height: d,
        transform_origin: format!("{r:.3}px {r:.3}px"),
    }
}

pub fn make_ellipse(rx: f64, ry: f64) -> ShapeGeometry {
    let rx = rx.max(0.5);
    let ry = ry.max(0.5);
    let w = rx * 2.0;
    let h = ry * 2.0;
    let path = format!(
        "M {rx:.3} 0 A {rx:.3} {ry:.3} 0 1 0 {rx:.3} {h:.3} A {rx:.3} {ry:.3} 0 1 0 {rx:.3} 0 Z"
    );
    ShapeGeometry {
        path,
        width: w,
        height: h,
        transform_origin: format!("{rx:.3}px {ry:.3}px"),
    }
}

pub fn make_rect(width: f64, height: f64, corner_radius: f64) -> ShapeGeometry {
    let w = width.max(1.0);
    let h = height.max(1.0);
    let r = corner_radius.clamp(0.0, (w * 0.5).min(h * 0.5));
    let path = if r <= 1e-4 {
        format!("M 0 0 L {w:.3} 0 L {w:.3} {h:.3} L 0 {h:.3} Z")
    } else {
        let wr = w - r;
        let hr = h - r;
        format!(
            "M {r:.3} 0 L {wr:.3} 0 Q {w:.3} 0 {w:.3} {r:.3} L {w:.3} {hr:.3} Q {w:.3} {h:.3} {wr:.3} {h:.3} L {r:.3} {h:.3} Q 0 {h:.3} 0 {hr:.3} L 0 {r:.3} Q 0 0 {r:.3} 0 Z"
        )
    };
    ShapeGeometry {
        path,
        width: w,
        height: h,
        transform_origin: format!("{:.3}px {:.3}px", w * 0.5, h * 0.5),
    }
}

pub fn make_triangle(length: f64, direction: &str) -> ShapeGeometry {
    let side = length.max(1.0);
    let h = side * (3.0_f64.sqrt() * 0.5);
    let pts: [(f64, f64); 3] = match direction {
        "down" => [(0.0, 0.0), (side, 0.0), (side * 0.5, h)],
        "right" => [(0.0, 0.0), (h, side * 0.5), (0.0, side)],
        "left" => [(h, 0.0), (0.0, side * 0.5), (h, side)],
        _ => [(side * 0.5, 0.0), (side, h), (0.0, h)],
    };
    let (w, out_h) = match direction {
        "left" | "right" => (h, side),
        _ => (side, h),
    };
    let path = format!(
        "M {:.3} {:.3} L {:.3} {:.3} L {:.3} {:.3} Z",
        pts[0].0, pts[0].1, pts[1].0, pts[1].1, pts[2].0, pts[2].1
    );
    ShapeGeometry {
        path,
        width: w,
        height: out_h,
        transform_origin: format!("{:.3}px {:.3}px", w * 0.5, out_h * 0.5),
    }
}

pub fn make_polygon(points: u32, radius: f64) -> ShapeGeometry {
    let n = points.max(3) as usize;
    let r = radius.max(1.0);
    let mut path = String::new();
    for i in 0..n {
        let angle = -PI * 0.5 + (i as f64) * TAU / (n as f64);
        let x = r + r * angle.cos();
        let y = r + r * angle.sin();
        if i == 0 {
            path.push_str(&format!("M {x:.3} {y:.3}"));
        } else {
            path.push_str(&format!(" L {x:.3} {y:.3}"));
        }
    }
    path.push_str(" Z");
    let d = r * 2.0;
    ShapeGeometry {
        path,
        width: d,
        height: d,
        transform_origin: format!("{r:.3}px {r:.3}px"),
    }
}

pub fn make_star(points: u32, inner_radius: f64, outer_radius: f64) -> ShapeGeometry {
    let n = points.max(3) as usize;
    let outer = outer_radius.max(1.0);
    let inner = inner_radius.clamp(0.5, outer);
    let mut path = String::new();
    for i in 0..(n * 2) {
        let r = if i % 2 == 0 { outer } else { inner };
        let angle = -PI * 0.5 + (i as f64) * PI / (n as f64);
        let x = outer + r * angle.cos();
        let y = outer + r * angle.sin();
        if i == 0 {
            path.push_str(&format!("M {x:.3} {y:.3}"));
        } else {
            path.push_str(&format!(" L {x:.3} {y:.3}"));
        }
    }
    path.push_str(" Z");
    let d = outer * 2.0;
    ShapeGeometry {
        path,
        width: d,
        height: d,
        transform_origin: format!("{outer:.3}px {outer:.3}px"),
    }
}

pub fn make_pie(radius: f64, progress: f64, close_path: bool) -> ShapeGeometry {
    let r = radius.max(1.0);
    let p = progress.clamp(0.0, 1.0);
    let d = r * 2.0;
    let path = if p <= 1e-6 {
        format!("M {r:.3} {r:.3}")
    } else if p >= 1.0 - 1e-6 {
        make_circle(r).path
    } else {
        let angle = -PI * 0.5 + p * TAU;
        let ex = r + r * angle.cos();
        let ey = r + r * angle.sin();
        let large_arc = if p > 0.5 { 1 } else { 0 };
        if close_path {
            format!("M {r:.3} {r:.3} L {r:.3} 0 A {r:.3} {r:.3} 0 {large_arc} 1 {ex:.3} {ey:.3} Z")
        } else {
            format!("M {r:.3} 0 A {r:.3} {r:.3} 0 {large_arc} 1 {ex:.3} {ey:.3}")
        }
    };
    ShapeGeometry {
        path,
        width: d,
        height: d,
        transform_origin: format!("{r:.3}px {r:.3}px"),
    }
}

pub fn make_arrow(width: f64, height: f64, head_ratio: f64) -> ShapeGeometry {
    let w = width.max(4.0);
    let h = height.max(4.0);
    let head = w * head_ratio.clamp(0.15, 0.75);
    let shaft_x = w - head;
    let shaft_top = h * 0.3;
    let shaft_bot = h * 0.7;
    let path = format!(
        "M 0 {shaft_top:.3} L {shaft_x:.3} {shaft_top:.3} L {shaft_x:.3} 0 L {w:.3} {:.3} L {shaft_x:.3} {h:.3} L {shaft_x:.3} {shaft_bot:.3} L 0 {shaft_bot:.3} Z",
        h * 0.5
    );
    ShapeGeometry {
        path,
        width: w,
        height: h,
        transform_origin: format!("{:.3}px {:.3}px", w * 0.5, h * 0.5),
    }
}

pub fn make_heart(height: f64) -> ShapeGeometry {
    let h = height.max(4.0);
    let w = h * 1.1;
    let cx = w * 0.5;
    let path = format!(
        "M {cx:.3} {:.3} C {cx:.3} {:.3} {:.3} 0 {:.3} 0 C {:.3} 0 0 {:.3} 0 {:.3} C 0 {:.3} {:.3} {:.3} {cx:.3} {h:.3} C {:.3} {:.3} {w:.3} {:.3} {w:.3} {:.3} C {w:.3} {:.3} {:.3} 0 {:.3} 0 C {:.3} 0 {cx:.3} {:.3} {cx:.3} {:.3} Z",
        h * 0.28,
        h * 0.14,
        w * 0.36,
        w * 0.25,
        w * 0.10,
        h * 0.12,
        h * 0.32,
        h * 0.60,
        w * 0.22,
        h * 0.80,
        w * 0.78,
        h * 0.80,
        h * 0.60,
        h * 0.32,
        h * 0.12,
        w * 0.90,
        w * 0.75,
        w * 0.64,
        h * 0.14,
        h * 0.28
    );
    ShapeGeometry {
        path,
        width: w,
        height: h,
        transform_origin: format!("{:.3}px {:.3}px", w * 0.5, h * 0.5),
    }
}

// ---------------------------------------------------------------------------
// 2. Paths Library (@remotion/paths clean-room)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum PathInstruction {
    M {
        x: f64,
        y: f64,
    },
    L {
        x: f64,
        y: f64,
    },
    Q {
        cpx: f64,
        cpy: f64,
        x: f64,
        y: f64,
    },
    C {
        cp1x: f64,
        cp1y: f64,
        cp2x: f64,
        cp2y: f64,
        x: f64,
        y: f64,
    },
    Z,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathBoundingBox {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvolvePathResult {
    pub stroke_dasharray: String,
    pub stroke_dashoffset: f64,
    pub total_length: f64,
}

/// Parses an SVG path string (`M/m`, `L/l`, `H/h`, `V/v`, `Q/q`, `C/c`, `A/a`, `Z/z`) into
/// normalized absolute `PathInstruction`s.
pub fn parse_path(d: &str) -> Result<Vec<PathInstruction>, CompError> {
    let tokens = tokenize_svg_path(d);
    let mut out = Vec::new();
    let mut idx = 0usize;
    let mut cmd = ' ';
    let mut cx = 0.0f64;
    let mut cy = 0.0f64;
    let mut sx = 0.0f64;
    let mut sy = 0.0f64;

    while idx < tokens.len() {
        if tokens[idx].len() == 1 && tokens[idx].as_bytes()[0].is_ascii_alphabetic() {
            cmd = tokens[idx].as_bytes()[0] as char;
            idx += 1;
            if cmd == 'Z' || cmd == 'z' {
                out.push(PathInstruction::Z);
                cx = sx;
                cy = sy;
                continue;
            }
        }
        if cmd == ' ' {
            return Err(CompError::InvalidMath(format!(
                "SVG path must start with a command: '{d}'"
            )));
        }

        let is_rel = cmd.is_ascii_lowercase();
        match cmd.to_ascii_uppercase() {
            'M' => {
                let x = next_f64(&tokens, &mut idx)?;
                let y = next_f64(&tokens, &mut idx)?;
                let (nx, ny) = if is_rel { (cx + x, cy + y) } else { (x, y) };
                out.push(PathInstruction::M { x: nx, y: ny });
                cx = nx;
                cy = ny;
                sx = nx;
                sy = ny;
                // Subsequent coordinate pairs after M are implicit L commands.
                cmd = if is_rel { 'l' } else { 'L' };
            }
            'L' => {
                let x = next_f64(&tokens, &mut idx)?;
                let y = next_f64(&tokens, &mut idx)?;
                let (nx, ny) = if is_rel { (cx + x, cy + y) } else { (x, y) };
                out.push(PathInstruction::L { x: nx, y: ny });
                cx = nx;
                cy = ny;
            }
            'H' => {
                let x = next_f64(&tokens, &mut idx)?;
                let nx = if is_rel { cx + x } else { x };
                out.push(PathInstruction::L { x: nx, y: cy });
                cx = nx;
            }
            'V' => {
                let y = next_f64(&tokens, &mut idx)?;
                let ny = if is_rel { cy + y } else { y };
                out.push(PathInstruction::L { x: cx, y: ny });
                cy = ny;
            }
            'Q' => {
                let cpx = next_f64(&tokens, &mut idx)?;
                let cpy = next_f64(&tokens, &mut idx)?;
                let x = next_f64(&tokens, &mut idx)?;
                let y = next_f64(&tokens, &mut idx)?;
                let (acpx, acpy, nx, ny) = if is_rel {
                    (cx + cpx, cy + cpy, cx + x, cy + y)
                } else {
                    (cpx, cpy, x, y)
                };
                out.push(PathInstruction::Q {
                    cpx: acpx,
                    cpy: acpy,
                    x: nx,
                    y: ny,
                });
                cx = nx;
                cy = ny;
            }
            'C' => {
                let c1x = next_f64(&tokens, &mut idx)?;
                let c1y = next_f64(&tokens, &mut idx)?;
                let c2x = next_f64(&tokens, &mut idx)?;
                let c2y = next_f64(&tokens, &mut idx)?;
                let x = next_f64(&tokens, &mut idx)?;
                let y = next_f64(&tokens, &mut idx)?;
                let (a1x, a1y, a2x, a2y, nx, ny) = if is_rel {
                    (cx + c1x, cy + c1y, cx + c2x, cy + c2y, cx + x, cy + y)
                } else {
                    (c1x, c1y, c2x, c2y, x, y)
                };
                out.push(PathInstruction::C {
                    cp1x: a1x,
                    cp1y: a1y,
                    cp2x: a2x,
                    cp2y: a2y,
                    x: nx,
                    y: ny,
                });
                cx = nx;
                cy = ny;
            }
            'A' => {
                let rx = next_f64(&tokens, &mut idx)?.abs();
                let ry = next_f64(&tokens, &mut idx)?.abs();
                let x_rot = next_f64(&tokens, &mut idx)?;
                let large_arc = next_f64(&tokens, &mut idx)? != 0.0;
                let sweep = next_f64(&tokens, &mut idx)? != 0.0;
                let x = next_f64(&tokens, &mut idx)?;
                let y = next_f64(&tokens, &mut idx)?;
                let (nx, ny) = if is_rel { (cx + x, cy + y) } else { (x, y) };
                append_arc_impl(
                    &mut out,
                    ArcParams {
                        x1: cx,
                        y1: cy,
                        rx,
                        ry,
                        phi: x_rot.to_radians(),
                        large_arc,
                        sweep,
                        x2: nx,
                        y2: ny,
                    },
                );
                cx = nx;
                cy = ny;
            }
            other => {
                return Err(CompError::InvalidMath(format!(
                    "Unsupported SVG path command '{other}'"
                )));
            }
        }
    }
    Ok(out)
}

pub fn serialize_instructions(insts: &[PathInstruction]) -> String {
    let mut parts = Vec::with_capacity(insts.len());
    for inst in insts {
        match inst {
            PathInstruction::M { x, y } => parts.push(format!("M {x:.3} {y:.3}")),
            PathInstruction::L { x, y } => parts.push(format!("L {x:.3} {y:.3}")),
            PathInstruction::Q { cpx, cpy, x, y } => {
                parts.push(format!("Q {cpx:.3} {cpy:.3} {x:.3} {y:.3}"))
            }
            PathInstruction::C {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => parts.push(format!(
                "C {cp1x:.3} {cp1y:.3} {cp2x:.3} {cp2y:.3} {x:.3} {y:.3}"
            )),
            PathInstruction::Z => parts.push("Z".to_string()),
        }
    }
    parts.join(" ")
}

/// Flattens parsed instructions into sampled polylines for exact length/point/tangent/bbox queries.
fn flatten_instructions(insts: &[PathInstruction]) -> Vec<Vec<PathPoint>> {
    let mut subpaths: Vec<Vec<PathPoint>> = Vec::new();
    let mut cur: Vec<PathPoint> = Vec::new();
    let mut cx = 0.0f64;
    let mut cy = 0.0f64;
    let mut sx = 0.0f64;
    let mut sy = 0.0f64;

    for inst in insts {
        match *inst {
            PathInstruction::M { x, y } => {
                if !cur.is_empty() {
                    subpaths.push(std::mem::take(&mut cur));
                }
                cur.push(PathPoint { x, y });
                cx = x;
                cy = y;
                sx = x;
                sy = y;
            }
            PathInstruction::L { x, y } => {
                if cur.is_empty() {
                    cur.push(PathPoint { x: cx, y: cy });
                }
                cur.push(PathPoint { x, y });
                cx = x;
                cy = y;
            }
            PathInstruction::Q { cpx, cpy, x, y } => {
                let steps = 16usize;
                for s in 1..=steps {
                    let t = s as f64 / steps as f64;
                    let mt = 1.0 - t;
                    let px = mt * mt * cx + 2.0 * mt * t * cpx + t * t * x;
                    let py = mt * mt * cy + 2.0 * mt * t * cpy + t * t * y;
                    cur.push(PathPoint { x: px, y: py });
                }
                cx = x;
                cy = y;
            }
            PathInstruction::C {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => {
                let steps = 20usize;
                for s in 1..=steps {
                    let t = s as f64 / steps as f64;
                    let mt = 1.0 - t;
                    let px = mt * mt * mt * cx
                        + 3.0 * mt * mt * t * cp1x
                        + 3.0 * mt * t * t * cp2x
                        + t * t * t * x;
                    let py = mt * mt * mt * cy
                        + 3.0 * mt * mt * t * cp1y
                        + 3.0 * mt * t * t * cp2y
                        + t * t * t * y;
                    cur.push(PathPoint { x: px, y: py });
                }
                cx = x;
                cy = y;
            }
            PathInstruction::Z => {
                if !cur.is_empty() {
                    cur.push(PathPoint { x: sx, y: sy });
                    subpaths.push(std::mem::take(&mut cur));
                }
                cx = sx;
                cy = sy;
            }
        }
    }
    if !cur.is_empty() {
        subpaths.push(cur);
    }
    subpaths
}

pub fn get_length(d: &str) -> Result<f64, CompError> {
    let insts = parse_path(d)?;
    let subpaths = flatten_instructions(&insts);
    let mut total = 0.0f64;
    for sp in &subpaths {
        for pair in sp.windows(2) {
            total += (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
        }
    }
    Ok(total)
}

pub fn get_point_at_length(d: &str, distance: f64) -> Result<PathPoint, CompError> {
    let (pt, _) = sample_point_and_tangent(d, distance)?;
    Ok(pt)
}

pub fn get_tangent_at_length(d: &str, distance: f64) -> Result<PathPoint, CompError> {
    let (_, tan) = sample_point_and_tangent(d, distance)?;
    Ok(tan)
}

fn sample_point_and_tangent(d: &str, distance: f64) -> Result<(PathPoint, PathPoint), CompError> {
    let insts = parse_path(d)?;
    let subpaths = flatten_instructions(&insts);
    let mut remaining = distance.max(0.0);
    let mut last_pt = PathPoint { x: 0.0, y: 0.0 };
    let mut last_tan = PathPoint { x: 1.0, y: 0.0 };

    for sp in &subpaths {
        if let Some(&first) = sp.first() {
            last_pt = first;
        }
        for pair in sp.windows(2) {
            let dx = pair[1].x - pair[0].x;
            let dy = pair[1].y - pair[0].y;
            let seg_len = dx.hypot(dy);
            if seg_len > 1e-9 {
                last_tan = PathPoint {
                    x: dx / seg_len,
                    y: dy / seg_len,
                };
            }
            if remaining <= seg_len && seg_len > 1e-9 {
                let t = remaining / seg_len;
                return Ok((
                    PathPoint {
                        x: pair[0].x + dx * t,
                        y: pair[0].y + dy * t,
                    },
                    last_tan,
                ));
            }
            remaining -= seg_len;
            last_pt = pair[1];
        }
    }
    Ok((last_pt, last_tan))
}

pub fn evolve_path(progress: f64, d: &str) -> Result<EvolvePathResult, CompError> {
    let total = get_length(d)?;
    let p = progress.clamp(0.0, 1.0);
    let offset = total * (1.0 - p);
    Ok(EvolvePathResult {
        stroke_dasharray: format!("{total:.3} {total:.3}"),
        stroke_dashoffset: offset,
        total_length: total,
    })
}

pub fn scale_path(d: &str, sx: f64, sy: f64) -> Result<String, CompError> {
    let insts = parse_path(d)?;
    let mapped: Vec<PathInstruction> = insts
        .into_iter()
        .map(|i| match i {
            PathInstruction::M { x, y } => PathInstruction::M {
                x: x * sx,
                y: y * sy,
            },
            PathInstruction::L { x, y } => PathInstruction::L {
                x: x * sx,
                y: y * sy,
            },
            PathInstruction::Q { cpx, cpy, x, y } => PathInstruction::Q {
                cpx: cpx * sx,
                cpy: cpy * sy,
                x: x * sx,
                y: y * sy,
            },
            PathInstruction::C {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => PathInstruction::C {
                cp1x: cp1x * sx,
                cp1y: cp1y * sy,
                cp2x: cp2x * sx,
                cp2y: cp2y * sy,
                x: x * sx,
                y: y * sy,
            },
            PathInstruction::Z => PathInstruction::Z,
        })
        .collect();
    Ok(serialize_instructions(&mapped))
}

pub fn translate_path(d: &str, dx: f64, dy: f64) -> Result<String, CompError> {
    let insts = parse_path(d)?;
    let mapped: Vec<PathInstruction> = insts
        .into_iter()
        .map(|i| match i {
            PathInstruction::M { x, y } => PathInstruction::M {
                x: x + dx,
                y: y + dy,
            },
            PathInstruction::L { x, y } => PathInstruction::L {
                x: x + dx,
                y: y + dy,
            },
            PathInstruction::Q { cpx, cpy, x, y } => PathInstruction::Q {
                cpx: cpx + dx,
                cpy: cpy + dy,
                x: x + dx,
                y: y + dy,
            },
            PathInstruction::C {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => PathInstruction::C {
                cp1x: cp1x + dx,
                cp1y: cp1y + dy,
                cp2x: cp2x + dx,
                cp2y: cp2y + dy,
                x: x + dx,
                y: y + dy,
            },
            PathInstruction::Z => PathInstruction::Z,
        })
        .collect();
    Ok(serialize_instructions(&mapped))
}

pub fn reverse_path(d: &str) -> Result<String, CompError> {
    let insts = parse_path(d)?;
    let was_closed = matches!(insts.last(), Some(PathInstruction::Z));
    let subpaths = flatten_instructions(&insts);
    let mut out = Vec::new();
    for sp in subpaths.into_iter().rev() {
        let mut pts = sp;
        pts.reverse();
        if let Some((first, rest)) = pts.split_first() {
            out.push(PathInstruction::M {
                x: first.x,
                y: first.y,
            });
            for p in rest {
                out.push(PathInstruction::L { x: p.x, y: p.y });
            }
            if was_closed {
                out.push(PathInstruction::Z);
            }
        }
    }
    Ok(serialize_instructions(&out))
}

/// Resamples a path to `n` evenly spaced points along its total arc length for smooth morphing.
fn resample_path(d: &str, samples: usize) -> Result<(Vec<PathPoint>, bool), CompError> {
    let insts = parse_path(d)?;
    let closed = insts.iter().any(|i| matches!(i, PathInstruction::Z));
    let total = get_length(d)?;
    let count = samples.max(2);
    let mut pts = Vec::with_capacity(count);
    for i in 0..count {
        let dist = total * (i as f64) / ((count - 1) as f64);
        pts.push(get_point_at_length(d, dist)?);
    }
    Ok((pts, closed))
}

pub fn interpolate_path(progress: f64, from_d: &str, to_d: &str) -> Result<String, CompError> {
    let t = progress.clamp(0.0, 1.0);
    let samples = 64usize;
    let (a, closed_a) = resample_path(from_d, samples)?;
    let (b, closed_b) = resample_path(to_d, samples)?;
    let mut out = Vec::with_capacity(samples + 1);
    for (idx, (pa, pb)) in a.iter().zip(b.iter()).enumerate() {
        let x = pa.x + (pb.x - pa.x) * t;
        let y = pa.y + (pb.y - pa.y) * t;
        if idx == 0 {
            out.push(PathInstruction::M { x, y });
        } else {
            out.push(PathInstruction::L { x, y });
        }
    }
    if closed_a || closed_b {
        out.push(PathInstruction::Z);
    }
    Ok(serialize_instructions(&out))
}

pub fn warp_path<F>(d: &str, mut warp_fn: F) -> Result<String, CompError>
where
    F: FnMut(PathPoint) -> PathPoint,
{
    let insts = parse_path(d)?;
    let closed = insts.iter().any(|i| matches!(i, PathInstruction::Z));
    let subpaths = flatten_instructions(&insts);
    let mut out = Vec::new();
    for sp in subpaths {
        if let Some((first, rest)) = sp.split_first() {
            let p0 = warp_fn(*first);
            out.push(PathInstruction::M { x: p0.x, y: p0.y });
            for p in rest {
                let wp = warp_fn(*p);
                out.push(PathInstruction::L { x: wp.x, y: wp.y });
            }
            if closed {
                out.push(PathInstruction::Z);
            }
        }
    }
    Ok(serialize_instructions(&out))
}

pub fn get_bounding_box(d: &str) -> Result<PathBoundingBox, CompError> {
    let insts = parse_path(d)?;
    let subpaths = flatten_instructions(&insts);
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for sp in &subpaths {
        for p in sp {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
    }
    if !min_x.is_finite() {
        return Ok(PathBoundingBox {
            x1: 0.0,
            y1: 0.0,
            x2: 0.0,
            y2: 0.0,
            width: 0.0,
            height: 0.0,
        });
    }
    Ok(PathBoundingBox {
        x1: min_x,
        y1: min_y,
        x2: max_x,
        y2: max_y,
        width: (max_x - min_x).max(0.0),
        height: (max_y - min_y).max(0.0),
    })
}

fn tokenize_svg_path(d: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let bytes = d.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || b == b',' {
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() {
            tokens.push((b as char).to_string());
            i += 1;
            continue;
        }
        let start = i;
        if b == b'+' || b == b'-' {
            i += 1;
        }
        let mut saw_dot = false;
        while i < bytes.len() {
            let c = bytes[i];
            if c.is_ascii_digit() {
                i += 1;
            } else if c == b'.' && !saw_dot {
                saw_dot = true;
                i += 1;
            } else if (c == b'e' || c == b'E') && i > start {
                i += 1;
                if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                    i += 1;
                }
            } else {
                break;
            }
        }
        if i > start {
            tokens.push(d[start..i].to_string());
        } else {
            i += 1;
        }
    }
    tokens
}

fn next_f64(tokens: &[String], idx: &mut usize) -> Result<f64, CompError> {
    let tok = tokens
        .get(*idx)
        .ok_or_else(|| CompError::InvalidMath("Unexpected end of SVG path parameters.".into()))?;
    *idx += 1;
    tok.parse::<f64>()
        .map_err(|_| CompError::InvalidMath(format!("Invalid SVG path number '{tok}'.")))
}

#[derive(Clone, Copy)]
struct ArcParams {
    x1: f64,
    y1: f64,
    rx: f64,
    ry: f64,
    phi: f64,
    large_arc: bool,
    sweep: bool,
    x2: f64,
    y2: f64,
}

fn append_arc_impl(out: &mut Vec<PathInstruction>, p: ArcParams) {
    if p.rx < 1e-6 || p.ry < 1e-6 || ((p.x1 - p.x2).abs() < 1e-9 && (p.y1 - p.y2).abs() < 1e-9) {
        out.push(PathInstruction::L { x: p.x2, y: p.y2 });
        return;
    }
    let cos_p = p.phi.cos();
    let sin_p = p.phi.sin();
    let dx2 = (p.x1 - p.x2) * 0.5;
    let dy2 = (p.y1 - p.y2) * 0.5;
    let x1p = cos_p * dx2 + sin_p * dy2;
    let y1p = -sin_p * dx2 + cos_p * dy2;

    let mut rx = p.rx;
    let mut ry = p.ry;
    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = (rx2 * y1p2 + ry2 * x1p2).max(1e-12);
    let sign = if p.large_arc == p.sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);

    let cx = cos_p * cxp - sin_p * cyp + (p.x1 + p.x2) * 0.5;
    let cy = sin_p * cxp + cos_p * cyp + (p.y1 + p.y2) * 0.5;

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = uy.atan2(ux);
    let mut dtheta = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    if !p.sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if p.sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let steps = ((dtheta.abs() / (PI / 18.0)).ceil() as usize).clamp(4, 72);
    for s in 1..=steps {
        let ang = theta1 + dtheta * (s as f64 / steps as f64);
        let ex = rx * ang.cos();
        let ey = ry * ang.sin();
        let x = cos_p * ex - sin_p * ey + cx;
        let y = sin_p * ex + cos_p * ey + cy;
        out.push(PathInstruction::L { x, y });
    }
}

// ---------------------------------------------------------------------------
// 3. Deterministic 2D / 3D / 4D Gradient Noise (@remotion/noise clean-room)
// ---------------------------------------------------------------------------

fn hash_seed_str(seed: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in seed.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn mix_u64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn grad2(seed: u64, ix: i64, iy: i64, dx: f64, dy: f64) -> f64 {
    let h = mix_u64(
        seed ^ (ix as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (iy as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f),
    );
    let ang = ((h & 0xffff) as f64 / 65536.0) * TAU;
    dx * ang.cos() + dy * ang.sin()
}

/// Deterministic seeded 2D gradient noise in `[-1.0, 1.0]`.
pub fn noise2d(seed: &str, x: f64, y: f64) -> f64 {
    let s = hash_seed_str(seed);
    let x0 = x.floor() as i64;
    let y0 = y.floor() as i64;
    let xf = x - x0 as f64;
    let yf = y - y0 as f64;
    let u = fade(xf);
    let v = fade(yf);

    let n00 = grad2(s, x0, y0, xf, yf);
    let n10 = grad2(s, x0 + 1, y0, xf - 1.0, yf);
    let n01 = grad2(s, x0, y0 + 1, xf, yf - 1.0);
    let n11 = grad2(s, x0 + 1, y0 + 1, xf - 1.0, yf - 1.0);

    (lerp(lerp(n00, n10, u), lerp(n01, n11, u), v) * std::f64::consts::SQRT_2).clamp(-1.0, 1.0)
}

fn grad3(seed: u64, ix: i64, iy: i64, iz: i64, dx: f64, dy: f64, dz: f64) -> f64 {
    let h = mix_u64(
        seed ^ (ix as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (iy as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
            ^ (iz as u64).wrapping_mul(0x1656_67b1_9e37_79f9),
    );
    let g = (h % 12) as usize;
    const GRADS: [(f64, f64, f64); 12] = [
        (1.0, 1.0, 0.0),
        (-1.0, 1.0, 0.0),
        (1.0, -1.0, 0.0),
        (-1.0, -1.0, 0.0),
        (1.0, 0.0, 1.0),
        (-1.0, 0.0, 1.0),
        (1.0, 0.0, -1.0),
        (-1.0, 0.0, -1.0),
        (0.0, 1.0, 1.0),
        (0.0, -1.0, 1.0),
        (0.0, 1.0, -1.0),
        (0.0, -1.0, -1.0),
    ];
    let (gx, gy, gz) = GRADS[g];
    (dx * gx + dy * gy + dz * gz) * std::f64::consts::FRAC_1_SQRT_2
}

/// Deterministic seeded 3D gradient noise in `[-1.0, 1.0]`.
pub fn noise3d(seed: &str, x: f64, y: f64, z: f64) -> f64 {
    let s = hash_seed_str(seed);
    let x0 = x.floor() as i64;
    let y0 = y.floor() as i64;
    let z0 = z.floor() as i64;
    let xf = x - x0 as f64;
    let yf = y - y0 as f64;
    let zf = z - z0 as f64;
    let u = fade(xf);
    let v = fade(yf);
    let w = fade(zf);

    let c000 = grad3(s, x0, y0, z0, xf, yf, zf);
    let c100 = grad3(s, x0 + 1, y0, z0, xf - 1.0, yf, zf);
    let c010 = grad3(s, x0, y0 + 1, z0, xf, yf - 1.0, zf);
    let c110 = grad3(s, x0 + 1, y0 + 1, z0, xf - 1.0, yf - 1.0, zf);
    let c001 = grad3(s, x0, y0, z0 + 1, xf, yf, zf - 1.0);
    let c101 = grad3(s, x0 + 1, y0, z0 + 1, xf - 1.0, yf, zf - 1.0);
    let c011 = grad3(s, x0, y0 + 1, z0 + 1, xf, yf - 1.0, zf - 1.0);
    let c111 = grad3(s, x0 + 1, y0 + 1, z0 + 1, xf - 1.0, yf - 1.0, zf - 1.0);

    let x00 = lerp(c000, c100, u);
    let x10 = lerp(c010, c110, u);
    let x01 = lerp(c001, c101, u);
    let x11 = lerp(c011, c111, u);
    (lerp(lerp(x00, x10, v), lerp(x01, x11, v), w) * 1.45).clamp(-1.0, 1.0)
}

fn grad4(seed: u64, c: [i64; 4], d: [f64; 4]) -> f64 {
    let h = mix_u64(
        seed ^ (c[0] as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (c[1] as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
            ^ (c[2] as u64).wrapping_mul(0x1656_67b1_9e37_79f9)
            ^ (c[3] as u64).wrapping_mul(0x85eb_ca77_c2b2_ae63),
    );
    let mut sum = 0.0;
    let skip = (h & 3) as usize;
    let mut bit = 2u32;
    for (i, &dv) in d.iter().enumerate() {
        if i != skip {
            let sign = if ((h >> bit) & 1) == 0 { 1.0 } else { -1.0 };
            sum += sign * dv;
            bit += 1;
        }
    }
    sum * 0.577_350_27
}

/// Deterministic seeded 4D gradient noise in `[-1.0, 1.0]`.
pub fn noise4d(seed: &str, x: f64, y: f64, z: f64, w: f64) -> f64 {
    let s = hash_seed_str(seed);
    let ix = x.floor() as i64;
    let iy = y.floor() as i64;
    let iz = z.floor() as i64;
    let iw = w.floor() as i64;
    let fx = x - ix as f64;
    let fy = y - iy as f64;
    let fz = z - iz as f64;
    let fw = w - iw as f64;
    let ux = fade(fx);
    let uy = fade(fy);
    let uz = fade(fz);
    let uw = fade(fw);

    let mut acc = 0.0;
    for mask in 0usize..16 {
        let bx = (mask & 1) as i64;
        let by = ((mask >> 1) & 1) as i64;
        let bz = ((mask >> 2) & 1) as i64;
        let bw = ((mask >> 3) & 1) as i64;
        let wx = if bx == 0 { 1.0 - ux } else { ux };
        let wy = if by == 0 { 1.0 - uy } else { uy };
        let wz = if bz == 0 { 1.0 - uz } else { uz };
        let ww = if bw == 0 { 1.0 - uw } else { uw };
        let val = grad4(
            s,
            [ix + bx, iy + by, iz + bz, iw + bw],
            [
                fx - bx as f64,
                fy - by as f64,
                fz - bz as f64,
                fw - bw as f64,
            ],
        );
        acc += val * wx * wy * wz * ww;
    }
    (acc * 1.5).clamp(-1.0, 1.0)
}

// ---------------------------------------------------------------------------
// 4. Layout Utils (@remotion/layout-utils clean-room)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextMetrics {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitTextResult {
    pub font_size: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FillTextBoxState {
    pub max_box_width: f64,
    pub max_lines: usize,
    pub lines_used: usize,
    pub current_line_width: f64,
    pub exceeds_box: bool,
}

pub fn measure_text(
    text: &str,
    font_size: f64,
    letter_spacing: f64,
    line_height: f64,
) -> TextMetrics {
    let fs = font_size.max(1.0);
    let char_w = fs * 0.62 + letter_spacing;
    let lh = if line_height <= 4.0 {
        fs * line_height.max(0.8)
    } else {
        line_height.max(fs * 0.8)
    };
    let mut max_w = 0.0f64;
    let mut line_count = 0usize;
    for line in text.split('\n') {
        line_count += 1;
        let w = (line.chars().count() as f64 * char_w).max(0.0);
        max_w = max_w.max(w);
    }
    TextMetrics {
        width: max_w,
        height: (line_count.max(1) as f64) * lh,
    }
}

pub fn fit_text(text: &str, within_width: f64, letter_spacing: f64) -> FitTextResult {
    let target = within_width.max(1.0);
    let mut lo = 4.0f64;
    let mut hi = 400.0f64;
    for _ in 0..20 {
        let mid = (lo + hi) * 0.5;
        let m = measure_text(text, mid, letter_spacing, 1.25);
        if m.width <= target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let m = measure_text(text, lo, letter_spacing, 1.25);
    FitTextResult {
        font_size: (lo * 100.0).floor() / 100.0,
        width: m.width,
        height: m.height,
    }
}

pub fn fill_text_box(
    max_box_width: f64,
    max_lines: usize,
    words: &[(&str, f64)],
) -> FillTextBoxState {
    let mut lines_used = 1usize;
    let mut cur_w = 0.0f64;
    let mut exceeds = false;
    for &(word, font_size) in words {
        let m = measure_text(word, font_size, 0.0, 1.25);
        let space = if cur_w > 0.0 { font_size * 0.35 } else { 0.0 };
        if cur_w + space + m.width <= max_box_width {
            cur_w += space + m.width;
        } else {
            lines_used += 1;
            cur_w = m.width;
            if lines_used > max_lines.max(1) {
                exceeds = true;
            }
        }
    }
    FillTextBoxState {
        max_box_width,
        max_lines: max_lines.max(1),
        lines_used,
        current_line_width: cur_w,
        exceeds_box: exceeds,
    }
}

// ---------------------------------------------------------------------------
// 5. Media Utils (@remotion/media-utils clean-room, powered by cut-audio)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDataSummary {
    pub sample_rate: u32,
    pub number_of_channels: usize,
    pub duration_in_seconds: f64,
    pub sample_count: usize,
    pub channel_waveforms: Vec<Vec<f32>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoMetadata {
    pub width: u32,
    pub height: u32,
    pub duration_in_seconds: f64,
    pub fps: f64,
    pub is_remote: bool,
}

/// Decodes an audio file from disk (WAV/MP3/FLAC/AAC/OGG/Opus) via `cut-audio` into an `AudioDataSummary`.
pub fn get_audio_data(path: &Path) -> Result<AudioDataSummary, CompError> {
    let buf = AudioDecoder::decode_file_to_48k(path).map_err(|e| CompError::Asset {
        path: path.display().to_string(),
        message: format!("Audio decode failed: {e}"),
    })?;
    Ok(audio_buffer_to_summary(&buf))
}

pub fn audio_buffer_to_summary(buf: &AudioBuffer) -> AudioDataSummary {
    AudioDataSummary {
        sample_rate: buf.sample_rate,
        number_of_channels: buf.channels.len(),
        duration_in_seconds: buf.duration_secs(),
        sample_count: buf.num_samples(),
        channel_waveforms: buf.channels.clone(),
    }
}

/// Computes `number_of_samples` power-of-two frequency magnitude bins in `[0, 1]` at `frame`/`fps`
/// using `cut-audio`'s FFT spectrum analyzer.
pub fn visualize_audio(
    audio: &AudioDataSummary,
    frame: f64,
    fps: f64,
    number_of_samples: usize,
    smoothing: bool,
) -> Vec<f64> {
    let bins = number_of_samples.clamp(4, 1024).next_power_of_two();
    let fft_size = (bins * 2).clamp(256, 4096);
    let sr = f64::from(audio.sample_rate.max(1));
    let time_s = (frame / fps.max(1.0)).max(0.0);
    let start = (time_s * sr).round() as usize;

    let mut mono = vec![0.0f32; fft_size];
    if !audio.channel_waveforms.is_empty() {
        let ch_count = audio.channel_waveforms.len() as f32;
        for (i, dst) in mono.iter_mut().enumerate() {
            let idx = start + i;
            let mut sum = 0.0f32;
            for ch in &audio.channel_waveforms {
                if let Some(&s) = ch.get(idx) {
                    sum += s;
                }
            }
            *dst = sum / ch_count;
        }
    }

    let buf = AudioBuffer {
        sample_rate: audio.sample_rate.max(1),
        layout: AudioChannelLayout::Stereo,
        channels: vec![mono.clone(), mono],
    };
    let spec = compute_spectrum(&buf, fft_size);
    let mut out = vec![0.0f64; bins];
    if !spec.is_empty() {
        let step = (spec.len() as f64 / bins as f64).max(1.0);
        for (i, slot) in out.iter_mut().enumerate() {
            let src_idx = ((i as f64) * step) as usize;
            let db = spec
                .get(src_idx)
                .map(|bin| bin.magnitude_db)
                .unwrap_or(-120.0);
            // Map [-80 dB, 0 dB] -> [0.0, 1.0].
            *slot = ((db + 80.0) / 80.0).clamp(0.0, 1.0);
        }
    }
    if smoothing && out.len() >= 3 {
        let raw = out.clone();
        for i in 1..(out.len() - 1) {
            out[i] = raw[i - 1] * 0.2 + raw[i] * 0.6 + raw[i + 1] * 0.2;
        }
    }
    out
}

/// Computes normalized waveform peak bars for a time window `[start_time_s, start_time_s + duration_s]`.
pub fn get_waveform_portion(
    audio: &AudioDataSummary,
    start_time_s: f64,
    duration_s: f64,
    number_of_output_samples: usize,
) -> Vec<f64> {
    let bars = number_of_output_samples.clamp(1, 4096);
    let sr_u32 = audio.sample_rate.max(1);
    let sr = f64::from(sr_u32);
    let start = (start_time_s.max(0.0) * sr).round() as usize;
    let len = (duration_s.max(0.001) * sr).round().max(1.0) as usize;
    let (layout, channels) = if audio.channel_waveforms.len() == 6 {
        (
            AudioChannelLayout::Surround51,
            audio.channel_waveforms.clone(),
        )
    } else if audio.channel_waveforms.len() >= 2 {
        (
            AudioChannelLayout::Stereo,
            audio.channel_waveforms[..2].to_vec(),
        )
    } else if let Some(ch0) = audio.channel_waveforms.first() {
        (AudioChannelLayout::Stereo, vec![ch0.clone(), ch0.clone()])
    } else {
        (AudioChannelLayout::Stereo, vec![Vec::new(), Vec::new()])
    };
    let buf = AudioBuffer {
        sample_rate: sr_u32,
        layout,
        channels,
    };
    let sliced = buf.slice(start, len);
    let wf = extract_waveform(&sliced, bars);
    wf.buckets
        .into_iter()
        .map(|b| f64::from(b.peak.clamp(0.0, 1.0)))
        .collect()
}

/// Inspects PNG/GIF/WAV/MP4 header metadata deterministically from local path or prefetched bytes.
pub fn get_video_metadata(
    src: &str,
    assets: Option<&AssetPrefetchCache>,
) -> Result<VideoMetadata, CompError> {
    let bytes = if let Some(cache) = assets {
        if let Some(b) = cache.get_bytes(src) {
            b.to_vec()
        } else {
            std::fs::read(src).map_err(|e| CompError::Asset {
                path: src.to_string(),
                message: e.to_string(),
            })?
        }
    } else {
        std::fs::read(src).map_err(|e| CompError::Asset {
            path: src.to_string(),
            message: e.to_string(),
        })?
    };

    // PNG IHDR header: width at [16..20], height at [20..24] big-endian.
    if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Ok(VideoMetadata {
            width: w,
            height: h,
            duration_in_seconds: 0.0,
            fps: 30.0,
            is_remote: false,
        });
    }
    // GIF logical screen descriptor: width at [6..8], height at [8..10] little-endian.
    if bytes.len() >= 10 && (&bytes[0..6] == b"GIF89a" || &bytes[0..6] == b"GIF87a") {
        let w = u32::from(u16::from_le_bytes([bytes[6], bytes[7]]));
        let h = u32::from(u16::from_le_bytes([bytes[8], bytes[9]]));
        return Ok(VideoMetadata {
            width: w,
            height: h,
            duration_in_seconds: 1.0,
            fps: 10.0,
            is_remote: false,
        });
    }
    // ISO BMFF / MP4: scan `mvhd` timescale/duration & `tkhd` dimensions if present.
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let (w, h, dur) = parse_mp4_basic_boxes(&bytes);
        return Ok(VideoMetadata {
            width: w.unwrap_or(1920),
            height: h.unwrap_or(1080),
            duration_in_seconds: dur.unwrap_or(1.0),
            fps: 30.0,
            is_remote: false,
        });
    }
    Err(CompError::Asset {
        path: src.to_string(),
        message: "Unrecognized media container format.".into(),
    })
}

fn parse_mp4_basic_boxes(bytes: &[u8]) -> (Option<u32>, Option<u32>, Option<f64>) {
    let mut dur = None;
    let mut width = None;
    let mut height = None;
    for i in 0..bytes.len().saturating_sub(32) {
        if &bytes[i..i + 4] == b"mvhd" && i + 24 < bytes.len() {
            let version = bytes[i + 4];
            if version == 0 && i + 24 <= bytes.len() {
                let ts = u32::from_be_bytes([
                    bytes[i + 16],
                    bytes[i + 17],
                    bytes[i + 18],
                    bytes[i + 19],
                ]);
                let d = u32::from_be_bytes([
                    bytes[i + 20],
                    bytes[i + 21],
                    bytes[i + 22],
                    bytes[i + 23],
                ]);
                if ts > 0 {
                    dur = Some(f64::from(d) / f64::from(ts));
                }
            }
        } else if &bytes[i..i + 4] == b"tkhd" && i + 88 <= bytes.len() {
            let version = bytes[i + 4];
            let off = if version == 0 { 80 } else { 92 };
            if i + off + 8 <= bytes.len() {
                let w_fixed = u32::from_be_bytes([
                    bytes[i + off],
                    bytes[i + off + 1],
                    bytes[i + off + 2],
                    bytes[i + off + 3],
                ]);
                let h_fixed = u32::from_be_bytes([
                    bytes[i + off + 4],
                    bytes[i + off + 5],
                    bytes[i + off + 6],
                    bytes[i + off + 7],
                ]);
                let w = w_fixed >> 16;
                let h = h_fixed >> 16;
                if w > 0 && h > 0 {
                    width = Some(w);
                    height = Some(h);
                }
            }
        }
    }
    (width, height, dur)
}

// ---------------------------------------------------------------------------
// 6. Captions Library (@remotion/captions clean-room)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionEntry {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
    #[serde(default)]
    pub timestamp_ms: Option<u64>,
    #[serde(default)]
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TikTokToken {
    pub text: String,
    pub from_ms: u64,
    pub to_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TikTokPage {
    pub text: String,
    pub start_ms: u64,
    pub duration_ms: u64,
    pub tokens: Vec<TikTokToken>,
}

pub fn parse_srt(input: &str) -> Result<Vec<CaptionEntry>, CompError> {
    let normalized = input.replace("\r\n", "\n");
    let mut entries = Vec::new();
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let Some(arrow_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let (start_ms, end_ms) = parse_caption_time_range(lines[arrow_idx])?;
        let text = lines[arrow_idx + 1..].join("\n");
        entries.push(CaptionEntry {
            text,
            start_ms,
            end_ms,
            timestamp_ms: Some((start_ms + end_ms) / 2),
            confidence: None,
        });
    }
    Ok(entries)
}

pub fn serialize_srt(entries: &[CaptionEntry]) -> String {
    let mut out = String::new();
    for (idx, e) in entries.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n",
            idx + 1,
            format_caption_time(e.start_ms, ','),
            format_caption_time(e.end_ms, ','),
            e.text
        ));
    }
    out
}

pub fn parse_vtt(input: &str) -> Result<Vec<CaptionEntry>, CompError> {
    let trimmed = input.trim_start_matches('\u{feff}');
    let body = trimmed.strip_prefix("WEBVTT").unwrap_or(trimmed);
    parse_srt(body)
}

pub fn serialize_vtt(entries: &[CaptionEntry]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for (idx, e) in entries.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{} --> {}\n{}\n",
            format_caption_time(e.start_ms, '.'),
            format_caption_time(e.end_ms, '.'),
            e.text
        ));
    }
    out
}

pub fn create_tiktok_style_captions(
    captions: &[CaptionEntry],
    combine_tokens_within_ms: u64,
) -> Vec<TikTokPage> {
    let window = combine_tokens_within_ms.max(100);
    let mut pages: Vec<TikTokPage> = Vec::new();
    let mut cur_tokens: Vec<TikTokToken> = Vec::new();
    let mut page_start = 0u64;

    for cap in captions {
        if cur_tokens.is_empty() {
            page_start = cap.start_ms;
            cur_tokens.push(TikTokToken {
                text: cap.text.clone(),
                from_ms: cap.start_ms,
                to_ms: cap.end_ms,
            });
        } else if cap.start_ms.saturating_sub(page_start) <= window {
            cur_tokens.push(TikTokToken {
                text: cap.text.clone(),
                from_ms: cap.start_ms,
                to_ms: cap.end_ms,
            });
        } else {
            pages.push(finalize_tiktok_page(
                page_start,
                std::mem::take(&mut cur_tokens),
            ));
            page_start = cap.start_ms;
            cur_tokens.push(TikTokToken {
                text: cap.text.clone(),
                from_ms: cap.start_ms,
                to_ms: cap.end_ms,
            });
        }
    }
    if !cur_tokens.is_empty() {
        pages.push(finalize_tiktok_page(page_start, cur_tokens));
    }
    pages
}

fn finalize_tiktok_page(start_ms: u64, tokens: Vec<TikTokToken>) -> TikTokPage {
    let end_ms = tokens.last().map(|t| t.to_ms).unwrap_or(start_ms);
    let text = tokens
        .iter()
        .map(|t| t.text.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    TikTokPage {
        text,
        start_ms,
        duration_ms: end_ms.saturating_sub(start_ms).max(1),
        tokens,
    }
}

fn parse_caption_time_range(line: &str) -> Result<(u64, u64), CompError> {
    let (lhs, rhs) = line
        .split_once("-->")
        .ok_or_else(|| CompError::InvalidMath(format!("Invalid caption cue line: '{line}'")))?;
    let start = parse_caption_timestamp(lhs.trim())?;
    let end_tok = rhs.split_whitespace().next().unwrap_or("");
    let end = parse_caption_timestamp(end_tok)?;
    Ok((start, end))
}

fn parse_caption_timestamp(ts: &str) -> Result<u64, CompError> {
    let norm = ts.replace(',', ".");
    let parts: Vec<&str> = norm.split(':').collect();
    let (h, m, s_ms) = match parts.as_slice() {
        [hh, mm, ss] => (
            hh.parse::<u64>().map_err(|_| bad_ts(ts))?,
            mm.parse::<u64>().map_err(|_| bad_ts(ts))?,
            *ss,
        ),
        [mm, ss] => (0u64, mm.parse::<u64>().map_err(|_| bad_ts(ts))?, *ss),
        _ => return Err(bad_ts(ts)),
    };
    let (s, ms) = if let Some((sec, frac)) = s_ms.split_once('.') {
        let sv = sec.parse::<u64>().map_err(|_| bad_ts(ts))?;
        let padded = format!("{frac:0<3}");
        let msv = padded[..3].parse::<u64>().map_err(|_| bad_ts(ts))?;
        (sv, msv)
    } else {
        (s_ms.parse::<u64>().map_err(|_| bad_ts(ts))?, 0u64)
    };
    Ok(((h * 3600 + m * 60 + s) * 1000) + ms)
}

fn bad_ts(ts: &str) -> CompError {
    CompError::InvalidMath(format!("Invalid caption timestamp '{ts}'."))
}

fn format_caption_time(ms: u64, sep: char) -> String {
    let total_secs = ms / 1000;
    let rem_ms = ms % 1000;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    format!("{hours:02}:{mins:02}:{secs:02}{sep}{rem_ms:03}")
}

// ---------------------------------------------------------------------------
// 7. Fonts Loader (System / Bundled / Local Google Fonts Cache)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedFontInfo {
    pub font_family: String,
    pub source: String,
    pub cached_path: Option<String>,
}

/// Resolves a font family against `cut-gfx`'s `FontManager` (bundled Apache-2.0/OFL fonts,
/// system fonts, and an optional local Google Fonts cache directory).
pub fn load_font_deterministic(
    family: &str,
    google_cache_dir: Option<&Path>,
    fonts: &mut FontManager,
) -> LoadedFontInfo {
    let clean = family.trim().trim_matches(['"', '\'']);
    if let Some(dir) = google_cache_dir {
        let slug = clean.replace(' ', "");
        let candidates = [
            dir.join(format!("{slug}-Regular.ttf")),
            dir.join(format!("{slug}.ttf")),
            dir.join(format!("{slug}.otf")),
            dir.join(format!("{clean}.ttf")),
        ];
        for cand in candidates {
            if cand.exists()
                && fonts
                    .font_system_mut()
                    .db_mut()
                    .load_font_file(&cand)
                    .is_ok()
            {
                return LoadedFontInfo {
                    font_family: clean.to_string(),
                    source: "google_fonts_cache".to_string(),
                    cached_path: Some(cand.display().to_string()),
                };
            }
        }
    }
    if fonts.has_family(clean) {
        return LoadedFontInfo {
            font_family: clean.to_string(),
            source: "system_or_bundled".to_string(),
            cached_path: None,
        };
    }
    LoadedFontInfo {
        font_family: "JetBrains Mono".to_string(),
        source: "bundled_fallback".to_string(),
        cached_path: None,
    }
}

/// Default local cache directory for pre-cached Google Fonts (`~/.cache/cut/fonts`).
pub fn default_google_fonts_cache_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".cache").join("cut").join("fonts"))
        .unwrap_or_else(|| PathBuf::from("/tmp/cut-fonts-cache"))
}

// ---------------------------------------------------------------------------
// 8. Procedural SFX Library (@remotion/sfx clean-room) & Composition Audio Bridge
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SfxPreset {
    Whoosh,
    Whip,
    PageTurn,
    MouseClick,
    Shutter,
    Ding,
    UiSwitch,
}

impl SfxPreset {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "whoosh" => Some(Self::Whoosh),
            "whip" => Some(Self::Whip),
            "pageturn" | "page_turn" | "page-turn" => Some(Self::PageTurn),
            "mouseclick" | "mouse_click" | "mouse-click" => Some(Self::MouseClick),
            "shutter" => Some(Self::Shutter),
            "ding" => Some(Self::Ding),
            "uiswitch" | "ui_switch" | "ui-switch" => Some(Self::UiSwitch),
            _ => None,
        }
    }
}

/// Deterministically synthesizes a stereo 48 kHz `cut_audio::AudioBuffer` for a built-in SFX preset.
pub fn synthesize_sfx(preset: SfxPreset) -> AudioBuffer {
    let sr = INTERNAL_SAMPLE_RATE;
    let sr_f = f64::from(sr);
    let dur_s = match preset {
        SfxPreset::Whoosh => 0.45,
        SfxPreset::Whip => 0.22,
        SfxPreset::PageTurn => 0.30,
        SfxPreset::MouseClick => 0.05,
        SfxPreset::Shutter => 0.12,
        SfxPreset::Ding => 0.60,
        SfxPreset::UiSwitch => 0.08,
    };
    let n = (dur_s * sr_f).round() as usize;
    let mut left = vec![0.0f32; n];
    let mut right = vec![0.0f32; n];
    let mut rng: u64 = 0x517c_c1b7_2722_0a95 ^ (preset as u64).wrapping_mul(0x9e37_79b9);

    for i in 0..n {
        let t = i as f64 / sr_f;
        let u = (i as f64) / (n.max(1) as f64);
        rng = mix_u64(rng.wrapping_add(1));
        let white = ((rng >> 11) as f64 / ((1u64 << 53) as f64)) * 2.0 - 1.0;

        let sample = match preset {
            SfxPreset::Whoosh => {
                let env = (u * PI).sin().powf(1.6);
                let sweep = (TAU * (160.0 + 420.0 * u) * t).sin() * 0.25;
                (white * 0.45 + sweep) * env
            }
            SfxPreset::Whip => {
                let env = (-u * 10.0).exp() * (u * 14.0).min(1.0);
                let freq = 220.0 + 1800.0 * u * u;
                ((TAU * freq * t).sin() * 0.6 + white * 0.35) * env
            }
            SfxPreset::PageTurn => {
                let env = (u * PI).sin() * (0.65 + 0.35 * (u * 18.0).sin().abs());
                white * 0.38 * env
            }
            SfxPreset::MouseClick => {
                let env = (-t * 140.0).exp();
                ((TAU * 1850.0 * t).sin() * 0.5 + white * 0.4) * env
            }
            SfxPreset::Shutter => {
                let click1 = (-t * 120.0).exp() * white * 0.6;
                let t2 = (t - 0.045).max(0.0);
                let click2 = if t >= 0.045 {
                    (-t2 * 130.0).exp() * white * 0.5
                } else {
                    0.0
                };
                click1 + click2
            }
            SfxPreset::Ding => {
                let env = (-t * 6.5).exp();
                ((TAU * 880.0 * t).sin() * 0.65 + (TAU * 1760.0 * t).sin() * 0.25) * env
            }
            SfxPreset::UiSwitch => {
                let env = (-t * 75.0).exp();
                let f = 600.0 + 900.0 * u;
                (TAU * f * t).sin() * 0.6 * env
            }
        };
        let s32 = sample.clamp(-0.95, 0.95) as f32;
        left[i] = s32;
        right[i] = s32;
    }

    AudioBuffer {
        sample_rate: sr,
        layout: AudioChannelLayout::Stereo,
        channels: vec![left, right],
    }
}

/// Mixes per-frame composition `AudioDirective`s across a frame range into a deterministic
/// stereo 48 kHz `cut_audio::AudioBuffer`.
pub fn mix_composition_audio(
    per_frame_directives: &[Vec<crate::scene::AudioDirective>],
    fps: f64,
    static_root: Option<&Path>,
) -> Result<AudioBuffer, CompError> {
    let sr = INTERNAL_SAMPLE_RATE;
    let total_frames = per_frame_directives.len();
    let samples_per_frame = (f64::from(sr) / fps.max(1.0)).round().max(1.0) as usize;
    let total_samples = total_frames * samples_per_frame;
    let mut out = AudioBuffer::silent(sr, AudioChannelLayout::Stereo, total_samples);
    let mut cache: std::collections::BTreeMap<String, AudioBuffer> =
        std::collections::BTreeMap::new();

    for (frame_idx, directives) in per_frame_directives.iter().enumerate() {
        let dst_start = frame_idx * samples_per_frame;
        for dir in directives {
            if dir.muted || dir.volume.abs() <= 1e-6 || dir.src.is_empty() {
                continue;
            }
            let src_buf = if let Some(b) = cache.get(&dir.src) {
                b
            } else {
                let loaded = if let Some(preset_name) = dir.src.strip_prefix("sfx://") {
                    let preset =
                        SfxPreset::from_name(preset_name).ok_or_else(|| CompError::Asset {
                            path: dir.src.clone(),
                            message: format!("Unknown sfx preset '{preset_name}'."),
                        })?;
                    synthesize_sfx(preset)
                } else {
                    let candidate = if let Some(root) = static_root {
                        let rel = dir
                            .src
                            .trim_start_matches('/')
                            .strip_prefix("static/")
                            .unwrap_or(dir.src.trim_start_matches('/'));
                        let p = root.join(rel);
                        if p.exists() {
                            p
                        } else {
                            PathBuf::from(&dir.src)
                        }
                    } else {
                        PathBuf::from(&dir.src)
                    };
                    AudioDecoder::decode_file_to_48k(&candidate).map_err(|e| CompError::Asset {
                        path: dir.src.clone(),
                        message: format!("Audio directive decode failed: {e}"),
                    })?
                };
                cache.insert(dir.src.clone(), loaded);
                cache.get(&dir.src).expect("just inserted")
            };

            let src_len = src_buf.num_samples();
            if src_len == 0 {
                continue;
            }
            let base_src = dir.media_frame * (f64::from(sr) / fps.max(1.0));
            let vol = dir.volume as f32;
            let rate = dir.playback_rate.max(0.05);

            for s in 0..samples_per_frame {
                let dst_i = dst_start + s;
                if dst_i >= total_samples {
                    break;
                }
                let raw_pos = base_src + (s as f64) * rate;
                if raw_pos < 0.0 {
                    continue;
                }
                let pos_idx = raw_pos.floor() as usize;
                let idx = if dir.loop_media {
                    pos_idx % src_len
                } else if pos_idx < src_len {
                    pos_idx
                } else {
                    continue;
                };
                let l = src_buf.channels[0][idx] * vol;
                let r = if src_buf.channels.len() > 1 {
                    src_buf.channels[1][idx] * vol
                } else {
                    l
                };
                out.channels[0][dst_i] = (out.channels[0][dst_i] + l).clamp(-1.0, 1.0);
                out.channels[1][dst_i] = (out.channels[1][dst_i] + r).clamp(-1.0, 1.0);
            }
        }
    }
    Ok(out)
}
