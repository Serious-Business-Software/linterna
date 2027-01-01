//! What scenes with more light (`game::d3::Lighting3d`) draw with. All of it is made when a game first asks for it.

use super::lamps::{BothSides, LampMaps, lighting_of};
use super::light_cells::{LightCells, MAX_LIGHTS, TEXTURE_SIZE};
use super::lit::{Of, derive};
use super::models::{
    ALL_VERTEX_FORMATS, MeshJob, compact_model_vertex_layout, compact_skin_vertex_layout,
    draw_mesh_pass,
};
use super::near::{self, Near, NearPipes, near_cost, surveys_run};
use super::particles::lit_pipeline;
use super::pipelines::make_bb_pipe;
use super::skin::{SKIN_VERTEX_FORMATS, SkinnedJob, draw_skinned_pass};
use super::splat_live_gpu::LiveSplatGpu;
use super::{BlendDraw, DRAW_STRIDE, Renderer3d, make_surface_pipeline, vertex_layout_3d};
use crate::gpu::Gpu;
use game::d3::{DrawList3d, Lighting3d, Primitive3d};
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
    /// Into the survey that the light between surfaces is found from.
    Survey,
}

/// Pipelines for the vertex formats of one kind of surface: those that hide the backs of triangles, then those that do not.
pub(super) type Sides<const N: usize> = [[RenderPipeline; N]; 2];

pub(super) struct LitPipes<const N: usize> {
    solid: Sides<N>,
    blend: Sides<N>,
    /// Made when a scene first asks for light between surfaces.
    survey: Option<Sides<N>>,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    formats: [wgpu::VertexBufferLayout<'static>; N],
}

/// The pipelines for one look of every kind of surface. A kind has none before it is first drawn.
pub(super) struct SurfacePipes<'a> {
    pub shapes: [&'a RenderPipeline; 2],
    pub models: Option<[&'a [RenderPipeline; 4]; 2]>,
    pub skins: Option<[&'a [RenderPipeline; 2]; 2]>,
}

/// The surfaces of one camera's picture that hide what is behind them.
pub(super) struct Solids<'a> {
    pub shapes: &'a [(u32, Primitive3d, bool)],
    pub terrain: &'a [super::terrain::TerrainJob],
    pub meshes: &'a [MeshJob],
    pub skins: &'a [SkinnedJob],
}

/// What is there while a scene uses the setting.
pub(super) struct Active {
    pub cells: wgpu::Texture,
    /// The camera and lights, without light between surfaces.
    group: wgpu::BindGroup,
    pub near: Option<Near>,
    pub lamps: LampMaps,
}

impl Active {
    fn picture_group(&self) -> &wgpu::BindGroup {
        self.near.as_ref().map_or(&self.group, |n| &n.groups[2])
    }
}

#[derive(Default)]
pub(super) struct Lighting {
    pub active: Option<Active>,
    pub layout: Option<BindGroupLayout>,
    shapes: Option<LitPipes<1>>,
    models: Option<LitPipes<4>>,
    skins: Option<LitPipes<2>>,
    /// Cut out, then blended.
    billboards: Option<[RenderPipeline; 2]>,
    particles: Option<RenderPipeline>,
    splats: Option<RenderPipeline>,
    pub near: Option<NearPipes>,
    pub both_sides: BothSides,
    messages: Vec<String>,
    /// Whether it has said that there are too many lights.
    told: bool,
    /// Whether this device can survey a view, once it has been asked, and whether it has been said that it cannot.
    surveys: Option<bool>,
    told_near: bool,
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
        let make = |entry, blend| {
            sides(
                gpu,
                (&layout, &shader),
                entry,
                r.hdr_format,
                blend,
                &formats,
            )
        };
        LitPipes {
            solid: make("fs_near", false),
            blend: make("fs_lit", true),
            survey: None,
            shader,
            layout,
            formats,
        }
    }

    fn add_survey(&mut self, gpu: &Gpu) {
        let (from, to) = ((&self.layout, &self.shader), TextureFormat::Rgba32Uint);
        let make = || sides(gpu, from, "fs_survey", to, false, &self.formats);
        self.survey = self.survey.take().or_else(|| Some(make()));
    }

    fn of(&self, look: Look) -> [&[RenderPipeline; N]; 2] {
        let sides = match look {
            Look::Solid => &self.solid,
            Look::Blend => &self.blend,
            Look::Survey => self.survey.as_ref().expect("made before it is drawn"),
        };
        sides.each_ref()
    }

    fn count(&self) -> usize {
        2 * N * (2 + usize::from(self.survey.is_some()))
    }
}

pub(super) fn sides<const N: usize>(
    gpu: &Gpu,
    (layout, shader): (&wgpu::PipelineLayout, &wgpu::ShaderModule),
    entry: &str,
    to: TextureFormat,
    blend: bool,
    formats: &[wgpu::VertexBufferLayout<'static>; N],
) -> Sides<N> {
    [Some(wgpu::Face::Back), None].map(|cull| {
        formats.clone().map(|format| {
            let shader = (shader, entry);
            make_surface_pipeline(&gpu.device, layout, shader, to, cull, blend, format)
        })
    })
}

/// Four whole numbers a pixel, which every device can read and draw to.
pub(super) fn texture(
    gpu: &Gpu,
    [width, height]: [u32; 2],
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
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

/// The camera and lights of the ordinary shaders, the lists of lights, the light between surfaces, and the shadows of
/// lamps: their maps, how to read them, and where each is.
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
    let depth = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Depth,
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
                entry(4, depth),
                entry(
                    5,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                ),
                entry(6, uniform),
            ],
        })
}

impl Renderer3d {
    pub fn lighting_stats(&self) -> LightingStats3d {
        let l = &self.lighting;
        LightingStats3d {
            pipelines: l.shapes.as_ref().map_or(0, LitPipes::count)
                + l.models.as_ref().map_or(0, LitPipes::count)
                + l.skins.as_ref().map_or(0, LitPipes::count)
                + 2 * usize::from(l.near.is_some())
                + l.billboards.as_ref().map_or(0, |b| b.len())
                + usize::from(l.particles.is_some())
                + usize::from(l.splats.is_some()),
            texture_bytes: l.active.as_ref().map_or(0, |a| {
                let near = a.near.as_ref().map_or(0, Near::bytes);
                let cells = u64::from(a.cells.width() * a.cells.height()) * 16;
                cells + 16 + near
            }),
        }
    }

    /// What went wrong with the light setting since the last call, each thing once.
    pub fn take_lighting_messages(&mut self) -> Vec<String> {
        std::mem::take(&mut self.lighting.messages)
    }

    /// Gives back the textures. Called for every frame without the setting, also those without 3D.
    pub(crate) fn release_lighting(&mut self) {
        self.lighting.active = None;
        self.lamp_shadows = Default::default();
    }

    /// Draws as on a device that can or cannot find the light between surfaces, whatever this one can. For tests.
    pub fn assume_near_light(&mut self, runs: bool) {
        self.lighting.surveys = Some(runs);
    }

    /// Whether this device can find the light between surfaces. Says once that it cannot.
    fn surveys_here(&mut self, gpu: &Gpu) -> bool {
        let l = &mut self.lighting;
        let ask = || {
            surveys_run(
                &gpu.adapter
                    .get_texture_format_features(TextureFormat::Rgba32Uint),
            )
        };
        let runs = *l.surveys.get_or_insert_with(ask);
        if !runs && !l.told_near {
            l.told_near = true;
            let line = "render: this device cannot draw to textures of four whole numbers, so near surfaces do not shade or light each other";
            l.messages.push(line.to_owned());
        }
        runs
    }

    /// Makes what the setting of this scene needs for a picture of `size` and an `atlas` of lamp shadows.
    pub(super) fn begin_lighting(
        &mut self,
        gpu: &Gpu,
        setting: Lighting3d,
        (size, atlas): ([u32; 2], [u32; 2]),
        reduced: bool,
    ) {
        if self.lighting.layout.is_none() {
            self.lighting.layout = Some(frame_layout(gpu));
        }
        let active = self.lighting.active.take();
        let active = active.filter(|a| a.lamps.size == atlas);
        let mut active = active.unwrap_or_else(|| {
            let cells = texture(gpu, TEXTURE_SIZE, wgpu::TextureUsages::COPY_DST);
            let none = texture(gpu, [1, 1], wgpu::TextureUsages::empty());
            let lamps = LampMaps::new(gpu, atlas);
            let group = self.lighting_group(gpu, [&cells, &none], &lamps);
            Active {
                cells,
                group,
                near: None,
                lamps,
            }
        });
        if near::wanted(setting) && self.surveys_here(gpu) {
            self.ensure_near(gpu, &mut active, size, near_cost(self.detail, reduced));
        } else {
            active.near = None;
        }
        self.lighting.active = Some(active);
    }

    pub(super) fn lighting_group(
        &self,
        gpu: &Gpu,
        textures: [&wgpu::Texture; 2],
        lamps: &LampMaps,
    ) -> wgpu::BindGroup {
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let views: [TextureView; 2] = textures.map(|t| t.create_view(&Default::default()));
        let layout = self.lighting.layout.as_ref();
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("d3_lighting"),
            layout: layout.expect("made first"),
            entries: &[
                entry(0, self.camera_buf.as_entire_binding()),
                entry(1, self.lights_buf.as_entire_binding()),
                entry(2, wgpu::BindingResource::TextureView(&views[0])),
                entry(3, wgpu::BindingResource::TextureView(&views[1])),
                entry(4, wgpu::BindingResource::TextureView(&lamps.atlas)),
                entry(5, wgpu::BindingResource::Sampler(&self.shadow_sampler)),
                entry(6, lamps.faces.as_entire_binding()),
            ],
        })
    }

    /// Uploads this camera's lists of lights, and makes the pipelines for the kinds of things that it draws.
    pub(super) fn prepare_lighting(
        &mut self,
        gpu: &Gpu,
        f3d: &Frame3d,
        list: &DrawList3d,
        cells: Option<LightCells>,
    ) {
        let setting = lighting_of(list);
        let (Some(active), Some(setting), Some(mut cells)) =
            (&self.lighting.active, setting, cells)
        else {
            return;
        };
        if let Some(near) = &active.near {
            let header = near::header(f3d, setting, near.cost).map(|t| t.map(f32::to_bits));
            cells.texels[1..4].copy_from_slice(&header);
        }
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(16 * TEXTURE_SIZE[0]),
            rows_per_image: None,
        };
        let bytes = bytemuck::cast_slice(&cells.texels);
        let to = active.cells.as_image_copy();
        gpu.queue
            .write_texture(to, bytes, layout, active.cells.size());
        if cells.left_out > 0 && !self.lighting.told {
            self.lighting.told = true;
            self.lighting.messages.push(format!(
                "render: {} point and spot lights in one camera's view, and only the first {MAX_LIGHTS} of them shine",
                MAX_LIGHTS + cells.left_out
            ));
        }
        self.make_lit_pipelines(gpu, !f3d.billboards.is_empty());
    }

    fn make_lit_pipelines(&mut self, gpu: &Gpu, billboards: bool) {
        let l = &self.lighting;
        let Some(layout) = &l.layout else {
            return;
        };
        let (draw, shadow) = (&self.draw_layout, &self.shadow_layout);
        let shapes = l.shapes.is_none().then(|| {
            let layouts = [layout, draw, shadow].map(Some);
            LitPipes::new(self, gpu, Of::Shapes, &layouts, [vertex_layout_3d()])
        });
        let materials = self.model_pipes.as_ref().map(|m| &m.mat_layout);
        let models = materials.filter(|_| l.models.is_none()).map(|materials| {
            let layouts = [layout, draw, shadow, materials].map(Some);
            let formats = ALL_VERTEX_FORMATS.map(compact_model_vertex_layout);
            LitPipes::new(self, gpu, Of::Models, &layouts, formats)
        });
        let skins = self.skin_pipes.as_ref().filter(|_| l.skins.is_none());
        let skins = skins.zip(materials).map(|(skins, materials)| {
            let layouts = [layout, &skins.skin_draw_layout, shadow, materials].map(Some);
            let format = |f| compact_skin_vertex_layout(f).expect("a format with bones");
            let formats = SKIN_VERTEX_FORMATS.map(format);
            LitPipes::new(self, gpu, Of::Skins, &layouts, formats)
        });
        let flat = (billboards && l.billboards.is_none()).then(|| {
            let source = derive(Of::Billboards, Of::Billboards.source());
            let shader = gpu
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("d3_lit"),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                });
            let layouts = [layout, draw, &self.atlas_layout, shadow];
            [0, 1].map(|i| make_bb_pipe(&gpu.device, layouts, &shader, self.hdr_format, i))
        });
        let particles = self.particle_pipes.is_some() && l.particles.is_none();
        let particles = particles.then(|| lit_pipeline(self, gpu, layout));
        let splats = (self.has_lit_splats() && l.splats.is_none()).then(|| {
            let source = derive(Of::Splats, Of::Splats.source());
            LiveSplatGpu::new(&gpu.device, [layout, draw, shadow], &source)
                .picture(&gpu.device, self.hdr_format)
        });
        let searches = l.active.as_ref().is_some_and(|a| a.near.is_some());
        let near = (searches && l.near.is_none()).then(|| NearPipes::new(gpu, layout));
        let l = &mut self.lighting;
        l.near = l.near.take().or(near);
        l.shapes = l.shapes.take().or(shapes);
        l.models = l.models.take().or(models);
        l.skins = l.skins.take().or(skins);
        l.billboards = l.billboards.take().or(flat);
        l.particles = l.particles.take().or(particles);
        l.splats = l.splats.take().or(splats);
        if searches {
            l.shapes.iter_mut().for_each(|p| p.add_survey(gpu));
            l.models.iter_mut().for_each(|p| p.add_survey(gpu));
            l.skins.iter_mut().for_each(|p| p.add_survey(gpu));
        }
    }

    /// The pipeline for billboards in this scene's picture, when it is not the ordinary one. The shadow map has only that.
    pub(super) fn lit_billboards(&self, kind: usize) -> Option<&RenderPipeline> {
        let on = self.lighting.active.is_some();
        self.lighting.billboards.as_ref().filter(|_| on)?.get(kind)
    }

    pub(super) fn lit_particles(&self) -> Option<&RenderPipeline> {
        let on = self.lighting.active.is_some();
        self.lighting.particles.as_ref().filter(|_| on)
    }

    /// For clouds that take light. The others are drawn as ever.
    pub(super) fn many_lit_splats(&self) -> Option<&RenderPipeline> {
        let on = self.lighting.active.is_some();
        self.lighting.splats.as_ref().filter(|_| on)
    }

    /// The camera and lights for a see-through thing.
    pub(super) fn group_for(&self, draw: &BlendDraw) -> &wgpu::BindGroup {
        match (draw, &self.lighting.active) {
            (_, None) => &self.frame_group,
            (BlendDraw::Splats(job), _) if !job.lit => &self.frame_group,
            (_, Some(active)) => active.picture_group(),
        }
    }

    pub(super) fn surface_pipes(&self, look: Look) -> SurfacePipes<'_> {
        let lit = self.lighting.active.as_ref().map(|_| &self.lighting);
        let shapes = match (lit.and_then(|l| l.shapes.as_ref()), look) {
            (Some(p), _) => p.of(look).map(|formats| &formats[0]),
            (None, Look::Solid | Look::Survey) => [&self.solid_cull, &self.solid_nocull],
            (None, Look::Blend) => [&self.blend_cull, &self.blend_nocull],
        };
        let plain = self.model_pipes.as_ref().map(|p| match look {
            Look::Solid | Look::Survey => [&p.solid_cull, &p.solid_nocull],
            Look::Blend => [&p.blend_cull, &p.blend_nocull],
        });
        let models = lit.and_then(|l| l.models.as_ref()).map(|p| p.of(look));
        let plain_skins = self.skin_pipes.as_ref().map(|p| match look {
            Look::Solid | Look::Survey => [&p.solid_cull, &p.solid_nocull],
            Look::Blend => [&p.blend_cull, &p.blend_nocull],
        });
        let skins = lit.and_then(|l| l.skins.as_ref()).map(|p| p.of(look));
        SurfacePipes {
            shapes,
            models: models.or(plain),
            skins: skins.or(plain_skins),
        }
    }

    pub(super) fn draw_solids(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        solids: &Solids<'_>,
        look: Look,
    ) {
        let pipes = self.surface_pipes(look);
        let group = match (&self.lighting.active, look) {
            (None, _) => &self.frame_group,
            (Some(active), Look::Survey) => &active.group,
            (Some(active), _) => active.picture_group(),
        };
        pass.set_bind_group(0, group, &[]);
        for &(i, shape, dbl) in solids.shapes {
            let mesh = &self.primitives[&shape];
            pass.set_pipeline(pipes.shapes[usize::from(dbl)]);
            pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
            pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
            pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        }
        self.draw_ter(pass, solids.terrain, pipes.shapes);
        if let Some(pipes) = pipes.models {
            let inside = self.subsurface_models().filter(|_| look == Look::Solid);
            for &job in solids.meshes {
                let inside = inside.filter(|_| self.subsurface.has(job.draw_idx));
                draw_mesh_pass(self, pass, job, inside.unwrap_or(pipes), true);
            }
        }
        if let Some(pipes) = pipes.skins {
            let inside = self.subsurface_skins().filter(|_| look == Look::Solid);
            for &job in solids.skins {
                let inside = inside.filter(|_| self.subsurface.has(job.draw_idx));
                draw_skinned_pass(self, pass, job, inside.unwrap_or(pipes), true);
            }
        }
    }
}
