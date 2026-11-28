use crate::error::CompError;
use crate::math::parse_css_color;
use crate::scene::{AssetPrefetchCache, Light3DProps, Mesh3DProps, Scene3DNodeProps};
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use cut_gfx::RgbaBuffer;
use glam::{Mat4, Vec3, Vec4};
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy)]
pub struct Triangle3D {
    pub v: [Vec3; 3],
    pub color: [f32; 4],
}

/// Deterministic software perspective + depth-buffered 3D scene rasterizer supporting
/// procedural primitives (`box`, `sphere`, `plane`, `pyramid`) and clean-room glTF 2.0 JSON meshes.
pub fn render_scene3d(
    spec: &Scene3DNodeProps,
    width: u32,
    height: u32,
    assets: &mut AssetPrefetchCache,
) -> Result<RgbaBuffer, CompError> {
    if width == 0 || height == 0 {
        return Err(CompError::Render(format!(
            "Invalid Scene3D dimensions {width}x{height}."
        )));
    }
    let w = width as usize;
    let h = height as usize;
    let mut rgba = vec![0u8; w * h * 4];
    let mut zbuf = vec![f32::INFINITY; w * h];

    if let Some(ref bg) = spec.background {
        if let Some(c) = parse_css_color(bg) {
            let px = [
                (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                (c[3].clamp(0.0, 1.0) * 255.0).round() as u8,
            ];
            for dst in rgba.as_chunks_mut::<4>().0 {
                *dst = px;
            }
        }
    }

    let cam_pos = Vec3::new(
        spec.camera.position[0] as f32,
        spec.camera.position[1] as f32,
        spec.camera.position[2] as f32,
    );
    let cam_target = Vec3::new(
        spec.camera.target[0] as f32,
        spec.camera.target[1] as f32,
        spec.camera.target[2] as f32,
    );
    let cam_up = Vec3::new(
        spec.camera.up[0] as f32,
        spec.camera.up[1] as f32,
        spec.camera.up[2] as f32,
    )
    .normalize_or_zero();
    let up = if cam_up.length_squared() < 1e-6 {
        Vec3::Y
    } else {
        cam_up
    };
    let aspect = (width as f32) / (height as f32);
    let fov_rad = (spec.camera.fov_deg.clamp(10.0, 120.0) as f32).to_radians();
    let view = Mat4::look_at_rh(cam_pos, cam_target, up);
    let proj = Mat4::perspective_rh(fov_rad, aspect, 0.1, 200.0);
    let vp = proj * view;

    let lights: Vec<Light3DProps> = if spec.lights.is_empty() {
        vec![
            Light3DProps {
                kind: "ambient".to_string(),
                direction: [0.0, 1.0, 0.0],
                color: [1.0, 1.0, 1.0],
                intensity: 0.32,
            },
            Light3DProps {
                kind: "directional".to_string(),
                direction: [0.6, 0.85, 0.55],
                color: [1.0, 0.98, 0.95],
                intensity: 0.85,
            },
        ]
    } else {
        spec.lights.clone()
    };

    for mesh in &spec.meshes {
        let base_rgba = parse_css_color(&mesh.color).unwrap_or([0.22, 0.74, 0.97, 1.0]);
        let col = [
            base_rgba[0] as f32,
            base_rgba[1] as f32,
            base_rgba[2] as f32,
            base_rgba[3] as f32,
        ];
        let tris = build_mesh_triangles(mesh, col, assets)?;
        let model = Mat4::from_translation(Vec3::new(
            mesh.position[0] as f32,
            mesh.position[1] as f32,
            mesh.position[2] as f32,
        )) * Mat4::from_rotation_z((mesh.rotation[2] as f32).to_radians())
            * Mat4::from_rotation_y((mesh.rotation[1] as f32).to_radians())
            * Mat4::from_rotation_x((mesh.rotation[0] as f32).to_radians())
            * Mat4::from_scale(Vec3::new(
                mesh.scale[0] as f32,
                mesh.scale[1] as f32,
                mesh.scale[2] as f32,
            ));

        for tri in tris {
            let world = [
                (model * Vec4::from((tri.v[0], 1.0))).truncate(),
                (model * Vec4::from((tri.v[1], 1.0))).truncate(),
                (model * Vec4::from((tri.v[2], 1.0))).truncate(),
            ];
            let normal = (world[1] - world[0])
                .cross(world[2] - world[0])
                .normalize_or_zero();
            let centroid = (world[0] + world[1] + world[2]) / 3.0;
            let view_dir = (cam_pos - centroid).normalize_or_zero();
            let shaded = shade_surface(tri.color, normal, view_dir, &lights);

            let clip = [
                vp * Vec4::from((world[0], 1.0)),
                vp * Vec4::from((world[1], 1.0)),
                vp * Vec4::from((world[2], 1.0)),
            ];
            if clip.iter().any(|c| c.w <= 0.05) {
                continue;
            }
            let screen: [(f32, f32, f32); 3] = [
                ndc_to_screen(clip[0], width as f32, height as f32),
                ndc_to_screen(clip[1], width as f32, height as f32),
                ndc_to_screen(clip[2], width as f32, height as f32),
            ];
            rasterize_triangle(&mut rgba, &mut zbuf, w, h, screen, shaded);
        }
    }

    Ok(RgbaBuffer {
        width,
        height,
        rgba,
    })
}

fn ndc_to_screen(c: Vec4, wf: f32, hf: f32) -> (f32, f32, f32) {
    let inv_w = 1.0 / c.w;
    let ndc_x = c.x * inv_w;
    let ndc_y = c.y * inv_w;
    let ndc_z = c.z * inv_w;
    ((ndc_x * 0.5 + 0.5) * wf, (0.5 - ndc_y * 0.5) * hf, ndc_z)
}

fn shade_surface(base: [f32; 4], normal: Vec3, view_dir: Vec3, lights: &[Light3DProps]) -> [u8; 4] {
    let mut r = 0.0f32;
    let mut g = 0.0f32;
    let mut b = 0.0f32;
    let n = if normal.dot(view_dir) < 0.0 {
        -normal
    } else {
        normal
    };

    for light in lights {
        let inten = light.intensity.max(0.0) as f32;
        let lc = [
            light.color[0] as f32 * inten,
            light.color[1] as f32 * inten,
            light.color[2] as f32 * inten,
        ];
        if light.kind.eq_ignore_ascii_case("ambient") {
            r += base[0] * lc[0];
            g += base[1] * lc[1];
            b += base[2] * lc[2];
        } else {
            let ldir = Vec3::new(
                light.direction[0] as f32,
                light.direction[1] as f32,
                light.direction[2] as f32,
            )
            .normalize_or_zero();
            let diff = n.dot(ldir).max(0.0);
            let half = (ldir + view_dir).normalize_or_zero();
            let spec = n.dot(half).max(0.0).powf(24.0) * 0.25;
            r += base[0] * lc[0] * diff + lc[0] * spec;
            g += base[1] * lc[1] * diff + lc[1] * spec;
            b += base[2] * lc[2] * diff + lc[2] * spec;
        }
    }

    [
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (base[3].clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

fn edge_fn(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (c.0 - a.0) * (b.1 - a.1) - (c.1 - a.1) * (b.0 - a.0)
}

fn rasterize_triangle(
    rgba: &mut [u8],
    zbuf: &mut [f32],
    w: usize,
    h: usize,
    s: [(f32, f32, f32); 3],
    color: [u8; 4],
) {
    let min_x = s[0].0.min(s[1].0).min(s[2].0).floor().max(0.0) as usize;
    let max_x = s[0]
        .0
        .max(s[1].0)
        .max(s[2].0)
        .ceil()
        .min((w.saturating_sub(1)) as f32) as usize;
    let min_y = s[0].1.min(s[1].1).min(s[2].1).floor().max(0.0) as usize;
    let max_y = s[0]
        .1
        .max(s[1].1)
        .max(s[2].1)
        .ceil()
        .min((h.saturating_sub(1)) as f32) as usize;

    let area = edge_fn((s[0].0, s[0].1), (s[1].0, s[1].1), (s[2].0, s[2].1));
    if area.abs() < 1e-4 {
        return;
    }
    let inv_area = 1.0 / area;

    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let w0 = edge_fn((s[1].0, s[1].1), (s[2].0, s[2].1), (px, py)) * inv_area;
            let w1 = edge_fn((s[2].0, s[2].1), (s[0].0, s[0].1), (px, py)) * inv_area;
            let w2 = edge_fn((s[0].0, s[0].1), (s[1].0, s[1].1), (px, py)) * inv_area;
            if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                let z = w0 * s[0].2 + w1 * s[1].2 + w2 * s[2].2;
                let idx = y * w + x;
                if z < zbuf[idx] {
                    zbuf[idx] = z;
                    let pi = idx * 4;
                    rgba[pi..pi + 4].copy_from_slice(&color);
                }
            }
        }
    }
}

fn build_mesh_triangles(
    mesh: &Mesh3DProps,
    color: [f32; 4],
    assets: &mut AssetPrefetchCache,
) -> Result<Vec<Triangle3D>, CompError> {
    match mesh.kind.to_ascii_lowercase().as_str() {
        "gltf" => {
            let json = if let Some(ref v) = mesh.gltf_json {
                v.clone()
            } else if let Some(ref src) = mesh.gltf_src {
                let raw = assets.resolve_or_load(src)?;
                serde_json::from_slice(&raw)
                    .map_err(|e| CompError::Render(format!("Invalid glTF JSON '{src}': {e}")))?
            } else {
                return Err(CompError::Render(
                    "glTF mesh requires either gltfJson or gltfSrc.".into(),
                ));
            };
            parse_gltf_meshes(&json, color)
        }
        "sphere" => Ok(build_uv_sphere(0.85, 10, 16, color)),
        "plane" => Ok(vec![
            Triangle3D {
                v: [
                    Vec3::new(-1.0, 0.0, -1.0),
                    Vec3::new(1.0, 0.0, -1.0),
                    Vec3::new(1.0, 0.0, 1.0),
                ],
                color,
            },
            Triangle3D {
                v: [
                    Vec3::new(-1.0, 0.0, -1.0),
                    Vec3::new(1.0, 0.0, 1.0),
                    Vec3::new(-1.0, 0.0, 1.0),
                ],
                color,
            },
        ]),
        "pyramid" => Ok(build_pyramid(color)),
        _ => Ok(build_unit_cube(color)),
    }
}

fn build_unit_cube(color: [f32; 4]) -> Vec<Triangle3D> {
    let p = [
        Vec3::new(-0.7, -0.7, -0.7),
        Vec3::new(0.7, -0.7, -0.7),
        Vec3::new(0.7, 0.7, -0.7),
        Vec3::new(-0.7, 0.7, -0.7),
        Vec3::new(-0.7, -0.7, 0.7),
        Vec3::new(0.7, -0.7, 0.7),
        Vec3::new(0.7, 0.7, 0.7),
        Vec3::new(-0.7, 0.7, 0.7),
    ];
    let faces = [
        [4, 5, 6, 7],
        [1, 0, 3, 2],
        [5, 1, 2, 6],
        [0, 4, 7, 3],
        [7, 6, 2, 3],
        [0, 1, 5, 4],
    ];
    let mut out = Vec::with_capacity(12);
    for [a, b, c, d] in faces {
        out.push(Triangle3D {
            v: [p[a], p[b], p[c]],
            color,
        });
        out.push(Triangle3D {
            v: [p[a], p[c], p[d]],
            color,
        });
    }
    out
}

fn build_pyramid(color: [f32; 4]) -> Vec<Triangle3D> {
    let apex = Vec3::new(0.0, 0.9, 0.0);
    let b0 = Vec3::new(-0.8, -0.6, -0.8);
    let b1 = Vec3::new(0.8, -0.6, -0.8);
    let b2 = Vec3::new(0.8, -0.6, 0.8);
    let b3 = Vec3::new(-0.8, -0.6, 0.8);
    vec![
        Triangle3D {
            v: [b0, b1, apex],
            color,
        },
        Triangle3D {
            v: [b1, b2, apex],
            color,
        },
        Triangle3D {
            v: [b2, b3, apex],
            color,
        },
        Triangle3D {
            v: [b3, b0, apex],
            color,
        },
        Triangle3D {
            v: [b0, b2, b1],
            color,
        },
        Triangle3D {
            v: [b0, b3, b2],
            color,
        },
    ]
}

fn build_uv_sphere(radius: f32, stacks: usize, slices: usize, color: [f32; 4]) -> Vec<Triangle3D> {
    let mut tris = Vec::new();
    for i in 0..stacks {
        let phi0 = PI * (i as f32 / stacks as f32);
        let phi1 = PI * ((i + 1) as f32 / stacks as f32);
        for j in 0..slices {
            let th0 = 2.0 * PI * (j as f32 / slices as f32);
            let th1 = 2.0 * PI * ((j + 1) as f32 / slices as f32);
            let pt = |phi: f32, th: f32| {
                Vec3::new(
                    radius * phi.sin() * th.cos(),
                    radius * phi.cos(),
                    radius * phi.sin() * th.sin(),
                )
            };
            let p00 = pt(phi0, th0);
            let p10 = pt(phi1, th0);
            let p11 = pt(phi1, th1);
            let p01 = pt(phi0, th1);
            tris.push(Triangle3D {
                v: [p00, p10, p11],
                color,
            });
            tris.push(Triangle3D {
                v: [p00, p11, p01],
                color,
            });
        }
    }
    tris
}

/// Clean-room glTF 2.0 JSON mesh parser supporting embedded base64 `data:` buffers,
/// `POSITION` (`VEC3` `FLOAT`), and optional `indices` (`UNSIGNED_SHORT` / `UNSIGNED_INT`).
pub fn parse_gltf_meshes(
    doc: &serde_json::Value,
    default_color: [f32; 4],
) -> Result<Vec<Triangle3D>, CompError> {
    let buffers_json = doc
        .get("buffers")
        .and_then(|v| v.as_array())
        .ok_or_else(|| CompError::Render("glTF JSON missing 'buffers' array.".into()))?;
    let mut decoded_buffers: Vec<Vec<u8>> = Vec::with_capacity(buffers_json.len());
    for buf in buffers_json {
        let uri = buf
            .get("uri")
            .and_then(|v| v.as_str())
            .ok_or_else(|| CompError::Render("glTF buffer missing 'uri'.".into()))?;
        let (_, b64) = uri.split_once("base64,").ok_or_else(|| {
            CompError::Render("Only base64 data-URI glTF buffers are supported.".into())
        })?;
        let raw = BASE64_STANDARD
            .decode(b64.trim())
            .map_err(|e| CompError::Render(format!("Invalid glTF base64 buffer: {e}")))?;
        decoded_buffers.push(raw);
    }

    let buffer_views = doc
        .get("bufferViews")
        .and_then(|v| v.as_array())
        .ok_or_else(|| CompError::Render("glTF JSON missing 'bufferViews'.".into()))?;
    let accessors = doc
        .get("accessors")
        .and_then(|v| v.as_array())
        .ok_or_else(|| CompError::Render("glTF JSON missing 'accessors'.".into()))?;
    let meshes = doc
        .get("meshes")
        .and_then(|v| v.as_array())
        .ok_or_else(|| CompError::Render("glTF JSON missing 'meshes'.".into()))?;

    let mut tris = Vec::new();
    for mesh in meshes {
        let Some(primitives) = mesh.get("primitives").and_then(|v| v.as_array()) else {
            continue;
        };
        for prim in primitives {
            let pos_acc_idx = prim
                .get("attributes")
                .and_then(|a| a.get("POSITION"))
                .and_then(|v| v.as_u64())
                .ok_or_else(|| {
                    CompError::Render("glTF primitive missing POSITION accessor.".into())
                })? as usize;
            let positions =
                read_gltf_vec3_accessor(accessors, buffer_views, &decoded_buffers, pos_acc_idx)?;
            if let Some(idx_acc) = prim.get("indices").and_then(|v| v.as_u64()) {
                let indices = read_gltf_index_accessor(
                    accessors,
                    buffer_views,
                    &decoded_buffers,
                    idx_acc as usize,
                )?;
                for tri_idx in indices.as_chunks::<3>().0 {
                    if let (Some(&a), Some(&b), Some(&c)) = (
                        positions.get(tri_idx[0]),
                        positions.get(tri_idx[1]),
                        positions.get(tri_idx[2]),
                    ) {
                        tris.push(Triangle3D {
                            v: [a, b, c],
                            color: default_color,
                        });
                    }
                }
            } else {
                for chunk in positions.as_chunks::<3>().0 {
                    tris.push(Triangle3D {
                        v: *chunk,
                        color: default_color,
                    });
                }
            }
        }
    }
    Ok(tris)
}

fn read_gltf_vec3_accessor(
    accessors: &[serde_json::Value],
    buffer_views: &[serde_json::Value],
    buffers: &[Vec<u8>],
    acc_idx: usize,
) -> Result<Vec<Vec3>, CompError> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| CompError::Render(format!("Invalid glTF accessor index {acc_idx}.")))?;
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| CompError::Render("glTF accessor missing bufferView.".into()))?
        as usize;
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let bv = buffer_views
        .get(bv_idx)
        .ok_or_else(|| CompError::Render(format!("Invalid glTF bufferView {bv_idx}.")))?;
    let buf_idx = bv.get("buffer").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let stride = bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(12) as usize;
    let buf = buffers
        .get(buf_idx)
        .ok_or_else(|| CompError::Render(format!("Invalid glTF buffer {buf_idx}.")))?;

    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = bv_off + acc_off + i * stride;
        if base + 12 > buf.len() {
            return Err(CompError::Render(
                "glTF POSITION buffer out of bounds.".into(),
            ));
        }
        let x = f32::from_le_bytes([buf[base], buf[base + 1], buf[base + 2], buf[base + 3]]);
        let y = f32::from_le_bytes([buf[base + 4], buf[base + 5], buf[base + 6], buf[base + 7]]);
        let z = f32::from_le_bytes([buf[base + 8], buf[base + 9], buf[base + 10], buf[base + 11]]);
        out.push(Vec3::new(x, y, z));
    }
    Ok(out)
}

fn read_gltf_index_accessor(
    accessors: &[serde_json::Value],
    buffer_views: &[serde_json::Value],
    buffers: &[Vec<u8>],
    acc_idx: usize,
) -> Result<Vec<usize>, CompError> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| CompError::Render(format!("Invalid glTF index accessor {acc_idx}.")))?;
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| CompError::Render("glTF index accessor missing bufferView.".into()))?
        as usize;
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let comp_type = acc
        .get("componentType")
        .and_then(|v| v.as_u64())
        .unwrap_or(5123);
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let bv = buffer_views
        .get(bv_idx)
        .ok_or_else(|| CompError::Render(format!("Invalid glTF bufferView {bv_idx}.")))?;
    let buf_idx = bv.get("buffer").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let buf = buffers
        .get(buf_idx)
        .ok_or_else(|| CompError::Render(format!("Invalid glTF buffer {buf_idx}.")))?;

    let mut out = Vec::with_capacity(count);
    match comp_type {
        5123 => {
            for i in 0..count {
                let base = bv_off + acc_off + i * 2;
                if base + 2 > buf.len() {
                    return Err(CompError::Render("glTF u16 index out of bounds.".into()));
                }
                out.push(usize::from(u16::from_le_bytes([buf[base], buf[base + 1]])));
            }
        }
        5125 => {
            for i in 0..count {
                let base = bv_off + acc_off + i * 4;
                if base + 4 > buf.len() {
                    return Err(CompError::Render("glTF u32 index out of bounds.".into()));
                }
                out.push(u32::from_le_bytes([
                    buf[base],
                    buf[base + 1],
                    buf[base + 2],
                    buf[base + 3],
                ]) as usize);
            }
        }
        other => {
            return Err(CompError::Render(format!(
                "Unsupported glTF index componentType {other}."
            )));
        }
    }
    Ok(out)
}
