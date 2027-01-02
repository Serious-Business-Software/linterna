//! Meshes with a skeleton that games make while they run. They are kept beside the generated meshes, and the pipelines of
//! packed skinned models draw them.

use super::generated::{ball_around, part_of};
use super::generated_corners::corners;
use super::models::{CachedModel3d, LodView, ModelKey, mesh_uniform};
use super::pipelines::{DrawUniform3d, Renderer3d};
use super::poses::{PoseKey, SkinBatch, bones_of};
use super::sight::{Jobs, Sight};
use super::skin::{PartMoves, SkinnedJob};
use super::{BlendDraw, model_and_normal};
use crate::gpu::Gpu;
use assets3d::l3d2_meta::LodRange3d;
use assets3d::l3d2_types::{L3dSkinnedVertex, VertexFormatId};
use fixed::Fx;
use game::d3::{
    AlphaMode3d, DrawItem3d, DrawList3d, GeneratedMesh3d, Mesh3dId, PackedTextures3d, RiggedMesh3d,
    SkinWeights3d,
};
use render_core::frame3d::{BoneMat3x4, DrawKind3d, Frame3d, Instance3d};
use render_core::view3d::Box3;
use std::borrow::Cow;

/// The weights as parts of 65,535, which they add up to: the shader does not divide by their sum.
fn shares(skin: &SkinWeights3d) -> [u16; 4] {
    let raw = skin.weights.map(|w| i64::from(w.0));
    let sum: i64 = raw.iter().sum::<i64>().max(1);
    let mut parts = raw.map(|w| w * 65_535 / sum);
    let left = 65_535 - parts.iter().sum::<i64>();
    if let Some(largest) = parts.iter_mut().max() {
        *largest += left;
    }
    parts.map(|p| p as u16)
}

/// One vertex for each position. Its joints are places in the list of those that the mesh uses.
pub fn skinned_corners(mesh: &RiggedMesh3d) -> Vec<L3dSkinnedVertex> {
    let used: Vec<u16> = mesh.joints().collect();
    // One that is not in the list has no weight.
    let place = |joint: u16| used.binary_search(&joint).unwrap_or(0) as u8;
    let plain = corners(mesh.mesh().data()).into_iter();
    let vertex = |(v, skin): (_, &SkinWeights3d)| {
        let assets3d::l3d2_types::L3dStaticVertex {
            pos,
            qtangent,
            color,
            uv0,
        } = v;
        L3dSkinnedVertex {
            pos,
            qtangent,
            color,
            uv0,
            joints: skin.joints.map(place),
            weights: shares(skin),
        }
    };
    plain.zip(mesh.skin()).map(vertex).collect()
}

/// The mesh as a model with one part and no material, and how many bytes it takes.
pub(super) fn upload_rigged(
    gpu: &Gpu,
    mesh: &RiggedMesh3d,
    levels: &[(Fx, Vec<u32>)],
) -> (CachedModel3d, u64) {
    let vertices = skinned_corners(mesh);
    let (bytes, format) = (bytemuck::cast_slice(&vertices), VertexFormatId::Skinned44);
    let data = mesh.mesh().data();
    let mut indices = Cow::Borrowed(&data.indices);
    for (_, level) in levels {
        indices.to_mut().extend_from_slice(level);
    }
    let mut part = part_of(gpu, data, &indices, bytes, format);
    let mut start = part.index_count;
    for (distance, level) in levels {
        let index_count = level.len() as u32;
        part.lods.push(LodRange3d {
            index_offset: start,
            index_count,
            max_screen_error_px: 0,
            min_distance_fx: *distance,
        });
        start += index_count;
    }
    part.center = part.around.middle;
    part.bone_palette = mesh.joints().collect();
    part.moves = PartMoves::new(bytes, format, &[]);
    CachedModel3d::of_part(part)
}

/// What a frame draws, what of it is blended, and what has bones, with those.
type Lists<'a> = (
    &'a mut Vec<DrawUniform3d>,
    &'a mut Vec<(f32, BlendDraw)>,
    (&'a mut Jobs<SkinnedJob>, &'a mut SkinBatch),
);

/// A rigged mesh that is on the graphics card, in its pose.
pub(super) struct Posed {
    key: PoseKey,
    /// In the space of the mesh.
    pub around: Box3,
    textures: Option<PackedTextures3d>,
}

impl Posed {
    /// Its draw, with the uniform and the bones at these places.
    pub fn job(
        &self,
        (draw_idx, skin_idx): (u32, u32),
        mat: Option<(Mesh3dId, usize)>,
        dbl: bool,
        lod_idx: usize,
    ) -> SkinnedJob {
        SkinnedJob {
            draw_idx,
            skin_idx,
            morph_key: None,
            mesh: self.key.0,
            submesh: 0,
            lod_idx,
            mat,
            dbl,
        }
    }
}

/// Whether an actor is so far out of view that these bones cannot bring it back. Each of its points goes to a mix of where
/// its bones put it. While no number of a matrix is over 2, none of those is farther from the origin of the mesh,
/// on any axis, than twice 1 + |x| + |y| + |z|. The half percent more is for rounding.
fn clearly_hidden(
    sight: &Sight,
    model: &[[f32; 4]; 4],
    mesh: &GeneratedMesh3d,
    bones: &[BoneMat3x4],
) -> bool {
    let Some([low, high]) = mesh.bounds().filter(|_| !mesh.data().indices.is_empty()) else {
        return false;
    };
    let farthest = |a: Fx, b: Fx| (a.0 as f32).abs().max((b.0 as f32).abs()) / 65_536.0;
    let [x, y, z] =
        [(low.x, high.x), (low.y, high.y), (low.z, high.z)].map(|(a, b)| farthest(a, b));
    let reach = Box3 {
        middle: [0.0; 3],
        half: [2.01 * (1.0 + x + y + z); 3],
    };
    // A number that is not one fails the comparison, and then the pose itself is looked at.
    !sight.sees(&reach.placed(model)) && bones.iter().flatten().flatten().all(|n| n.abs() <= 2.0)
}

impl Renderer3d {
    /// Uploads the mesh of an item unless it is there, or gives `None` when it is another kind or has no triangles.
    pub(super) fn ensure_posed(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        f3d: &Frame3d,
        inst: &Instance3d,
        batch: &mut SkinBatch,
    ) -> Option<Posed> {
        let DrawKind3d::RiggedMesh(palette) = inst.kind else {
            return None;
        };
        let DrawItem3d::RiggedMesh { mesh, textures, .. } =
            &list.items()[inst.item_index as usize].2
        else {
            return None;
        };
        if mesh.mesh().data().indices.is_empty() {
            return None;
        }
        f3d.skin_palettes.get(palette as usize)?;
        let model = match &batch.last_rig {
            Some((last, model)) if last == mesh => *model,
            _ => {
                self.ensure_skin_pipelines(gpu);
                let model = ModelKey::Generated(self.generated.ensure(gpu, mesh.clone().into()));
                batch.last_rig = Some((mesh.clone(), model));
                model
            }
        };
        let key = (model, 0, palette);
        let around = if let Some(around) = batch.known_box(f3d, key) {
            around
        } else {
            batch.around(f3d, key, &self.uploaded(model)?.submeshes[0], &[])
        };
        Some(Posed {
            key,
            around,
            textures: *textures,
        })
    }

    /// Where the bones of a mesh that is drawn are in the buffer, and its level of detail.
    pub(super) fn place_bones(
        &self,
        f3d: &Frame3d,
        posed: &Posed,
        batch: &mut SkinBatch,
        (view, model): (&LodView, &[[f32; 4]; 4]),
    ) -> (u32, usize) {
        let mesh = self.uploaded(posed.key.0).expect("it was made for this");
        let (key, part) = (posed.key, &mesh.submeshes[0]);
        let level = batch.level(view, f3d, key, part, model);
        (batch.place(f3d, key, part), level)
    }

    /// Lists the draws of the rigged meshes of a camera's picture, and the balls that cast shadows.
    pub(super) fn pack_rigged(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        (f3d, reduced_quality): (&Frame3d, bool),
        sight: &mut Sight,
        (draws, blend_draws, (jobs, batch)): Lists<'_>,
        bounds: &mut Vec<([f32; 3], f32)>,
    ) {
        let view = LodView::new(f3d, reduced_quality);
        let mut last_kept = None;
        for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
            let DrawKind3d::RiggedMesh(palette) = inst.kind else {
                continue;
            };
            let (model, normal) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
            let blend = inst.material.alpha_mode == AlphaMode3d::Blend;
            // Actors that share a pose look up its box, which is quicker still.
            if !f3d.shared_skin_palettes
                && !blend
                && !inst.cast_shadows
                && let DrawItem3d::RiggedMesh { mesh, .. } =
                    &list.items()[inst.item_index as usize].2
                && clearly_hidden(sight, &model, mesh.mesh(), bones_of(f3d, palette))
            {
                // Nothing else marks it as used in this frame.
                if last_kept != Some(mesh) {
                    self.generated.keep(&mesh.clone().into());
                    last_kept = Some(mesh);
                }
                sight.stats.parts += 1;
                sight.stats.hidden += 1;
                continue;
            }
            let Some(posed) = self.ensure_posed(gpu, list, f3d, inst, batch) else {
                continue;
            };
            if inst.cast_shadows {
                bounds.push(ball_around(posed.around, &model, inst.scale));
            }
            let place = posed.around.placed(&model);
            let shown = sight.shows(&place, inst.cast_shadows && !blend);
            if blend && !shown.seen {
                sight.hidden.push(inst.cam_space_z);
            }
            if shown.nowhere() {
                continue;
            }
            let mat = posed.textures.and_then(|t| self.packed_textures(gpu, t));
            let cached = mat.and_then(|(id, i)| self.model_cache.get(id)?.materials.get(i));
            let (uniform, dbl, _) = mesh_uniform(model, normal, cached, Some(inst.material), false);
            let (bones, level) = self.place_bones(f3d, &posed, batch, (&view, &model));
            let job = posed.job((draws.len() as u32, bones), mat, dbl, level);
            draws.push(uniform);
            if blend {
                blend_draws.push((inst.cam_space_z, BlendDraw::Skinned(job)));
            } else {
                jobs.add(job, shown);
            }
        }
    }
}
