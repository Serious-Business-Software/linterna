//! Meshes with a skeleton that games make while they run. They are kept beside the generated meshes, and the pipelines of
//! packed skinned models draw them.

use super::generated::{ball_around, part_of};
use super::generated_corners::corners;
use super::models::{CachedModel3d, LodView, ModelKey, mesh_uniform};
use super::pipelines::{DrawUniform3d, Renderer3d};
use super::sight::{Jobs, Sight};
use super::skin::{PartMoves, PreparedSkin, SkinBatch, SkinUniform3d, SkinnedJob};
use super::{BlendDraw, model_and_normal};
use crate::gpu::Gpu;
use assets3d::l3d2_types::{L3dSkinnedVertex, VertexFormatId};
use game::d3::{DrawItem3d, DrawList3d, Mesh3dId, PackedTextures3d, RiggedMesh3d, SkinWeights3d};
use render_core::frame3d::{DrawKind3d, Frame3d, Instance3d};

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
    levels: &[(fixed::Fx, Vec<u32>)],
) -> (CachedModel3d, u64) {
    let vertices = skinned_corners(mesh);
    let (bytes, format) = (bytemuck::cast_slice(&vertices), VertexFormatId::Skinned44);
    let data = mesh.mesh().data();
    let mut indices = std::borrow::Cow::Borrowed(&data.indices);
    for (_, level) in levels {
        indices.to_mut().extend_from_slice(level);
    }
    let mut part = part_of(gpu, data, &indices, bytes, format);
    part.center = part.around.middle;
    let mut start = part.index_count;
    for (distance, level) in levels {
        part.lods.push(assets3d::l3d2_meta::LodRange3d {
            index_offset: start,
            index_count: level.len() as u32,
            min_distance_fx: *distance,
            max_screen_error_px: 0,
        });
        start += level.len() as u32;
    }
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
pub(super) struct Posed<'a> {
    pub key: ModelKey,
    part: &'a super::models::CachedSubmesh3d,
    lod_idx: usize,
    pub skin: PreparedSkin<'a>,
    textures: Option<PackedTextures3d>,
}

impl Posed<'_> {
    /// Its draw, with the uniform and the bones at these places.
    pub fn job(
        self,
        draw_idx: u32,
        skins: &mut Vec<SkinUniform3d>,
        mat: Option<(Mesh3dId, usize)>,
        dbl: bool,
    ) -> SkinnedJob {
        SkinnedJob {
            draw_idx,
            skin_idx: self.skin.submit(skins),
            morph_key: None,
            mesh: self.key,
            submesh: 0,
            lod_idx: self.lod_idx,
            mat,
            dbl,
        }
    }
}

/// A generated rig has nonnegative, normalized skin weights and no morphs.
/// If every matrix coefficient is at most two in magnitude, each transformed
/// coordinate is at most 2 * (|x| + |y| + |z| + 1). A convex blend obeys
/// the same bound. Leave extra room for quantization and GPU rounding.
/// Missing bones use identity. Larger or invalid matrices take the exact path.
fn clearly_hidden(
    sight: &Sight,
    model: &[[f32; 4]; 4],
    mesh: &RiggedMesh3d,
    bones: &[render_core::frame3d::BoneMat3x4],
) -> bool {
    let Some([low, high]) = mesh.mesh().bounds() else {
        return false;
    };
    let largest = |a: fixed::Fx, b: fixed::Fx| (a.0 as f32).abs().max((b.0 as f32).abs()) / 65536.;
    let radius =
        2.01 * (1. + largest(low.x, high.x) + largest(low.y, high.y) + largest(low.z, high.z));
    let envelope = render_core::view3d::Box3 {
        middle: [0.; 3],
        half: [radius; 3],
    };
    !sight.sees(&envelope.placed(model)) && bones.iter().flatten().flatten().all(|x| x.abs() <= 2.)
}

impl Renderer3d {
    /// Uploads the mesh of an item unless it is there, or gives `None` when it is another kind or has no triangles.
    pub(super) fn ensure_posed<'a>(
        &'a mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        f3d: &'a Frame3d,
        inst: &Instance3d,
        batch: &'a mut SkinBatch,
        detail: Option<(&LodView, &[[f32; 4]; 4])>,
    ) -> Option<Posed<'a>> {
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
        let key = if let Some((previous, key)) = &batch.last_rig
            && previous == mesh
        {
            *key
        } else {
            self.ensure_skin_pipelines(gpu);
            let key = ModelKey::Generated(self.generated.ensure(gpu, mesh.clone().into()));
            batch.last_rig = Some((mesh.clone(), key));
            key
        };
        let part = &self.uploaded(key)?.submeshes[0];
        let skin = batch.prepare(f3d, (key, 0, palette), part, &[]);
        let lod_idx = detail.map_or(0, |(view, model)| {
            view.pick(part, model, &f3d.skin_palettes[palette as usize])
        });
        Some(Posed {
            part,
            key,
            lod_idx,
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
        #[cfg(feature = "crowd-profile")]
        let started = std::time::Instant::now();
        let mut batch = SkinBatch::default();
        let view = LodView::new(f3d, false);
        let mut stretches = super::skin::PoseCache::default();
        let mut last_hidden = false;
        let mut last_kept = None;
        let share_stretch = f3d.shared_skin_palettes && view.orthographic();
        for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
            let DrawKind3d::RiggedMesh(palette) = inst.kind else {
                continue;
            };
            let (model, normal) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
            // Probe the cache only in hidden runs. Visible crowds keep one
            // lookup per actor. Always test this actor's own transform.
            let blend = inst.material.alpha_mode == game::d3::AlphaMode3d::Blend;
            if (last_hidden || !f3d.shared_skin_palettes)
                && !inst.cast_shadows
                && !blend
                && let DrawItem3d::RiggedMesh { mesh, .. } =
                    &list.items()[inst.item_index as usize].2
            {
                let hidden = if f3d.shared_skin_palettes {
                    batch
                        .rig_bounds(mesh, palette)
                        .is_some_and(|b| !sight.sees(&b.placed(&model)))
                } else {
                    !mesh.mesh().data().indices.is_empty()
                        && clearly_hidden(sight, &model, mesh, &f3d.skin_palettes[palette as usize])
                };
                if hidden {
                    // A shared pose was prepared in this frame, which keeps its mesh.
                    if !f3d.shared_skin_palettes && last_kept != Some(mesh) {
                        self.generated.keep(&mesh.clone().into());
                        last_kept = Some(mesh);
                    }
                    #[cfg(feature = "crowd-profile")]
                    if f3d.shared_skin_palettes {
                        crate::crowd_profile::record(|c| c.hits += 1);
                    }
                    sight.stats.parts += 1;
                    sight.stats.hidden += 1;
                    continue;
                }
            }
            let Some(mut posed) = self.ensure_posed(gpu, list, f3d, inst, &mut batch, None) else {
                continue;
            };
            if inst.cast_shadows {
                bounds.push(ball_around(posed.skin.around, &model, inst.scale));
            }
            let place = posed.skin.around.placed(&model);
            let shown = sight.shows(&place, inst.cast_shadows && !blend);
            if blend && !shown.seen {
                sight.hidden.push(inst.cam_space_z);
            }
            last_hidden = shown.nowhere();
            if last_hidden {
                #[cfg(feature = "crowd-profile")]
                crate::crowd_profile::record(|c| {
                    c.prepared_hidden += 1;
                });

                posed.skin.hidden();
                continue;
            }
            if posed.part.lods.len() > 1 {
                let bones = &f3d.skin_palettes[palette as usize];
                posed.lod_idx = if share_stretch {
                    let cached = stretches.slot((posed.key, 0, palette));
                    view.pick_with_stretch(posed.part, &model, bones, cached)
                } else {
                    view.pick(posed.part, &model, bones)
                };
            }
            let textures = posed.textures;
            let mut job = posed.job(draws.len() as u32, skins, None, inst.material.double_sided);
            let mat = textures.and_then(|t| self.packed_textures(gpu, t));
            let cached = mat.and_then(|(id, i)| self.model_cache.get(id)?.materials.get(i));
            let (uniform, _, _) = mesh_uniform(model, normal, cached, Some(inst.material), false);
            job.mat = mat;
            draws.push(uniform);
            if blend {
                blend_draws.push((inst.cam_space_z, BlendDraw::Skinned(job)));
            } else {
                jobs.add(job, shown);
            }
        }
        #[cfg(feature = "crowd-profile")]
        crate::crowd_profile::record(|c| {
            c.pack_us += started.elapsed().as_secs_f64() * 1e6;
        });
    }
}
