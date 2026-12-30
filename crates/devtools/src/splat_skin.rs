//! Hangs a cloud of splats on the skeleton of a model: each splat moves with the point of the model that lies nearest to
//! it while both are at rest.

use crate::models3d_cluster_error::nearest;
use crate::models3d_qem::dot3;
use crate::splat_facings::places;
use crate::splat_near::{Box3, BoxTree};
use anyhow::{Result, anyhow, ensure};
use assets3d::{
    MAX_SPLAT_JOINTS, ModelAsset3d, SPLAT_WEIGHT, SplatBones3d, SplatCloudAsset3d, SplatSkin3d,
    SubmeshAsset3d,
};
use fixed::Affine3;
use rayon::prelude::*;
use skel3d::SkeletonData3d;
use std::collections::BTreeMap;

/// A splat farther from the model than this share of its size is counted as off it, and more of them than one in ten
/// are worth a warning.
const OFF: f64 = 0.05;

/// The columns of a matrix, then where it moves the origin.
type Matrix = [[f64; 3]; 4];

/// A corner of the model at rest, and how much each joint moves it.
struct Corner {
    at: [f64; 3],
    joints: [(u16, f64); 4],
}

fn matrix(m: &Affine3) -> Matrix {
    let [a, b, c] = m.cols;
    [a, b, c, m.translation].map(|v| [v.x, v.y, v.z].map(|v| f64::from(v.0) / 65_536.0))
}

fn apply(m: &Matrix, p: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|k| m[0][k] * p[0] + m[1][k] * p[1] + m[2][k] * p[2] + m[3][k])
}

/// The rows of the way back, unless there is none.
fn back([a, b, c, d]: &Matrix) -> Option<[[f64; 4]; 3]> {
    let cross = |u: &[f64; 3], v: &[f64; 3]| {
        [1, 2, 0].map(|k| u[k] * v[(k + 1) % 3] - u[(k + 1) % 3] * v[k])
    };
    let sides = [cross(b, c), cross(c, a), cross(a, b)];
    let space = dot3(*a, sides[0]);
    let long: f64 = [a, b, c].iter().map(|v| dot3(**v, **v).sqrt()).product();
    // Less than a millionth of a box with sides of these lengths is flat, whatever its size.
    let sound = space.abs() > long * 1e-6 && space.is_finite();
    let row = |side: [f64; 3]| {
        let [x, y, z] = side.map(|v| v / space);
        [x, y, z, -dot3([x, y, z], *d)]
    };
    sound.then(|| sides.map(row))
}

fn corners(part: &SubmeshAsset3d, rig: &SkeletonData3d, rest: &[Matrix]) -> Result<Vec<Corner>> {
    let corner = |v: &assets3d::verts::L3dVertexWords| {
        let p = v.pos.map(|w| f64::from(f32::from_bits(w)));
        let [low, high] = v.weights_unorm16x4;
        let weights = [low & 0xFFFF, low >> 16, high & 0xFFFF, high >> 16].map(f64::from);
        let all: f64 = weights.iter().sum();
        let mut joints = [(0, 0.0); 4];
        for (n, slot) in v.joints_u8x4.to_le_bytes().into_iter().enumerate() {
            // One that no joint moves goes with its first.
            let alone = if n == 0 { 1.0 } else { 0.0 };
            let weight = if all > 0.0 { weights[n] / all } else { alone };
            if weight > 0.0 {
                let joint = part.bone_palette.get(usize::from(slot));
                let joint = joint.and_then(|&j| rig.mapped_bone(j));
                let joint = joint.ok_or_else(|| anyhow!("its model has no joint {slot}"))?;
                joints[n] = (joint.0, weight);
            }
        }
        let parts = joints.map(|(j, w)| apply(&rest[usize::from(j)], p).map(|v| v * w));
        let at = [0, 1, 2].map(|k| parts.iter().map(|p| p[k]).sum());
        Ok(Corner { at, joints })
    };
    part.vertices.iter().map(corner).collect()
}

/// The four joints that move a splat most, the first one most of all.
fn strongest(all: BTreeMap<u16, f64>) -> SplatBones3d {
    let mut all: Vec<(u16, f64)> = all.into_iter().filter(|(_, w)| *w > 0.0).collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    all.truncate(4);
    let sum: f64 = all.iter().map(|(_, w)| w).sum();
    let mut out = SplatBones3d::default();
    for (n, (joint, weight)) in all.into_iter().enumerate() {
        let part = (weight / sum * f64::from(SPLAT_WEIGHT)).round() as u16;
        out.joints[n] = joint as u8;
        if let Some(n) = n.checked_sub(1).filter(|_| part > 0) {
            out.weights[n] = part;
        }
    }
    out
}

fn around(points: impl Iterator<Item = [f64; 3]>) -> Box3 {
    points.fold([[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]], |b, p| {
        [
            [0, 1, 2].map(|k| b[0][k].min(p[k])),
            [0, 1, 2].map(|k| b[1][k].max(p[k])),
        ]
    })
}

/// The bones of every splat of `cloud`, from the packed `model`, and what is odd about how the two lie.
pub fn hang(cloud: &SplatCloudAsset3d, model: &[u8]) -> Result<(SplatSkin3d, Option<String>)> {
    let model = ModelAsset3d::decode_l3d(model)?;
    ensure!(!model.skins.is_empty(), "its model has no skin");
    let rig = SkeletonData3d::from_model(&model)?;
    let bones = rig.bones().len();
    ensure!(
        bones <= MAX_SPLAT_JOINTS,
        "its model has a skeleton of {bones} bones, and a cloud can follow one of at most {MAX_SPLAT_JOINTS}"
    );
    let rest = rig.skinning_matrices(&rig.setup_world_transforms());
    let rest: Vec<Matrix> = rest.iter().map(matrix).collect();
    let (mut all, mut tris) = (Vec::new(), Vec::new());
    for part in model.submeshes.iter().filter(|p| p.skin == Some(0)) {
        let first = all.len();
        all.extend(corners(part, &rig, &rest)?);
        let tri = |t: &[u32]| [t[0], t[1], t[2]].map(|v| first + v as usize);
        tris.extend(part.indices.chunks_exact(3).map(tri));
    }
    ensure!(!tris.is_empty(), "no part of its model hangs on the skin");
    let points = |t: &[usize; 3]| t.map(|v| all[v].at);
    let boxes = tris.iter().map(|t| around(points(t).into_iter()));
    let tree = BoxTree::new(boxes.collect());
    let of = |p: [f64; 3]| {
        let shares = |i: usize| {
            let (corners, mut out) = (points(&tris[i]), [0.0; 3]);
            let shares = nearest(p, corners);
            (0..3).for_each(|c| (0..3).for_each(|k| out[k] += corners[c][k] * shares[c]));
            let off = [0, 1, 2].map(|k| p[k] - out[k]);
            (shares, dot3(off, off))
        };
        // A triangle without a surface may have no nearest point.
        let far = |i| {
            Some(shares(i).1)
                .filter(|d| !d.is_nan())
                .unwrap_or(f64::MAX)
        };
        let (far, i) = tree.nearest(p, 1, far)[0];
        let mut joints = BTreeMap::new();
        for (v, share) in tris[i].into_iter().zip(shares(i).0) {
            for (joint, weight) in all[v].joints {
                *joints.entry(joint).or_insert(0.0) += weight * share;
            }
        }
        (strongest(joints), far.sqrt())
    };
    let at = places(cloud);
    let seen = |i: usize| cloud.splats[i].color[3] > 0;
    let found: Vec<_> = (0..at.len())
        .into_par_iter()
        .map(|i| {
            if seen(i) {
                of(at[i])
            } else {
                Default::default()
            }
        })
        .collect();

    let model_box = around(tris.iter().flat_map(points));
    let wide = [0, 1, 2].map(|k| model_box[1][k] - model_box[0][k]);
    let limit = dot3(wide, wide).sqrt() * OFF;
    let off = found.iter().filter(|(_, far)| *far > limit).count();
    let count = (0..at.len()).filter(|&i| seen(i)).count();
    let warning = (off * 10 > count).then(|| {
        let cloud_box = around((0..at.len()).filter(|&i| seen(i)).map(|i| at[i]));
        format!(
            "{off} of {count} splats lie away from the model that moves them: the splats are from {:.2?} to {:.2?}, the model from {:.2?} to {:.2?} (see scale, up, turn and move)",
            cloud_box[0], cloud_box[1], model_box[0], model_box[1]
        )
    });
    let splats: Vec<SplatBones3d> = found.into_iter().map(|(b, _)| b).collect();
    let mut used = vec![false; rest.len()];
    for b in &splats {
        used[usize::from(b.joints[0])] = true;
        let rest = b.joints[1..].iter().zip(b.weights).filter(|(_, w)| *w > 0);
        rest.for_each(|(j, _)| used[usize::from(*j)] = true);
    }
    let still = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];
    let rows = rest
        .iter()
        .zip(rig.bones())
        .zip(used)
        .map(|((m, bone), used)| {
            let rows = back(m).or((!used).then_some(still));
            let rows = rows.ok_or_else(|| {
                anyhow!(
                    "joint {:?} of its model is squashed flat at rest",
                    bone.name
                )
            })?;
            Ok(rows.map(|row| row.map(|v| (v as f32).to_bits())))
        });
    let from_rest = rows.collect::<Result<_>>()?;
    Ok((SplatSkin3d { from_rest, splats }, warning))
}
