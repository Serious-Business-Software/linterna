//! Topological skin pre-sort and lossless linear keyframe pruning for `L3D2` `SIM0`.

use assets3d::animation::{RawInterp3d, RawTrack3d, RawTrackKind3d, SkinBindAsset3d};
use assets3d::extract::ModelSimData;
use assets3d::model::ModelAsset3d;
use assets3d::wire::Asset3dError;
use fixed::{Fx, Vec3Fx};
use std::collections::BTreeSet;

const QUAT_1LSB_Q30: u64 = 1 << 14;

/// Topologically sorts a skin's joints using `skel3d`'s exact deterministic Kahn order.
fn toposort_skin_joints(skin: &mut SkinBindAsset3d) -> Result<Option<Vec<u16>>, Asset3dError> {
    let count = skin.joints.len();
    if count == 0 {
        return Ok(None);
    }
    let pre_sorted = skin
        .joints
        .iter()
        .enumerate()
        .all(|(i, j)| j.parent.is_none_or(|p| usize::from(p) < i));
    if pre_sorted {
        return Ok(None);
    }
    let (mut children, mut in_deg, mut ready) =
        (vec![Vec::new(); count], vec![0u8; count], BTreeSet::new());
    for (i, j) in skin.joints.iter().enumerate() {
        match j.parent {
            Some(p) => {
                let pi = usize::from(p);
                if pi >= count || pi == i {
                    return Err(Asset3dError::InvalidSkin("bone tree out of bounds or self"));
                }
                children[pi].push(i);
                in_deg[i] = 1;
            }
            None => {
                ready.insert(i);
            }
        }
    }
    let (mut order, mut remap) = (Vec::with_capacity(count), vec![0u16; count]);
    while let Some(u) = ready.pop_first() {
        remap[u] = order.len() as u16;
        order.push(u);
        for &c in &children[u] {
            in_deg[c] -= 1;
            if in_deg[c] == 0 {
                ready.insert(c);
            }
        }
    }
    if order.len() != count {
        return Err(Asset3dError::InvalidSkin("cyclic bone tree"));
    }
    let old = std::mem::take(&mut skin.joints);
    skin.joints = order
        .into_iter()
        .map(|orig| {
            let mut j = old[orig].clone();
            j.parent = j.parent.map(|p| remap[usize::from(p)]);
            j
        })
        .collect();
    Ok(Some(remap))
}

/// Topologically pre-sorts every skin and remaps referencing submesh palettes, sockets, and tracks.
pub fn sort_model_skins(
    model: &ModelAsset3d,
    sim: &mut ModelSimData,
    skins: &mut [SkinBindAsset3d],
    clips: &mut [assets3d::animation::RawClipAsset3d],
) -> Result<Vec<Vec<u16>>, Asset3dError> {
    let mut palettes: Vec<Vec<u16>> = model
        .submeshes
        .iter()
        .map(|s| s.bone_palette.clone())
        .collect();
    for (si, skin) in skins.iter_mut().enumerate() {
        let Some(remap) = toposort_skin_joints(skin)? else {
            continue;
        };
        for (sm, pal) in model.submeshes.iter().zip(&mut palettes) {
            if sm.skin == Some(si as u16) {
                for b in pal.iter_mut() {
                    if let Some(&nj) = remap.get(usize::from(*b)) {
                        *b = nj;
                    }
                }
            }
        }
        if si == 0 {
            for s in &mut sim.sockets {
                if let Some(nj) = s.bone.and_then(|b| remap.get(usize::from(b)).copied()) {
                    s.bone = Some(nj);
                }
            }
            for c in &mut *clips {
                for tr in &mut c.tracks {
                    if !matches!(tr.values, RawTrackKind3d::Weights { .. })
                        && let Some(&nj) = remap.get(usize::from(tr.joint))
                    {
                        tr.joint = nj;
                    }
                }
            }
        }
    }
    Ok(palettes)
}

fn lerp_s(t0: u64, t: u64, t1: u64) -> Fx {
    let dt = t1 - t0;
    Fx((((u128::from(t - t0) << 16) + u128::from(dt / 2)) / u128::from(dt)).min(65_536) as i32)
}

fn fx_within_1lsb(a: Fx, b: Fx) -> bool {
    (i64::from(a.0) - i64::from(b.0)).unsigned_abs() <= 1
}

fn vec3_within_1lsb(a: Vec3Fx, b: Vec3Fx) -> bool {
    fx_within_1lsb(a.x, b.x) && fx_within_1lsb(a.y, b.y) && fx_within_1lsb(a.z, b.z)
}

fn key_matches_interp(tr: &RawTrack3d, i0: usize, im: usize, i1: usize) -> bool {
    let s = lerp_s(tr.times_us[i0], tr.times_us[im], tr.times_us[i1]);
    match &tr.values {
        RawTrackKind3d::Translation(v) | RawTrackKind3d::Scale(v) => {
            vec3_within_1lsb(v[i0].add_sat(v[i1].sub_sat(v[i0]).scale_sat(s)), v[im])
        }
        RawTrackKind3d::Rotation(v) => {
            let ic = v[i0].slerp(v[i1], s).components_q30();
            let mc = v[im].components_q30();
            let pos = (0..4)
                .all(|k| (i64::from(ic[k]) - i64::from(mc[k])).unsigned_abs() <= QUAT_1LSB_Q30);
            let neg = (0..4)
                .all(|k| (i64::from(ic[k]) + i64::from(mc[k])).unsigned_abs() <= QUAT_1LSB_Q30);
            pos || neg
        }
        RawTrackKind3d::Weights { targets, values } => {
            let tc = usize::from(*targets);
            (0..tc).all(|k| {
                let (a, b, m) = (
                    values[i0 * tc + k],
                    values[i1 * tc + k],
                    values[im * tc + k],
                );
                fx_within_1lsb(a.add_sat(b.sub_sat(a).mul_sat(s)), m)
            })
        }
    }
}

fn key_exact_eq(tr: &RawTrack3d, a: usize, b: usize) -> bool {
    match &tr.values {
        RawTrackKind3d::Translation(v) | RawTrackKind3d::Scale(v) => v[a] == v[b],
        RawTrackKind3d::Weights { targets, values } => {
            let tc = usize::from(*targets);
            values[a * tc..(a + 1) * tc] == values[b * tc..(b + 1) * tc]
        }
        RawTrackKind3d::Rotation(_) => false,
    }
}

/// Drops redundant interior linear keyframes whose interpolation error stays `<= 1` LSB of `Fx`.
pub fn prune_linear_track(tr: &mut RawTrack3d) {
    let n = tr.times_us.len();
    if tr.interp != RawInterp3d::Linear
        || tr.tangents.is_some()
        || n <= 2
        || tr.times_us.windows(2).any(|w| w[1] < w[0])
    {
        return;
    }
    let len_ok = match &tr.values {
        RawTrackKind3d::Translation(v) | RawTrackKind3d::Scale(v) => v.len() == n,
        RawTrackKind3d::Rotation(v) => v.len() == n,
        RawTrackKind3d::Weights { targets, values } => {
            *targets > 0 && values.len() == n * usize::from(*targets)
        }
    };
    if !len_ok {
        return;
    }
    let mut kept = Vec::with_capacity(n);
    kept.push(0usize);
    let mut pending = 1usize;
    let mut run_const = key_exact_eq(tr, 0, 1);
    for cand in 2..n {
        let start = kept[kept.len() - 1];
        let can_bridge = tr.times_us[cand] > tr.times_us[start]
            && ((run_const && key_exact_eq(tr, start, cand))
                || (start + 1..cand).all(|m| key_matches_interp(tr, start, m, cand)));
        if can_bridge {
            run_const &= key_exact_eq(tr, start, cand);
            pending = cand;
        } else {
            kept.push(pending);
            run_const = key_exact_eq(tr, pending, cand);
            pending = cand;
        }
    }
    kept.push(pending);
    if kept.len() == n {
        return;
    }
    tr.times_us = kept.iter().map(|&i| tr.times_us[i]).collect();
    match &mut tr.values {
        RawTrackKind3d::Translation(v) | RawTrackKind3d::Scale(v) => {
            *v = kept.iter().map(|&i| v[i]).collect();
        }
        RawTrackKind3d::Rotation(v) => *v = kept.iter().map(|&i| v[i]).collect(),
        RawTrackKind3d::Weights { targets, values } => {
            let tc = usize::from(*targets);
            let mut next = Vec::with_capacity(kept.len() * tc);
            for &i in &kept {
                next.extend_from_slice(&values[i * tc..(i + 1) * tc]);
            }
            *values = next;
        }
    }
}
