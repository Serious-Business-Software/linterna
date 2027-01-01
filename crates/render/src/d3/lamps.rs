//! Shadows from point and spot lights (`game::d3::LampShadows3d`): one depth texture that holds the maps of every lamp
//! that casts.

use super::Renderer3d;
use super::detail::{LampCost, lamp_cost};
use super::light_cells::{CellLight, LightCells, cell_lights, light_cells};
use super::lighting::Solids;
use super::models::MeshJob;
use super::pipelines::depth_map;
use super::skin::SkinnedJob;
use super::splats::takes_light;
use super::terrain::TerrainJob;
use crate::gpu::Gpu;
use game::d3::{DrawItem3d, DrawList3d, Lighting3d, Primitive3d};
use render_core::frame3d::Frame3d;
use render_core::lamps3d::{Cone3d, Lamp3d, cast_shares, face_matters, face_side, lamp_faces};
use render_core::view3d::{ClipView, PlacedBox};
use wgpu::{Buffer, BufferUsages, TextureView};

/// The matrix, the place in the atlas and the size of a texel of 8 lamps with 6 maps each.
const FACES_BYTES: u64 = 48 * 96;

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

/// The light setting that a scene is drawn with. Lamp shadows need the shaders of one, so they bring the least.
pub(super) fn lighting_of(list: &DrawList3d) -> Option<Lighting3d> {
    let least = list.lamp_shadows().map(|_| Lighting3d::LIGHTS_ONLY);
    list.lighting().or(least)
}

/// What the shaders read the maps from. Without lamp shadows there is one texel and no light names a map.
pub(super) struct LampMaps {
    pub atlas: TextureView,
    pub faces: Buffer,
}

impl LampMaps {
    pub(super) fn none(gpu: &Gpu) -> LampMaps {
        LampMaps {
            atlas: depth_map(gpu, "d3_lamp_shadows", [1, 1]).create_view(&Default::default()),
            faces: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("d3_lamp_shadows"),
                size: FACES_BYTES,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }
}

/// The lamps that cast in one camera's picture, and the lists of all lights that shine in it.
#[derive(Default)]
pub(super) struct LampView {
    /// None in a scene without more light.
    pub cells: Option<LightCells>,
    /// Their places and ranges.
    pub casting: Vec<([f32; 3], f32)>,
    /// The maps to draw.
    pub maps: Vec<LampMap>,
}

/// One map, for one camera.
pub(super) struct LampMap {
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
}

impl MapJobs {
    pub fn solids(&self) -> Solids<'_> {
        Solids {
            shapes: &self.shapes,
            terrain: &self.terrain,
            meshes: &self.meshes,
            skins: &self.skins,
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
        let cells = light_cells(f3d, &lights);
        let mut out = LampView::default();
        if let Some(setting) = list.lamp_shadows() {
            let LampCost { lamps, side } = lamp_cost(self.detail, reduced);
            let most = lamps.min(u32::from(setting.most));
            let largest = gpu.device.limits().max_texture_dimension_2d;
            let side = face_side(most, side, largest);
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
            self.list_maps(&mut out, f3d, &kept, (most, side), anywhere);
        }
        out.cells = Some(cells);
        out
    }

    fn list_maps(
        &mut self,
        out: &mut LampView,
        f3d: &Frame3d,
        kept: &[Lamp3d],
        (most, side): (u32, u32),
        anywhere: bool,
    ) {
        let all = self.draws_unseen();
        let view = ClipView::new(&f3d.camera_view_proj);
        let shares = cast_shares(&view, kept, most as usize);
        // One with no share casts nothing that could be seen.
        let casting = shares.into_iter().filter(|s| s.1 > 0.0);
        for (block, (k, _)) in (0..).zip(casting) {
            let lamp = &kept[k];
            out.casting.push((lamp.place, lamp.range));
            self.lamp_shadows.lamps += 1;
            for face in lamp_faces(lamp, block, side) {
                if !all && !face_matters(&f3d.camera_view_proj, lamp, &face, anywhere) {
                    self.lamp_shadows.skipped += 1;
                    continue;
                }
                self.lamp_shadows.drawn += 1;
                out.maps.push(LampMap {
                    view: ClipView::new(&from_camera(&face.matrix, lamp.place)),
                    all,
                });
            }
        }
    }
}
