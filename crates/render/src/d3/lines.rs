//! Debug lines: one pixel wide, over everything else a camera draws, hidden by solid things or not. And what a dig would
//! change, which is drawn under them in the same way.

use super::pipelines::Renderer3d;
use crate::gpu::Gpu;
use render_core::debug_lines3d::DebugLineVert3d;
use render_core::frame3d::Frame3d;
use wgpu::vertex_attr_array;

pub const LINES_3D_WGSL: &str = include_str!("lines.wgsl");
const ATTRIBUTES: [wgpu::VertexAttribute; 2] = vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
const VERTEX: u64 = size_of::<DebugLineVert3d>() as u64;

/// Made when a game first draws a line or the preview of a dig.
pub(super) struct LinePipes {
    depth_tested: wgpu::RenderPipeline,
    xray: wgpu::RenderPipeline,
    /// The far sides of previews, then the near ones.
    previews: [wgpu::RenderPipeline; 2],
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
        let pipeline = |compare, cull: Option<wgpu::Face>| {
            let (topology, [vertex, fragment]) = match cull {
                None => (wgpu::PrimitiveTopology::LineList, ["vs_main", "fs_main"]),
                Some(_) => (
                    wgpu::PrimitiveTopology::TriangleList,
                    ["vs_preview", "fs_preview"],
                ),
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("d3_lines"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                primitive: wgpu::PrimitiveState {
                    topology,
                    cull_mode: cull,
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
            depth_tested: pipeline(wgpu::CompareFunction::LessEqual, None),
            xray: pipeline(wgpu::CompareFunction::Always, None),
            previews: [
                pipeline(wgpu::CompareFunction::Always, Some(wgpu::Face::Front)),
                pipeline(wgpu::CompareFunction::LessEqual, Some(wgpu::Face::Back)),
            ],
            buffer: vertex_buffer(gpu, 1024),
        }
    }
}

impl Renderer3d {
    pub fn has_line_pipelines(&self) -> bool {
        self.line_pipes.is_some()
    }

    /// Uploads the lines and previews of one camera. The limits of `DrawList3d` keep the buffer within what WebGL2 allows.
    pub(super) fn upload_lines(&mut self, gpu: &Gpu, frame: &Frame3d) {
        let parts = parts_of(frame);
        let count = parts.iter().map(|part| part.len()).sum::<usize>();
        if count == 0 {
            return;
        }
        let pipes = self.line_pipes.take();
        let mut pipes = pipes.unwrap_or_else(|| LinePipes::new(self, gpu));
        if count as u64 * VERTEX > pipes.buffer.size() {
            pipes.buffer = vertex_buffer(gpu, count.next_power_of_two());
        }
        let mut at = 0;
        for part in parts {
            let bytes = bytemuck::cast_slice(part);
            gpu.queue
                .write_buffer(&pipes.buffer, at as u64 * VERTEX, bytes);
            at += part.len();
        }
        self.line_pipes = Some(pipes);
    }

    /// Draws the previews and then the lines last uploaded, which are those of `frame`.
    pub(super) fn draw_lines(&self, pass: &mut wgpu::RenderPass<'_>, frame: &Frame3d) {
        let Some(pipes) = &self.line_pipes else {
            return;
        };
        let [previews, lines, xray] = parts_of(frame).map(|part| part.len() as u32);
        let [far, near] = &pipes.previews;
        for (pipeline, start, count) in [
            (far, 0, previews),
            (near, 0, previews),
            (&pipes.depth_tested, previews, lines),
            (&pipes.xray, previews + lines, xray),
        ] {
            if count > 0 {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &self.frame_group, &[]);
                pass.set_vertex_buffer(0, pipes.buffer.slice(..));
                pass.draw(start..start + count, 0..1);
            }
        }
    }
}

/// What goes into the buffer, one after the other.
fn parts_of(frame: &Frame3d) -> [&[DebugLineVert3d]; 3] {
    let lines = &frame.debug_lines;
    [&frame.field_previews, &lines.depth_tested, &lines.xray]
}
