//! Real-time 3D `LineList` pipeline for crisp quad-flow wireframes, highlighted edge loops,
//! simplified collision capsules, and skeletal bind-point overlays. `#![forbid(unsafe_code)]`.

use crate::gpu::Gpu;
use render_core::frame3d::DebugLineVert3d;
use std::mem::size_of;
use wgpu::{
    BindGroupLayout, Buffer, BufferUsages as Usages, PipelineLayoutDescriptor, RenderPipeline,
    TextureFormat,
};

pub const LINES_WGSL: &str = include_str!("lines.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct LineVertexGpu {
    pos: [f32; 3],
    color: [f32; 4],
}

const LINE_ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Float32x4,
];

pub struct LinePipes3d {
    depth_pipe: RenderPipeline,
    xray_pipe: RenderPipeline,
    vbuf: Buffer,
    vbuf_cap: usize,
}

impl LinePipes3d {
    pub fn new(gpu: &Gpu, frame_layout: &BindGroupLayout, hdr_format: TextureFormat) -> Self {
        let shader = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("lines_3d_wgsl"),
                source: wgpu::ShaderSource::Wgsl(LINES_WGSL.into()),
            });
        let pl = gpu
            .device
            .create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("lines_3d_pl"),
                bind_group_layouts: &[Some(frame_layout)],
                immediate_size: 0,
            });
        let vlayout = wgpu::VertexBufferLayout {
            array_stride: size_of::<LineVertexGpu>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &LINE_ATTRS,
        };
        let make = |label: &'static str, depth_cmp: wgpu::CompareFunction| {
            gpu.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&pl),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs_main"),
                        buffers: &[Some(vlayout.clone())],
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("fs_main"),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: hdr_format,
                            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: Default::default(),
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::LineList,
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: TextureFormat::Depth24Plus,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(depth_cmp),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
        };

        let depth_pipe = make("lines_3d_depth", wgpu::CompareFunction::LessEqual);
        let xray_pipe = make("lines_3d_xray", wgpu::CompareFunction::Always);
        let vbuf_cap = 16_384;
        let vbuf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lines_3d_vb"),
            size: (vbuf_cap * size_of::<LineVertexGpu>()) as u64,
            usage: Usages::VERTEX | Usages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            depth_pipe,
            xray_pipe,
            vbuf,
            vbuf_cap,
        }
    }

    pub fn upload(
        &mut self,
        gpu: &Gpu,
        depth: &[DebugLineVert3d],
        xray: &[DebugLineVert3d],
    ) -> (u32, u32) {
        let total = depth.len().saturating_add(xray.len());
        if total == 0 {
            return (0, 0);
        }
        if total > self.vbuf_cap {
            self.vbuf_cap = total.next_power_of_two();
            self.vbuf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("lines_3d_vb"),
                size: (self.vbuf_cap * size_of::<LineVertexGpu>()) as u64,
                usage: Usages::VERTEX | Usages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        let mut verts = Vec::with_capacity(total);
        for v in depth.iter().chain(xray.iter()) {
            verts.push(LineVertexGpu {
                pos: v.pos,
                color: v.rgba,
            });
        }
        gpu.queue
            .write_buffer(&self.vbuf, 0, bytemuck::cast_slice(&verts));
        (depth.len() as u32, xray.len() as u32)
    }

    pub fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        frame_group: &'a wgpu::BindGroup,
        depth_count: u32,
        xray_count: u32,
    ) {
        if depth_count == 0 && xray_count == 0 {
            return;
        }
        pass.set_bind_group(0, frame_group, &[]);
        pass.set_vertex_buffer(0, self.vbuf.slice(..));
        if depth_count > 0 {
            pass.set_pipeline(&self.depth_pipe);
            pass.draw(0..depth_count, 0..1);
        }
        if xray_count > 0 {
            pass.set_pipeline(&self.xray_pipe);
            pass.draw(depth_count..(depth_count + xray_count), 0..1);
        }
    }
}
