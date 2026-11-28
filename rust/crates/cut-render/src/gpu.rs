use crate::math::{blend_mode_index, mat3_to_wgsl_rows, srgb_u8_to_linear};
use crate::pool::{BoundedTexturePool, PoolStats, TextureKey};
use crate::{FrameBuffer, RenderError, RenderLayer, ResolvedSourceFrame};
use cut_core::{ColorGradeSpec, EffectInstance, ShapeRevealKind, Transition, TransitionKind};
use cut_fx::{
    bake_color_grade_lut3d, srgb_to_linear, transition_shader_id, EffectRegistry,
    TransitionRegistry, COLOR_GRADE_WGSL,
};
use std::collections::HashMap;
use std::sync::OnceLock;

const MASK_BLEND_WGSL: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = positions[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

struct MaskUniforms {
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: MaskUniforms;
@group(0) @binding(1) var orig_tex: texture_2d<f32>;
@group(0) @binding(2) var fx_tex: texture_2d<f32>;
@group(0) @binding(3) var mask_tex: texture_2d<f32>;
@group(0) @binding(4) var lin_sampler: sampler;

@fragment
fn fs_mask_blend(in: VsOut) -> @location(0) vec4<f32> {
    let orig = textureSampleLevel(orig_tex, lin_sampler, in.uv, 0.0);
    let fx = textureSampleLevel(fx_tex, lin_sampler, in.uv, 0.0);
    let m = textureSampleLevel(mask_tex, lin_sampler, in.uv, 0.0).r;
    if (u.params.x > 0.5) {
        return vec4<f32>(fx.rgb, fx.a * m);
    }
    return mix(orig, fx, clamp(m * u.params.y, 0.0, 1.0));
}
"#;

const MIX_TRANSITION_WGSL: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = positions[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

struct TransitionUniforms {
    frame_info: vec4<f32>,
    control: vec4<f32>,
    color: vec4<f32>,
    p0: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: TransitionUniforms;
@group(0) @binding(1) var tex_a: texture_2d<f32>;
@group(0) @binding(2) var tex_b: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

@fragment
fn fs_transition(in: VsOut) -> @location(0) vec4<f32> {
    let a = textureSampleLevel(tex_a, lin_sampler, in.uv, 0.0);
    let b = textureSampleLevel(tex_b, lin_sampler, in.uv, 0.0);
    return mix(a, b, clamp(u.control.x, 0.0, 1.0));
}
"#;

/// Identifies the active hardware or software Vulkan/Metal/DX12 adapter initialized by `wgpu`.
#[derive(Debug, Clone)]
pub struct GpuAdapterInfo {
    pub name: String,
    pub backend: String,
    pub device_type: String,
}

struct CachedGpuTexture {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

struct StackPassInput<'a> {
    src_view: &'a wgpu::TextureView,
    width: u32,
    height: u32,
    frame_index: u64,
    color_grade: Option<&'a ColorGradeSpec>,
    effects: &'a [EffectInstance],
}

struct MaskBlendPass<'a> {
    orig_view: &'a wgpu::TextureView,
    fx_view: &'a wgpu::TextureView,
    mask_view: &'a wgpu::TextureView,
    dst_view: &'a wgpu::TextureView,
    mode: f32,
    opacity: f32,
}

/// Headless linear-light FP16 (`Rgba16Float`) compositor running on `wgpu` + WGSL.
pub struct GpuCompositor {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: GpuAdapterInfo,
    composite_bgl: wgpu::BindGroupLayout,
    composite_pipeline: wgpu::RenderPipeline,
    present_bgl: wgpu::BindGroupLayout,
    present_pipeline: wgpu::RenderPipeline,
    effect_bgl: wgpu::BindGroupLayout,
    effect_layout: wgpu::PipelineLayout,
    effect_pipelines: HashMap<(String, u64), wgpu::RenderPipeline>,
    transition_bgl: wgpu::BindGroupLayout,
    transition_layout: wgpu::PipelineLayout,
    transition_pipelines: HashMap<(String, u64), wgpu::RenderPipeline>,
    mix_transition_pipeline: wgpu::RenderPipeline,
    mask_blend_bgl: wgpu::BindGroupLayout,
    mask_blend_pipeline: wgpu::RenderPipeline,
    color_grade_bgl: wgpu::BindGroupLayout,
    color_grade_pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    texture_pool: BoundedTexturePool<CachedGpuTexture>,
}

impl GpuCompositor {
    /// Initializes a headless `wgpu` device, preferring hardware GPUs and falling back to
    /// software Vulkan/DX12/Metal adapters (e.g. Mesa Lavapipe on headless Linux).
    pub fn new(texture_pool_max_bytes: usize) -> Result<Self, RenderError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(async {
            if let Some(hw) = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: None,
                    force_fallback_adapter: false,
                })
                .await
            {
                return Some(hw);
            }
            instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: None,
                    force_fallback_adapter: true,
                })
                .await
        })
        .ok_or(RenderError::NoGpuAdapter)?;

        let info = adapter.get_info();
        let adapter_info = GpuAdapterInfo {
            name: info.name,
            backend: format!("{:?}", info.backend),
            device_type: format!("{:?}", info.device_type),
        };

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("cut-render-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| RenderError::GpuInitFailed(e.to_string()))?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cut-compositor-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("compositor.wgsl").into()),
        });

        let composite_bgl = create_5_binding_bgl(&device, "cut-composite-bgl");
        let composite_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cut-composite-layout"),
            bind_group_layouts: &[&composite_bgl],
            push_constant_ranges: &[],
        });
        let composite_pipeline = create_fullscreen_pipeline(
            &device,
            "cut-composite-pipeline",
            &composite_layout,
            &shader,
            "fs_composite",
            wgpu::TextureFormat::Rgba16Float,
        );

        let present_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cut-present-bgl"),
            entries: &[tex_2d_entry(0, true), sampler_entry(1)],
        });
        let present_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cut-present-layout"),
            bind_group_layouts: &[&present_bgl],
            push_constant_ranges: &[],
        });
        let present_pipeline = create_fullscreen_pipeline(
            &device,
            "cut-present-pipeline",
            &present_layout,
            &shader,
            "fs_present",
            wgpu::TextureFormat::Rgba8Unorm,
        );

        // Effect plugin pipeline layout (bindings: 0=EffectUniforms, 1=src_tex, 2=orig_tex, 3=sampler).
        let effect_bgl = create_4_binding_bgl(&device, "cut-effect-bgl");
        let effect_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cut-effect-layout"),
            bind_group_layouts: &[&effect_bgl],
            push_constant_ranges: &[],
        });

        // Transition pipeline layout (bindings: 0=TransitionUniforms, 1=tex_a, 2=tex_b, 3=sampler).
        let transition_bgl = create_4_binding_bgl(&device, "cut-transition-bgl");
        let transition_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cut-transition-layout"),
            bind_group_layouts: &[&transition_bgl],
            push_constant_ranges: &[],
        });
        let mix_transition_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cut-mix-transition-wgsl"),
            source: wgpu::ShaderSource::Wgsl(MIX_TRANSITION_WGSL.into()),
        });
        let mix_transition_pipeline = create_fullscreen_pipeline(
            &device,
            "cut-mix-transition-pipeline",
            &transition_layout,
            &mix_transition_shader,
            "fs_transition",
            wgpu::TextureFormat::Rgba16Float,
        );

        // Mask blend pipeline (bindings: 0=MaskUniforms, 1=orig_tex, 2=fx_tex, 3=mask_tex, 4=sampler).
        let mask_blend_bgl = create_5_binding_bgl(&device, "cut-mask-blend-bgl");
        let mask_blend_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cut-mask-blend-layout"),
            bind_group_layouts: &[&mask_blend_bgl],
            push_constant_ranges: &[],
        });
        let mask_blend_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cut-mask-blend-wgsl"),
            source: wgpu::ShaderSource::Wgsl(MASK_BLEND_WGSL.into()),
        });
        let mask_blend_pipeline = create_fullscreen_pipeline(
            &device,
            "cut-mask-blend-pipeline",
            &mask_blend_layout,
            &mask_blend_shader,
            "fs_mask_blend",
            wgpu::TextureFormat::Rgba16Float,
        );

        // Color grading 3D tetrahedral LUT pipeline.
        let color_grade_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cut-color-grade-bgl"),
            entries: &[
                uniform_entry(0),
                tex_2d_entry(1, true),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                sampler_entry(3),
            ],
        });
        let color_grade_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cut-color-grade-layout"),
            bind_group_layouts: &[&color_grade_bgl],
            push_constant_ranges: &[],
        });
        let color_grade_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cut-color-grade-wgsl"),
            source: wgpu::ShaderSource::Wgsl(COLOR_GRADE_WGSL.into()),
        });
        let color_grade_pipeline = create_fullscreen_pipeline(
            &device,
            "cut-color-grade-pipeline",
            &color_grade_layout,
            &color_grade_shader,
            "fs_color_grade",
            wgpu::TextureFormat::Rgba16Float,
        );

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cut-linear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        Ok(Self {
            device,
            queue,
            adapter_info,
            composite_bgl,
            composite_pipeline,
            present_bgl,
            present_pipeline,
            effect_bgl,
            effect_layout,
            effect_pipelines: HashMap::new(),
            transition_bgl,
            transition_layout,
            transition_pipelines: HashMap::new(),
            mix_transition_pipeline,
            mask_blend_bgl,
            mask_blend_pipeline,
            color_grade_bgl,
            color_grade_pipeline,
            sampler,
            texture_pool: BoundedTexturePool::new(texture_pool_max_bytes),
        })
    }

    pub fn adapter_info(&self) -> &GpuAdapterInfo {
        &self.adapter_info
    }

    pub fn pool_stats(&self) -> PoolStats {
        self.texture_pool.stats()
    }

    fn ensure_effect_pipeline(&mut self, effect_id: &str, revision: u64, wgsl: &str) {
        let key = (effect_id.to_string(), revision);
        if self.effect_pipelines.contains_key(&key) {
            return;
        }
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(effect_id),
                source: wgpu::ShaderSource::Wgsl(wgsl.into()),
            });
        let pipeline = create_fullscreen_pipeline(
            &self.device,
            effect_id,
            &self.effect_layout,
            &module,
            "fs_effect",
            wgpu::TextureFormat::Rgba16Float,
        );
        self.effect_pipelines.insert(key, pipeline);
    }

    fn ensure_transition_pipeline(&mut self, transition_id: &str, revision: u64, wgsl: &str) {
        let key = (transition_id.to_string(), revision);
        if self.transition_pipelines.contains_key(&key) {
            return;
        }
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(transition_id),
                source: wgpu::ShaderSource::Wgsl(wgsl.into()),
            });
        let pipeline = create_fullscreen_pipeline(
            &self.device,
            transition_id,
            &self.transition_layout,
            &module,
            "fs_transition",
            wgpu::TextureFormat::Rgba16Float,
        );
        self.transition_pipelines.insert(key, pipeline);
    }

    fn upload_or_fetch_texture(&mut self, src: &ResolvedSourceFrame) -> wgpu::TextureView {
        let key = TextureKey {
            asset_id: src.asset_id.clone(),
            source_frame: src.source_frame,
            width: src.buffer.width,
            height: src.buffer.height,
        };
        if let Some(cached) = self.texture_pool.get(&key) {
            return cached.view.clone();
        }

        let (srgb_lut, alpha_lut) = fp16_upload_luts();
        let pixel_count = (src.buffer.width as usize) * (src.buffer.height as usize);
        let mut fp16_bytes = Vec::with_capacity(pixel_count * 8);
        for px in src.buffer.rgba.as_chunks::<4>().0 {
            fp16_bytes.extend_from_slice(&srgb_lut[usize::from(px[0])]);
            fp16_bytes.extend_from_slice(&srgb_lut[usize::from(px[1])]);
            fp16_bytes.extend_from_slice(&srgb_lut[usize::from(px[2])]);
            fp16_bytes.extend_from_slice(&alpha_lut[usize::from(px[3])]);
        }

        let size = wgpu::Extent3d {
            width: src.buffer.width,
            height: src.buffer.height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cut-source-tex"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &fp16_bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(src.buffer.width * 8),
                rows_per_image: Some(src.buffer.height),
            },
            size,
        );

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let byte_size = fp16_bytes.len();
        self.texture_pool.insert(
            key,
            byte_size,
            CachedGpuTexture {
                _texture: texture,
                view: view.clone(),
            },
        );
        view
    }

    fn upload_mask_texture(
        &self,
        mask: &[f32],
        width: u32,
        height: u32,
        owned_textures: &mut Vec<wgpu::Texture>,
    ) -> wgpu::TextureView {
        let mut rgba = Vec::with_capacity((width as usize) * (height as usize) * 4);
        for &m in mask {
            let v = (m.clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba.extend_from_slice(&[v, v, v, 255]);
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cut-mask-tex"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            size,
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        owned_textures.push(tex);
        view
    }

    fn create_fp16_target(
        &self,
        label: &str,
        size: wgpu::Extent3d,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (tex, view)
    }

    fn run_mask_blend_pass(&self, encoder: &mut wgpu::CommandEncoder, params: &MaskBlendPass<'_>) {
        let u_bytes = encode_f32x4([params.mode, params.opacity, 0.0, 0.0]);
        let u_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cut-mask-uniform"),
            size: u_bytes.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&u_buf, 0, &u_bytes);
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cut-mask-blend-bg"),
            layout: &self.mask_blend_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: u_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(params.orig_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(params.fx_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(params.mask_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cut-mask-blend-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: params.dst_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.mask_blend_pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }

    fn run_grade_and_effects_stack(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        input: &StackPassInput<'_>,
        registry: &EffectRegistry,
        owned_textures: &mut Vec<wgpu::Texture>,
    ) -> wgpu::TextureView {
        let fx_size = wgpu::Extent3d {
            width: input.width,
            height: input.height,
            depth_or_array_layers: 1,
        };
        let (t0, v0) = self.create_fp16_target("cut-fx-scratch-0", fx_size);
        let (t1, v1) = self.create_fp16_target("cut-fx-scratch-1", fx_size);
        let (t2, v2) = self.create_fp16_target("cut-fx-scratch-2", fx_size);
        owned_textures.push(t0);
        owned_textures.push(t1);
        owned_textures.push(t2);
        let scratch_views = [v0, v1, v2];
        let mut cur_scratch: Option<usize> = None;

        if let Some(grade) = input.color_grade {
            let lut = bake_color_grade_lut3d(grade, 33);
            let lut_n = 33u32;
            let mut lut_rgba = Vec::with_capacity((lut_n * lut_n * lut_n * 16) as usize);
            for rgb in &lut.data {
                lut_rgba.extend_from_slice(&rgb[0].to_le_bytes());
                lut_rgba.extend_from_slice(&rgb[1].to_le_bytes());
                lut_rgba.extend_from_slice(&rgb[2].to_le_bytes());
                lut_rgba.extend_from_slice(&1.0f32.to_le_bytes());
            }
            let lut_extent = wgpu::Extent3d {
                width: lut_n,
                height: lut_n,
                depth_or_array_layers: lut_n,
            };
            let lut_tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("cut-color-grade-lut3d"),
                size: lut_extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &lut_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &lut_rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(lut_n * 16),
                    rows_per_image: Some(lut_n),
                },
                lut_extent,
            );
            let lut_view = lut_tex.create_view(&wgpu::TextureViewDescriptor::default());
            owned_textures.push(lut_tex);

            let lut_u_bytes = encode_f32x4([lut_n as f32, 1.0, 0.0, 0.0]);
            let lut_u_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cut-lut-uniform"),
                size: lut_u_bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&lut_u_buf, 0, &lut_u_bytes);

            let src_v = match cur_scratch {
                Some(i) => &scratch_views[i],
                None => input.src_view,
            };
            let dst_idx = next_scratch_slot(cur_scratch, None);
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cut-color-grade-bg"),
                layout: &self.color_grade_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: lut_u_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(src_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&lut_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("cut-color-grade-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &scratch_views[dst_idx],
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                });
                pass.set_pipeline(&self.color_grade_pipeline);
                pass.set_bind_group(0, &bg, &[]);
                pass.draw(0..3, 0..1);
            }
            cur_scratch = Some(dst_idx);
        }

        for fx in input.effects {
            if !fx.enabled || fx.mix <= 1e-6 {
                continue;
            }
            let Some(reg_fx) = registry.get(&fx.effect_id) else {
                continue;
            };
            let Some(pipeline) = self
                .effect_pipelines
                .get(&(fx.effect_id.clone(), reg_fx.revision))
            else {
                continue;
            };
            let packed = registry.pack_params(&fx.effect_id, &fx.params);
            let passes = reg_fx.manifest.passes.clamp(1, 2);
            let orig_slot = cur_scratch;

            if passes == 1 {
                let dst_idx = next_scratch_slot(orig_slot, None);
                let src_v = match orig_slot {
                    Some(i) => &scratch_views[i],
                    None => input.src_view,
                };
                self.draw_effect_pass(
                    encoder,
                    pipeline,
                    src_v,
                    src_v,
                    &scratch_views[dst_idx],
                    encode_effect_uniforms(
                        input.width,
                        input.height,
                        input.frame_index,
                        0.0,
                        fx.mix as f32,
                        packed,
                    ),
                );
                cur_scratch = Some(dst_idx);
            } else {
                let mid_idx = next_scratch_slot(orig_slot, None);
                let dst_idx = next_scratch_slot(orig_slot, Some(mid_idx));
                let orig_v = match orig_slot {
                    Some(i) => &scratch_views[i],
                    None => input.src_view,
                };
                self.draw_effect_pass(
                    encoder,
                    pipeline,
                    orig_v,
                    orig_v,
                    &scratch_views[mid_idx],
                    encode_effect_uniforms(
                        input.width,
                        input.height,
                        input.frame_index,
                        0.0,
                        fx.mix as f32,
                        packed,
                    ),
                );
                self.draw_effect_pass(
                    encoder,
                    pipeline,
                    &scratch_views[mid_idx],
                    orig_v,
                    &scratch_views[dst_idx],
                    encode_effect_uniforms(
                        input.width,
                        input.height,
                        input.frame_index,
                        1.0,
                        fx.mix as f32,
                        packed,
                    ),
                );
                cur_scratch = Some(dst_idx);
            }
        }

        match cur_scratch {
            Some(i) => scratch_views[i].clone(),
            None => input.src_view.clone(),
        }
    }

    fn draw_effect_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        src_view: &wgpu::TextureView,
        orig_view: &wgpu::TextureView,
        dst_view: &wgpu::TextureView,
        u_bytes: [u8; 64],
    ) {
        let u_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cut-fx-uniform"),
            size: u_bytes.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&u_buf, 0, &u_bytes);
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cut-fx-bg"),
            layout: &self.effect_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: u_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(orig_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cut-fx-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }

    fn draw_transition_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        view_a: &wgpu::TextureView,
        view_b: &wgpu::TextureView,
        dst_view: &wgpu::TextureView,
        u_bytes: [u8; 64],
    ) {
        let u_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cut-transition-uniform"),
            size: u_bytes.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&u_buf, 0, &u_bytes);
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cut-transition-bg"),
            layout: &self.transition_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: u_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view_a),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(view_b),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cut-transition-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }

    fn present_and_readback(
        &self,
        mut encoder: wgpu::CommandEncoder,
        final_linear_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        owned_textures: Vec<wgpu::Texture>,
    ) -> Result<FrameBuffer, RenderError> {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let out_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cut-srgb-out"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let out_view = out_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let present_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cut-present-bg"),
            layout: &self.present_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(final_linear_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cut-present-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &out_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.present_pipeline);
            pass.set_bind_group(0, &present_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        let unpadded_bytes_per_row = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let readback_size = u64::from(padded_bytes_per_row) * u64::from(height);

        let readback_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cut-readback-buf"),
            size: readback_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &out_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback_buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            size,
        );

        self.queue.submit(std::iter::once(encoder.finish()));
        drop(owned_textures);

        let slice = readback_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|e| RenderError::ReadbackFailed(e.to_string()))?
            .map_err(|e| RenderError::ReadbackFailed(format!("{e:?}")))?;

        let mapped = slice.get_mapped_range();
        let mut rgba = Vec::with_capacity((unpadded_bytes_per_row * height) as usize);
        for row in 0..height {
            let start = (row * padded_bytes_per_row) as usize;
            let end = start + unpadded_bytes_per_row as usize;
            rgba.extend_from_slice(&mapped[start..end]);
        }
        drop(mapped);
        readback_buf.unmap();

        Ok(FrameBuffer {
            width,
            height,
            rgba,
        })
    }

    /// Executes a direct GPU WGSL transition between `a` and `b` at `progress` in `[0, 1]`.
    pub(crate) fn render_transition_pair(
        &mut self,
        a: &ResolvedSourceFrame,
        b: &ResolvedSourceFrame,
        transition: &Transition,
        progress: f32,
        frame_index: u64,
        transition_registry: &TransitionRegistry,
    ) -> Result<FrameBuffer, RenderError> {
        let width = a.buffer.width;
        let height = a.buffer.height;
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };

        let pipeline_key = transition_shader_id(transition).and_then(|id| {
            let reg = transition_registry.get(id)?;
            self.ensure_transition_pipeline(id, reg.revision, &reg.wgsl);
            Some((id.to_string(), reg.revision))
        });

        let view_a = self.upload_or_fetch_texture(a);
        let view_b = self.upload_or_fetch_texture(b);
        let (dst_tex, dst_view) = self.create_fp16_target("cut-tr-out", size);

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("cut-transition-pair-encoder"),
            });

        let effective_progress = match transition.kind {
            TransitionKind::None | TransitionKind::Cut => {
                if progress < 0.5 {
                    0.0
                } else {
                    1.0
                }
            }
            _ => progress.clamp(0.0, 1.0),
        };
        let u_bytes =
            encode_transition_uniforms(width, height, frame_index, transition, effective_progress);

        let pipeline = pipeline_key
            .as_ref()
            .and_then(|k| self.transition_pipelines.get(k))
            .unwrap_or(&self.mix_transition_pipeline);

        self.draw_transition_pass(&mut encoder, pipeline, &view_a, &view_b, &dst_view, u_bytes);

        self.present_and_readback(encoder, &dst_view, width, height, vec![dst_tex])
    }

    /// Executes the linear-light FP16 (`Rgba16Float`) ping-pong render graph on the GPU
    /// (including per-clip 3D LUT color grading, ordered WGSL effect stacks, masks,
    /// adjustment layers, and WGSL transitions) and reads back an sRGB `Rgba8Unorm` framebuffer.
    pub(crate) fn render_layers(
        &mut self,
        width: u32,
        height: u32,
        layers: &[RenderLayer],
        registry: &EffectRegistry,
        transition_registry: &TransitionRegistry,
    ) -> Result<FrameBuffer, RenderError> {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };

        let (_ping_tex, ping_view) = self.create_fp16_target("cut-fp16-ping", size);
        let (_pong_tex, pong_view) = self.create_fp16_target("cut-fp16-pong", size);

        let mut uploaded_views: Vec<(
            wgpu::TextureView,
            wgpu::TextureView,
            Option<wgpu::TextureView>,
        )> = Vec::with_capacity(layers.len());
        for layer in layers {
            for fx in &layer.effects {
                if fx.enabled && fx.mix > 1e-6 {
                    if let Some(reg_fx) = registry.get(&fx.effect_id) {
                        self.ensure_effect_pipeline(&fx.effect_id, reg_fx.revision, &reg_fx.wgsl);
                    }
                }
            }
            if let Some(ref tr) = layer.transition_overlay {
                if let Some(id) = transition_shader_id(&tr.transition) {
                    if let Some(reg) = transition_registry.get(id) {
                        self.ensure_transition_pipeline(id, reg.revision, &reg.wgsl);
                    }
                }
            }
            let view_a = self.upload_or_fetch_texture(&layer.source_a);
            let view_b = match &layer.source_b {
                Some(b) => self.upload_or_fetch_texture(b),
                None => view_a.clone(),
            };
            let view_tr_b = layer
                .transition_overlay
                .as_ref()
                .map(|tr| self.upload_or_fetch_texture(&tr.source_b));
            uploaded_views.push((view_a, view_b, view_tr_b));
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("cut-render-encoder"),
            });

        // Clear initial linear FP16 canvas to opaque black (0, 0, 0, 1).
        {
            let _clear_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cut-clear-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &ping_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
        }

        let mut owned_textures: Vec<wgpu::Texture> = Vec::new();
        let mut current_is_ping = true;

        for (layer, (raw_view_a, view_b, view_tr_b)) in layers.iter().zip(uploaded_views.iter()) {
            let has_active_fx = layer
                .effects
                .iter()
                .any(|e| e.enabled && e.mix > 1e-6 && registry.get(&e.effect_id).is_some());
            let needs_stack = layer.color_grade.is_some() || has_active_fx;

            let (dst_read_view, dst_write_view) = if current_is_ping {
                (&ping_view, &pong_view)
            } else {
                (&pong_view, &ping_view)
            };

            if layer.is_adjustment {
                if !needs_stack {
                    continue;
                }
                let adjusted_view = self.run_grade_and_effects_stack(
                    &mut encoder,
                    &StackPassInput {
                        src_view: dst_read_view,
                        width,
                        height,
                        frame_index: layer.frame_index,
                        color_grade: layer.color_grade.as_ref(),
                        effects: &layer.effects,
                    },
                    registry,
                    &mut owned_textures,
                );
                let combined_mask: Vec<f32> = match (&layer.effect_mask, &layer.alpha_mask) {
                    (Some(em), Some(am)) => em.iter().zip(am.iter()).map(|(a, b)| a * b).collect(),
                    (Some(em), None) => em.clone(),
                    (None, Some(am)) => am.clone(),
                    (None, None) => vec![1.0; (width * height) as usize],
                };
                let mask_view =
                    self.upload_mask_texture(&combined_mask, width, height, &mut owned_textures);
                self.run_mask_blend_pass(
                    &mut encoder,
                    &MaskBlendPass {
                        orig_view: dst_read_view,
                        fx_view: &adjusted_view,
                        mask_view: &mask_view,
                        dst_view: dst_write_view,
                        mode: 0.0,
                        opacity: layer.effective_opacity,
                    },
                );
                current_is_ping = !current_is_ping;
                continue;
            }

            let src_w = layer.source_a.buffer.width;
            let src_h = layer.source_a.buffer.height;
            let src_size = wgpu::Extent3d {
                width: src_w,
                height: src_h,
                depth_or_array_layers: 1,
            };

            // Step 1: Optional WGSL transition pass between source A and transition source B.
            let base_view_a =
                if let (Some(ref tr), Some(vb)) = (&layer.transition_overlay, view_tr_b) {
                    let (tr_tex, tr_view) = self.create_fp16_target("cut-layer-tr", src_size);
                    owned_textures.push(tr_tex);
                    let pipeline = transition_shader_id(&tr.transition)
                        .and_then(|id| {
                            let rev = transition_registry.get(id)?.revision;
                            self.transition_pipelines.get(&(id.to_string(), rev))
                        })
                        .unwrap_or(&self.mix_transition_pipeline);
                    let u_bytes = encode_transition_uniforms(
                        src_w,
                        src_h,
                        layer.frame_index,
                        &tr.transition,
                        tr.progress,
                    );
                    self.draw_transition_pass(
                        &mut encoder,
                        pipeline,
                        raw_view_a,
                        vb,
                        &tr_view,
                        u_bytes,
                    );
                    tr_view
                } else {
                    raw_view_a.clone()
                };

            // Step 2: Color grade + ordered effect stack (honoring effect_mask when present).
            let mut final_view_a = if !needs_stack {
                base_view_a.clone()
            } else {
                let fx_view = self.run_grade_and_effects_stack(
                    &mut encoder,
                    &StackPassInput {
                        src_view: &base_view_a,
                        width: src_w,
                        height: src_h,
                        frame_index: layer.frame_index,
                        color_grade: layer.color_grade.as_ref(),
                        effects: &layer.effects,
                    },
                    registry,
                    &mut owned_textures,
                );
                if let Some(ref em) = layer.effect_mask {
                    let mask_view = self.upload_mask_texture(em, src_w, src_h, &mut owned_textures);
                    let (m_tex, m_view) = self.create_fp16_target("cut-fx-masked", src_size);
                    owned_textures.push(m_tex);
                    self.run_mask_blend_pass(
                        &mut encoder,
                        &MaskBlendPass {
                            orig_view: &base_view_a,
                            fx_view: &fx_view,
                            mask_view: &mask_view,
                            dst_view: &m_view,
                            mode: 0.0,
                            opacity: 1.0,
                        },
                    );
                    m_view
                } else {
                    fx_view
                }
            };

            // Step 3: Clip alpha cutout mask (for masks with effects_only == false).
            if let Some(ref am) = layer.alpha_mask {
                let mask_view = self.upload_mask_texture(am, src_w, src_h, &mut owned_textures);
                let (c_tex, c_view) = self.create_fp16_target("cut-alpha-masked", src_size);
                owned_textures.push(c_tex);
                self.run_mask_blend_pass(
                    &mut encoder,
                    &MaskBlendPass {
                        orig_view: &final_view_a,
                        fx_view: &final_view_a,
                        mask_view: &mask_view,
                        dst_view: &c_view,
                        mode: 1.0,
                        opacity: 1.0,
                    },
                );
                final_view_a = c_view;
            }

            // Step 4: Composite transformed layer onto ping-pong canvas.
            let uniform_bytes = encode_layer_uniforms(layer);
            let uniform_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cut-layer-uniform"),
                size: uniform_bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&uniform_buf, 0, &uniform_bytes);

            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cut-composite-bg"),
                layout: &self.composite_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(dst_read_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&final_view_a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(view_b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("cut-layer-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: dst_write_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                });
                pass.set_pipeline(&self.composite_pipeline);
                pass.set_bind_group(0, &bg, &[]);
                pass.draw(0..3, 0..1);
            }

            current_is_ping = !current_is_ping;
        }

        let final_linear_view = if current_is_ping {
            &ping_view
        } else {
            &pong_view
        };

        self.present_and_readback(encoder, final_linear_view, width, height, owned_textures)
    }
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn tex_2d_entry(binding: u32, filterable: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn create_4_binding_bgl(device: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[
            uniform_entry(0),
            tex_2d_entry(1, true),
            tex_2d_entry(2, true),
            sampler_entry(3),
        ],
    })
}

fn create_5_binding_bgl(device: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[
            uniform_entry(0),
            tex_2d_entry(1, true),
            tex_2d_entry(2, true),
            tex_2d_entry(3, true),
            sampler_entry(4),
        ],
    })
}

fn create_fullscreen_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    fragment_entry: &str,
    target_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_fullscreen"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    })
}

fn next_scratch_slot(avoid_a: Option<usize>, avoid_b: Option<usize>) -> usize {
    for candidate in 0..3 {
        if avoid_a != Some(candidate) && avoid_b != Some(candidate) {
            return candidate;
        }
    }
    0
}

fn encode_f32x4(v: [f32; 4]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (i, f) in v.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&f.to_le_bytes());
    }
    out
}

/// Safe, zero-unsafe serialization of `TransitionUniforms` (4 x vec4<f32> = 64 bytes).
fn encode_transition_uniforms(
    width: u32,
    height: u32,
    frame_index: u64,
    transition: &Transition,
    progress: f32,
) -> [u8; 64] {
    let aspect = (width.max(1) as f32 / height.max(1) as f32).max(0.1);
    let ang = (transition.angle_deg as f32).to_radians();
    let shape_id = match transition.shape {
        ShapeRevealKind::Circle => 0.0,
        ShapeRevealKind::Diamond => 1.0,
        ShapeRevealKind::Heart => 2.0,
        ShapeRevealKind::Star => 3.0,
    };
    let soft = transition.params.get("softness").copied().unwrap_or(0.02) as f32;
    let p0_x = transition.params.values().next().copied().unwrap_or(0.0) as f32;
    let floats: [f32; 16] = [
        width as f32,
        height as f32,
        frame_index as f32,
        aspect,
        progress.clamp(0.0, 1.0),
        ang,
        shape_id,
        soft,
        srgb_to_linear(transition.color[0] as f32),
        srgb_to_linear(transition.color[1] as f32),
        srgb_to_linear(transition.color[2] as f32),
        transition.color[3] as f32,
        p0_x,
        0.0,
        0.0,
        0.0,
    ];
    let mut bytes = [0u8; 64];
    for (idx, f) in floats.iter().enumerate() {
        bytes[idx * 4..idx * 4 + 4].copy_from_slice(&f.to_le_bytes());
    }
    bytes
}

/// Safe, zero-unsafe serialization of `EffectUniforms` (4 x vec4<f32> = 64 bytes).
fn encode_effect_uniforms(
    width: u32,
    height: u32,
    frame_index: u64,
    pass_index: f32,
    mix: f32,
    p: [f32; 8],
) -> [u8; 64] {
    let floats: [f32; 16] = [
        width as f32,
        height as f32,
        frame_index as f32,
        pass_index,
        mix.clamp(0.0, 1.0),
        0.0,
        0.0,
        0.0,
        p[0],
        p[1],
        p[2],
        p[3],
        p[4],
        p[5],
        p[6],
        p[7],
    ];
    let mut bytes = [0u8; 64];
    for (idx, f) in floats.iter().enumerate() {
        bytes[idx * 4..idx * 4 + 4].copy_from_slice(&f.to_le_bytes());
    }
    bytes
}

/// Safe, zero-unsafe serialization of `LayerUniforms` (5 x vec4<f32> = 80 bytes).
fn encode_layer_uniforms(layer: &RenderLayer) -> [u8; 80] {
    let rows = mat3_to_wgsl_rows(layer.inv_homography);
    let floats: [f32; 20] = [
        rows[0][0],
        rows[0][1],
        rows[0][2],
        rows[0][3],
        rows[1][0],
        rows[1][1],
        rows[1][2],
        rows[1][3],
        rows[2][0],
        rows[2][1],
        rows[2][2],
        rows[2][3],
        layer.effective_opacity,
        blend_mode_index(layer.blend_mode) as f32,
        layer.motion_blur_samples as f32,
        layer.frame_blend_weight,
        layer.shutter_delta.x,
        layer.shutter_delta.y,
        0.0,
        0.0,
    ];
    let mut bytes = [0u8; 80];
    for (idx, f) in floats.iter().enumerate() {
        let b = f.to_le_bytes();
        bytes[idx * 4..idx * 4 + 4].copy_from_slice(&b);
    }
    bytes
}

/// Converts a normalized `[0.0, 1.0]` `f32` value to IEEE-754 binary16 (FP16) bits
/// using round-to-nearest-even without unsafe code.
fn f32_to_f16_bits(val: f32) -> u16 {
    let x = val.clamp(0.0, 1.0);
    if x == 0.0 {
        return 0;
    }
    if x >= 1.0 {
        return 0x3c00;
    }
    let bits = x.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32 - 127;
    let mant = bits & 0x007f_ffff;
    if exp < -14 {
        return (x * 16_777_216.0).round().clamp(0.0, 1023.0) as u16;
    }
    let mut h_exp = (exp + 15) as u32;
    let mut h_mant = mant >> 13;
    let round_bit = (mant >> 12) & 1;
    let sticky = (mant & 0x0fff) != 0;
    if round_bit == 1 && (sticky || (h_mant & 1) == 1) {
        h_mant += 1;
        if h_mant == 0x0400 {
            h_mant = 0;
            h_exp += 1;
        }
    }
    ((h_exp << 10) | h_mant) as u16
}

type Fp16LutPair = ([[u8; 2]; 256], [[u8; 2]; 256]);

fn fp16_upload_luts() -> &'static Fp16LutPair {
    static LUTS: OnceLock<Fp16LutPair> = OnceLock::new();
    LUTS.get_or_init(|| {
        let mut srgb = [[0u8; 2]; 256];
        let mut alpha = [[0u8; 2]; 256];
        for i in 0..256 {
            srgb[i] = f32_to_f16_bits(srgb_u8_to_linear(i as u8)).to_le_bytes();
            alpha[i] = f32_to_f16_bits(i as f32 / 255.0).to_le_bytes();
        }
        (srgb, alpha)
    })
}
