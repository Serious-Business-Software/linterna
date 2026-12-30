//! Cuts a mesh whose vertices are moved by joints past the 256th into pieces that number their own joints from 0.

use crate::morph::MorphTargetAsset3d;
use crate::verts::SubmeshAsset3d;
use crate::wire::Asset3dError;
use std::collections::BTreeMap;

/// As many joints as the byte of a vertex can number.
const PIECE_JOINTS: usize = 256;

pub(crate) fn weight(v: [u32; 2], slot: usize) -> u32 {
    v[slot / 2] >> (16 * (slot % 2)) & 0xFFFF
}

#[derive(Default)]
struct Piece {
    /// The number in the piece of each joint, and of each vertex, of the whole mesh.
    joints: BTreeMap<u16, u8>,
    vertices: BTreeMap<u32, u32>,
    palette: Vec<u16>,
    kept: Vec<usize>,
    indices: Vec<u32>,
}

impl Piece {
    fn finish(self, mesh: &SubmeshAsset3d, joints: &[[u16; 4]]) -> SubmeshAsset3d {
        let vertex = |&i: &usize| {
            let mut v = mesh.vertices[i];
            let own = |slot: usize| self.joints.get(&joints[i][slot]).copied();
            let own = [0, 1, 2, 3].map(|slot| match weight(v.weights_unorm16x4, slot) {
                0 => 0,
                _ => own(slot).unwrap_or_default(),
            });
            v.joints_u8x4 = u32::from_le_bytes(own);
            v
        };
        let some = |all: &[[u32; 3]]| -> Vec<[u32; 3]> {
            let of = self.kept.iter().filter_map(|&i| all.get(i));
            of.copied().collect()
        };
        let morph = |m: &MorphTargetAsset3d| MorphTargetAsset3d {
            name: m.name.clone(),
            pos_deltas: some(&m.pos_deltas),
            normal_deltas: some(&m.normal_deltas),
            tangent_deltas: some(&m.tangent_deltas),
        };
        SubmeshAsset3d {
            name: mesh.name.clone(),
            part_order: mesh.part_order,
            group: mesh.group,
            material: mesh.material,
            skin: mesh.skin,
            vertices: self.kept.iter().map(vertex).collect(),
            morph_targets: mesh.morph_targets.iter().map(morph).collect(),
            default_morph_weights: mesh.default_morph_weights.clone(),
            bone_palette: self.palette,
            indices: self.indices,
        }
    }
}

/// `joints` has the joints of each vertex by their numbers in the skin, of which there are `count`. The triangles stay in
/// their order.
pub(crate) fn split(
    mesh: &SubmeshAsset3d,
    joints: &[[u16; 4]],
    count: usize,
) -> Result<Vec<SubmeshAsset3d>, Asset3dError> {
    if !mesh.indices.len().is_multiple_of(3) {
        return Err(Asset3dError::InvalidTriangleCount);
    }
    let (mut done, mut piece) = (Vec::new(), Piece::default());
    for triangle in mesh.indices.chunks_exact(3) {
        let mut used = Vec::with_capacity(12);
        for &i in triangle {
            let at = i as usize;
            let v = mesh
                .vertices
                .get(at)
                .ok_or(Asset3dError::IndexOutOfBounds)?;
            for (slot, &joint) in joints[at].iter().enumerate() {
                if weight(v.weights_unorm16x4, slot) == 0 || used.contains(&joint) {
                    continue;
                }
                if usize::from(joint) >= count {
                    return Err(Asset3dError::InvalidSkin("joint index out of skin"));
                }
                used.push(joint);
            }
        }
        let new = used.iter().filter(|j| !piece.joints.contains_key(j));
        if piece.palette.len() + new.count() > PIECE_JOINTS {
            done.push(std::mem::take(&mut piece).finish(mesh, joints));
        }
        for joint in used {
            piece.joints.entry(joint).or_insert_with(|| {
                piece.palette.push(joint);
                (piece.palette.len() - 1) as u8
            });
        }
        for &i in triangle {
            let own = *piece.vertices.entry(i).or_insert_with(|| {
                piece.kept.push(i as usize);
                (piece.kept.len() - 1) as u32
            });
            piece.indices.push(own);
        }
    }
    done.push(piece.finish(mesh, joints));
    Ok(done)
}
