//! Debug lines: one pixel wide, over everything else a camera draws, hidden by solid things or not.

use super::pipelines::Renderer3d;
use crate::gpu::Gpu;
use render_core::debug_lines3d::{DebugLineVert3d, DebugLines3d};
use wgpu::vertex_attr_array;

pub const LINES_3D_WGSL: &str = include_str!("lines.wgsl");
const ATTRIBUTES: [wgpu::VertexAttribute; 2] = vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
const VERTEX: u64 = size_of::<DebugLineVert3d>() as u64;

/// Made when a game first draws a line.
pub(super) struct LinePipes {
    depth_tested: wgpu::RenderPipeline,
    xray: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
}

fn vertex_buffer(gpu: &Gpu, count: usize) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("d3_lines"),
        size: count as u64 * VERTEX,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl LinePipes {
    fn new(r: &Renderer3d, gpu: &Gpu) -> LinePipes {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_lines"),
            source: wgpu::ShaderSource::Wgsl(LINES_3D_WGSL.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("d3_lines"),
            bind_group_layouts: &[Some(&r.frame_layout)],
            immediate_size: 0,
        });
        let targets = [Some(wgpu::ColorTargetState {
            format: r.hdr_format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: VERTEX,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBUTES,
        })];
        let pipeline = |compare| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("d3_lines"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::LineList,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth24Plus,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        LinePipes {
            depth_tested: pipeline(wgpu::CompareFunction::LessEqual),
            xray: pipeline(wgpu::CompareFunction::Always),
            buffer: vertex_buffer(gpu, 1024),
        }
    }
}

impl Renderer3d {
    pub fn has_line_pipelines(&self) -> bool {
        self.line_pipes.is_some()
    }

    /// Uploads the lines of one camera. `DrawList3d::MAX_DEBUG_LINES` keeps the buffer within what WebGL2 allows.
    pub(super) fn upload_lines(&mut self, gpu: &Gpu, lines: &DebugLines3d) {
        let first = lines.depth_tested.len();
        let count = first + lines.xray.len();
        if count == 0 {
            return;
        }
        let pipes = self.line_pipes.take();
        let mut pipes = pipes.unwrap_or_else(|| LinePipes::new(self, gpu));
        if count as u64 * VERTEX > pipes.buffer.size() {
            pipes.buffer = vertex_buffer(gpu, count.next_power_of_two());
        }
        let write = |at: usize, part: &[DebugLineVert3d]| {
            let bytes = bytemuck::cast_slice(part);
            gpu.queue
                .write_buffer(&pipes.buffer, at as u64 * VERTEX, bytes);
        };
        write(0, &lines.depth_tested);
        write(first, &lines.xray);
        self.line_pipes = Some(pipes);
    }

    /// Draws the lines last uploaded, which are `lines`.
    pub(super) fn draw_lines(&self, pass: &mut wgpu::RenderPass<'_>, lines: &DebugLines3d) {
        let Some(pipes) = &self.line_pipes else {
            return;
        };
        let first = lines.depth_tested.len() as u32;
        let end = first + lines.xray.len() as u32;
        for (pipeline, part) in [(&pipes.depth_tested, 0..first), (&pipes.xray, first..end)] {
            if !part.is_empty() {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &self.frame_group, &[]);
                pass.set_vertex_buffer(0, pipes.buffer.slice(..));
                pass.draw(part, 0..1);
            }
        }
    }
}
