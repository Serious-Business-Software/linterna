//! What scenes with more light (`game::d3::Lighting3d`) draw with. All of it is made when a game first asks for it.

use super::light_cells::{CellLight, TEXTURE_SIZE, light_cells};
use super::lit::{Of, derive};
use super::models::{ALL_VERTEX_FORMATS, MeshJob, compact_model_vertex_layout, draw_mesh_pass};
use super::skin::{SkinnedJob, draw_skinned_pass};
use super::{BlendDraw, DRAW_STRIDE, Renderer3d, make_surface_pipeline, vertex_layout_3d};
use crate::gpu::Gpu;
use game::d3::Primitive3d;
use render_core::frame3d::Frame3d;
use wgpu::{BindGroupLayout, RenderPipeline, ShaderStages, TextureFormat, TextureView};

/// What the light setting of a scene has made. All of it is 0 in a program that never sets one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LightingStats3d {
    /// They stay, so that turning the setting on again costs nothing.
    pub pipelines: usize,
    /// Textures are there only while a scene uses the setting.
    pub texture_bytes: u64,
}

/// Which of its pipelines a surface is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Look {
    Solid,
    Blend,
}

/// Pipelines for the vertex formats of one kind of surface: those that hide the backs of triangles, then those that do not.
type Sides<const N: usize> = [[RenderPipeline; N]; 2];

pub(super) struct LitPipes<const N: usize> {
    solid: Sides<N>,
    blend: Sides<N>,
}

/// The pipelines for one look of every kind of surface. A kind has none before it is first drawn.
pub(super) struct SurfacePipes<'a> {
    pub shapes: [&'a RenderPipeline; 2],
    pub models: Option<[&'a [RenderPipeline; 4]; 2]>,
    pub skins: Option<[&'a [RenderPipeline; 2]; 2]>,
}

/// The surfaces of one camera's picture that hide what is behind them.
pub(super) struct Solids<'a> {
    pub shapes: &'a [(u32, Primitive3d, bool, bool)],
    pub terrain: &'a [super::terrain::TerrainJob],
    pub meshes: &'a [MeshJob],
    pub skins: &'a [SkinnedJob],
}

/// What is there while a scene uses the setting.
struct Active {
    cells: wgpu::Texture,
    group: wgpu::BindGroup,
}

#[derive(Default)]
pub(super) struct Lighting {
    active: Option<Active>,
    layout: Option<BindGroupLayout>,
    shapes: Option<LitPipes<1>>,
    models: Option<LitPipes<4>>,
}

impl<const N: usize> LitPipes<N> {
    fn new(
        r: &Renderer3d,
        gpu: &Gpu,
        of: Of,
        layouts: &[Option<&BindGroupLayout>],
        formats: [wgpu::VertexBufferLayout<'static>; N],
    ) -> LitPipes<N> {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_lit"),
            source: wgpu::ShaderSource::Wgsl(derive(of, of.source()).into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("d3_lit"),
            bind_group_layouts: layouts,
            immediate_size: 0,
        });
        let sides = |entry: &str, blend: bool| {
            [Some(wgpu::Face::Back), None].map(|cull| {
                let shader = (&shader, entry);
                formats.clone().map(|format| {
                    let to = r.hdr_format;
                    make_surface_pipeline(device, &layout, shader, to, cull, blend, format)
                })
            })
        };
        LitPipes {
            solid: sides("fs_near", false),
            blend: sides("fs_lit", true),
        }
    }

    fn of(&self, look: Look) -> [&[RenderPipeline; N]; 2] {
        let sides = match look {
            Look::Solid => &self.solid,
            Look::Blend => &self.blend,
        };
        sides.each_ref()
    }
}

/// Four whole numbers a pixel, which every device can read and draw to.
fn texture(gpu: &Gpu, [width, height]: [u32; 2], usage: wgpu::TextureUsages) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("d3_lighting"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TextureFormat::Rgba32Uint,
        usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// The camera and lights of the ordinary shaders, then the lists of lights and the light between surfaces.
fn frame_layout(gpu: &Gpu) -> BindGroupLayout {
    let uniform = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let numbers = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Uint,
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::VERTEX_FRAGMENT,
        ty,
        count: None,
    };
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("d3_lighting"),
            entries: &[
                entry(0, uniform),
                entry(1, uniform),
                entry(2, numbers),
                entry(3, numbers),
            ],
        })
}

impl Renderer3d {
    pub fn lighting_stats(&self) -> LightingStats3d {
        let l = &self.lighting;
        let count = |made: bool, formats: usize| if made { 4 * formats } else { 0 };
        let bytes = |t: &wgpu::Texture| u64::from(t.width() * t.height()) * 16;
        LightingStats3d {
            pipelines: count(l.shapes.is_some(), 1) + count(l.models.is_some(), 4),
            texture_bytes: l.active.as_ref().map_or(0, |a| bytes(&a.cells) + 16),
        }
    }

    /// Gives back the textures. Called for every frame without the setting, also those without 3D.
    pub(crate) fn release_lighting(&mut self) {
        self.lighting.active = None;
    }

    pub(super) fn begin_lighting(&mut self, gpu: &Gpu) {
        let layout = self.lighting.layout.take();
        let layout = layout.unwrap_or_else(|| frame_layout(gpu));
        if self.lighting.active.is_none() {
            let cells = texture(gpu, TEXTURE_SIZE, wgpu::TextureUsages::COPY_DST);
            let none = texture(gpu, [1, 1], wgpu::TextureUsages::empty());
            let group = self.lighting_group(gpu, &layout, [&cells, &none]);
            self.lighting.active = Some(Active { cells, group });
        }
        if self.lighting.shapes.is_none() {
            let layouts = [&layout, &self.draw_layout, &self.shadow_layout].map(Some);
            let pipes = LitPipes::new(self, gpu, Of::Shapes, &layouts, [vertex_layout_3d()]);
            self.lighting.shapes = Some(pipes);
        }
        self.lighting.layout = Some(layout);
    }

    fn lighting_group(
        &self,
        gpu: &Gpu,
        layout: &BindGroupLayout,
        textures: [&wgpu::Texture; 2],
    ) -> wgpu::BindGroup {
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let views: [TextureView; 2] = textures.map(|t| t.create_view(&Default::default()));
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("d3_lighting"),
            layout,
            entries: &[
                entry(0, self.camera_buf.as_entire_binding()),
                entry(1, self.lights_buf.as_entire_binding()),
                entry(2, wgpu::BindingResource::TextureView(&views[0])),
                entry(3, wgpu::BindingResource::TextureView(&views[1])),
            ],
        })
    }

    /// Makes the pipelines for the kinds of things that this camera draws, and uploads its lists of lights.
    pub(super) fn write_lights(&mut self, gpu: &Gpu, f3d: &Frame3d, lights: &[CellLight]) {
        let Some(active) = &self.lighting.active else {
            return;
        };
        let cells = light_cells(f3d, lights);
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(16 * TEXTURE_SIZE[0]),
            rows_per_image: None,
        };
        let bytes = bytemuck::cast_slice(&cells.texels);
        let to = active.cells.as_image_copy();
        gpu.queue
            .write_texture(to, bytes, layout, active.cells.size());
        if let (None, Some(models), Some(layout)) = (
            &self.lighting.models,
            &self.model_pipes,
            &self.lighting.layout,
        ) {
            let ls = [
                layout,
                &self.draw_layout,
                &self.shadow_layout,
                &models.mat_layout,
            ];
            let formats = ALL_VERTEX_FORMATS.map(compact_model_vertex_layout);
            let pipes = LitPipes::new(self, gpu, Of::Models, &ls.map(Some), formats);
            self.lighting.models = Some(pipes);
        }
    }

    /// The camera and lights for a see-through thing.
    pub(super) fn group_for(&self, draw: &BlendDraw) -> &wgpu::BindGroup {
        match (draw, &self.lighting.active) {
            (BlendDraw::Prim(..) | BlendDraw::Mesh(_), Some(active)) => &active.group,
            _ => &self.frame_group,
        }
    }

    pub(super) fn surface_pipes(&self, look: Look) -> SurfacePipes<'_> {
        let lit = self.lighting.active.as_ref().map(|_| &self.lighting);
        let shapes = match (lit.and_then(|l| l.shapes.as_ref()), look) {
            (Some(p), _) => p.of(look).map(|formats| &formats[0]),
            (None, Look::Solid) => [&self.solid_cull, &self.solid_nocull],
            (None, Look::Blend) => [&self.blend_cull, &self.blend_nocull],
        };
        let plain = self.model_pipes.as_ref().map(|p| match look {
            Look::Solid => [&p.solid_cull, &p.solid_nocull],
            Look::Blend => [&p.blend_cull, &p.blend_nocull],
        });
        let models = lit.and_then(|l| l.models.as_ref()).map(|p| p.of(look));
        let skins = self.skin_pipes.as_ref().map(|p| match look {
            Look::Solid => [&p.solid_cull, &p.solid_nocull],
            Look::Blend => [&p.blend_cull, &p.blend_nocull],
        });
        SurfacePipes {
            shapes,
            models: models.or(plain),
            skins,
        }
    }

    pub(super) fn draw_solids(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        solids: &Solids<'_>,
        look: Look,
    ) {
        let pipes = self.surface_pipes(look);
        let active = self.lighting.active.as_ref();
        pass.set_bind_group(0, active.map_or(&self.frame_group, |a| &a.group), &[]);
        for &(i, shape, dbl, _) in solids.shapes {
            let mesh = &self.primitives[&shape];
            pass.set_pipeline(pipes.shapes[usize::from(dbl)]);
            pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
            pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
            pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        }
        self.draw_ter(pass, solids.terrain, Some(pipes.shapes));
        if let Some(pipes) = pipes.models {
            for &job in solids.meshes {
                draw_mesh_pass(self, pass, job, pipes, true);
            }
        }
        pass.set_bind_group(0, &self.frame_group, &[]);
        if let Some(pipes) = pipes.skins {
            for &job in solids.skins {
                draw_skinned_pass(self, pass, job, pipes, true);
            }
        }
    }
}
