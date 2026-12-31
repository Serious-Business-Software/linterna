//! Topological skin pre-sort and lossless linear keyframe pruning for `L3D2` `SIM0`.

use assets3d::animation::{RawInterp3d, RawTrack3d, RawTrackKind3d, SkinBindAsset3d};
use assets3d::body_rules::{BodyRules3d, RulesView3d};
use assets3d::cloth_rules::ClothRules3d;
use assets3d::extract::ModelSimData;
use assets3d::model::ModelAsset3d;
use assets3d::wire::Asset3dError;
use fixed::Fx;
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

/// The rules by the joints of the first skin as [`sort_model_skins`] orders them. `skin` is that skin as it was.
pub fn sort_rules<'a>(
    skin: Option<&SkinBindAsset3d>,
    rules: impl Into<RulesView3d<'a>>,
) -> Result<BodyRules3d, Asset3dError> {
    let rules = rules.into();
    let mut rules = BodyRules3d {
        joints: rules.joints.clone(),
        colliders: rules.colliders.to_vec(),
        feels: rules.feels.to_vec(),
    };
    if !rules.is_empty() {
        let limits = rules.joints.limits.iter_mut().map(|l| &mut l.joint);
        let springs = rules.joints.springs.iter_mut().map(|s| &mut s.joint);
        let colliders = rules.colliders.iter_mut().map(|c| &mut c.joint);
        let feels = rules.feels.iter_mut().map(|f| &mut f.joint);
        renumber(skin, limits.chain(springs).chain(colliders).chain(feels))?;
        rules.sort();
    }
    Ok(rules)
}

/// As [`sort_rules`], for cloth. The sheets and rows stay in their order, which does not go by joints.
pub fn sort_cloth(
    skin: Option<&SkinBindAsset3d>,
    cloth: &ClothRules3d,
) -> Result<ClothRules3d, Asset3dError> {
    let mut cloth = cloth.clone();
    if !cloth.is_empty() {
        let rows = cloth.sheets.iter_mut().flat_map(|s| &mut s.rows);
        renumber(skin, rows.flat_map(|r| [&mut r.first, &mut r.last]))?;
    }
    Ok(cloth)
}

/// Turns joints of `skin` into those that it has once it is sorted.
fn renumber<'a>(
    skin: Option<&SkinBindAsset3d>,
    joints: impl IntoIterator<Item = &'a mut u16>,
) -> Result<(), Asset3dError> {
    let remap = skin.map(|skin| toposort_skin_joints(&mut skin.clone()));
    let Some(remap) = remap.transpose()?.flatten() else {
        return Ok(());
    };
    joints.into_iter().try_for_each(|j| {
        let to = remap.get(usize::from(*j)).copied();
        *j = to.ok_or(Asset3dError::InvalidSkin("a rule of no joint"))?;
        Ok(())
    })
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

fn fx_err(a: Fx, b: Fx) -> u64 {
    (i64::from(a.0) - i64::from(b.0)).unsigned_abs()
}

fn key_tol(tr: &RawTrack3d) -> u64 {
    match tr.values {
        RawTrackKind3d::Rotation(_) => QUAT_1LSB_Q30,
        _ => 1,
    }
}

fn key_interp_err(tr: &RawTrack3d, i0: usize, im: usize, i1: usize) -> u64 {
    let s = lerp_s(tr.times_us[i0], tr.times_us[im], tr.times_us[i1]);
    match &tr.values {
        RawTrackKind3d::Translation(v) | RawTrackKind3d::Scale(v) => {
            let p = v[i0].add_sat(v[i1].sub_sat(v[i0]).scale_sat(s));
            fx_err(p.x, v[im].x)
                .max(fx_err(p.y, v[im].y))
                .max(fx_err(p.z, v[im].z))
        }
        RawTrackKind3d::Rotation(v) => {
            let ic = v[i0].slerp(v[i1], s).components_q30();
            let mc = v[im].components_q30();
            let pos = (0..4)
                .map(|k| (i64::from(ic[k]) - i64::from(mc[k])).unsigned_abs())
                .max()
                .unwrap_or(0);
            let neg = (0..4)
                .map(|k| (i64::from(ic[k]) + i64::from(mc[k])).unsigned_abs())
                .max()
                .unwrap_or(0);
            pos.min(neg)
        }
        RawTrackKind3d::Weights { targets, values } => {
            let tc = usize::from(*targets);
            (0..tc)
                .map(|k| {
                    let (a, b, m) = (
                        values[i0 * tc + k],
                        values[i1 * tc + k],
                        values[im * tc + k],
                    );
                    fx_err(a.add_sat(b.sub_sat(a).mul_sat(s)), m)
                })
                .max()
                .unwrap_or(0)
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
        RawTrackKind3d::Rotation(v) => {
            let qa = v[a].components_q30();
            let qb = v[b].components_q30();
            qa == qb || qa == qb.map(i32::wrapping_neg)
        }
    }
}

fn span_matches(tr: &RawTrack3d, start: usize, cand: usize, tol: u64) -> bool {
    tr.times_us[cand] > tr.times_us[start]
        && (start + 1..cand).all(|m| key_interp_err(tr, start, m, cand) <= tol)
}

/// Drops redundant interior linear keyframes whose interpolation error stays `<= 1` LSB of `Fx`.
///
/// Uses a constant-run `O(1)`-per-key fast path plus exponential-backoff and binary search
/// (`O(n)` on constant/sawtooth tracks and strictly `O(n log n)` worst-case across all inputs).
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
    let tol = key_tol(tr);
    let mut kept = Vec::with_capacity(n);
    kept.push(0usize);
    let mut start = 0usize;
    while start + 1 < n {
        let mut end = start;
        while end + 1 < n
            && tr.times_us[end + 1] > tr.times_us[end]
            && key_exact_eq(tr, start, end + 1)
        {
            end += 1;
        }
        if end > start {
            kept.push(end);
            start = end;
            continue;
        }
        let mut lo = start + 1;
        let mut hi = n - 1;
        let mut step = 2usize;
        let mut hit_end = false;
        while lo < n - 1 {
            let cand = start.saturating_add(step).min(n - 1);
            if span_matches(tr, start, cand, tol) {
                lo = cand;
                if cand == n - 1 {
                    hit_end = true;
                    break;
                }
                step = step.saturating_mul(2);
            } else {
                hi = cand;
                break;
            }
        }
        if !hit_end {
            while lo + 1 < hi {
                let mid = lo + (hi - lo) / 2;
                if span_matches(tr, start, mid, tol) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
        }
        kept.push(lo);
        start = lo;
    }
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
