#![forbid(unsafe_code)]

pub mod math;
pub mod pool;
pub use cut_comp;

#[cfg(feature = "gpu")]
pub mod gpu;

#[cfg(any(feature = "gpu", test, feature = "oracle"))]
use cut_core::{
    evaluate_clip_effects_at, evaluate_clip_time_remap, evaluate_clip_transform_at, BlendMode,
    Clip, ClipKind, ColorGradeSpec, EffectInstance, TrackKind, Transform3D, TransitionAlignment,
    TransitionKind,
};
use cut_core::{Timeline, Transition};
#[cfg(any(feature = "gpu", test, feature = "oracle"))]
use cut_fx::{evaluate_clip_masks, transition_shader_id, EffectRegistry, TransitionRegistry};
#[cfg(any(feature = "gpu", test, feature = "oracle"))]
use cut_gfx::{render_shape_clip, render_svg_clip, render_text_clip, FontManager};
#[cfg(any(feature = "gpu", test, feature = "oracle"))]
use glam::{Mat3, Vec2};
#[cfg(any(test, feature = "oracle"))]
use math::{apply_homography, composite_linear, linear_to_srgb_u8, srgb_u8_to_linear};
#[cfg(any(feature = "gpu", test, feature = "oracle"))]
use math::{compute_inverse_homography, compute_motion_blur_shutter};
use pool::PoolStats;
#[cfg(any(feature = "gpu", test, feature = "oracle"))]
use pool::{BoundedTexturePool, TextureKey};
use thiserror::Error;

/// Rendered RGBA8 sRGB framebuffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameBuffer {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Graceful preview quality downscale levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderQuality {
    #[default]
    Full,
    Half,
    Quarter,
}

impl RenderQuality {
    pub fn divisor(self) -> u32 {
        match self {
            Self::Full => 1,
            Self::Half => 2,
            Self::Quarter => 4,
        }
    }

    pub fn scaled_dimensions(self, width: u32, height: u32) -> (u32, u32) {
        let d = self.divisor();
        ((width / d).max(2), (height / d).max(2))
    }
}

/// Requested rendering backend policy.
///
/// The CPU FP16 reference path is strictly a test oracle (`cfg(test)` or `feature = "oracle"`)
/// and is never compiled as a product runtime fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderBackendPreference {
    /// Require the real `wgpu` linear-light FP16 GPU pipeline.
    #[default]
    Gpu,
    /// Test-oracle CPU linear-light FP16 evaluator (available only under `cfg(test)` or `feature = "oracle"`).
    #[cfg(any(test, feature = "oracle"))]
    CpuOracle,
}

/// Actual backend that executed a render call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveBackend {
    Gpu {
        adapter_name: String,
        backend: String,
        device_type: String,
    },
    #[cfg(any(test, feature = "oracle"))]
    CpuOracleFp16,
}

#[derive(Debug, Clone)]
pub struct RenderConfig {
    pub quality: RenderQuality,
    pub backend: RenderBackendPreference,
    pub texture_pool_max_bytes: usize,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            quality: RenderQuality::Full,
            backend: default_backend_preference(),
            texture_pool_max_bytes: 64 * 1024 * 1024,
        }
    }
}

#[cfg(feature = "gpu")]
fn default_backend_preference() -> RenderBackendPreference {
    RenderBackendPreference::Gpu
}

#[cfg(all(not(feature = "gpu"), any(test, feature = "oracle")))]
fn default_backend_preference() -> RenderBackendPreference {
    RenderBackendPreference::CpuOracle
}

#[cfg(all(not(feature = "gpu"), not(any(test, feature = "oracle"))))]
fn default_backend_preference() -> RenderBackendPreference {
    RenderBackendPreference::Gpu
}

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("No compatible wgpu adapter available.")]
    NoGpuAdapter,
    #[error("Failed to initialize wgpu device: {0}")]
    GpuInitFailed(String),
    #[error("Failed to read back GPU framebuffer: {0}")]
    ReadbackFailed(String),
    #[error("Timeline resolution failed: {0}")]
    TimelineResolve(String),
    #[error("PNG codec error: {0}")]
    PngCodec(String),
    #[error("Graphics rasterization failed: {0}")]
    Graphics(String),
}

/// Output of rendering a single timeline frame.
#[derive(Debug, Clone)]
pub struct RenderOutput {
    pub frame: FrameBuffer,
    pub backend_used: ActiveBackend,
    pub pool_stats: PoolStats,
}

/// Supplies decoded RGBA8 source frames for an `(asset_id, source_frame)` pair.
pub trait FrameSource {
    fn sample_frame(
        &mut self,
        asset_id: &str,
        source_frame: u64,
        width: u32,
        height: u32,
    ) -> FrameBuffer;
}

/// Deterministic procedural frame source producing distinct color/gradient/motion patterns
/// per `(asset_id, source_frame, width, height)` for headless preview and golden-frame tests.
#[derive(Debug, Default, Clone)]
pub struct ProceduralFrameSource;

impl FrameSource for ProceduralFrameSource {
    fn sample_frame(
        &mut self,
        asset_id: &str,
        source_frame: u64,
        width: u32,
        height: u32,
    ) -> FrameBuffer {
        let mut seed: u64 = 0xcbf2_9ce4_8422_2325;
        for b in asset_id.as_bytes() {
            seed ^= u64::from(*b);
            seed = seed.wrapping_mul(0x0000_0100_0000_01b3);
        }
        let base_r = 64 + ((seed & 0xff) as u8 / 2);
        let base_g = 64 + (((seed >> 8) & 0xff) as u8 / 2);
        let base_b = 64 + (((seed >> 16) & 0xff) as u8 / 2);

        let mut rgba = vec![0u8; (width * height * 4) as usize];
        let wf = width.max(1) as f32;
        let hf = height.max(1) as f32;

        let band_x = ((source_frame * 13) % u64::from(width.max(1))) as u32;
        let band_w = (width / 10).max(2);

        for y in 0..height {
            let vf = y as f32 / hf;
            for x in 0..width {
                let uf = x as f32 / wf;
                let idx = ((y * width + x) * 4) as usize;

                let in_band = x >= band_x && x < band_x.saturating_add(band_w);
                let checker = ((x / 8) ^ (y / 8)) & 1 == 0;

                let r = if in_band {
                    240
                } else {
                    (f32::from(base_r) * (0.45 + 0.55 * uf)).clamp(0.0, 255.0) as u8
                };
                let g = if in_band {
                    210
                } else {
                    (f32::from(base_g) * (0.45 + 0.55 * vf)).clamp(0.0, 255.0) as u8
                };
                let b = if checker {
                    base_b.saturating_add(36)
                } else {
                    base_b.saturating_sub(24)
                };

                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = 255;
            }
        }

        FrameBuffer {
            width,
            height,
            rgba,
        }
    }
}

/// Solid-color frame source useful for exact algebraic blend-mode golden tests.
#[derive(Debug, Clone)]
pub struct SolidColorFrameSource {
    pub colors: Vec<(String, [u8; 4])>,
    pub fallback: [u8; 4],
}

impl SolidColorFrameSource {
    pub fn new(colors: Vec<(String, [u8; 4])>) -> Self {
        Self {
            colors,
            fallback: [128, 128, 128, 255],
        }
    }
}

impl FrameSource for SolidColorFrameSource {
    fn sample_frame(
        &mut self,
        asset_id: &str,
        _source_frame: u64,
        width: u32,
        height: u32,
    ) -> FrameBuffer {
        let color = self
            .colors
            .iter()
            .find(|(id, _)| id == asset_id)
            .map(|(_, c)| *c)
            .unwrap_or(self.fallback);
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for px in rgba.as_chunks_mut::<4>().0 {
            *px = color;
        }
        FrameBuffer {
            width,
            height,
            rgba,
        }
    }
}

#[cfg(any(feature = "gpu", test, feature = "oracle"))]
pub(crate) struct ResolvedSourceFrame {
    #[cfg(feature = "gpu")]
    pub asset_id: String,
    #[cfg(feature = "gpu")]
    pub source_frame: u64,
    pub buffer: FrameBuffer,
}

#[cfg(any(feature = "gpu", test, feature = "oracle"))]
pub(crate) struct TransitionPassSpec {
    pub source_b: ResolvedSourceFrame,
    pub transition: Transition,
    pub progress: f32,
}

#[cfg(any(feature = "gpu", test, feature = "oracle"))]
pub(crate) struct RenderLayer {
    pub source_a: ResolvedSourceFrame,
    pub source_b: Option<ResolvedSourceFrame>,
    pub frame_blend_weight: f32,
    pub inv_homography: Mat3,
    pub effective_opacity: f32,
    pub blend_mode: BlendMode,
    pub motion_blur_samples: u32,
    pub shutter_delta: Vec2,
    pub frame_index: u64,
    pub effects: Vec<EffectInstance>,
    pub color_grade: Option<ColorGradeSpec>,
    pub is_adjustment: bool,
    pub effect_mask: Option<Vec<f32>>,
    pub alpha_mask: Option<Vec<f32>>,
    pub transition_overlay: Option<TransitionPassSpec>,
}

/// Main linear-light FP16 compositor running on `wgpu` + WGSL.
///
/// The CPU FP16 oracle is available only under `cfg(test)` or `feature = "oracle"`.
pub struct Compositor {
    config: RenderConfig,
    #[cfg(feature = "gpu")]
    gpu: Option<gpu::GpuCompositor>,
    #[cfg(any(feature = "gpu", test, feature = "oracle"))]
    effect_registry: EffectRegistry,
    #[cfg(any(feature = "gpu", test, feature = "oracle"))]
    transition_registry: TransitionRegistry,
    #[cfg(any(feature = "gpu", test, feature = "oracle"))]
    font_manager: FontManager,
    #[cfg(any(feature = "gpu", test, feature = "oracle"))]
    surface_pool: BoundedTexturePool<FrameBuffer>,
}

impl Compositor {
    pub fn new(config: RenderConfig) -> Result<Self, RenderError> {
        #[cfg(feature = "gpu")]
        let gpu = match config.backend {
            RenderBackendPreference::Gpu => {
                Some(gpu::GpuCompositor::new(config.texture_pool_max_bytes)?)
            }
            #[cfg(any(test, feature = "oracle"))]
            RenderBackendPreference::CpuOracle => None,
        };

        #[cfg(not(any(feature = "gpu", test, feature = "oracle")))]
        {
            let _ = config;
            Err(RenderError::NoGpuAdapter)
        }

        #[cfg(any(feature = "gpu", test, feature = "oracle"))]
        {
            #[cfg(all(not(feature = "gpu"), any(test, feature = "oracle")))]
            if config.backend == RenderBackendPreference::Gpu {
                return Err(RenderError::NoGpuAdapter);
            }
            let pool_cap = config.texture_pool_max_bytes;
            Ok(Self {
                config,
                #[cfg(feature = "gpu")]
                gpu,
                effect_registry: EffectRegistry::with_builtins(),
                transition_registry: TransitionRegistry::with_builtins(),
                font_manager: FontManager::new(false, None),
                surface_pool: BoundedTexturePool::new(pool_cap),
            })
        }
    }

    pub fn config(&self) -> &RenderConfig {
        &self.config
    }

    pub fn set_quality(&mut self, quality: RenderQuality) {
        self.config.quality = quality;
    }

    #[cfg(any(feature = "gpu", test, feature = "oracle"))]
    pub fn effect_registry(&self) -> &EffectRegistry {
        &self.effect_registry
    }

    #[cfg(any(feature = "gpu", test, feature = "oracle"))]
    pub fn set_effect_registry(&mut self, registry: EffectRegistry) {
        self.effect_registry = registry;
    }

    #[cfg(any(feature = "gpu", test, feature = "oracle"))]
    pub fn transition_registry(&self) -> &TransitionRegistry {
        &self.transition_registry
    }

    #[cfg(any(feature = "gpu", test, feature = "oracle"))]
    pub fn set_transition_registry(&mut self, registry: TransitionRegistry) {
        self.transition_registry = registry;
    }

    #[cfg(any(feature = "gpu", test, feature = "oracle"))]
    pub fn font_manager_mut(&mut self) -> &mut FontManager {
        &mut self.font_manager
    }

    /// Renders a direct A->B transition pair at `progress` in `[0.0, 1.0]` through the active
    /// GPU WGSL transition shader (or CPU FP16 test oracle).
    pub fn render_transition_pair(
        &mut self,
        a: &FrameBuffer,
        b: &FrameBuffer,
        transition: &Transition,
        progress: f32,
        frame_index: u64,
    ) -> Result<RenderOutput, RenderError> {
        if a.width != b.width || a.height != b.height {
            return Err(RenderError::TimelineResolve(format!(
                "Transition source dimensions mismatch: {}x{} vs {}x{}",
                a.width, a.height, b.width, b.height
            )));
        }

        #[cfg(not(any(feature = "gpu", test, feature = "oracle")))]
        {
            let _ = (a, b, transition, progress, frame_index);
            Err(RenderError::NoGpuAdapter)
        }

        #[cfg(any(feature = "gpu", test, feature = "oracle"))]
        {
            let src_a = ResolvedSourceFrame {
                #[cfg(feature = "gpu")]
                asset_id: format!("__tr_a_{:016x}", frame_hash(a)),
                #[cfg(feature = "gpu")]
                source_frame: frame_index,
                buffer: a.clone(),
            };
            let src_b = ResolvedSourceFrame {
                #[cfg(feature = "gpu")]
                asset_id: format!("__tr_b_{:016x}", frame_hash(b)),
                #[cfg(feature = "gpu")]
                source_frame: frame_index,
                buffer: b.clone(),
            };

            #[cfg(feature = "gpu")]
            if let Some(ref mut gpu) = self.gpu {
                let fb = gpu.render_transition_pair(
                    &src_a,
                    &src_b,
                    transition,
                    progress,
                    frame_index,
                    &self.transition_registry,
                )?;
                let info = gpu.adapter_info();
                return Ok(RenderOutput {
                    frame: fb,
                    backend_used: ActiveBackend::Gpu {
                        adapter_name: info.name.clone(),
                        backend: info.backend.clone(),
                        device_type: info.device_type.clone(),
                    },
                    pool_stats: gpu.pool_stats(),
                });
            }

            #[cfg(any(test, feature = "oracle"))]
            {
                let _ = frame_index;
                let lin_a = framebuffer_to_linear(&src_a.buffer);
                let lin_b = framebuffer_to_linear(&src_b.buffer);
                let out_lin = cut_fx::evaluate_transition_linear_cpu(
                    &lin_a, &lin_b, a.width, a.height, transition, progress,
                );
                let fb = linear_to_framebuffer(&out_lin, a.width, a.height);
                Ok(RenderOutput {
                    frame: fb,
                    backend_used: ActiveBackend::CpuOracleFp16,
                    pool_stats: self.surface_pool.stats(),
                })
            }

            #[cfg(not(any(test, feature = "oracle")))]
            {
                let _ = (src_a, src_b);
                Err(RenderError::NoGpuAdapter)
            }
        }
    }

    /// Renders `timeline` at `frame` using `source` into a linear-light FP16 graph
    /// and outputs an sRGB RGBA8 `FrameBuffer`.
    pub fn render_frame(
        &mut self,
        timeline: &Timeline,
        frame: u64,
        source: &mut dyn FrameSource,
    ) -> Result<RenderOutput, RenderError> {
        let (width, height) = self
            .config
            .quality
            .scaled_dimensions(timeline.width.max(2), timeline.height.max(2));

        #[cfg(not(any(feature = "gpu", test, feature = "oracle")))]
        {
            let _ = (timeline, frame, source, width, height);
            Err(RenderError::NoGpuAdapter)
        }

        #[cfg(any(feature = "gpu", test, feature = "oracle"))]
        {
            let layers = self.resolve_layers(timeline, frame, width, height, source)?;

            #[cfg(feature = "gpu")]
            if let Some(ref mut gpu) = self.gpu {
                let mut fb = gpu.render_layers(
                    width,
                    height,
                    &layers,
                    &self.effect_registry,
                    &self.transition_registry,
                )?;
                apply_sequence_output_transform(
                    &mut fb,
                    timeline.output_color_space,
                    timeline.output_tone_mapping,
                );
                let info = gpu.adapter_info();
                return Ok(RenderOutput {
                    frame: fb,
                    backend_used: ActiveBackend::Gpu {
                        adapter_name: info.name.clone(),
                        backend: info.backend.clone(),
                        device_type: info.device_type.clone(),
                    },
                    pool_stats: gpu.pool_stats(),
                });
            }

            #[cfg(any(test, feature = "oracle"))]
            {
                let mut fb =
                    render_layers_cpu_oracle(width, height, &layers, &self.effect_registry);
                apply_sequence_output_transform(
                    &mut fb,
                    timeline.output_color_space,
                    timeline.output_tone_mapping,
                );
                Ok(RenderOutput {
                    frame: fb,
                    backend_used: ActiveBackend::CpuOracleFp16,
                    pool_stats: self.surface_pool.stats(),
                })
            }

            #[cfg(not(any(test, feature = "oracle")))]
            {
                let _ = layers;
                Err(RenderError::NoGpuAdapter)
            }
        }
    }

    #[cfg(any(feature = "gpu", test, feature = "oracle"))]
    fn fetch_source_frame(
        &mut self,
        source: &mut dyn FrameSource,
        asset_id: &str,
        source_frame: u64,
        width: u32,
        height: u32,
    ) -> ResolvedSourceFrame {
        let key = TextureKey {
            asset_id: asset_id.to_string(),
            source_frame,
            width,
            height,
        };
        if let Some(cached) = self.surface_pool.get(&key) {
            return ResolvedSourceFrame {
                #[cfg(feature = "gpu")]
                asset_id: asset_id.to_string(),
                #[cfg(feature = "gpu")]
                source_frame,
                buffer: cached.clone(),
            };
        }
        let buffer = source.sample_frame(asset_id, source_frame, width, height);
        let byte_len = buffer.rgba.len();
        self.surface_pool.insert(key, byte_len, buffer.clone());
        ResolvedSourceFrame {
            #[cfg(feature = "gpu")]
            asset_id: asset_id.to_string(),
            #[cfg(feature = "gpu")]
            source_frame,
            buffer,
        }
    }

    #[cfg(any(feature = "gpu", test, feature = "oracle"))]
    fn resolve_layers(
        &mut self,
        timeline: &Timeline,
        frame: u64,
        width: u32,
        height: u32,
        source: &mut dyn FrameSource,
    ) -> Result<Vec<RenderLayer>, RenderError> {
        let flattened = timeline
            .resolve_flattened_clips()
            .map_err(|e| RenderError::TimelineResolve(e.message))?;

        let any_solo = timeline
            .tracks
            .iter()
            .any(|t| t.kind != TrackKind::Audio && t.solo);

        let visible_track_order: Vec<&str> = timeline
            .tracks
            .iter()
            .filter(|t| t.kind != TrackKind::Audio && !t.muted && (!any_solo || t.solo))
            .map(|t| t.id.as_str())
            .collect();

        let mut layers = Vec::new();

        for track_id in &visible_track_order {
            let mut all_track_clips: Vec<&Clip> = timeline
                .clips
                .iter()
                .filter(|c| c.track_id == *track_id)
                .collect();
            all_track_clips.sort_by_key(|c| c.start_frame);

            // Detect any active adjacent-clip WGSL transition window covering `frame`.
            let mut suppressed_clip_ids: Vec<String> = Vec::new();
            for pair in all_track_clips.windows(2) {
                let clip_a = pair[0];
                let clip_b = pair[1];
                if clip_a.end_frame() != clip_b.start_frame {
                    continue;
                }
                let active_tr = if clip_b.transition_in.duration_frames > 0
                    && transition_shader_id(&clip_b.transition_in).is_some()
                {
                    Some(&clip_b.transition_in)
                } else if clip_a.transition_out.duration_frames > 0
                    && transition_shader_id(&clip_a.transition_out).is_some()
                {
                    Some(&clip_a.transition_out)
                } else {
                    None
                };

                if let Some(tr) = active_tr {
                    let cut = clip_b.start_frame;
                    let dur = tr.duration_frames;
                    let (win_start, win_end) = match tr.alignment {
                        TransitionAlignment::Start => (cut, cut.saturating_add(dur)),
                        TransitionAlignment::Center => {
                            let half = dur / 2;
                            (cut.saturating_sub(half), cut.saturating_add(dur - half))
                        }
                        TransitionAlignment::End => (cut.saturating_sub(dur), cut),
                    };
                    if frame >= win_start && frame < win_end {
                        let progress = ((frame - win_start) as f32 + 0.5) / dur as f32;
                        let src_f_a = clip_a
                            .source_in_frame
                            .saturating_add(frame.saturating_sub(clip_a.start_frame));
                        let src_f_b = if frame >= clip_b.start_frame {
                            clip_b
                                .source_in_frame
                                .saturating_add(frame - clip_b.start_frame)
                        } else {
                            clip_b
                                .source_in_frame
                                .saturating_sub(clip_b.start_frame - frame)
                        };
                        let source_a = self.fetch_source_frame(
                            source,
                            &clip_a.asset_id,
                            src_f_a,
                            width,
                            height,
                        );
                        let source_b = self.fetch_source_frame(
                            source,
                            &clip_b.asset_id,
                            src_f_b,
                            width,
                            height,
                        );
                        let eval_transform = Transform3D::default();
                        layers.push(build_render_layer(LayerBuildInput {
                            source_a,
                            source_b: None,
                            frame_blend_weight: 0.0,
                            clip: clip_b,
                            eval_transform: &eval_transform,
                            effects: Vec::new(),
                            frame_index: frame,
                            local_frame: frame.saturating_sub(win_start),
                            effective_opacity: 1.0,
                            dimensions: (width, height),
                            is_adjustment: false,
                            transition_overlay: Some(TransitionPassSpec {
                                source_b,
                                transition: tr.clone(),
                                progress: progress.clamp(0.0, 1.0),
                            }),
                        }));
                        suppressed_clip_ids.push(clip_a.id.clone());
                        suppressed_clip_ids.push(clip_b.id.clone());
                    }
                }
            }

            let track_clips: Vec<&Clip> = all_track_clips
                .into_iter()
                .filter(|c| {
                    frame >= c.start_frame
                        && frame < c.end_frame()
                        && !suppressed_clip_ids.iter().any(|id| id == &c.id)
                })
                .collect();

            for clip in track_clips {
                let local_frame_u64 = frame.saturating_sub(clip.start_frame);
                let local_frame = local_frame_u64 as f64;
                let eval_transform = evaluate_clip_transform_at(clip, local_frame);
                let effective_opacity =
                    compute_clip_opacity(clip, frame, eval_transform.opacity as f32);
                if effective_opacity <= 1e-5 {
                    continue;
                }
                let eval_effects = evaluate_clip_effects_at(clip, local_frame);

                if clip.kind == ClipKind::Adjustment {
                    let dummy = FrameBuffer {
                        width: 2,
                        height: 2,
                        rgba: vec![0u8; 16],
                    };
                    let source_a = ResolvedSourceFrame {
                        #[cfg(feature = "gpu")]
                        asset_id: "__adjustment_dummy".to_string(),
                        #[cfg(feature = "gpu")]
                        source_frame: 0,
                        buffer: dummy,
                    };
                    layers.push(build_render_layer(LayerBuildInput {
                        source_a,
                        source_b: None,
                        frame_blend_weight: 0.0,
                        clip,
                        eval_transform: &eval_transform,
                        effects: eval_effects,
                        frame_index: frame,
                        local_frame: local_frame_u64,
                        effective_opacity,
                        dimensions: (width, height),
                        is_adjustment: true,
                        transition_overlay: None,
                    }));
                    continue;
                }

                if clip.kind == ClipKind::Text {
                    if let Some(ref text_data) = clip.text {
                        let gfx = render_text_clip(
                            text_data,
                            width,
                            height,
                            local_frame_u64,
                            &mut self.font_manager,
                        )
                        .map_err(|e| RenderError::Graphics(e.to_string()))?;
                        let fb = FrameBuffer {
                            width: gfx.width,
                            height: gfx.height,
                            rgba: gfx.rgba,
                        };
                        let source_a = ResolvedSourceFrame {
                            #[cfg(feature = "gpu")]
                            asset_id: format!("__text_{}_{:016x}", clip.id, frame_hash(&fb)),
                            #[cfg(feature = "gpu")]
                            source_frame: local_frame_u64,
                            buffer: fb,
                        };
                        layers.push(build_render_layer(LayerBuildInput {
                            source_a,
                            source_b: None,
                            frame_blend_weight: 0.0,
                            clip,
                            eval_transform: &eval_transform,
                            effects: eval_effects,
                            frame_index: frame,
                            local_frame: local_frame_u64,
                            effective_opacity,
                            dimensions: (width, height),
                            is_adjustment: false,
                            transition_overlay: None,
                        }));
                        continue;
                    }
                }

                if clip.kind == ClipKind::Shape {
                    if let Some(ref shape_data) = clip.shape {
                        let gfx = render_shape_clip(shape_data, width, height)
                            .map_err(|e| RenderError::Graphics(e.to_string()))?;
                        let fb = FrameBuffer {
                            width: gfx.width,
                            height: gfx.height,
                            rgba: gfx.rgba,
                        };
                        let source_a = ResolvedSourceFrame {
                            #[cfg(feature = "gpu")]
                            asset_id: format!("__shape_{}_{:016x}", clip.id, frame_hash(&fb)),
                            #[cfg(feature = "gpu")]
                            source_frame: 0,
                            buffer: fb,
                        };
                        layers.push(build_render_layer(LayerBuildInput {
                            source_a,
                            source_b: None,
                            frame_blend_weight: 0.0,
                            clip,
                            eval_transform: &eval_transform,
                            effects: eval_effects,
                            frame_index: frame,
                            local_frame: local_frame_u64,
                            effective_opacity,
                            dimensions: (width, height),
                            is_adjustment: false,
                            transition_overlay: None,
                        }));
                        continue;
                    }
                }

                if clip.kind == ClipKind::Svg {
                    if let Some(ref svg_data) = clip.svg {
                        let gfx = render_svg_clip(svg_data, width, height)
                            .map_err(|e| RenderError::Graphics(e.to_string()))?;
                        let fb = FrameBuffer {
                            width: gfx.width,
                            height: gfx.height,
                            rgba: gfx.rgba,
                        };
                        let source_a = ResolvedSourceFrame {
                            #[cfg(feature = "gpu")]
                            asset_id: format!("__svg_{}_{:016x}", clip.id, frame_hash(&fb)),
                            #[cfg(feature = "gpu")]
                            source_frame: 0,
                            buffer: fb,
                        };
                        layers.push(build_render_layer(LayerBuildInput {
                            source_a,
                            source_b: None,
                            frame_blend_weight: 0.0,
                            clip,
                            eval_transform: &eval_transform,
                            effects: eval_effects,
                            frame_index: frame,
                            local_frame: local_frame_u64,
                            effective_opacity,
                            dimensions: (width, height),
                            is_adjustment: false,
                            transition_overlay: None,
                        }));
                        continue;
                    }
                }

                if clip.kind == ClipKind::Composition {
                    if let Some(ref comp_data) = clip.composition {
                        let comp_cfg = cut_comp::VideoConfig {
                            id: comp_data
                                .composition_id
                                .clone()
                                .unwrap_or_else(|| clip.name.clone()),
                            width,
                            height,
                            fps: f64::from(timeline.fps.max(1)),
                            duration_in_frames: clip.duration_frames,
                        };
                        let root_path = comp_data.root_dir.as_deref().map(std::path::Path::new);
                        let mut assets = cut_comp::AssetPrefetchCache::default();
                        if let Some(rp) = root_path {
                            assets = assets.with_static_root(rp);
                        }
                        let evaluated_props =
                            cut_core::evaluate_composition_props_at(clip, local_frame_u64 as f64);
                        let req = cut_comp::CompositionRenderRequest {
                            entry_path: &comp_data.entry_path,
                            virtual_files: &comp_data.source_files,
                            root_dir: root_path,
                            composition_id: comp_data.composition_id.as_deref(),
                            frame: local_frame_u64,
                            input_props: &evaluated_props,
                            config_override: Some(&comp_cfg),
                            runtime_config: cut_comp::RuntimeConfig::default(),
                        };
                        let rendered = cut_comp::render_composition_frame(
                            &req,
                            &mut self.font_manager,
                            &mut assets,
                            None,
                        )
                        .map_err(|e| RenderError::Graphics(e.to_string()))?;
                        let fb = FrameBuffer {
                            width: rendered.image.width,
                            height: rendered.image.height,
                            rgba: rendered.image.rgba,
                        };
                        let source_a = ResolvedSourceFrame {
                            #[cfg(feature = "gpu")]
                            asset_id: format!("__comp_{}_{:016x}", clip.id, frame_hash(&fb)),
                            #[cfg(feature = "gpu")]
                            source_frame: local_frame_u64,
                            buffer: fb,
                        };
                        layers.push(build_render_layer(LayerBuildInput {
                            source_a,
                            source_b: None,
                            frame_blend_weight: 0.0,
                            clip,
                            eval_transform: &eval_transform,
                            effects: eval_effects,
                            frame_index: frame,
                            local_frame: local_frame_u64,
                            effective_opacity,
                            dimensions: (width, height),
                            is_adjustment: false,
                            transition_overlay: None,
                        }));
                        continue;
                    }
                }

                let active_segments: Vec<_> = flattened
                    .iter()
                    .filter(|seg| {
                        frame >= seg.timeline_start_frame
                            && frame < seg.timeline_start_frame.saturating_add(seg.duration_frames)
                            && clip_owns_segment(timeline, clip, seg)
                    })
                    .collect();

                if active_segments.is_empty() {
                    let (src_f, next_f, frac_w) = compute_source_frame_pair_remapped(
                        clip,
                        frame,
                        clip.source_in_frame,
                        clip.reversed,
                    );
                    let source_a =
                        self.fetch_source_frame(source, &clip.asset_id, src_f, width, height);
                    let (source_b, blend_w) =
                        if clip.frame_blending && next_f != src_f && frac_w > 1e-4 {
                            (
                                Some(self.fetch_source_frame(
                                    source,
                                    &clip.asset_id,
                                    next_f,
                                    width,
                                    height,
                                )),
                                frac_w,
                            )
                        } else {
                            (None, 0.0)
                        };
                    layers.push(build_render_layer(LayerBuildInput {
                        source_a,
                        source_b,
                        frame_blend_weight: blend_w,
                        clip,
                        eval_transform: &eval_transform,
                        effects: eval_effects.clone(),
                        frame_index: frame,
                        local_frame: local_frame_u64,
                        effective_opacity,
                        dimensions: (width, height),
                        is_adjustment: false,
                        transition_overlay: None,
                    }));
                } else {
                    for seg in active_segments {
                        let local = frame.saturating_sub(seg.timeline_start_frame);
                        let (src_f, next_f, frac_w) = if clip.time_remap.is_some()
                            && clip.nested_sequence_id.is_none()
                            && clip.compound_id.is_none()
                        {
                            compute_source_frame_pair_remapped(
                                clip,
                                frame,
                                seg.source_in_frame,
                                seg.reversed,
                            )
                        } else if let Some(ff) = clip.freeze_frame {
                            let clip_local = frame.saturating_sub(clip.start_frame);
                            let base = if clip_local < ff.hold_frames {
                                ff.source_frame
                            } else {
                                ff.source_frame
                                    .saturating_add(clip_local.saturating_sub(ff.hold_frames))
                            };
                            (base, base, 0.0)
                        } else if seg.reversed {
                            let max_offset = seg.duration_frames.saturating_sub(1);
                            let rev_off = max_offset.saturating_sub(local);
                            let cur = seg.source_in_frame.saturating_add(rev_off);
                            let nxt = seg
                                .source_in_frame
                                .saturating_add(rev_off.saturating_sub(1));
                            (cur, nxt, 0.5)
                        } else {
                            let cur = seg.source_in_frame.saturating_add(local);
                            (cur, cur.saturating_add(1), 0.5)
                        };

                        let source_a = self.fetch_source_frame(
                            source,
                            &seg.source_asset_id,
                            src_f,
                            width,
                            height,
                        );
                        let (source_b, blend_w) =
                            if clip.frame_blending && next_f != src_f && frac_w > 1e-4 {
                                (
                                    Some(self.fetch_source_frame(
                                        source,
                                        &seg.source_asset_id,
                                        next_f,
                                        width,
                                        height,
                                    )),
                                    frac_w,
                                )
                            } else {
                                (None, 0.0)
                            };
                        layers.push(build_render_layer(LayerBuildInput {
                            source_a,
                            source_b,
                            frame_blend_weight: blend_w,
                            clip,
                            eval_transform: &eval_transform,
                            effects: eval_effects.clone(),
                            frame_index: frame,
                            local_frame: local_frame_u64,
                            effective_opacity,
                            dimensions: (width, height),
                            is_adjustment: false,
                            transition_overlay: None,
                        }));
                    }
                }
            }
        }

        Ok(layers)
    }
}

#[cfg(any(feature = "gpu", test, feature = "oracle"))]
fn clip_owns_segment(
    timeline: &Timeline,
    clip: &Clip,
    seg: &cut_core::ResolvedClipSegment,
) -> bool {
    if seg.clip_id == clip.id {
        return true;
    }
    if let Some(ref seq_id) = clip.nested_sequence_id {
        if let Some(seq) = timeline.nested_sequences.iter().find(|s| s.id == *seq_id) {
            if seq.clips.iter().any(|c| c.id == seg.clip_id) {
                return true;
            }
        }
    }
    if let Some(ref comp_id) = clip.compound_id {
        if let Some(comp) = timeline.compound_clips.iter().find(|c| c.id == *comp_id) {
            if comp.clips.iter().any(|c| c.id == seg.clip_id) {
                return true;
            }
        }
    }
    false
}

#[cfg(any(feature = "gpu", test, feature = "oracle"))]
struct LayerBuildInput<'a> {
    source_a: ResolvedSourceFrame,
    source_b: Option<ResolvedSourceFrame>,
    frame_blend_weight: f32,
    clip: &'a Clip,
    eval_transform: &'a Transform3D,
    effects: Vec<EffectInstance>,
    frame_index: u64,
    local_frame: u64,
    effective_opacity: f32,
    dimensions: (u32, u32),
    is_adjustment: bool,
    transition_overlay: Option<TransitionPassSpec>,
}

#[cfg(any(feature = "gpu", test, feature = "oracle"))]
fn build_render_layer(input: LayerBuildInput<'_>) -> RenderLayer {
    let (width, height) = input.dimensions;
    let inv_homography = compute_inverse_homography(input.eval_transform, width, height);
    let (motion_blur_samples, shutter_delta) = if input.clip.motion_blur {
        (
            5,
            compute_motion_blur_shutter(input.eval_transform, width, height),
        )
    } else {
        (1, Vec2::ZERO)
    };

    let (mask_w, mask_h) = if input.is_adjustment {
        (width, height)
    } else {
        (input.source_a.buffer.width, input.source_a.buffer.height)
    };

    let has_any_enabled_mask = input.clip.masks.iter().any(|m| m.enabled);
    let has_alpha_mask = input
        .clip
        .masks
        .iter()
        .any(|m| m.enabled && !m.effects_only);

    let effect_mask = if has_any_enabled_mask {
        evaluate_clip_masks(&input.clip.masks, mask_w, mask_h, input.local_frame, None)
    } else {
        None
    };
    let alpha_mask = if has_alpha_mask {
        evaluate_clip_masks(
            &input.clip.masks,
            mask_w,
            mask_h,
            input.local_frame,
            Some(false),
        )
    } else {
        None
    };

    RenderLayer {
        source_a: input.source_a,
        source_b: input.source_b,
        frame_blend_weight: input.frame_blend_weight,
        inv_homography,
        effective_opacity: input.effective_opacity,
        blend_mode: input.clip.blend_mode,
        motion_blur_samples,
        shutter_delta,
        frame_index: input.frame_index,
        effects: input.effects,
        color_grade: input.clip.color_grade.clone(),
        is_adjustment: input.is_adjustment,
        effect_mask,
        alpha_mask,
        transition_overlay: input.transition_overlay,
    }
}

#[cfg(any(feature = "gpu", test, feature = "oracle"))]
fn compute_source_frame_pair_remapped(
    clip: &Clip,
    frame: u64,
    base_source_in: u64,
    reversed: bool,
) -> (u64, u64, f32) {
    let local = frame.saturating_sub(clip.start_frame);
    if let Some(remapped) = evaluate_clip_time_remap(clip, local as f64) {
        let clamped = remapped.max(0.0);
        let floor_f = clamped.floor() as u64;
        let frac = (clamped - clamped.floor()) as f32;
        let cur = base_source_in.saturating_add(floor_f);
        let nxt = cur.saturating_add(1);
        return (cur, nxt, if frac > 1e-4 { frac } else { 0.0 });
    }
    if let Some(ff) = clip.freeze_frame {
        if local < ff.hold_frames {
            return (ff.source_frame, ff.source_frame, 0.0);
        }
        let resumed = ff
            .source_frame
            .saturating_add(local.saturating_sub(ff.hold_frames));
        return (resumed, resumed.saturating_add(1), 0.5);
    }
    if reversed {
        let max_off = clip.duration_frames.saturating_sub(1);
        let rev_off = max_off.saturating_sub(local);
        let cur = base_source_in.saturating_add(rev_off);
        let nxt = base_source_in.saturating_add(rev_off.saturating_sub(1));
        (cur, nxt, 0.5)
    } else {
        let cur = base_source_in.saturating_add(local);
        (cur, cur.saturating_add(1), 0.5)
    }
}

#[cfg(any(feature = "gpu", test, feature = "oracle"))]
fn compute_clip_opacity(clip: &Clip, frame: u64, base_opacity: f32) -> f32 {
    let local = frame.saturating_sub(clip.start_frame);
    let mut factor = base_opacity;

    if matches!(
        clip.transition_in.kind,
        TransitionKind::Fade | TransitionKind::Dissolve
    ) && clip.transition_in.duration_frames > 0
        && local < clip.transition_in.duration_frames
    {
        let t = (local as f32 + 0.5) / clip.transition_in.duration_frames as f32;
        factor *= t.clamp(0.0, 1.0);
    }

    if matches!(
        clip.transition_out.kind,
        TransitionKind::Fade | TransitionKind::Dissolve
    ) && clip.transition_out.duration_frames > 0
    {
        let remaining = clip.duration_frames.saturating_sub(local);
        if remaining <= clip.transition_out.duration_frames {
            let t = (remaining as f32 - 0.5).max(0.0) / clip.transition_out.duration_frames as f32;
            factor *= t.clamp(0.0, 1.0);
        }
    }

    factor.clamp(0.0, 1.0)
}

#[cfg(any(test, feature = "oracle"))]
fn framebuffer_to_linear(buf: &FrameBuffer) -> Vec<[f32; 4]> {
    buf.rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| {
            [
                srgb_u8_to_linear(px[0]),
                srgb_u8_to_linear(px[1]),
                srgb_u8_to_linear(px[2]),
                f32::from(px[3]) / 255.0,
            ]
        })
        .collect()
}

#[cfg(any(test, feature = "oracle"))]
fn linear_to_framebuffer(linear: &[[f32; 4]], width: u32, height: u32) -> FrameBuffer {
    let mut rgba = vec![0u8; linear.len() * 4];
    for (idx, px) in linear.iter().enumerate() {
        rgba[idx * 4] = linear_to_srgb_u8(px[0]);
        rgba[idx * 4 + 1] = linear_to_srgb_u8(px[1]);
        rgba[idx * 4 + 2] = linear_to_srgb_u8(px[2]);
        rgba[idx * 4 + 3] = (px[3].clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    FrameBuffer {
        width,
        height,
        rgba,
    }
}

/// CPU linear-light FP16 reference oracle (compiled ONLY under `cfg(test)` or `feature = "oracle"`).
#[cfg(any(test, feature = "oracle"))]
fn render_layers_cpu_oracle(
    width: u32,
    height: u32,
    layers: &[RenderLayer],
    registry: &EffectRegistry,
) -> FrameBuffer {
    let pixel_count = (width * height) as usize;
    let mut linear = vec![[0.0_f32, 0.0, 0.0, 1.0]; pixel_count];

    let wf = width as f32;
    let hf = height as f32;

    for layer in layers {
        let has_active_fx = layer
            .effects
            .iter()
            .any(|e| e.enabled && e.mix > 1e-6 && registry.get(&e.effect_id).is_some());
        let needs_stack = layer.color_grade.is_some() || has_active_fx;

        if layer.is_adjustment {
            if !needs_stack {
                continue;
            }
            let mut adjusted = linear.clone();
            if let Some(ref grade) = layer.color_grade {
                adjusted = cut_fx::oracle::apply_color_grade_linear_cpu(&adjusted, grade);
            }
            for fx in &layer.effects {
                if fx.enabled && fx.mix > 1e-6 && registry.get(&fx.effect_id).is_some() {
                    adjusted = cut_fx::oracle::apply_effect_linear_cpu(
                        &adjusted,
                        width,
                        height,
                        layer.frame_index,
                        fx,
                        registry,
                    );
                }
            }
            for i in 0..pixel_count {
                let em = layer.effect_mask.as_ref().map_or(1.0, |m| m[i]);
                let am = layer.alpha_mask.as_ref().map_or(1.0, |m| m[i]);
                let w = (em * am * layer.effective_opacity).clamp(0.0, 1.0);
                let orig = linear[i];
                let fx = adjusted[i];
                linear[i] = [
                    orig[0] * (1.0 - w) + fx[0] * w,
                    orig[1] * (1.0 - w) + fx[1] * w,
                    orig[2] * (1.0 - w) + fx[2] * w,
                    orig[3] * (1.0 - w) + fx[3] * w,
                ];
            }
            continue;
        }

        let needs_prepass =
            needs_stack || layer.alpha_mask.is_some() || layer.transition_overlay.is_some();

        let preprocessed_a: Option<(Vec<[f32; 4]>, u32, u32)> = if needs_prepass {
            let sw = layer.source_a.buffer.width;
            let sh = layer.source_a.buffer.height;
            let mut base_lin = framebuffer_to_linear(&layer.source_a.buffer);

            if let Some(ref tr) = layer.transition_overlay {
                let lin_b = framebuffer_to_linear(&tr.source_b.buffer);
                base_lin = cut_fx::evaluate_transition_linear_cpu(
                    &base_lin,
                    &lin_b,
                    sw,
                    sh,
                    &tr.transition,
                    tr.progress,
                );
            }

            let mut lin = base_lin.clone();
            if needs_stack {
                if let Some(ref grade) = layer.color_grade {
                    lin = cut_fx::oracle::apply_color_grade_linear_cpu(&lin, grade);
                }
                for fx in &layer.effects {
                    if fx.enabled && fx.mix > 1e-6 && registry.get(&fx.effect_id).is_some() {
                        lin = cut_fx::oracle::apply_effect_linear_cpu(
                            &lin,
                            sw,
                            sh,
                            layer.frame_index,
                            fx,
                            registry,
                        );
                    }
                }
                if let Some(ref em) = layer.effect_mask {
                    for (i, px) in lin.iter_mut().enumerate() {
                        let m = em[i].clamp(0.0, 1.0);
                        let orig = base_lin[i];
                        *px = [
                            orig[0] * (1.0 - m) + px[0] * m,
                            orig[1] * (1.0 - m) + px[1] * m,
                            orig[2] * (1.0 - m) + px[2] * m,
                            orig[3] * (1.0 - m) + px[3] * m,
                        ];
                    }
                }
            }

            if let Some(ref am) = layer.alpha_mask {
                for (i, px) in lin.iter_mut().enumerate() {
                    px[3] *= am[i].clamp(0.0, 1.0);
                }
            }

            Some((lin, sw, sh))
        } else {
            None
        };

        let samples = layer.motion_blur_samples.max(1);
        let half = (samples - 1) as f32 * 0.5;

        for y in 0..height {
            let v = (y as f32 + 0.5) / hf;
            for x in 0..width {
                let u = (x as f32 + 0.5) / wf;
                let dst_idx = (y * width + x) as usize;

                let sampled = if samples <= 1 {
                    sample_layer_source_linear(layer, preprocessed_a.as_ref(), Vec2::new(u, v))
                } else {
                    let mut acc = [0.0f32; 4];
                    for s in 0..samples {
                        let t = (s as f32 - half) / half.max(1.0);
                        let p = sample_layer_source_linear(
                            layer,
                            preprocessed_a.as_ref(),
                            Vec2::new(u + layer.shutter_delta.x * t, v + layer.shutter_delta.y * t),
                        );
                        acc[0] += p[0];
                        acc[1] += p[1];
                        acc[2] += p[2];
                        acc[3] += p[3];
                    }
                    let inv = 1.0 / samples as f32;
                    [acc[0] * inv, acc[1] * inv, acc[2] * inv, acc[3] * inv]
                };

                let src = [
                    sampled[0],
                    sampled[1],
                    sampled[2],
                    (sampled[3] * layer.effective_opacity).clamp(0.0, 1.0),
                ];
                linear[dst_idx] = composite_linear(linear[dst_idx], src, layer.blend_mode);
            }
        }
    }

    linear_to_framebuffer(&linear, width, height)
}

#[cfg(any(test, feature = "oracle"))]
fn sample_layer_source_linear(
    layer: &RenderLayer,
    preprocessed_a: Option<&(Vec<[f32; 4]>, u32, u32)>,
    dst_uv: Vec2,
) -> [f32; 4] {
    let Some(suv) = apply_homography(layer.inv_homography, dst_uv) else {
        return [0.0, 0.0, 0.0, 0.0];
    };
    if !(0.0..=1.0).contains(&suv.x) || !(0.0..=1.0).contains(&suv.y) {
        return [0.0, 0.0, 0.0, 0.0];
    }

    let sa = match preprocessed_a {
        Some((lin, w, h)) => sample_bilinear_linear_slice(lin, *w, *h, suv),
        None => sample_bilinear_linear(&layer.source_a.buffer, suv),
    };
    if let Some(ref b) = layer.source_b {
        let sb = sample_bilinear_linear(&b.buffer, suv);
        let w = layer.frame_blend_weight;
        [
            sa[0] * (1.0 - w) + sb[0] * w,
            sa[1] * (1.0 - w) + sb[1] * w,
            sa[2] * (1.0 - w) + sb[2] * w,
            sa[3] * (1.0 - w) + sb[3] * w,
        ]
    } else {
        sa
    }
}

#[cfg(any(test, feature = "oracle"))]
fn sample_bilinear_linear_slice(buf: &[[f32; 4]], width: u32, height: u32, uv: Vec2) -> [f32; 4] {
    let w = width.max(1);
    let h = height.max(1);
    let fx = (uv.x * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (uv.y * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let x0 = fx.floor() as u32;
    let y0 = fy.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let c00 = buf[(y0 * w + x0) as usize];
    let c10 = buf[(y0 * w + x1) as usize];
    let c01 = buf[(y1 * w + x0) as usize];
    let c11 = buf[(y1 * w + x1) as usize];

    let mut out = [0.0f32; 4];
    for i in 0..4 {
        let top = c00[i] * (1.0 - tx) + c10[i] * tx;
        let bot = c01[i] * (1.0 - tx) + c11[i] * tx;
        out[i] = top * (1.0 - ty) + bot * ty;
    }
    out
}

#[cfg(any(test, feature = "oracle"))]
fn sample_bilinear_linear(buf: &FrameBuffer, uv: Vec2) -> [f32; 4] {
    let w = buf.width.max(1);
    let h = buf.height.max(1);
    let fx = (uv.x * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (uv.y * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let x0 = fx.floor() as u32;
    let y0 = fy.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let read_px = |x: u32, y: u32| -> [f32; 4] {
        let idx = ((y * w + x) * 4) as usize;
        [
            srgb_u8_to_linear(buf.rgba[idx]),
            srgb_u8_to_linear(buf.rgba[idx + 1]),
            srgb_u8_to_linear(buf.rgba[idx + 2]),
            f32::from(buf.rgba[idx + 3]) / 255.0,
        ]
    };

    let c00 = read_px(x0, y0);
    let c10 = read_px(x1, y0);
    let c01 = read_px(x0, y1);
    let c11 = read_px(x1, y1);

    let mut out = [0.0f32; 4];
    for i in 0..4 {
        let top = c00[i] * (1.0 - tx) + c10[i] * tx;
        let bot = c01[i] * (1.0 - tx) + c11[i] * tx;
        out[i] = top * (1.0 - ty) + bot * ty;
    }
    out
}

/// Encodes an RGBA8 `FrameBuffer` into PNG bytes.
pub fn encode_png(buf: &FrameBuffer) -> Result<Vec<u8>, RenderError> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, buf.width, buf.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| RenderError::PngCodec(e.to_string()))?;
        writer
            .write_image_data(&buf.rgba)
            .map_err(|e| RenderError::PngCodec(e.to_string()))?;
    }
    Ok(out)
}

/// Decodes RGBA8 PNG bytes into a `FrameBuffer`.
pub fn decode_png(bytes: &[u8]) -> Result<FrameBuffer, RenderError> {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder
        .read_info()
        .map_err(|e| RenderError::PngCodec(e.to_string()))?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| RenderError::PngCodec(e.to_string()))?;
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut v = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in raw.as_chunks::<3>().0 {
                v.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            v
        }
        other => {
            return Err(RenderError::PngCodec(format!(
                "Unsupported PNG color type: {other:?}"
            )));
        }
    };
    Ok(FrameBuffer {
        width: info.width,
        height: info.height,
        rgba,
    })
}

/// Computes `(max_per_channel_diff, mean_per_channel_diff)` across two equal-sized framebuffers.
pub fn diff_framebuffers(a: &FrameBuffer, b: &FrameBuffer) -> Result<(u8, f64), RenderError> {
    if a.width != b.width || a.height != b.height || a.rgba.len() != b.rgba.len() {
        return Err(RenderError::PngCodec(format!(
            "Dimension mismatch: {}x{} ({}B) vs {}x{} ({}B)",
            a.width,
            a.height,
            a.rgba.len(),
            b.width,
            b.height,
            b.rgba.len()
        )));
    }
    let mut max_diff: u8 = 0;
    let mut sum_diff: u64 = 0;
    for (&x, &y) in a.rgba.iter().zip(b.rgba.iter()) {
        let d = x.abs_diff(y);
        if d > max_diff {
            max_diff = d;
        }
        sum_diff += u64::from(d);
    }
    let mean = sum_diff as f64 / a.rgba.len().max(1) as f64;
    Ok((max_diff, mean))
}

/// Convenience full-resolution render helper using the default configured backend.
pub fn render_frame_stub(timeline: &Timeline, frame: u64) -> Result<FrameBuffer, RenderError> {
    let mut comp = Compositor::new(RenderConfig::default())?;
    let mut src = ProceduralFrameSource;
    Ok(comp.render_frame(timeline, frame, &mut src)?.frame)
}

/// Deterministic FNV-1a 64-bit hash over `width`, `height`, and RGBA pixel bytes.
pub fn frame_hash(buf: &FrameBuffer) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in buf
        .width
        .to_le_bytes()
        .iter()
        .chain(buf.height.to_le_bytes().iter())
        .chain(buf.rgba.iter())
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(any(feature = "gpu", test, feature = "oracle"))]
fn apply_sequence_output_transform(
    fb: &mut FrameBuffer,
    output_space: cut_core::InputColorSpace,
    tone_mapping: cut_core::ToneMapping,
) {
    if output_space == cut_core::InputColorSpace::Srgb
        && tone_mapping == cut_core::ToneMapping::None
    {
        return;
    }
    for px in fb.rgba.as_chunks_mut::<4>().0 {
        let mut lin = [
            cut_fx::srgb_to_linear(f32::from(px[0]) / 255.0),
            cut_fx::srgb_to_linear(f32::from(px[1]) / 255.0),
            cut_fx::srgb_to_linear(f32::from(px[2]) / 255.0),
        ];
        if tone_mapping != cut_core::ToneMapping::None {
            lin = cut_fx::apply_tone_mapping(tone_mapping, lin);
        }
        let enc = cut_fx::working_linear_to_space(output_space, lin);
        px[0] = (enc[0].clamp(0.0, 1.0) * 255.0).round() as u8;
        px[1] = (enc[1].clamp(0.0, 1.0) * 255.0).round() as u8;
        px[2] = (enc[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cut_core::{
        Command, CommandBus, CornerPin, FreezeFrame, Point2D, TrackKind, Transform3D, Vec3,
    };

    fn make_two_track_timeline(width: u32, height: u32) -> CommandBus {
        let mut bus = CommandBus::new(Timeline::new("render_test", 30, width, height));
        bus.execute(
            &Command::AddTrack {
                id: Some("track_v2".into()),
                name: "V2 Overlay".into(),
                kind: TrackKind::Overlay,
            },
            false,
        )
        .unwrap();
        bus
    }

    #[test]
    fn frame_hash_differs_between_720p_and_1080p() {
        let build = |w: u32, h: u32| {
            let mut bus = CommandBus::new(Timeline::new("res_hash", 30, w, h));
            bus.execute(
                &Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "shot_a".into(),
                    name: Some("Shot A".into()),
                    start_frame: 0,
                    duration_frames: 60,
                },
                false,
            )
            .unwrap();
            bus.timeline
        };

        let tl_720 = build(1280, 720);
        let tl_1080 = build(1920, 1080);

        let fb_720 = render_frame_stub(&tl_720, 15).unwrap();
        let fb_1080 = render_frame_stub(&tl_1080, 15).unwrap();

        assert_eq!((fb_720.width, fb_720.height), (1280, 720));
        assert_eq!((fb_1080.width, fb_1080.height), (1920, 1080));
        assert_ne!(frame_hash(&fb_720), frame_hash(&fb_1080));
    }

    #[test]
    fn frame_hash_is_deterministic_on_repeated_renders() {
        let mut bus = CommandBus::new(Timeline::new("det", 30, 320, 180));
        bus.execute(
            &Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 60,
            },
            false,
        )
        .unwrap();

        let a = render_frame_stub(&bus.timeline, 25).unwrap();
        let b = render_frame_stub(&bus.timeline, 25).unwrap();
        assert_eq!(a.width, 320);
        assert_eq!(a.height, 180);
        assert_eq!(a.rgba, b.rgba);
        assert_eq!(frame_hash(&a), frame_hash(&b));

        let fake_a = FrameBuffer {
            width: 4,
            height: 2,
            rgba: vec![128; 32],
        };
        let fake_b = FrameBuffer {
            width: 2,
            height: 4,
            rgba: vec![128; 32],
        };
        assert_ne!(frame_hash(&fake_a), frame_hash(&fake_b));
    }

    #[test]
    fn golden_all_13_blend_modes_in_linear_light() {
        let modes = [
            BlendMode::Normal,
            BlendMode::Multiply,
            BlendMode::Screen,
            BlendMode::Overlay,
            BlendMode::Add,
            BlendMode::Darken,
            BlendMode::Lighten,
            BlendMode::Difference,
            BlendMode::Exclusion,
            BlendMode::ColorDodge,
            BlendMode::ColorBurn,
            BlendMode::SoftLight,
            BlendMode::HardLight,
        ];

        let mut source = SolidColorFrameSource::new(vec![
            ("base".into(), [180, 120, 80, 255]),
            ("top".into(), [100, 200, 160, 255]),
        ]);

        let mut comp = Compositor::new(RenderConfig::default()).unwrap();
        let mut seen_hashes = std::collections::HashSet::new();

        for mode in modes {
            let mut bus = make_two_track_timeline(64, 64);
            bus.execute_batch(
                &[
                    Command::AddClip {
                        track_id: "track_v1".into(),
                        asset_id: "base".into(),
                        name: None,
                        start_frame: 0,
                        duration_frames: 30,
                    },
                    Command::AddClip {
                        track_id: "track_v2".into(),
                        asset_id: "top".into(),
                        name: None,
                        start_frame: 0,
                        duration_frames: 30,
                    },
                    Command::SetClipParams {
                        clip_id: "clip_2".into(),
                        reversed: None,
                        freeze_frame: None,
                        transform: None,
                        frame_blending: None,
                        blend_mode: Some(mode),
                        motion_blur: None,
                    },
                ],
                false,
            )
            .unwrap();

            let out = comp.render_frame(&bus.timeline, 5, &mut source).unwrap();
            let px = &out.frame.rgba[0..4];

            let dst = [
                srgb_u8_to_linear(180),
                srgb_u8_to_linear(120),
                srgb_u8_to_linear(80),
                1.0,
            ];
            let src = [
                srgb_u8_to_linear(100),
                srgb_u8_to_linear(200),
                srgb_u8_to_linear(160),
                1.0,
            ];
            let expected = composite_linear(dst, src, mode);
            let er = linear_to_srgb_u8(expected[0]);
            let eg = linear_to_srgb_u8(expected[1]);
            let eb = linear_to_srgb_u8(expected[2]);

            assert!(
                (i16::from(px[0]) - i16::from(er)).abs() <= 2
                    && (i16::from(px[1]) - i16::from(eg)).abs() <= 2
                    && (i16::from(px[2]) - i16::from(eb)).abs() <= 2,
                "BlendMode {mode:?} mismatch: got {:?}, expected [{er}, {eg}, {eb}]",
                px
            );
            seen_hashes.insert(frame_hash(&out.frame));
        }

        assert_eq!(seen_hashes.len(), 13);
    }

    #[test]
    fn golden_transform_anchor_skew_3d_and_corner_pin() {
        let mut src = ProceduralFrameSource;
        let mut comp = Compositor::new(RenderConfig::default()).unwrap();

        let mut render_with = |transform: Transform3D| -> u64 {
            let mut bus = CommandBus::new(Timeline::new("xform", 30, 128, 72));
            bus.execute_batch(
                &[
                    Command::AddClip {
                        track_id: "track_v1".into(),
                        asset_id: "shot_a".into(),
                        name: None,
                        start_frame: 0,
                        duration_frames: 30,
                    },
                    Command::SetClipParams {
                        clip_id: "clip_1".into(),
                        reversed: None,
                        freeze_frame: None,
                        transform: Some(transform),
                        frame_blending: None,
                        blend_mode: None,
                        motion_blur: None,
                    },
                ],
                false,
            )
            .unwrap();
            frame_hash(&comp.render_frame(&bus.timeline, 5, &mut src).unwrap().frame)
        };

        let hashes = [
            render_with(Transform3D::default()),
            render_with(Transform3D {
                anchor: Point2D { x: 0.2, y: 0.2 },
                rotation_deg: Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 25.0,
                },
                ..Transform3D::default()
            }),
            render_with(Transform3D {
                skew: Point2D { x: 18.0, y: -10.0 },
                ..Transform3D::default()
            }),
            render_with(Transform3D {
                rotation_deg: Vec3 {
                    x: 22.0,
                    y: -30.0,
                    z: 5.0,
                },
                position: Vec3 {
                    x: 8.0,
                    y: -4.0,
                    z: 120.0,
                },
                ..Transform3D::default()
            }),
            render_with(Transform3D {
                corner_pin: Some(CornerPin {
                    top_left: Point2D { x: 0.1, y: 0.1 },
                    top_right: Point2D { x: 0.85, y: 0.15 },
                    bottom_left: Point2D { x: 0.05, y: 0.9 },
                    bottom_right: Point2D { x: 0.95, y: 0.85 },
                }),
                ..Transform3D::default()
            }),
        ];
        let unique: std::collections::HashSet<u64> = hashes.into_iter().collect();
        assert_eq!(unique.len(), 5);
    }

    #[test]
    fn golden_motion_blur_frame_blending_reverse_freeze_and_fade() {
        let mut src = ProceduralFrameSource;
        let mut comp = Compositor::new(RenderConfig::default()).unwrap();

        let mut bus = CommandBus::new(Timeline::new("fx", 30, 128, 72));
        bus.execute(
            &Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 40,
            },
            false,
        )
        .unwrap();

        let h_normal = frame_hash(&comp.render_frame(&bus.timeline, 5, &mut src).unwrap().frame);

        bus.execute(
            &Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: None,
                freeze_frame: None,
                transform: None,
                frame_blending: None,
                blend_mode: None,
                motion_blur: Some(true),
            },
            false,
        )
        .unwrap();
        let h_mblur = frame_hash(&comp.render_frame(&bus.timeline, 5, &mut src).unwrap().frame);
        assert_ne!(h_normal, h_mblur);

        bus.execute(
            &Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: None,
                freeze_frame: None,
                transform: None,
                frame_blending: Some(true),
                blend_mode: None,
                motion_blur: Some(false),
            },
            false,
        )
        .unwrap();
        let h_fblend = frame_hash(&comp.render_frame(&bus.timeline, 5, &mut src).unwrap().frame);
        assert_ne!(h_normal, h_fblend);

        bus.execute(
            &Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: Some(true),
                freeze_frame: None,
                transform: None,
                frame_blending: Some(false),
                blend_mode: None,
                motion_blur: None,
            },
            false,
        )
        .unwrap();
        let h_rev = frame_hash(&comp.render_frame(&bus.timeline, 5, &mut src).unwrap().frame);
        assert_ne!(h_normal, h_rev);

        bus.execute(
            &Command::SetClipParams {
                clip_id: "clip_1".into(),
                reversed: Some(false),
                freeze_frame: Some(Some(FreezeFrame {
                    source_frame: 7,
                    hold_frames: 15,
                })),
                transform: None,
                frame_blending: None,
                blend_mode: None,
                motion_blur: None,
            },
            false,
        )
        .unwrap();
        let h_ff_0 = frame_hash(&comp.render_frame(&bus.timeline, 0, &mut src).unwrap().frame);
        let h_ff_10 = frame_hash(
            &comp
                .render_frame(&bus.timeline, 10, &mut src)
                .unwrap()
                .frame,
        );
        assert_eq!(h_ff_0, h_ff_10);

        bus.execute(
            &Command::SetTransition {
                clip_id: "clip_1".into(),
                edge: "in".into(),
                kind: TransitionKind::Fade,
                duration_frames: 10,
            },
            false,
        )
        .unwrap();
        let f_start = comp.render_frame(&bus.timeline, 0, &mut src).unwrap().frame;
        let f_full = comp
            .render_frame(&bus.timeline, 12, &mut src)
            .unwrap()
            .frame;
        assert_ne!(frame_hash(&f_start), frame_hash(&f_full));
        let sum_start: u64 = f_start.rgba.iter().step_by(4).map(|&v| u64::from(v)).sum();
        let sum_full: u64 = f_full.rgba.iter().step_by(4).map(|&v| u64::from(v)).sum();
        assert!(sum_start < sum_full);
    }

    #[test]
    fn nested_sequence_compound_clip_and_subclip_render() {
        let mut src = ProceduralFrameSource;
        let mut comp = Compositor::new(RenderConfig::default()).unwrap();

        let mut bus = CommandBus::new(Timeline::new("hier", 30, 128, 72));
        bus.execute_batch(
            &[
                Command::RegisterAsset {
                    id: "raw_a".into(),
                    path: "a.mp4".into(),
                    duration_frames: 120,
                    width: 128,
                    height: 72,
                    fps: 30,
                },
                Command::CreateSubclip {
                    asset_id: "raw_a".into(),
                    name: "Sub A".into(),
                    in_frame: 20,
                    out_frame: 60,
                },
                Command::AddSubclipToTimeline {
                    subclip_id: "subclip_1".into(),
                    track_id: "track_v1".into(),
                    start_frame: 0,
                },
                Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "raw_a".into(),
                    name: Some("C2".into()),
                    start_frame: 40,
                    duration_frames: 15,
                },
                Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "raw_a".into(),
                    name: Some("C3".into()),
                    start_frame: 55,
                    duration_frames: 15,
                },
                Command::CreateCompoundClip {
                    name: "Compound".into(),
                    clip_ids: vec!["clip_3".into(), "clip_4".into()],
                },
                Command::CreateNestedSequence {
                    id: Some("seq_1".into()),
                    name: "Nested".into(),
                    fps: 30,
                    width: 128,
                    height: 72,
                    tracks: vec![],
                    clips: vec![cut_core::Clip {
                        id: "inner_1".into(),
                        track_id: "track_v1".into(),
                        asset_id: "raw_a".into(),
                        kind: cut_core::ClipKind::Media,
                        name: "Inner".into(),
                        start_frame: 0,
                        duration_frames: 30,
                        source_in_frame: 5,
                        source_duration_frames: Some(120),
                        transition_in: cut_core::Transition::default(),
                        transition_out: cut_core::Transition::default(),
                        color_label: cut_core::ClipColorLabel::None,
                        link_id: None,
                        group_id: None,
                        nested_sequence_id: None,
                        compound_id: None,
                        subclip_id: None,
                        reversed: false,
                        freeze_frame: None,
                        transform: Transform3D::default(),
                        frame_blending: false,
                        blend_mode: BlendMode::Normal,
                        motion_blur: false,
                        keyframes: std::collections::BTreeMap::new(),
                        time_remap: None,
                        effects: Vec::new(),
                        color_grade: None,
                        masks: Vec::new(),
                        text: None,
                        shape: None,
                        svg: None,
                        composition: None,
                        audio: cut_core::ClipAudioParams::default(),
                    }],
                },
                Command::AddNestedSequenceClip {
                    sequence_id: "seq_1".into(),
                    track_id: "track_v1".into(),
                    start_frame: 80,
                    duration_frames: Some(30),
                },
            ],
            false,
        )
        .unwrap();

        let f_sub = comp.render_frame(&bus.timeline, 5, &mut src).unwrap().frame;
        let f_cmp = comp
            .render_frame(&bus.timeline, 45, &mut src)
            .unwrap()
            .frame;
        let f_seq = comp
            .render_frame(&bus.timeline, 85, &mut src)
            .unwrap()
            .frame;
        let f_gap = comp
            .render_frame(&bus.timeline, 75, &mut src)
            .unwrap()
            .frame;

        let h_gap = frame_hash(&f_gap);
        assert_ne!(frame_hash(&f_sub), h_gap);
        assert_ne!(frame_hash(&f_cmp), h_gap);
        assert_ne!(frame_hash(&f_seq), h_gap);
    }

    #[test]
    fn graceful_quality_downscale_and_bounded_texture_pool() {
        let mut bus = CommandBus::new(Timeline::new("qual", 30, 320, 180));
        bus.execute(
            &Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 60,
            },
            false,
        )
        .unwrap();

        let mut src = ProceduralFrameSource;
        let mut comp = Compositor::new(RenderConfig {
            quality: RenderQuality::Full,
            texture_pool_max_bytes: 160 * 90 * 4 * 2,
            ..RenderConfig::default()
        })
        .unwrap();

        let full = comp.render_frame(&bus.timeline, 0, &mut src).unwrap().frame;
        assert_eq!((full.width, full.height), (320, 180));

        comp.set_quality(RenderQuality::Half);
        let half0 = comp.render_frame(&bus.timeline, 0, &mut src).unwrap();
        assert_eq!((half0.frame.width, half0.frame.height), (160, 90));
        let half0_hit = comp.render_frame(&bus.timeline, 0, &mut src).unwrap();
        assert!(half0_hit.pool_stats.hits >= 1);

        let _ = comp.render_frame(&bus.timeline, 1, &mut src).unwrap();
        let _ = comp.render_frame(&bus.timeline, 2, &mut src).unwrap();
        let last = comp.render_frame(&bus.timeline, 3, &mut src).unwrap();
        assert!(last.pool_stats.current_bytes <= last.pool_stats.max_bytes);
        assert!(last.pool_stats.evictions >= 1);

        comp.set_quality(RenderQuality::Quarter);
        let qtr = comp.render_frame(&bus.timeline, 0, &mut src).unwrap().frame;
        assert_eq!((qtr.width, qtr.height), (80, 45));
    }

    #[test]
    fn png_encode_decode_roundtrip() {
        let mut bus = CommandBus::new(Timeline::new("png_rt", 30, 64, 36));
        bus.execute(
            &Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            false,
        )
        .unwrap();
        let fb = render_frame_stub(&bus.timeline, 4).unwrap();
        let png_bytes = encode_png(&fb).unwrap();
        assert_eq!(&png_bytes[0..8], b"\x89PNG\r\n\x1a\n");
        let decoded = decode_png(&png_bytes).unwrap();
        assert_eq!(fb, decoded);
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn gpu_wgsl_linear_fp16_matches_cpu_oracle() {
        let mut bus = make_two_track_timeline(128, 72);
        bus.execute_batch(
            &[
                Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "shot_a".into(),
                    name: None,
                    start_frame: 0,
                    duration_frames: 30,
                },
                Command::AddClip {
                    track_id: "track_v2".into(),
                    asset_id: "shot_b".into(),
                    name: None,
                    start_frame: 0,
                    duration_frames: 30,
                },
                Command::SetClipParams {
                    clip_id: "clip_2".into(),
                    reversed: None,
                    freeze_frame: None,
                    transform: Some(Transform3D {
                        rotation_deg: Vec3 {
                            x: 10.0,
                            y: -15.0,
                            z: 12.0,
                        },
                        opacity: 0.75,
                        ..Transform3D::default()
                    }),
                    frame_blending: None,
                    blend_mode: Some(BlendMode::SoftLight),
                    motion_blur: Some(true),
                },
            ],
            false,
        )
        .unwrap();

        let mut src_gpu = ProceduralFrameSource;
        let mut src_cpu = ProceduralFrameSource;

        let mut gpu_comp = Compositor::new(RenderConfig {
            backend: RenderBackendPreference::Gpu,
            ..RenderConfig::default()
        })
        .expect("Headless wgpu GPU/Lavapipe adapter must initialize in GPU feature build");

        let mut cpu_oracle = Compositor::new(RenderConfig {
            backend: RenderBackendPreference::CpuOracle,
            ..RenderConfig::default()
        })
        .unwrap();

        let gpu_out = gpu_comp
            .render_frame(&bus.timeline, 10, &mut src_gpu)
            .unwrap();
        let cpu_out = cpu_oracle
            .render_frame(&bus.timeline, 10, &mut src_cpu)
            .unwrap();

        assert!(matches!(gpu_out.backend_used, ActiveBackend::Gpu { .. }));
        assert_eq!(cpu_out.backend_used, ActiveBackend::CpuOracleFp16);

        let (max_diff, mean_diff) = diff_framebuffers(&gpu_out.frame, &cpu_out.frame).unwrap();
        assert!(
            mean_diff < 1.0 && max_diff <= 4,
            "GPU WGSL linear-light FP16 diverged from CPU oracle (mean={mean_diff:.3}, max={max_diff})"
        );
    }

    #[test]
    fn m3a_seeded_effects_are_deterministic_and_seed_sensitive() {
        let mut src = ProceduralFrameSource;
        let mut comp = Compositor::new(RenderConfig::default()).unwrap();

        let render_seeded = |comp: &mut Compositor,
                             src: &mut ProceduralFrameSource,
                             effect_id: &str,
                             seed: f64|
         -> FrameBuffer {
            let mut bus = CommandBus::new(Timeline::new("seed_det", 30, 128, 72));
            let mut params = std::collections::BTreeMap::new();
            if effect_id == "film_grain" {
                params.insert("amount".into(), 0.25);
                params.insert("size".into(), 1.5);
                params.insert("seed".into(), seed);
            } else {
                params.insert("amount".into(), 0.5);
                params.insert("block_size".into(), 8.0);
                params.insert("seed".into(), seed);
            }
            bus.execute_batch(
                &[
                    Command::AddClip {
                        track_id: "track_v1".into(),
                        asset_id: "shot_a".into(),
                        name: None,
                        start_frame: 0,
                        duration_frames: 30,
                    },
                    Command::ApplyEffect {
                        clip_id: "clip_1".into(),
                        instance_id: Some("fx_1".into()),
                        effect_id: effect_id.into(),
                        params,
                        mix: Some(1.0),
                        enabled: Some(true),
                    },
                ],
                false,
            )
            .unwrap();
            comp.render_frame(&bus.timeline, 6, src).unwrap().frame
        };

        for fx in ["film_grain", "glitch"] {
            let a = render_seeded(&mut comp, &mut src, fx, 42.0);
            let b = render_seeded(&mut comp, &mut src, fx, 42.0);
            let c = render_seeded(&mut comp, &mut src, fx, 99.0);
            assert_eq!(a, b, "{fx} must be deterministic for the same seed");
            assert_ne!(
                a, c,
                "{fx} must produce distinct output for different seeds"
            );
        }
    }

    #[test]
    fn m3a_effect_stack_order_matters_and_mix_zero_is_identity() {
        let mut src = ProceduralFrameSource;
        let mut comp = Compositor::new(RenderConfig::default()).unwrap();

        let mut base_bus = CommandBus::new(Timeline::new("base", 30, 128, 72));
        base_bus
            .execute(
                &Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "shot_a".into(),
                    name: None,
                    start_frame: 0,
                    duration_frames: 30,
                },
                false,
            )
            .unwrap();
        let base_fb = comp
            .render_frame(&base_bus.timeline, 5, &mut src)
            .unwrap()
            .frame;

        // mix = 0.0 must be exact identity
        let mut mix0_bus = base_bus.clone();
        let mut p_pix = std::collections::BTreeMap::new();
        p_pix.insert("pixel_size".into(), 10.0);
        mix0_bus
            .execute(
                &Command::ApplyEffect {
                    clip_id: "clip_1".into(),
                    instance_id: Some("fx_pix".into()),
                    effect_id: "pixelate".into(),
                    params: p_pix.clone(),
                    mix: Some(0.0),
                    enabled: Some(true),
                },
                false,
            )
            .unwrap();
        let mix0_fb = comp
            .render_frame(&mix0_bus.timeline, 5, &mut src)
            .unwrap()
            .frame;
        assert_eq!(base_fb, mix0_fb, "mix=0.0 must be an exact identity");

        // Order A: pixelate -> sharpen
        let mut p_sharp = std::collections::BTreeMap::new();
        p_sharp.insert("amount".into(), 1.8);
        p_sharp.insert("radius".into(), 2.0);

        let mut bus_ab = base_bus.clone();
        bus_ab
            .execute_batch(
                &[
                    Command::ApplyEffect {
                        clip_id: "clip_1".into(),
                        instance_id: Some("fx_pix".into()),
                        effect_id: "pixelate".into(),
                        params: p_pix.clone(),
                        mix: Some(1.0),
                        enabled: Some(true),
                    },
                    Command::ApplyEffect {
                        clip_id: "clip_1".into(),
                        instance_id: Some("fx_sharp".into()),
                        effect_id: "sharpen".into(),
                        params: p_sharp.clone(),
                        mix: Some(1.0),
                        enabled: Some(true),
                    },
                ],
                false,
            )
            .unwrap();
        let fb_ab = comp
            .render_frame(&bus_ab.timeline, 5, &mut src)
            .unwrap()
            .frame;

        // Order B: sharpen -> pixelate
        let mut bus_ba = base_bus;
        bus_ba
            .execute_batch(
                &[
                    Command::ApplyEffect {
                        clip_id: "clip_1".into(),
                        instance_id: Some("fx_sharp".into()),
                        effect_id: "sharpen".into(),
                        params: p_sharp,
                        mix: Some(1.0),
                        enabled: Some(true),
                    },
                    Command::ApplyEffect {
                        clip_id: "clip_1".into(),
                        instance_id: Some("fx_pix".into()),
                        effect_id: "pixelate".into(),
                        params: p_pix,
                        mix: Some(1.0),
                        enabled: Some(true),
                    },
                ],
                false,
            )
            .unwrap();
        let fb_ba = comp
            .render_frame(&bus_ba.timeline, 5, &mut src)
            .unwrap()
            .frame;

        assert_ne!(
            frame_hash(&fb_ab),
            frame_hash(&fb_ba),
            "Effect stack order (pixelate->sharpen vs sharpen->pixelate) must change output"
        );
    }

    #[test]
    fn m3a_keyframed_transform_and_time_remap_render_distinct_frames() {
        let mut src = ProceduralFrameSource;
        let mut comp = Compositor::new(RenderConfig::default()).unwrap();

        let mut bus = CommandBus::new(Timeline::new("kf_render", 30, 128, 72));
        bus.execute_batch(
            &[
                Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "shot_a".into(),
                    name: None,
                    start_frame: 0,
                    duration_frames: 60,
                },
                Command::SetKeyframe {
                    clip_id: "clip_1".into(),
                    param: "position.x".into(),
                    frame: 0,
                    value: -20.0,
                    interpolation: Some(cut_core::InterpolationMode::Linear),
                },
                Command::SetKeyframe {
                    clip_id: "clip_1".into(),
                    param: "position.x".into(),
                    frame: 30,
                    value: 20.0,
                    interpolation: Some(cut_core::InterpolationMode::Linear),
                },
                Command::SetTimeRemap {
                    clip_id: "clip_1".into(),
                    enabled: true,
                    keyframes: vec![
                        cut_core::Keyframe {
                            frame: 0,
                            value: 0.0,
                            interpolation: cut_core::InterpolationMode::EaseInOut,
                        },
                        cut_core::Keyframe {
                            frame: 30,
                            value: 50.0,
                            interpolation: cut_core::InterpolationMode::Linear,
                        },
                    ],
                },
            ],
            false,
        )
        .unwrap();

        let f0 = comp.render_frame(&bus.timeline, 0, &mut src).unwrap().frame;
        let f15 = comp
            .render_frame(&bus.timeline, 15, &mut src)
            .unwrap()
            .frame;
        let f30 = comp
            .render_frame(&bus.timeline, 30, &mut src)
            .unwrap()
            .frame;
        assert_ne!(frame_hash(&f0), frame_hash(&f15));
        assert_ne!(frame_hash(&f15), frame_hash(&f30));
        assert_ne!(frame_hash(&f0), frame_hash(&f30));
    }

    #[test]
    fn m3a_effect_enable_disable_preset_roundtrip_and_copy_paste_render_consistent() {
        let mut src = ProceduralFrameSource;
        let mut comp = Compositor::new(RenderConfig::default()).unwrap();

        let mut bus = CommandBus::new(Timeline::new("fx_lifecycle", 30, 128, 72));
        bus.execute(
            &Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            false,
        )
        .unwrap();
        let baseline = comp.render_frame(&bus.timeline, 4, &mut src).unwrap().frame;

        let mut p = std::collections::BTreeMap::new();
        p.insert("strength".into(), 0.85);
        bus.execute_batch(
            &[
                Command::ApplyEffect {
                    clip_id: "clip_1".into(),
                    effect_id: "vignette".into(),
                    params: p,
                    mix: Some(1.0),
                    enabled: Some(true),
                    instance_id: Some("fx_vig".into()),
                },
                Command::SaveEffectPreset {
                    name: "dark_vig".into(),
                    clip_id: "clip_1".into(),
                    effect_instance_id: "fx_vig".into(),
                },
                Command::CopyEffects {
                    clip_id: "clip_1".into(),
                },
            ],
            false,
        )
        .unwrap();
        let with_fx = comp.render_frame(&bus.timeline, 4, &mut src).unwrap().frame;
        assert_ne!(frame_hash(&baseline), frame_hash(&with_fx));

        // Disabling the effect restores pixel-identical baseline output
        bus.execute(
            &Command::SetEffectEnabled {
                clip_id: "clip_1".into(),
                effect_instance_id: "fx_vig".into(),
                enabled: false,
            },
            false,
        )
        .unwrap();
        let disabled = comp.render_frame(&bus.timeline, 4, &mut src).unwrap().frame;
        assert_eq!(frame_hash(&baseline), frame_hash(&disabled));

        // Preset round-trip on clip_2 renders identical to original clip_1 with effect
        bus.execute_batch(
            &[
                Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "shot_a".into(),
                    name: None,
                    start_frame: 30,
                    duration_frames: 30,
                },
                Command::ApplyEffectPreset {
                    clip_id: "clip_2".into(),
                    preset_name: "dark_vig".into(),
                    instance_id: Some("fx_from_preset".into()),
                },
                Command::AddClip {
                    track_id: "track_v1".into(),
                    asset_id: "shot_a".into(),
                    name: None,
                    start_frame: 60,
                    duration_frames: 30,
                },
                Command::PasteEffects {
                    clip_id: "clip_3".into(),
                    replace: Some(true),
                },
            ],
            false,
        )
        .unwrap();
        let preset_fb = comp
            .render_frame(&bus.timeline, 34, &mut src)
            .unwrap()
            .frame;
        let pasted_fb = comp
            .render_frame(&bus.timeline, 64, &mut src)
            .unwrap()
            .frame;
        assert_eq!(frame_hash(&with_fx), frame_hash(&preset_fb));
        assert_eq!(frame_hash(&with_fx), frame_hash(&pasted_fb));
    }

    #[test]
    fn m3a_clip_input_and_sequence_output_transforms_affect_render() {
        let mut src = ProceduralFrameSource;
        let mut comp = Compositor::new(RenderConfig::default()).unwrap();

        let mut bus = CommandBus::new(Timeline::new("cm_render", 30, 128, 72));
        bus.execute(
            &Command::AddClip {
                track_id: "track_v1".into(),
                asset_id: "shot_a".into(),
                name: None,
                start_frame: 0,
                duration_frames: 30,
            },
            false,
        )
        .unwrap();
        let base = comp.render_frame(&bus.timeline, 5, &mut src).unwrap().frame;

        bus.execute(
            &Command::SetClipInputTransform {
                clip_id: "clip_1".into(),
                input_space: cut_core::InputColorSpace::SLog3,
            },
            false,
        )
        .unwrap();
        let slog = comp.render_frame(&bus.timeline, 5, &mut src).unwrap().frame;
        assert_ne!(frame_hash(&base), frame_hash(&slog));

        bus.execute(
            &Command::SetSequenceOutputTransform {
                sequence_id: None,
                output_space: cut_core::InputColorSpace::Rec2020,
                tone_mapping: Some(cut_core::ToneMapping::AcesFit),
            },
            false,
        )
        .unwrap();
        let rec2020 = comp.render_frame(&bus.timeline, 5, &mut src).unwrap().frame;
        assert_ne!(frame_hash(&slog), frame_hash(&rec2020));
    }
}
