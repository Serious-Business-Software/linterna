//! What each level of detail draws, and the pass that enlarges a 3D picture drawn with fewer pixels.

use super::{Renderer3d, set_vp};
use crate::gpu::Gpu;
use crate::pool::{Slot, slot_as};
use game::render::{Detail, Resolution};
use render_core::game_frame::GameFrame;
use wgpu::util::{BufferInitDescriptor, DeviceExt};

/// What a level of detail draws. The numbers to change after measuring a phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetailCost {
    /// The share of the pixels along a side, in percent.
    pub pixels: u32,
    /// The pixels along a side of the shadow map.
    pub shadow_map: u32,
    pub glow: bool,
    /// The share of a big cloud's particles, in percent. The rest are drawn stronger, and the game's own particles
    /// stay as they are.
    pub particles: u32,
    /// The most splats of one cloud. The largest stay, and are drawn a little larger.
    pub splats: usize,
    /// The cells that all blobs of a picture share. A blob with 32 along its longest side takes up to 32,768.
    pub blob_cells: u64,
}

pub fn detail_cost(detail: Detail) -> DetailCost {
    let (pixels, shadow_map, glow, particles, splats, blob_cells) = match detail {
        Detail::Full => (100, 2048, true, 100, 1_000_000, 262_144),
        Detail::High => (85, 1024, true, 100, 400_000, 131_072),
        Detail::Medium => (70, 1024, false, 60, 200_000, 65_536),
        Detail::Low => (50, 512, false, 35, 100_000, 32_768),
    };
    DetailCost {
        pixels,
        shadow_map,
        glow,
        particles,
        splats,
        blob_cells,
    }
}

/// The shadows of lamps at a level of detail. Six maps with this many texels along a side belong to each lamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LampCost {
    /// The most lamps of one camera's view that cast.
    pub lamps: u32,
    pub side: u32,
}

/// The numbers to change after measuring a phone.
pub fn lamp_cost(detail: Detail, reduced: bool) -> LampCost {
    let detail = match reduced {
        true => detail.max(Detail::Medium),
        false => detail,
    };
    let (lamps, side) = match detail {
        Detail::Full => (8, 512),
        Detail::High => (8, 256),
        Detail::Medium => (4, 256),
        Detail::Low => (2, 256),
    };
    LampCost { lamps, side }
}

impl DetailCost {
    /// The size to draw 3D at in a picture of `size`. A game that chose its own fixed size keeps it.
    pub fn size(&self, size: [u32; 2], resolution: Resolution) -> [u32; 2] {
        match resolution {
            Resolution::Native => size.map(|side| (side * self.pixels).div_ceil(100).max(1)),
            Resolution::Fixed { .. } => size,
        }
    }
}

/// The smaller picture and the pipeline that draws it over the scene.
pub(super) struct Enlarge {
    pub(super) small: Slot,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    /// For each camera, where its part is read and drawn, and the bindings for that.
    views: Vec<([[u32; 4]; 2], wgpu::BindGroup)>,
}

impl Enlarge {
    fn new(gpu: &Gpu, size: [u32; 2], format: wgpu::TextureFormat) -> Enlarge {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_enlarge"),
            source: wgpu::ShaderSource::Wgsl(include_str!("enlarge.wgsl").into()),
        });
        let targets = [Some(format.into())];
        Enlarge {
            small: slot_as(gpu, size, format),
            pipeline: device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("d3_enlarge"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            }),
            views: Vec::new(),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    fn binding(&self, gpu: &Gpu, rects: [[u32; 4]; 2]) -> wgpu::BindGroup {
        let numbers = rects.map(|part| part.map(|n| n as f32));
        let places = gpu.device.create_buffer_init(&BufferInitDescriptor {
            label: Some("d3_enlarge"),
            contents: bytemuck::bytes_of(&numbers),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("d3_enlarge"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&self.small.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: places.as_entire_binding(),
                },
            ],
        })
    }

    /// Draws each camera's part of the small picture over its part of the scene: `(from, to)` in pixels.
    pub(super) fn draw(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        cameras: impl Iterator<Item = ([u32; 4], [u32; 4])>,
    ) {
        pass.set_pipeline(&self.pipeline);
        let mut used = 0;
        for (from, to) in cameras {
            let rects = [from, to];
            if self.views.get(used).is_none_or(|v| v.0 != rects) {
                let entry = (rects, self.binding(gpu, rects));
                if let Some(old) = self.views.get_mut(used) {
                    *old = entry;
                } else {
                    self.views.push(entry);
                }
            }
            let group = &self.views[used].1;
            used += 1;
            pass.set_bind_group(0, group, &[]);
            set_vp(pass, to);
            pass.draw(0..3, 0..1);
        }
        self.views.truncate(used);
    }
}

/// Where each 3D camera of `frame` draws in a picture of `size`, for those `build_frames_3d` draws at `small`.
pub(super) fn places(
    frame: &GameFrame,
    small: [u32; 2],
    size: [u32; 2],
) -> impl Iterator<Item = [u32; 4]> {
    let cameras = frame.curr_3d.cameras().iter().map(|c| c.viewport);
    let drawn = cameras.filter(move |v| v.pixels(small).is_some());
    drawn.filter_map(move |v| v.pixels(size))
}

impl Renderer3d {
    /// Makes the smaller picture ready.
    pub(super) fn ensure_small(&mut self, gpu: &Gpu, size: [u32; 2]) {
        match self.enlarge.as_mut() {
            Some(e) if e.small.size == size => {}
            Some(e) => {
                e.views.clear();
                e.small = slot_as(gpu, size, self.color_format);
            }
            None => self.enlarge = Some(Enlarge::new(gpu, size, self.color_format)),
        }
    }
}
