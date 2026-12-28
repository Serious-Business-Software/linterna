//! The shader and pipelines that draw Gaussian splats, and a cloud as the texture they read.
//!
//! The splats are in a texture and not in a storage buffer, which WebGL2 and older Android phones cannot read while
//! placing vertices.

use crate::gpu::Gpu;
use assets3d::SplatCloudAsset3d;
use wgpu::util::{DeviceExt, TextureDataOrder};

pub const SPLATS_3D_WGSL: &str = include_str!("splats.wgsl");
/// The texels in a row of a cloud's texture, which every WebGL2 device has.
const ROW: usize = 2_048;

pub struct SplatGpu {
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    cloud_layout: wgpu::BindGroupLayout,
}

impl SplatGpu {
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        draw_layout: &wgpu::BindGroupLayout,
    ) -> SplatGpu {
        let cloud_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("d3_splats"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Uint,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        SplatGpu {
            shader: device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("d3_splats"),
                source: wgpu::ShaderSource::Wgsl(SPLATS_3D_WGSL.into()),
            }),
            layout: device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("d3_splats"),
                bind_group_layouts: &[Some(frame_layout), Some(draw_layout), Some(&cloud_layout)],
                immediate_size: 0,
            }),
            cloud_layout,
        }
    }

    /// Draws splats into a picture, behind solid things and over what is already there.
    pub fn picture(
        &self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        let target = wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        };
        let names = ("vs_main", "fs_main");
        self.pipeline(device, names, Some(target), Default::default())
    }

    /// Draws splats into the sun's shadow map.
    pub fn shadow(&self, device: &wgpu::Device) -> wgpu::RenderPipeline {
        let bias = wgpu::DepthBiasState {
            constant: 2,
            slope_scale: 2.0,
            clamp: 0.0,
        };
        self.pipeline(device, ("vs_shadow", "fs_shadow"), None, bias)
    }

    /// Draws splats into the diagnostic captures of `aov.rs`.
    pub fn diagnostic(&self, device: &wgpu::Device) -> wgpu::RenderPipeline {
        let target = wgpu::TextureFormat::Rgba8Unorm.into();
        let names = ("vs_aov", "fs_aov");
        self.pipeline(device, names, Some(target), Default::default())
    }

    fn pipeline(
        &self,
        device: &wgpu::Device,
        (vertex, fragment): (&str, &str),
        target: Option<wgpu::ColorTargetState>,
        bias: wgpu::DepthBiasState,
    ) -> wgpu::RenderPipeline {
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: 4,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Uint32],
        })];
        // What is mixed with the picture hides nothing. The rest is there or not, and hides what is behind it.
        let mixed = target.as_ref().is_some_and(|t| t.blend.is_some());
        let targets: Vec<_> = target.into_iter().map(Some).collect();
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("d3_splats"),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24Plus,
                depth_write_enabled: Some(!mixed),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias,
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    /// Puts a cloud into a texture, for bind group 2.
    pub fn upload(&self, gpu: &Gpu, cloud: &SplatCloudAsset3d) -> wgpu::BindGroup {
        let mut texels = cloud.texels();
        texels.resize(texels.len().next_multiple_of(ROW), [0; 4]);
        let texture = gpu.device.create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("d3_splats"),
                size: wgpu::Extent3d {
                    width: ROW as u32,
                    height: (texels.len() / ROW) as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Uint,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&texels),
        );
        let view = texture.create_view(&Default::default());
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("d3_splats"),
            layout: &self.cloud_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        })
    }
}
