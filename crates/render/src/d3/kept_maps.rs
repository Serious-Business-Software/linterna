//! Maps of lamps that stay from one frame to the next. One does when drawing it again would give the same bits, which is
//! found by comparing what would go into it with what it was drawn from. So no frame looks different for what came before.

use super::Renderer3d;
use super::cuts::Detail;
use super::lamps::{LampMap, LampView, MapJobs};
use super::models::ModelKey;
use super::pipelines::DrawUniform3d;
use super::terrain::TerrainCache3d;
use bytemuck::Zeroable;
use game::d3::Primitive3d;
use render_core::frame3d::Frame3d;

type Bits = [[u32; 4]; 4];

/// The triangles of a thing in a map.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Primitive(Primitive3d),
    /// Which upload made its mesh, and which of its indices.
    Ground(u64, [u32; 2]),
    /// The pack and place of a model, which are never loaded anew, its part, and the version of that.
    Model((usize, u16), usize, usize),
}

/// A thing in a map: what it is, whether both its sides are drawn, and its matrix relative to the lamp.
type Caster = (Shape, bool, Bits);

/// What a part of the texture holds, and all that it was drawn from.
#[derive(PartialEq)]
pub(super) struct Held {
    /// Left, top, width and height in texels.
    rect: [u32; 4],
    /// That of the map, or zeros for an empty one.
    matrix: Bits,
    /// In the order of the list, since that in which they are drawn changes with the camera and never what comes out.
    casters: Vec<Caster>,
}

impl Held {
    fn nothing(rect: [u32; 4]) -> Held {
        Held {
            rect,
            matrix: Bits::default(),
            casters: Vec::new(),
        }
    }
}

fn bits(matrix: &[[f32; 4]; 4]) -> Bits {
    matrix.map(|column| column.map(f32::to_bits))
}

impl MapJobs {
    /// What is in the map, in the order of `standing`, if all of it can be told apart from anything else.
    fn shapes(&self, grounds: &TerrainCache3d) -> Option<Vec<(Shape, bool)>> {
        let shape = |j: &(u32, Primitive3d, bool)| Some((Shape::Primitive(j.1), j.2));
        let ground = |&(_, key, first, count, both)| {
            let made = grounds.entries.get(&key)?.6;
            Some((Shape::Ground(made, [first, count]), both))
        };
        let meshes = self.meshes.iter().map(|j| match (j.mesh, j.detail) {
            (ModelKey::Packed(id), Detail::Level(level)) => {
                let model = (std::ptr::from_ref(id.pack) as usize, id.index);
                Some((Shape::Model(model, j.submesh, level), j.dbl))
            }
            _ => None,
        });
        let shapes = self.shapes.iter().map(shape);
        let grounds = self.terrain.iter().map(ground);
        shapes.chain(grounds).chain(meshes).collect()
    }

    /// The matrix of everything in the map relative to the lamp, which is an item of the list too. None when something in
    /// it does not stand as an item does.
    fn beside(&self, lamp: u32, f3d: &Frame3d) -> Option<Vec<[f32; 3]>> {
        let place = |item: &Option<u32>| f3d.place_from(lamp, (*item)?);
        let places = self.items.iter().map(place).collect::<Option<_>>();
        places.filter(|_| self.billboards.is_empty())
    }
}

impl LampMap {
    /// Places what goes into the map relative to its lamp, when all of it can be, and says what it then holds. `moved` has
    /// for each draw uniform the one with the same thing relative to this lamp.
    fn place_casters(
        &mut self,
        (jobs, places): (&mut MapJobs, Vec<[f32; 3]>),
        (before, grounds): (&[Held], &TerrainCache3d),
        draws: &mut Vec<DrawUniform3d>,
        moved: &mut Vec<u32>,
    ) -> Option<Held> {
        self.matrix = self.from_lamp;
        let models = jobs.standing().zip(places).map(|(draw, [x, y, z])| {
            let [a, b, c, _] = draws[*draw as usize].model;
            [a, b, c, [x, y, z, 1.0]]
        });
        let models: Vec<[[f32; 4]; 4]> = models.collect();
        let held = jobs.shapes(grounds).map(|shapes| {
            let mut held = Held::nothing(self.rect);
            if !shapes.is_empty() {
                held.matrix = bits(&self.matrix);
            }
            let casters = shapes.into_iter().zip(&models);
            let casters = casters.map(|((shape, both), model)| (shape, both, bits(model)));
            let mut casters: Vec<_> = jobs.items.iter().zip(casters).collect();
            casters.sort_by_key(|c| *c.0);
            held.casters = casters.into_iter().map(|c| c.1).collect();
            held
        });
        self.stays = held.as_ref().is_some_and(|held| before.contains(held));
        if self.stays {
            *jobs = MapJobs::default();
            return held;
        }
        for (draw, model) in jobs.standing().zip(models) {
            let old = *draw as usize;
            moved.resize(moved.len().max(old + 1), u32::MAX);
            if moved[old] == u32::MAX {
                moved[old] = draws.len() as u32;
                draws.push(DrawUniform3d {
                    model,
                    ..DrawUniform3d::zeroed()
                });
            }
            *draw = moved[old];
        }
        held
    }
}

impl Renderer3d {
    /// Whether maps of lamps stay from one frame to the next, which changes no pixel. They do unless told otherwise, but not
    /// in a `Capturer`, whose pictures need not follow each other. For tests and measurements.
    pub fn keep_lamp_maps(&mut self, on: bool) {
        self.views.maps_anew = !on;
    }

    /// Places what goes into maps relative to their lamps where it can be, and finds the maps that stay as they are.
    pub(super) fn place_casters(
        &mut self,
        f3d: &Frame3d,
        (lamps, jobs): (&mut LampView, &mut [MapJobs]),
        draws: &mut Vec<DrawUniform3d>,
    ) {
        let Some(active) = &mut self.lighting.active else {
            return;
        };
        let mut before = std::mem::take(&mut active.lamps.holds);
        if self.views.maps_anew {
            before.clear();
        }
        let (mut now, mut moved, mut lamp) = (Vec::new(), Vec::new(), usize::MAX);
        for (map, jobs) in lamps.maps.iter_mut().zip(jobs) {
            if map.lamp != lamp {
                lamp = map.lamp;
                moved.clear();
            }
            let places = jobs.beside(lamps.items[lamp], f3d);
            let known = (&before[..], &self.terrain);
            let held = places
                .and_then(|places| map.place_casters((jobs, places), known, draws, &mut moved));
            if map.stays {
                self.lamp_shadows.kept += 1;
                self.lamp_shadows.drawn -= 1;
                lamps.some_stay |= held.as_ref().is_some_and(|held| !held.casters.is_empty());
            } else {
                lamps.wipe.push(map.rect);
            }
            now.extend(held);
        }
        for &rect in &lamps.left_out {
            let held = Held::nothing(rect);
            if !before.contains(&held) {
                lamps.wipe.push(rect);
            }
            now.push(held);
        }
        active.lamps.holds = now;
    }
}

/// Draws a triangle at the far end over the whole of a map.
pub(super) fn wipe_pipe(device: &wgpu::Device) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("d3_lamp_wipe"),
        source: wgpu::ShaderSource::Wgsl(include_str!("wipe.wgsl").into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("d3_lamp_wipe"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: None,
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth24Plus,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}
