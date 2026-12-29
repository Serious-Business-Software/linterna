//! Ground that games dig while it is drawn. Each block of a field with a surface in it is uploaded as a model with one
//! part, like a generated mesh, and only the blocks that an edit changed are made again.

use super::cuts::Detail;
use super::generated::{ball_around, upload};
use super::generated_corners::float;
use super::model_and_normal;
use super::models::{CachedModel3d, MeshJob, ModelKey, mesh_uniform};
use super::pipelines::{DrawUniform3d, Renderer3d};
use super::sight::{Jobs, Sight};
use crate::gpu::Gpu;
use game::Color;
use game::d3::{DrawItem3d, DrawList3d, Field3, FieldLook3d, Material3d, MeshData3d, Surface3};
use render_core::frame3d::{FieldInstance3d, Frame3d};
use render_core::view3d::Box3;
use std::collections::{BTreeMap, HashMap};

/// The draw id of a field, and which of the fields with that id in the list it is.
pub(super) type FieldKey = (u32, u32);

/// A block of a field, by its place in each direction.
type Block = [u32; 3];

/// After this many frames in a row without a field, its memory is released.
const KEPT_FRAMES: u8 = 2;

struct Kept {
    /// What the blocks were made from.
    field: Field3,
    look: FieldLook3d,
    blocks: BTreeMap<Block, (CachedModel3d, u64)>,
    /// Frames since it was last drawn.
    unused: u8,
}

/// The fields that the renderer holds now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldStats3d {
    pub fields: usize,
    /// The blocks with a surface in them.
    pub blocks: usize,
    /// Graphics memory for their vertices and indices.
    pub bytes: u64,
    /// How many blocks were uploaded since the start.
    pub uploads: u64,
}

#[derive(Default)]
pub(super) struct FieldCache3d {
    kept: HashMap<FieldKey, Kept>,
    uploads: u64,
}

fn mesh_of(surface: Surface3, look: &FieldLook3d) -> MeshData3d {
    MeshData3d {
        colors: surface
            .materials
            .iter()
            .map(|m| look.color_of(*m))
            .collect(),
        positions: surface.points,
        normals: surface.normals,
        uvs: Vec::new(),
        indices: surface.triangles.into_flattened(),
    }
}

fn all_blocks(field: &Field3) -> Vec<Block> {
    let [nx, ny, nz] = field.blocks();
    let row = |y, z| (0..nx).map(move |x| [x, y, z]);
    let layer = |z| (0..ny).flat_map(move |y| row(y, z));
    (0..nz).flat_map(layer).collect()
}

impl FieldCache3d {
    pub fn get(&self, key: FieldKey, block: Block) -> Option<&CachedModel3d> {
        Some(&self.kept.get(&key)?.blocks.get(&block)?.0)
    }

    /// Brings the blocks of a field up to date. All that changed is made at once, so no picture shows half an edit.
    fn ensure(&mut self, gpu: &Gpu, key: FieldKey, field: &Field3, look: &FieldLook3d) {
        let old = self.kept.remove(&key).filter(|k| k.look == *look);
        // Equal ground shares its memory with that of the last picture, so asking is quick.
        let changed = old.as_ref().and_then(|k| match k.field == *field {
            true => Some(Vec::new()),
            false => field.changed_blocks(&k.field),
        });
        let (mut blocks, changed) = match (old, changed) {
            (Some(old), Some(changed)) => (old.blocks, changed),
            _ => (BTreeMap::new(), all_blocks(field)),
        };
        for block in changed {
            let surface = field.surface(block);
            if surface.triangles.is_empty() {
                blocks.remove(&block);
            } else {
                self.uploads += 1;
                blocks.insert(block, upload(gpu, &mesh_of(surface, look)));
            }
        }
        let kept = Kept {
            field: field.clone(),
            look: look.clone(),
            blocks,
            unused: 0,
        };
        self.kept.insert(key, kept);
    }

    /// The lines between the corners of a block, for the wireframe capture.
    pub fn ensure_edges(&mut self, gpu: &Gpu, key: FieldKey, block: Block) {
        let Some(kept) = self.kept.get_mut(&key) else {
            return;
        };
        if let Some((model, _)) = kept.blocks.get_mut(&block)
            && model.submeshes[0].edge_buffer.is_none()
        {
            let indices = kept.field.surface(block).triangles.into_flattened();
            model.submeshes[0].set_edges(&gpu.device, &indices);
        }
    }

    pub fn finish_frame(&mut self) {
        self.kept.retain(|_, kept| {
            kept.unused += 1;
            kept.unused <= KEPT_FRAMES
        });
    }
}

/// A block to draw, where it goes, and the box around it before it goes there.
pub(super) type FieldPart = (ModelKey, [[f32; 4]; 4], Box3);

impl Renderer3d {
    pub fn field_stats(&self) -> FieldStats3d {
        let blocks = || self.fields.kept.values().flat_map(|k| k.blocks.values());
        FieldStats3d {
            fields: self.fields.kept.len(),
            blocks: blocks().count(),
            bytes: blocks().map(|(_, bytes)| bytes).sum(),
            uploads: self.fields.uploads,
        }
    }

    /// Uploads what changed of a field, and lists its blocks.
    pub(super) fn field_parts(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        inst: &FieldInstance3d,
    ) -> Vec<FieldPart> {
        let (before, rest) = list.items().split_at(inst.item_index as usize);
        let DrawItem3d::Field { field, look, .. } = &rest[0].2 else {
            return Vec::new();
        };
        let same = |(id, _, item): &&(u32, bool, DrawItem3d)| {
            *id == inst.draw_id && matches!(item, DrawItem3d::Field { .. })
        };
        let key = (inst.draw_id, before.iter().filter(same).count() as u32);
        self.ensure_model_pipes(gpu);
        self.fields.ensure(gpu, key, field, look);
        // Two blocks have the same points where they meet. Sums of numbers with few digits are exact, so the points
        // stay the same after each block is moved to its place, and no pixel shows between them.
        let corner = inst.cam_rel_pos.map(|v| (v * 16384.0).round() / 16384.0);
        let side = 16.0 * float(field.def().cell.size());
        let place = |block: Block| {
            let at = [0, 1, 2].map(|k| corner[k] + block[k] as f32 * side);
            model_and_normal(at, [0.0, 0.0, 0.0, 1.0], [1.0; 3]).0
        };
        let blocks = self.fields.kept[&key].blocks.iter();
        let part = |(block, (model, _)): (&Block, &(CachedModel3d, u64))| {
            let around = model.submeshes[0].around;
            (ModelKey::Field(key, *block), place(*block), around)
        };
        blocks.map(part).collect()
    }

    /// Lists the draws of the fields in a camera's picture, and the balls that cast shadows.
    pub(super) fn pack_fields(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        f3d: &Frame3d,
        sight: &mut Sight,
        (draws, jobs): (&mut Vec<DrawUniform3d>, &mut Jobs<MeshJob>),
        bounds: &mut Vec<([f32; 3], f32)>,
    ) {
        for inst in &f3d.fields {
            let DrawItem3d::Field { look, .. } = &list.items()[inst.item_index as usize].2 else {
                continue;
            };
            let material = Material3d {
                roughness: look.roughness,
                ..Material3d::pbr(Color::White)
            };
            let normal = model_and_normal([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]).1;
            for (mesh, model, around) in self.field_parts(gpu, list, inst) {
                if inst.cast_shadows {
                    bounds.push(ball_around(around, &model, [1.0; 3]));
                }
                let shown = sight.shows(&around.placed(&model), inst.cast_shadows);
                if shown.nowhere() {
                    continue;
                }
                let job = MeshJob {
                    draw_idx: draws.len() as u32,
                    mesh,
                    submesh: 0,
                    detail: Detail::Level(0),
                    mat: None,
                    dbl: false,
                };
                draws.push(mesh_uniform(model, normal, None, Some(material), false).0);
                jobs.add(job, shown);
            }
        }
    }
}
