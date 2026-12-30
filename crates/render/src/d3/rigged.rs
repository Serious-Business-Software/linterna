//! Meshes with a skeleton that games make while they run. They are kept beside the generated meshes, and the pipelines of
//! packed skinned models draw them.

use super::generated::{ball_around, part_of};
use super::generated_corners::corners;
use super::models::{CachedModel3d, ModelKey, mesh_uniform};
use super::pipelines::{DrawUniform3d, Renderer3d};
use super::sight::{Jobs, Sight};
use super::skin::{PartMoves, SkinUniform3d, SkinnedJob, build_skin_uniform};
use super::{BlendDraw, model_and_normal};
use crate::gpu::Gpu;
use assets3d::l3d2_types::{L3dSkinnedVertex, VertexFormatId};
use game::d3::{DrawItem3d, DrawList3d, Mesh3dId, PackedTextures3d, RiggedMesh3d, SkinWeights3d};
use render_core::frame3d::{DrawKind3d, Frame3d, Instance3d};
use render_core::view3d::Box3;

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
pub(super) fn upload_rigged(gpu: &Gpu, mesh: &RiggedMesh3d) -> (CachedModel3d, u64) {
    let vertices = skinned_corners(mesh);
    let (bytes, format) = (bytemuck::cast_slice(&vertices), VertexFormatId::Skinned44);
    let mut part = part_of(gpu, mesh.mesh().data(), bytes, format);
    part.bone_palette = mesh.joints().collect();
    part.moves = PartMoves::new(bytes, format, &[]);
    CachedModel3d::of_part(part)
}

/// What a frame draws, what of it is blended, and what has bones, with those.
type Lists<'a> = (
    &'a mut Vec<DrawUniform3d>,
    &'a mut Vec<(f32, BlendDraw)>,
    (&'a mut Jobs<SkinnedJob>, &'a mut Vec<SkinUniform3d>),
);

/// A rigged mesh that is on the graphics card, in its pose.
pub(super) struct Posed {
    pub key: ModelKey,
    pub skin: SkinUniform3d,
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
    ) -> SkinnedJob {
        SkinnedJob {
            draw_idx,
            skin_idx,
            morph_key: None,
            mesh: self.key,
            submesh: 0,
            lod_idx: 0,
            mat,
            dbl,
        }
    }
}

impl Renderer3d {
    /// Uploads the mesh of an item unless it is there, or gives `None` when it is another kind or has no triangles.
    pub(super) fn ensure_posed(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        f3d: &Frame3d,
        inst: &Instance3d,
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
        self.ensure_skin_pipelines(gpu);
        let key = ModelKey::Generated(self.generated.ensure(gpu, mesh.clone().into()));
        let part = &self.uploaded(key)?.submeshes[0];
        let bones = f3d.skin_palettes.get(palette as usize)?;
        let skin = build_skin_uniform(bones, &part.bone_palette);
        Some(Posed {
            key,
            around: part.moves.posed(&skin, &[]),
            skin,
            textures: *textures,
        })
    }

    /// Lists the draws of the rigged meshes of a camera's picture, and the balls that cast shadows.
    pub(super) fn pack_rigged(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        f3d: &Frame3d,
        sight: &mut Sight,
        (draws, blend_draws, (jobs, skins)): Lists<'_>,
        bounds: &mut Vec<([f32; 3], f32)>,
    ) {
        for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
            let Some(posed) = self.ensure_posed(gpu, list, f3d, inst) else {
                continue;
            };
            let mat = posed.textures.and_then(|t| self.packed_textures(gpu, t));
            let (model, normal) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
            let cached = mat.and_then(|(id, i)| self.model_cache.get(id)?.materials.get(i));
            let (uniform, dbl, blend) =
                mesh_uniform(model, normal, cached, Some(inst.material), false);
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
            let job = posed.job((draws.len() as u32, skins.len() as u32), mat, dbl);
            draws.push(uniform);
            skins.push(posed.skin);
            if blend {
                blend_draws.push((inst.cam_space_z, BlendDraw::Skinned(job)));
            } else {
                jobs.add(job, shown);
            }
        }
    }
}
