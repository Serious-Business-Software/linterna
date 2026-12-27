//! Real-Time Neural Rendering / Image-Space Refinement Pipeline (MRT G-Buffer + Temporal
//! Motion-Vector Neural Radiance Cache + AI Ray Reconstruction + Split-Screen Comparison).
//! `#![forbid(unsafe_code)]`.

use super::nanite::{NANITE_VERT_ATTRS, NaniteFrameBatch, NanitePipes3d, NaniteVertex3d};
use crate::gpu::Gpu;
use game::d3::NeuralRefine3d;
use std::collections::HashMap;
use std::mem::size_of;
use wgpu::{
    BindGroup, BindGroupEntry as Bge, BindGroupLayout, Buffer, BufferUsages as Usages,
    PipelineLayoutDescriptor, ShaderStages as Stages, Texture, TextureFormat, TextureUsages,
    TextureView,
};

pub const NANITE_GBUF_WGSL: &str = include_str!("nanite_gbuf.wgsl");
pub const NEURAL_SKY_WGSL: &str = include_str!("neural_sky.wgsl");
pub const NEURAL_REFINE_WGSL: &str = include_str!("neural_refine.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct NeuralUniform3d {
    pub params: [f32; 4], // (split_x, bounce_strength, detail_strength, temporal_weight)
    pub extra: [f32; 4],  // (debug_view, frame_index, vp_w, vp_h)
    pub cam_eye: [f32; 4], // (eye_x % 256, eye_y % 256, eye_z % 256, 0)
}

pub struct NeuralTargets {
    pub size: [u32; 2],
    pub base_color: (Texture, TextureView),
    pub normal_rough: [(Texture, TextureView); 2],
    pub motion_depth: [(Texture, TextureView); 2],
    pub radiance_hist: [(Texture, TextureView); 2],
    pub restir_direct: [(Texture, TextureView); 2],
    pub albedo_mat: (Texture, TextureView),
    pub refine_groups: [BindGroup; 2],
}

pub struct NeuralPipes3d {
    pub sky_pipe: wgpu::RenderPipeline,
    pub gbuf_cull: wgpu::RenderPipeline,
    pub gbuf_nocull: wgpu::RenderPipeline,
    pub refine_pipe: wgpu::RenderPipeline,
    refine_layout: BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform_buf: Buffer,
    pub targets: Option<NeuralTargets>,
    pub ping: usize,
    pub frame_index: u32,
    pub prev_view_proj: Option<[[f32; 4]; 4]>,
    pub prev_models: HashMap<u32, [[f32; 4]; 4]>,
}

fn make_tex(
    gpu: &Gpu,
    size: [u32; 2],
    format: TextureFormat,
    label: &str,
) -> (Texture, TextureView) {
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size[0].max(1),
            height: size[1].max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    (tex, view)
}

impl NeuralPipes3d {
    pub fn new(
        gpu: &Gpu,
        frame_layout: &BindGroupLayout,
        nanite_draw_layout: &BindGroupLayout,
        shadow_layout: &BindGroupLayout,
        hdr_format: TextureFormat,
    ) -> Self {
        let dev = &gpu.device;
        let sky_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("neural_sky_wgsl"),
            source: wgpu::ShaderSource::Wgsl(NEURAL_SKY_WGSL.into()),
        });
        let gbuf_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("nanite_gbuf_wgsl"),
            source: wgpu::ShaderSource::Wgsl(NANITE_GBUF_WGSL.into()),
        });
        let ref_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("neural_refine_wgsl"),
            source: wgpu::ShaderSource::Wgsl(NEURAL_REFINE_WGSL.into()),
        });

        let gbuf_targets = [
            Some(wgpu::ColorTargetState {
                format: hdr_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            }),
            Some(wgpu::ColorTargetState {
                format: TextureFormat::Rgba16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            }),
            Some(wgpu::ColorTargetState {
                format: TextureFormat::Rgba16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            }),
            Some(wgpu::ColorTargetState {
                format: TextureFormat::Rgba8Unorm,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            }),
        ];

        let sky_pl = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("neural_sky_pl"),
            bind_group_layouts: &[Some(frame_layout)],
            immediate_size: 0,
        });
        let sky_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("neural_sky_pipe"),
            layout: Some(&sky_pl),
            vertex: wgpu::VertexState {
                module: &sky_sh,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_sh,
                entry_point: Some("fs_main"),
                targets: &gbuf_targets,
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: TextureFormat::Depth24Plus,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let gbuf_pl = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("nanite_gbuf_pl"),
            bind_group_layouts: &[
                Some(frame_layout),
                Some(nanite_draw_layout),
                Some(shadow_layout),
            ],
            immediate_size: 0,
        });
        let vbuf_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<NaniteVertex3d>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &NANITE_VERT_ATTRS,
        };
        let make_gbuf = |cull: Option<wgpu::Face>, label: &'static str| {
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&gbuf_pl),
                vertex: wgpu::VertexState {
                    module: &gbuf_sh,
                    entry_point: Some("vs_main"),
                    buffers: &[Some(vbuf_layout.clone())],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &gbuf_sh,
                    entry_point: Some("fs_main"),
                    targets: &gbuf_targets,
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: TextureFormat::Depth24Plus,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let gbuf_cull = make_gbuf(Some(wgpu::Face::Back), "nanite_gbuf_cull");
        let gbuf_nocull = make_gbuf(None, "nanite_gbuf_nocull");

        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: Stages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let refine_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("neural_refine_bgl"),
            entries: &[
                tex_entry(0),
                tex_entry(1),
                tex_entry(2),
                tex_entry(3),
                tex_entry(4),
                tex_entry(5),
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: Stages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: Stages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex_entry(8),
            ],
        });
        let refine_pl = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("neural_refine_pl"),
            bind_group_layouts: &[Some(frame_layout), Some(&refine_layout)],
            immediate_size: 0,
        });
        let refine_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("neural_refine_pipe"),
            layout: Some(&refine_pl),
            vertex: wgpu::VertexState {
                module: &ref_sh,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &ref_sh,
                entry_point: Some("fs_main"),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: hdr_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: TextureFormat::Rgba16Float,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("neural_linear_samp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let uniform_buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("neural_ubo"),
            size: size_of::<NeuralUniform3d>() as u64,
            usage: Usages::UNIFORM | Usages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            sky_pipe,
            gbuf_cull,
            gbuf_nocull,
            refine_pipe,
            refine_layout,
            sampler,
            uniform_buf,
            targets: None,
            ping: 0,
            frame_index: 0,
            prev_view_proj: None,
            prev_models: HashMap::new(),
        }
    }

    pub fn ensure_targets(&mut self, gpu: &Gpu, size: [u32; 2], hdr_format: TextureFormat) {
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let base_color = make_tex(gpu, size, hdr_format, "neural_base_color");
        let normal_rough = [
            make_tex(gpu, size, TextureFormat::Rgba16Float, "neural_nr_0"),
            make_tex(gpu, size, TextureFormat::Rgba16Float, "neural_nr_1"),
        ];
        let motion_depth = [
            make_tex(gpu, size, TextureFormat::Rgba16Float, "neural_md_0"),
            make_tex(gpu, size, TextureFormat::Rgba16Float, "neural_md_1"),
        ];
        let radiance_hist = [
            make_tex(gpu, size, TextureFormat::Rgba16Float, "neural_rad_0"),
            make_tex(gpu, size, TextureFormat::Rgba16Float, "neural_rad_1"),
        ];
        let restir_direct = [
            make_tex(gpu, size, TextureFormat::Rgba16Float, "neural_restir_0"),
            make_tex(gpu, size, TextureFormat::Rgba16Float, "neural_restir_1"),
        ];
        let albedo_mat = make_tex(gpu, size, TextureFormat::Rgba8Unorm, "neural_albedo_mat");

        let mk_bg = |curr: usize| {
            let prev = 1 - curr;
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("neural_refine_bg"),
                layout: &self.refine_layout,
                entries: &[
                    Bge {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&base_color.1),
                    },
                    Bge {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&normal_rough[curr].1),
                    },
                    Bge {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&motion_depth[curr].1),
                    },
                    Bge {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&albedo_mat.1),
                    },
                    Bge {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&radiance_hist[prev].1),
                    },
                    Bge {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&motion_depth[prev].1),
                    },
                    Bge {
                        binding: 6,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    Bge {
                        binding: 7,
                        resource: self.uniform_buf.as_entire_binding(),
                    },
                    Bge {
                        binding: 8,
                        resource: wgpu::BindingResource::TextureView(&restir_direct[curr].1),
                    },
                ],
            })
        };
        let refine_groups = [mk_bg(0), mk_bg(1)];
        self.targets = Some(NeuralTargets {
            size,
            base_color,
            normal_rough,
            motion_depth,
            radiance_hist,
            restir_direct,
            albedo_mat,
            refine_groups,
        });
        self.ping = 0;
        self.frame_index = 0;
    }

    pub fn write_uniform(
        &self,
        gpu: &Gpu,
        cfg: NeuralRefine3d,
        vp: [u32; 4],
        cam_eye_mod: [f32; 3],
    ) {
        let fx = |v: fixed::Fx| v.0 as f32 / 65536.0;
        let u = NeuralUniform3d {
            params: [
                fx(cfg.split_x).clamp(0.0, 1.0),
                fx(cfg.bounce_strength).clamp(0.0, 2.5),
                fx(cfg.detail_strength).clamp(0.0, 2.5),
                fx(cfg.temporal_weight).clamp(0.0, 0.94),
            ],
            extra: [
                f32::from(cfg.debug_view),
                self.frame_index as f32,
                (vp[2] as f32).max(1.0),
                (vp[3] as f32).max(1.0),
            ],
            cam_eye: [cam_eye_mod[0], cam_eye_mod[1], cam_eye_mod[2], 0.0],
        };
        gpu.queue
            .write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&u));
    }

    pub fn draw_clusters_gbuf<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        nanite: &'a NanitePipes3d,
        batch: &NaniteFrameBatch,
    ) {
        nanite.draw_main_with_pipes(pass, batch, &self.gbuf_cull, &self.gbuf_nocull);
    }

    pub fn advance_frame(
        &mut self,
        curr_vp: [[f32; 4]; 4],
        curr_models: HashMap<u32, [[f32; 4]; 4]>,
    ) {
        self.ping = 1 - self.ping;
        self.frame_index = self.frame_index.wrapping_add(1);
        self.prev_view_proj = Some(curr_vp);
        self.prev_models = curr_models;
    }
}
