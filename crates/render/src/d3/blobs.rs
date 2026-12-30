//! Soft bodies whose parts melt together. The skin of a blob is made when its shapes changed since the last picture, and
//! is uploaded as a model with one part, like a generated mesh.

use super::generated::upload;
use super::models::{CachedModel3d, ModelKey};
use super::pipelines::Renderer3d;
use crate::gpu::Gpu;
use fixed::{Fx, Vec3Fx};
use game::Color;
use game::d3::{DrawItem3d, DrawList3d, FieldLook3d, MeshData3d};
use render_core::blob3d::{BlobMesh3d, BlobShape3d, blob_cells};
use render_core::frame3d::{DrawKind3d, Frame3d, Instance3d};
use std::collections::HashMap;

/// The draw id of a blob, and which of the blobs with that id in the list it is.
pub(super) type BlobKey = (u32, u32);

/// After this many frames in a row without a blob, its memory is released.
const KEPT_FRAMES: u8 = 2;

struct Kept {
    /// What the skin was made from.
    shape: BlobShape3d,
    colors: Vec<Color>,
    cells: u32,
    /// `None` when nothing of it can be seen.
    model: Option<(CachedModel3d, u64)>,
    indices: Vec<u32>,
    /// Frames since it was last drawn.
    unused: u8,
}

/// The blobs that the renderer holds now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlobStats3d {
    pub blobs: usize,
    pub triangles: usize,
    /// Graphics memory for their vertices and indices.
    pub bytes: u64,
    /// How many skins were uploaded since the start.
    pub uploads: u64,
}

#[derive(Default)]
pub(super) struct BlobCache3d {
    kept: HashMap<BlobKey, Kept>,
    uploads: u64,
    /// For the item at each place in the list, where its skin is kept and how many cells it has.
    turns: HashMap<u32, (BlobKey, u32)>,
}

fn mesh_of(mesh: BlobMesh3d, colors: &[Color]) -> MeshData3d {
    let fixed = |v: &[f32; 3]| {
        let [x, y, z] = v.map(|v| Fx((v * 65536.0).round() as i32));
        Vec3Fx::new(x, y, z)
    };
    let look = FieldLook3d::colors(colors);
    MeshData3d {
        positions: mesh.points.iter().map(fixed).collect(),
        normals: mesh.normals.iter().map(fixed).collect(),
        colors: mesh.materials.iter().map(|m| look.color_of(*m)).collect(),
        uvs: Vec::new(),
        indices: mesh.triangles.into_flattened(),
    }
}

impl BlobCache3d {
    pub fn get(&self, key: BlobKey) -> Option<&CachedModel3d> {
        Some(&self.kept.get(&key)?.model.as_ref()?.0)
    }

    /// Makes the skin of a blob, unless that of the last picture is the same. Says whether there is anything to draw.
    fn ensure(
        &mut self,
        gpu: &Gpu,
        (key, cells): (BlobKey, u32),
        shape: &BlobShape3d,
        colors: &[Color],
    ) -> bool {
        if let Some(kept) = self.kept.get_mut(&key)
            && (kept.cells, &kept.shape, &kept.colors[..]) == (cells, shape, colors)
        {
            kept.unused = 0;
            return kept.model.is_some();
        }
        let data = mesh_of(shape.mesh(cells), colors);
        let model = (!data.indices.is_empty()).then(|| upload(gpu, &data));
        let some = model.is_some();
        self.uploads += u64::from(some);
        let kept = Kept {
            shape: shape.clone(),
            colors: colors.to_vec(),
            cells,
            model,
            indices: data.indices,
            unused: 0,
        };
        self.kept.insert(key, kept);
        some
    }

    /// The lines between the corners of a skin, for the wireframe capture.
    pub fn ensure_edges(&mut self, gpu: &Gpu, key: BlobKey) {
        if let Some(kept) = self.kept.get_mut(&key)
            && let Some((model, _)) = &mut kept.model
            && model.submeshes[0].edge_buffer.is_none()
        {
            model.submeshes[0].set_edges(&gpu.device, &kept.indices);
        }
    }

    pub fn finish_frame(&mut self) {
        self.kept.retain(|_, kept| {
            kept.unused += 1;
            kept.unused <= KEPT_FRAMES
        });
    }
}

impl Renderer3d {
    pub fn blob_stats(&self) -> BlobStats3d {
        let kept = || self.blobs.kept.values();
        BlobStats3d {
            blobs: kept().count(),
            triangles: kept().map(|k| k.indices.len() / 3).sum(),
            bytes: kept().flat_map(|k| &k.model).map(|(_, b)| b).sum(),
            uploads: self.blobs.uploads,
        }
    }

    /// Shares the cells among the blobs of a picture. Comes before the first camera.
    pub(super) fn begin_blob_frame(&mut self, list: &DrawList3d, frames: &[Frame3d]) {
        let most = super::detail::detail_cost(self.detail).blob_cells;
        let cells = blob_cells(frames, list, most);
        self.blobs.turns.clear();
        let mut same: HashMap<u32, u32> = HashMap::new();
        for (item, (id, _, kind)) in list.items().iter().enumerate() {
            if let DrawItem3d::Blob { .. } = kind {
                let nth = same.entry(*id).or_default();
                if let Some(cells) = cells.get(&(item as u32)) {
                    self.blobs.turns.insert(item as u32, ((*id, *nth), *cells));
                }
                *nth += 1;
            }
        }
    }

    pub(super) fn ensure_blob(
        &mut self,
        gpu: &Gpu,
        f3d: &Frame3d,
        inst: &Instance3d,
        colors: &[Color],
    ) -> Option<ModelKey> {
        let DrawKind3d::Blob(index) = inst.kind else {
            return None;
        };
        let turn = *self.blobs.turns.get(&inst.item_index)?;
        self.ensure_model_pipes(gpu);
        let shape = f3d.blobs.get(index as usize)?;
        let some = self.blobs.ensure(gpu, turn, shape, colors);
        some.then_some(ModelKey::Blob(turn.0))
    }
}
