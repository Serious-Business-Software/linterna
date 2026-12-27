use assets3d::model::ModelAsset3d;
use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use assets3d::wire::Asset3dError;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

const MAX_PALETTE_BONES: usize = 64;

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let l2 = dot(v, v);
    if l2 > 1e-16 {
        scale(v, 1.0 / l2.sqrt())
    } else {
        fallback
    }
}

fn f3(w: [u32; 3]) -> [f32; 3] {
    w.map(f32::from_bits)
}

fn weight_at(v: &L3dVertexWords, slot: usize) -> u16 {
    (v.weights_unorm16x4[slot >> 1] >> ((slot & 1) * 16)) as u16
}

fn ensure_normals(sm: &mut SubmeshAsset3d) {
    if !sm
        .vertices
        .iter()
        .any(|v| dot(f3(v.normal), f3(v.normal)) < 1e-12)
    {
        return;
    }
    let mut acc = vec![[0.0f32; 3]; sm.vertices.len()];
    for tri in sm.indices.chunks_exact(3) {
        let idx = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        let p = idx.map(|i| f3(sm.vertices[i].pos));
        let fnrm = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        for i in idx {
            acc[i] = add(acc[i], fnrm);
        }
    }
    for (v, a) in sm.vertices.iter_mut().zip(acc) {
        if dot(f3(v.normal), f3(v.normal)) < 1e-12 {
            v.normal = norm_or(a, [0.0, 1.0, 0.0]).map(f32::to_bits);
        }
    }
}

fn ensure_tangents(sm: &mut SubmeshAsset3d, has_normal_tex: bool) {
    let missing = |t: [u32; 4]| t == [0; 4] || f32::from_bits(t[3]).abs() <= 0.5;
    if !has_normal_tex || !sm.vertices.iter().any(|v| missing(v.tangent)) {
        return;
    }
    let mut tan1 = vec![[0.0f32; 3]; sm.vertices.len()];
    let mut tan2 = vec![[0.0f32; 3]; sm.vertices.len()];
    for tri in sm.indices.chunks_exact(3) {
        let idx = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        let p = idx.map(|i| f3(sm.vertices[i].pos));
        let uv = idx.map(|i| sm.vertices[i].uv0.map(f32::from_bits));
        let (dx1, dx2) = (sub(p[1], p[0]), sub(p[2], p[0]));
        let (du1, dv1) = (uv[1][0] - uv[0][0], uv[1][1] - uv[0][1]);
        let (du2, dv2) = (uv[2][0] - uv[0][0], uv[2][1] - uv[0][1]);
        let det = du1 * dv2 - du2 * dv1;
        if det.abs() > 1e-12 {
            let inv = 1.0 / det;
            let t = scale(sub(scale(dx1, dv2), scale(dx2, dv1)), inv);
            let b = scale(sub(scale(dx2, du1), scale(dx1, du2)), inv);
            for i in idx {
                tan1[i] = add(tan1[i], t);
                tan2[i] = add(tan2[i], b);
            }
        }
    }
    for (i, v) in sm.vertices.iter_mut().enumerate() {
        if !missing(v.tangent) {
            continue;
        }
        let n = norm_or(f3(v.normal), [0.0, 1.0, 0.0]);
        let t_ortho = sub(tan1[i], scale(n, dot(n, tan1[i])));
        let perp = if n[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let t_dir = if dot(t_ortho, t_ortho) > 1e-12 {
            t_ortho
        } else {
            cross(perp, n)
        };
        let tu = norm_or(t_dir, [1.0, 0.0, 0.0]);
        let w = if dot(cross(n, tu), tan2[i]) < 0.0 {
            -1.0
        } else {
            1.0f32
        };
        v.tangent = [tu[0], tu[1], tu[2], w].map(f32::to_bits);
    }
}

#[derive(Default)]
struct Batch {
    palette: Vec<u16>,
    to_local: BTreeMap<u16, u8>,
    vert_remap: BTreeMap<u32, u32>,
    orig_verts: Vec<u32>,
    verts: Vec<L3dVertexWords>,
    indices: Vec<u32>,
}

impl Batch {
    fn flush(&mut self, sm: &SubmeshAsset3d, out: &mut Vec<SubmeshAsset3d>) {
        if self.indices.is_empty() {
            return;
        }
        let slice = |src: &[[u32; 3]]| {
            self.orig_verts
                .iter()
                .filter_map(|&vi| src.get(vi as usize).copied())
                .collect()
        };
        let morph_targets = sm
            .morph_targets
            .iter()
            .map(|mt| MorphTargetAsset3d {
                name: mt.name.clone(),
                pos_deltas: slice(&mt.pos_deltas),
                normal_deltas: slice(&mt.normal_deltas),
                tangent_deltas: slice(&mt.tangent_deltas),
            })
            .collect();
        out.push(SubmeshAsset3d {
            name: sm.name.clone(),
            part_order: sm.part_order,
            group: sm.group,
            material: sm.material,
            skin: sm.skin,
            bone_palette: std::mem::take(&mut self.palette),
            vertices: std::mem::take(&mut self.verts),
            indices: std::mem::take(&mut self.indices),
            morph_targets,
            default_morph_weights: sm.default_morph_weights.clone(),
        });
        *self = Self::default();
    }
}

fn collect_tri_bones(
    sm: &SubmeshAsset3d,
    tri: &[u32],
    out: &mut Vec<u16>,
) -> Result<(), Asset3dError> {
    out.clear();
    for &vi in tri {
        let v = &sm.vertices[vi as usize];
        let j = v.joints_u8x4.to_le_bytes();
        for (slot, &ji) in j.iter().enumerate() {
            if weight_at(v, slot) > 0 {
                let g = *sm
                    .bone_palette
                    .get(usize::from(ji))
                    .ok_or(Asset3dError::InvalidSkin("joint index out of palette"))?;
                if !out.contains(&g) {
                    out.push(g);
                }
            }
        }
    }
    Ok(())
}

fn partition_submesh(
    mut sm: SubmeshAsset3d,
    out: &mut Vec<SubmeshAsset3d>,
) -> Result<(), Asset3dError> {
    if sm.skin.is_none() || sm.bone_palette.len() <= MAX_PALETTE_BONES {
        if sm.skin.is_some() {
            let mut tmp = Vec::new();
            for tri in sm.indices.chunks_exact(3) {
                collect_tri_bones(&sm, tri, &mut tmp)?;
            }
        }
        out.push(sm);
        return Ok(());
    }
    if sm.indices.is_empty() {
        sm.bone_palette.truncate(MAX_PALETTE_BONES);
        out.push(sm);
        return Ok(());
    }
    let (mut batch, mut tri_bones) = (Batch::default(), Vec::with_capacity(12));
    for tri in sm.indices.chunks_exact(3) {
        collect_tri_bones(&sm, tri, &mut tri_bones)?;
        let needed = tri_bones
            .iter()
            .filter(|b| !batch.to_local.contains_key(b))
            .count();
        if !batch.indices.is_empty() && batch.palette.len() + needed > MAX_PALETTE_BONES {
            batch.flush(&sm, out);
        }
        for &b in &tri_bones {
            if let Entry::Vacant(e) = batch.to_local.entry(b) {
                e.insert(batch.palette.len() as u8);
                batch.palette.push(b);
            }
        }
        for &vi in tri {
            let local_vi = match batch.vert_remap.get(&vi) {
                Some(&idx) => idx,
                None => {
                    let mut v = sm.vertices[vi as usize];
                    let (j, mut remapped) = (v.joints_u8x4.to_le_bytes(), [0u8; 4]);
                    for (slot, (&ji, dst)) in j.iter().zip(&mut remapped).enumerate() {
                        if weight_at(&v, slot) > 0 {
                            *dst = batch.to_local[&sm.bone_palette[usize::from(ji)]];
                        }
                    }
                    v.joints_u8x4 = u32::from_le_bytes(remapped);
                    let idx = batch.verts.len() as u32;
                    batch.vert_remap.insert(vi, idx);
                    batch.orig_verts.push(vi);
                    batch.verts.push(v);
                    idx
                }
            };
            batch.indices.push(local_vi);
        }
    }
    batch.flush(&sm, out);
    Ok(())
}

pub fn prepare_model_for_pack(model: &mut ModelAsset3d) -> Result<(), Asset3dError> {
    let mut out = Vec::with_capacity(model.submeshes.len());
    for mut sm in std::mem::take(&mut model.submeshes) {
        if !sm.indices.len().is_multiple_of(3) {
            return Err(Asset3dError::InvalidTriangleCount);
        }
        if sm.indices.iter().any(|&i| i as usize >= sm.vertices.len()) {
            return Err(Asset3dError::IndexOutOfBounds);
        }
        ensure_normals(&mut sm);
        let has_normal_tex = sm
            .material
            .and_then(|mi| model.materials.get(mi as usize))
            .is_some_and(|m| m.normal_tex.is_some());
        ensure_tangents(&mut sm, has_normal_tex);
        partition_submesh(sm, &mut out)?;
    }
    model.submeshes = out;
    model.sim.submesh_groups = model.submeshes.iter().map(|s| s.group).collect();
    Ok(())
}

// Vertices are already in engine axes. Bake before generating missing normals,
// tangents and LODs, while primitives still match the importer traversal.
pub(crate) fn place_static(sm: &mut SubmeshAsset3d, world: fixed::Affine3) {
    if world == fixed::Affine3::IDENTITY {
        return;
    }
    let unpack =
        |v: fixed::Vec3Fx| [v.x, v.y, v.z].map(|x| x.raw() as f32 / fixed::Fx::ONE.raw() as f32);
    let offset = unpack(world.translation);
    let basis = world.cols.map(unpack);
    let [a, b, c] = basis;
    let reflected = world.det_raw() < 0;
    let sign = if reflected { -1. } else { 1. };
    // Cofactors times the determinant sign give the inverse transpose
    // up to positive scale, without division for collapsed axes.
    let normal_basis = [cross(b, c), cross(c, a), cross(a, b)];
    let apply = |cols: [[f32; 3]; 3], v: [f32; 3]| {
        add(
            add(scale(cols[0], v[0]), scale(cols[1], v[1])),
            scale(cols[2], v[2]),
        )
    };
    for v in &mut sm.vertices {
        v.pos = add(offset, apply(basis, f3(v.pos))).map(f32::to_bits);
        v.normal =
            norm_or(scale(apply(normal_basis, f3(v.normal)), sign), [0.; 3]).map(f32::to_bits);
        let [x, y, z, w] = v.tangent;
        let [x, y, z] = norm_or(apply(basis, f3([x, y, z])), [0.; 3]).map(f32::to_bits);
        v.tangent = [x, y, z, (sign * f32::from_bits(w)).to_bits()];
    }
    if reflected {
        for triangle in sm.indices.chunks_exact_mut(3) {
            triangle.swap(1, 2);
        }
    }
}
