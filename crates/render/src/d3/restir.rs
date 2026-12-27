//! ReSTIR DI (Reservoir-Based Spatiotemporal Importance Resampling) & Naive Many-Light
//! Direct Illumination GPU Pipelines (up to 128 dynamic point lights with soft screen-space shadows).
//! `#![forbid(unsafe_code)]`.

use super::neural::NeuralTargets;
use crate::gpu::Gpu;
use game::d3::{DrawItem3d, DrawList3d, Light3dKind, record_gpu_light_count};
use render_core::frame3d::Frame3d;
use render_core::palette::srgb_to_linear;
use std::mem::size_of;
use wgpu::{
    BindGroup, BindGroupEntry as Bge, BindGroupLayout, Buffer, BufferUsages as Usages,
    PipelineLayoutDescriptor, ShaderStages as Stages, Texture, TextureFormat, TextureUsages,
    TextureView,
};

pub const RESTIR_NAIVE_WGSL: &str = include_str!("restir_naive.wgsl");
pub const RESTIR_TEMPORAL_WGSL: &str = include_str!("restir_temporal.wgsl");
pub const RESTIR_SPATIAL_WGSL: &str = include_str!("restir_spatial.wgsl");
pub const MAX_RESTIR_LIGHTS: usize = 128;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ReStirLightGpu {
    pub pos_range: [f32; 4],
    pub col_intensity: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ReStirLightsUniform3d {
    pub header: [f32; 4], // (light_count, frame_index, vp_w, vp_h)
    pub lights: [ReStirLightGpu; MAX_RESTIR_LIGHTS],
}

pub struct ReStirTargets {
    pub size: [u32; 2],
    pub res_temp: (Texture, TextureView),
    pub res_hist: [(Texture, TextureView); 2],
    pub naive_groups: [BindGroup; 2],
    pub temporal_groups: [BindGroup; 2],
    pub spatial_groups: [BindGroup; 2],
}

pub struct ReStirPipes3d {
    pub naive_pipe: wgpu::RenderPipeline,
    pub temporal_pipe: wgpu::RenderPipeline,
    pub spatial_pipe: wgpu::RenderPipeline,
    naive_layout: BindGroupLayout,
    temporal_layout: BindGroupLayout,
    spatial_layout: BindGroupLayout,
    sampler: wgpu::Sampler,
    lights_buf: Buffer,
    pub targets: Option<ReStirTargets>,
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

impl ReStirPipes3d {
    pub fn new(gpu: &Gpu, frame_layout: &BindGroupLayout) -> Self {
        let dev = &gpu.device;
        let naive_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("restir_naive_wgsl"),
            source: wgpu::ShaderSource::Wgsl(RESTIR_NAIVE_WGSL.into()),
        });
        let temp_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("restir_temporal_wgsl"),
            source: wgpu::ShaderSource::Wgsl(RESTIR_TEMPORAL_WGSL.into()),
        });
        let spat_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("restir_spatial_wgsl"),
            source: wgpu::ShaderSource::Wgsl(RESTIR_SPATIAL_WGSL.into()),
        });

        let tex_ent = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: Stages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let samp_ent = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: Stages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let ubo_ent = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: Stages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };

        let naive_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("restir_naive_bgl"),
            entries: &[tex_ent(0), tex_ent(1), tex_ent(2), samp_ent(3), ubo_ent(4)],
        });
        let temporal_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("restir_temporal_bgl"),
            entries: &[
                tex_ent(0),
                tex_ent(1),
                tex_ent(2),
                tex_ent(3),
                tex_ent(4),
                tex_ent(5),
                samp_ent(6),
                ubo_ent(7),
            ],
        });
        let spatial_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("restir_spatial_bgl"),
            entries: &[
                tex_ent(0),
                tex_ent(1),
                tex_ent(2),
                tex_ent(3),
                tex_ent(4),
                tex_ent(5),
                samp_ent(6),
                ubo_ent(7),
            ],
        });

        let mk_pipe = |label,
                       layout: &BindGroupLayout,
                       sh: &wgpu::ShaderModule,
                       targets: &[Option<wgpu::ColorTargetState>]| {
            let pl = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(frame_layout), Some(layout)],
                immediate_size: 0,
            });
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: sh,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: sh,
                    entry_point: Some("fs_main"),
                    targets,
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };

        let rgba16 = Some(wgpu::ColorTargetState {
            format: TextureFormat::Rgba16Float,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        });
        let naive_pipe = mk_pipe(
            "restir_naive_pipe",
            &naive_layout,
            &naive_sh,
            std::slice::from_ref(&rgba16),
        );
        let temporal_pipe = mk_pipe(
            "restir_temporal_pipe",
            &temporal_layout,
            &temp_sh,
            std::slice::from_ref(&rgba16),
        );
        let spatial_pipe = mk_pipe(
            "restir_spatial_pipe",
            &spatial_layout,
            &spat_sh,
            &[rgba16.clone(), rgba16],
        );

        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("restir_linear_samp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let lights_buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("restir_lights_ubo"),
            size: size_of::<ReStirLightsUniform3d>() as u64,
            usage: Usages::UNIFORM | Usages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            naive_pipe,
            temporal_pipe,
            spatial_pipe,
            naive_layout,
            temporal_layout,
            spatial_layout,
            sampler,
            lights_buf,
            targets: None,
        }
    }

    pub fn ensure_targets(&mut self, gpu: &Gpu, neural: &NeuralTargets) {
        if self.targets.as_ref().is_some_and(|t| t.size == neural.size) {
            return;
        }
        let size = neural.size;
        let res_temp = make_tex(gpu, size, TextureFormat::Rgba16Float, "restir_res_temp");
        let res_hist = [
            make_tex(gpu, size, TextureFormat::Rgba16Float, "restir_res_0"),
            make_tex(gpu, size, TextureFormat::Rgba16Float, "restir_res_1"),
        ];

        let mk_naive = |curr: usize| {
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("restir_naive_bg"),
                layout: &self.naive_layout,
                entries: &[
                    Bge {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&neural.normal_rough[curr].1),
                    },
                    Bge {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&neural.motion_depth[curr].1),
                    },
                    Bge {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&neural.albedo_mat.1),
                    },
                    Bge {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    Bge {
                        binding: 4,
                        resource: self.lights_buf.as_entire_binding(),
                    },
                ],
            })
        };
        let mk_temporal = |curr: usize| {
            let prev = 1 - curr;
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("restir_temporal_bg"),
                layout: &self.temporal_layout,
                entries: &[
                    Bge {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&neural.normal_rough[curr].1),
                    },
                    Bge {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&neural.motion_depth[curr].1),
                    },
                    Bge {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&neural.albedo_mat.1),
                    },
                    Bge {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&res_hist[prev].1),
                    },
                    Bge {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&neural.motion_depth[prev].1),
                    },
                    Bge {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&neural.normal_rough[prev].1),
                    },
                    Bge {
                        binding: 6,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    Bge {
                        binding: 7,
                        resource: self.lights_buf.as_entire_binding(),
                    },
                ],
            })
        };
        let mk_spatial = |curr: usize| {
            let prev = 1 - curr;
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("restir_spatial_bg"),
                layout: &self.spatial_layout,
                entries: &[
                    Bge {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&neural.normal_rough[curr].1),
                    },
                    Bge {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&neural.motion_depth[curr].1),
                    },
                    Bge {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&neural.albedo_mat.1),
                    },
                    Bge {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&res_temp.1),
                    },
                    Bge {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&neural.restir_direct[prev].1),
                    },
                    Bge {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&neural.motion_depth[prev].1),
                    },
                    Bge {
                        binding: 6,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    Bge {
                        binding: 7,
                        resource: self.lights_buf.as_entire_binding(),
                    },
                ],
            })
        };

        let naive_groups = [mk_naive(0), mk_naive(1)];
        let temporal_groups = [mk_temporal(0), mk_temporal(1)];
        let spatial_groups = [mk_spatial(0), mk_spatial(1)];
        self.targets = Some(ReStirTargets {
            size,
            res_temp,
            res_hist,
            naive_groups,
            temporal_groups,
            spatial_groups,
        });
    }

    /// Uploads up to 128 dynamic point/spot lights from `f3d.lights` for ReSTIR / Naive evaluation.
    pub fn upload_lights(&self, gpu: &Gpu, curr_3d: &DrawList3d, f3d: &Frame3d, frame_index: u32) {
        let fx = |v: fixed::Fx| v.0 as f32 / 65536.0;
        let mut u = ReStirLightsUniform3d {
            header: [
                0.0,
                frame_index as f32,
                (f3d.viewport_px[2] as f32).max(1.0),
                (f3d.viewport_px[3] as f32).max(1.0),
            ],
            lights: [ReStirLightGpu {
                pos_range: [0.0; 4],
                col_intensity: [0.0; 4],
            }; MAX_RESTIR_LIGHTS],
        };
        let mut count = 0usize;
        for &(idx, pos) in &f3d.lights.0 {
            if count >= MAX_RESTIR_LIGHTS {
                break;
            }
            if let DrawItem3d::Light {
                kind: Light3dKind::Point { range, .. } | Light3dKind::Spot { range, .. },
                color,
                intensity,
                ..
            } = curr_3d.items()[idx as usize].2
            {
                let rgba = color.rgba();
                u.lights[count] = ReStirLightGpu {
                    pos_range: [pos[0], pos[1], pos[2], fx(range).max(0.25)],
                    col_intensity: [
                        srgb_to_linear(rgba.r),
                        srgb_to_linear(rgba.g),
                        srgb_to_linear(rgba.b),
                        fx(intensity).max(0.0),
                    ],
                };
                count += 1;
            }
        }
        u.header[0] = count as f32;
        record_gpu_light_count(count as u32);
        gpu.queue
            .write_buffer(&self.lights_buf, 0, bytemuck::bytes_of(&u));
    }
}
