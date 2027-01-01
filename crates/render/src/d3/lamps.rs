//! Shadows from point and spot lights (`game::d3::LampShadows3d`): one depth texture that holds the maps of every lamp
//! that casts.

use super::Renderer3d;
use super::detail::{LampCost, lamp_cost};
use super::light_cells::{CellLight, FIRST_LIGHT, LightCells, cell_lights, light_cells};
use super::lighting::Solids;
use super::models::{MeshJob, draw_mesh_pass, model_shadow_pipes};
use super::pipelines::{
    DRAW_STRIDE, DrawUniform3d, LightsEnvUniform3d, depth_map, depth_pass, shape_shadow_pipe,
};
use super::skin::{SkinnedJob, draw_skinned_pass, skin_shadow_pipes};
use super::splats::takes_light;
use super::terrain::TerrainJob;
use crate::gpu::Gpu;
use bytemuck::Zeroable;
use game::d3::{DrawItem3d, DrawList3d, Lighting3d, Primitive3d};
use render_core::frame3d::Frame3d;
use render_core::lamps3d::{
    Cone3d, Lamp3d, atlas_size, cast_shares, face_matters, face_side, lamp_faces,
};
use render_core::view3d::{ClipView, PlacedBox};
use wgpu::{BindGroup, Buffer, BufferUsages, RenderPipeline, TextureView};

/// 8 lamps with 6 maps each.
const FACES: usize = 48;

/// One map as the shaders read it.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct FaceUniform {
    /// For places relative to the lamp.
    matrix: [[f32; 4]; 4],
    /// Left, top, width and height as shares of the atlas.
    rect: [f32; 4],
    /// The size of a texel at distance 1, then nothing.
    texel: [f32; 4],
}

/// What shadows from lamps took in the last frame, over all its cameras.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LampShadowStats3d {
    /// Lamps that cast shadows, and could be seen to.
    pub lamps: u32,
    /// Maps that were drawn. A spot has one, and a point light or a wide spot six.
    pub drawn: u32,
    /// Maps that nothing in the picture can look at.
    pub skipped: u32,
    /// Maps that were still right from the frame before.
    pub kept: u32,
    /// The size of the texture with all maps.
    pub texture_bytes: u64,
}

/// Draw both sides of a part into a lamp's map. The sun goes by one, but lamps stand on both sides of walls. Each is made
/// with the first maps after that kind of thing was drawn.
#[derive(Default)]
pub(super) struct BothSides {
    /// For terrain as well.
    shapes: Option<RenderPipeline>,
    models: Option<[RenderPipeline; 4]>,
    skins: Option<[RenderPipeline; 2]>,
}

impl BothSides {
    fn add(&mut self, gpu: &Gpu, r: &Renderer3d) {
        let dev = &gpu.device;
        self.shapes
            .get_or_insert_with(|| shape_shadow_pipe(dev, &r.pipeline_layout, None));
        if r.model_pipes.is_some() {
            self.models
                .get_or_insert_with(|| model_shadow_pipes(dev, r, None));
        }
        if let Some(own) = &r.skin_pipes {
            self.skins
                .get_or_insert_with(|| skin_shadow_pipes(dev, r, &own.skin_draw_layout, None));
        }
    }
}

/// The light setting that a scene is drawn with. Lamp shadows need the shaders of one, so they bring the least.
pub(super) fn lighting_of(list: &DrawList3d) -> Option<Lighting3d> {
    let least = list.lamp_shadows().map(|_| Lighting3d::LIGHTS_ONLY);
    list.lighting().or(least)
}

/// What the shaders read the maps from. Without lamp shadows there is one texel and no light names a map.
pub(super) struct LampMaps {
    pub size: [u32; 2],
    pub atlas: TextureView,
    pub faces: Buffer,
    /// For each map that is drawn, what its matrix is read from, and the group with it.
    views: Vec<(Buffer, BindGroup)>,
}

impl LampMaps {
    pub(super) fn new(gpu: &Gpu, size: [u32; 2]) -> LampMaps {
        LampMaps {
            size,
            atlas: depth_map(gpu, "d3_lamp_shadows", size).create_view(&Default::default()),
            faces: uniform(gpu, size_of::<[FaceUniform; FACES]>()),
            views: Vec::new(),
        }
    }

    fn bytes(&self) -> u64 {
        match self.size {
            [1, 1] => 0,
            [width, height] => u64::from(width) * u64::from(height) * 4,
        }
    }
}

fn uniform(gpu: &Gpu, size: usize) -> Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("d3_lamp_shadows"),
        size: size as u64,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// The lamps that cast in one camera's picture, and the lists of all lights that shine in it.
#[derive(Default)]
pub(super) struct LampView {
    /// None in a scene without more light.
    pub cells: Option<LightCells>,
    /// Their places and ranges.
    pub casting: Vec<([f32; 3], f32)>,
    /// Which items of the list they are.
    items: Vec<u32>,
    /// The maps to draw.
    pub maps: Vec<LampMap>,
    /// All maps by their place in the atlas, also those that are not drawn.
    faces: Vec<FaceUniform>,
}

/// One map, for one camera.
pub(super) struct LampMap {
    /// Whose it is, among those that cast.
    pub lamp: usize,
    /// For places relative to the camera, or to the lamp when everything in it is placed so.
    matrix: [[f32; 4]; 4],
    from_lamp: [[f32; 4]; 4],
    /// Left, top, width and height in texels.
    rect: [u32; 4],
    view: ClipView,
    all: bool,
}

impl LampMap {
    /// Whether to draw what is in this place into it.
    pub fn holds(&self, place: &PlacedBox) -> bool {
        self.all || self.view.sees(place)
    }
}

/// What goes into one map.
pub(super) struct MapJobs {
    pub shapes: Vec<(u32, Primitive3d, bool)>,
    pub terrain: Vec<TerrainJob>,
    pub meshes: Vec<MeshJob>,
    pub skins: Vec<SkinnedJob>,
    /// Draw uniforms and atlases.
    pub billboards: Vec<(u32, usize)>,
    /// For each of the others in this order, the item whose matrix it has, if it has just that.
    pub items: Vec<Option<u32>>,
}

impl MapJobs {
    /// The draw uniforms of what can stand as an item does.
    fn standing(&mut self) -> impl Iterator<Item = &mut u32> {
        let shapes = self.shapes.iter_mut().map(|j| &mut j.0);
        let terrain = self.terrain.iter_mut().map(|j| &mut j.0);
        let meshes = self.meshes.iter_mut().map(|j| &mut j.draw_idx);
        shapes.chain(terrain).chain(meshes)
    }

    pub fn solids(&self) -> Solids<'_> {
        Solids {
            shapes: &self.shapes,
            terrain: &self.terrain,
            meshes: &self.meshes,
            skins: &self.skins,
        }
    }
}

impl LampView {
    /// Places what goes into a map relative to its lamp, when all of it can be. Such a map has the same bits in every frame
    /// in which nothing in it moves, whatever the camera does.
    pub fn place_casters(
        &mut self,
        f3d: &Frame3d,
        jobs: &mut [MapJobs],
        draws: &mut Vec<DrawUniform3d>,
    ) {
        // For each draw uniform, the one with the same thing relative to the lamp at hand.
        let (mut moved, mut lamp) = (Vec::new(), usize::MAX);
        for (map, jobs) in self.maps.iter_mut().zip(jobs) {
            if map.lamp != lamp {
                lamp = map.lamp;
                moved.clear();
            }
            let from = self.items[lamp];
            let place = |item: &Option<u32>| f3d.place_from(from, (*item)?);
            let places: Option<Vec<_>> = jobs.items.iter().map(place).collect();
            let Some(places) = places.filter(|_| jobs.billboards.is_empty()) else {
                continue;
            };
            map.matrix = map.from_lamp;
            for (draw, [x, y, z]) in jobs.standing().zip(places) {
                let old = *draw as usize;
                moved.resize(moved.len().max(old + 1), u32::MAX);
                if moved[old] == u32::MAX {
                    moved[old] = draws.len() as u32;
                    let [a, b, c, _] = draws[old].model;
                    draws.push(DrawUniform3d {
                        model: [a, b, c, [x, y, z, 1.0]],
                        ..DrawUniform3d::zeroed()
                    });
                }
                *draw = moved[old];
            }
        }
    }
}

/// A matrix for places relative to the camera, from one for places relative to `origin`.
fn from_camera(matrix: &[[f32; 4]; 4], origin: [f32; 3]) -> [[f32; 4]; 4] {
    let [x, y, z, end] = matrix.map(|c| c.map(f64::from));
    let [a, b, c] = origin.map(f64::from);
    let moved = [0, 1, 2, 3].map(|r| (end[r] - x[r] * a - y[r] * b - z[r] * c) as f32);
    [matrix[0], matrix[1], matrix[2], moved]
}

fn lamp(CellLight([at, color, way, extra]): &CellLight, casts: bool) -> Lamp3d {
    let [x, y, z, range] = *at;
    Lamp3d {
        place: [x, y, z],
        range,
        strength: color[3] * color[0].max(color[1]).max(color[2]),
        cone: (extra[1] > 0.5).then_some(Cone3d {
            way: [way[0], way[1], way[2]],
            outer_cos: extra[0],
        }),
        casts,
    }
}

impl Renderer3d {
    /// What shadows from lamps took in the last frame.
    pub fn lamp_shadow_stats(&self) -> LampShadowStats3d {
        self.lamp_shadows
    }

    /// How many lamps of one camera's view can cast here, and the texels along a side of their maps.
    fn lamp_room(&self, gpu: &Gpu, list: &DrawList3d, reduced: bool) -> Option<(u32, u32)> {
        let setting = list.lamp_shadows()?;
        let LampCost { lamps, side } = lamp_cost(self.detail, reduced);
        let most = lamps.min(u32::from(setting.most));
        let largest = gpu.device.limits().max_texture_dimension_2d;
        Some((most, face_side(most, side, largest)))
    }

    /// The size of the texture with the maps of this scene, which is one texel without any.
    pub(super) fn lamp_atlas(&self, gpu: &Gpu, list: &DrawList3d, reduced: bool) -> [u32; 2] {
        let room = self.lamp_room(gpu, list, reduced);
        room.map_or([1, 1], |(most, side)| atlas_size(most, side))
    }

    /// Lists the lights of one camera's view, and picks those that cast shadows and the maps that they need. It comes
    /// before anything is listed to draw, since things out of view are only kept when light of these reaches them.
    pub(super) fn choose_lamps(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        f3d: &Frame3d,
        reduced: bool,
    ) -> LampView {
        if self.lighting.active.is_none() {
            return LampView::default();
        }
        let lights = cell_lights(list, f3d);
        let mut cells = light_cells(f3d, &lights);
        let mut out = LampView::default();
        if let Some(room) = self.lamp_room(gpu, list, reduced) {
            let casts = |k: usize| {
                let item = &list.items()[f3d.lights.0[k].0 as usize].2;
                matches!(item, DrawItem3d::Light { shadows: true, .. })
            };
            let kept = cells.kept.iter().map(|&k| lamp(&lights[k], casts(k)));
            let kept: Vec<Lamp3d> = kept.collect();
            let item = |index: u32| &list.items()[index as usize].2;
            let clouds = f3d.particles.iter().map(|p| item(p.item_index));
            // Both take light at their middles, which can be out of the picture.
            let anywhere = self.draws_unseen()
                || clouds
                    .into_iter()
                    .any(|i| matches!(i, DrawItem3d::Particles { cloud } if cloud.lit))
                || f3d.splats.iter().any(|s| takes_light(item(s.item_index)));
            self.list_maps(&mut out, f3d, (&kept, &mut cells), room, anywhere);
        }
        out.cells = Some(cells);
        out
    }

    fn list_maps(
        &mut self,
        out: &mut LampView,
        f3d: &Frame3d,
        (kept, cells): (&[Lamp3d], &mut LightCells),
        (most, side): (u32, u32),
        anywhere: bool,
    ) {
        let all = self.draws_unseen();
        let view = ClipView::new(&f3d.camera_view_proj);
        let shares = cast_shares(&view, kept, most as usize);
        // One with no share casts nothing that could be seen.
        let casting = shares.into_iter().filter(|s| s.1 > 0.0);
        let [wide, high] = atlas_size(most, side).map(|v| v as f32);
        out.faces = vec![FaceUniform::zeroed(); FACES];
        for (block, (k, share)) in (0..).zip(casting) {
            let lamp = &kept[k];
            out.casting.push((lamp.place, lamp.range));
            out.items.push(f3d.lights.0[cells.kept[k]].0);
            self.lamp_shadows.lamps += 1;
            let first = 6 * block as usize;
            // The last two numbers of a light: one more than its first map, and how dark its shadows are.
            let extra = &mut cells.texels[FIRST_LIGHT + 4 * k + 3];
            (extra[2], extra[3]) = ((first as f32 + 1.0).to_bits(), share.to_bits());
            for (at, face) in (first..).zip(lamp_faces(lamp, block, side)) {
                let [x, y, w, h] = face.rect.map(|v| v as f32);
                out.faces[at] = FaceUniform {
                    matrix: face.matrix,
                    rect: [x / wide, y / high, w / wide, h / high],
                    texel: [face.texel, 0.0, 0.0, 0.0],
                };
                if !all && !face_matters(&f3d.camera_view_proj, lamp, &face, anywhere) {
                    self.lamp_shadows.skipped += 1;
                    continue;
                }
                self.lamp_shadows.drawn += 1;
                let matrix = from_camera(&face.matrix, lamp.place);
                out.maps.push(LampMap {
                    lamp: block as usize,
                    matrix,
                    from_lamp: face.matrix,
                    rect: face.rect,
                    view: ClipView::new(&matrix),
                    all,
                });
            }
        }
    }

    /// Uploads where one camera's maps are, and what each of them is drawn with.
    pub(super) fn upload_lamps(&mut self, gpu: &Gpu, lamps: &LampView) {
        if !lamps.maps.is_empty() {
            let mut pipes = std::mem::take(&mut self.lighting.both_sides);
            pipes.add(gpu, self);
            self.lighting.both_sides = pipes;
        }
        let (camera, layout) = (&self.camera_buf, &self.frame_layout);
        let Some(active) = self.lighting.active.as_mut() else {
            return;
        };
        let made = &mut active.lamps;
        self.lamp_shadows.texture_bytes = made.bytes();
        let write = |to: &Buffer, bytes: &[u8]| gpu.queue.write_buffer(to, 0, bytes);
        if !lamps.faces.is_empty() {
            write(&made.faces, bytemuck::cast_slice(&lamps.faces));
        }
        for (k, map) in lamps.maps.iter().enumerate() {
            if k == made.views.len() {
                let lights = uniform(gpu, size_of::<LightsEnvUniform3d>());
                let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
                let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("d3_lamp_shadows"),
                    layout,
                    entries: &[
                        entry(0, camera.as_entire_binding()),
                        entry(1, lights.as_entire_binding()),
                    ],
                });
                made.views.push((lights, group));
            }
            let lights = LightsEnvUniform3d {
                shadow_vp: map.matrix,
                ..LightsEnvUniform3d::zeroed()
            };
            write(&made.views[k].0, bytemuck::bytes_of(&lights));
        }
    }

    /// Draws what each of one camera's maps holds.
    pub(super) fn draw_lamp_maps(
        &self,
        enc: &mut wgpu::CommandEncoder,
        lamps: &LampView,
        jobs: &[MapJobs],
    ) {
        let Some(active) = &self.lighting.active else {
            return;
        };
        if lamps.casting.is_empty() {
            return;
        }
        let mut pass = depth_pass(enc, "d3_lamp_shadow_pass", &active.lamps.atlas);
        for ((map, jobs), (_, group)) in lamps.maps.iter().zip(jobs).zip(&active.lamps.views) {
            let [x, y, w, h] = map.rect;
            let [left, top, wide, high] = map.rect.map(|v| v as f32);
            pass.set_viewport(left, top, wide, high, 0.0, 1.0);
            pass.set_scissor_rect(x, y, w, h);
            pass.set_bind_group(0, group, &[]);
            self.draw_casting(&mut pass, &jobs.solids(), Some(&self.lighting.both_sides));
            self.draw_bbs(&mut pass, 2, &jobs.billboards);
        }
    }

    /// Draws what casts shadows into a map that the pass has been set to, and with `both` both sides of what has two.
    pub(super) fn draw_casting(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        casting: &Solids<'_>,
        both: Option<&BothSides>,
    ) {
        let one = &self.shadow_pipe;
        let pipes = [one, both.and_then(|b| b.shapes.as_ref()).unwrap_or(one)];
        for &(i, shape, dbl) in casting.shapes {
            pass.set_pipeline(pipes[usize::from(dbl)]);
            let mesh = &self.primitives[&shape];
            pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
            pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
            pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        }
        self.draw_ter(pass, casting.terrain, pipes);
        if let Some(mp) = &self.model_pipes {
            let one = &mp.shadow_pipe;
            let pipes = [one, both.and_then(|b| b.models.as_ref()).unwrap_or(one)];
            for &job in casting.meshes {
                draw_mesh_pass(self, pass, job, pipes, false);
            }
        }
        if let Some(sp) = &self.skin_pipes {
            let one = &sp.shadow_pipe;
            let pipes = [one, both.and_then(|b| b.skins.as_ref()).unwrap_or(one)];
            for &job in casting.skins {
                draw_skinned_pass(self, pass, job, pipes, false);
            }
        }
    }
}
