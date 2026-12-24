//! Automated 3D spatial sanity checks (`grounding`, `intersections`, `framing`, `reachability`).

use super::{CaptureCamera3d, resolve_camera, to_fx};
use crate::{AgentError, registry::DynSession};
use fixed::{Aabb3, Frustum3, Fx, Sat, Vec3Fx, WorldPos3};
use game::d3::{ColliderRole3d, DrawItem3d, DrawList3d, Projection3d, SpatialWorld3d};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpatialRule3d {
    Grounding {
        #[serde(default)]
        ids: Vec<u32>,
        min_clearance: Option<f32>,
        max_clearance: Option<f32>,
    },
    Intersections {
        #[serde(default)]
        ids: Vec<u32>,
        tolerance: Option<f32>,
    },
    Framing {
        #[serde(default)]
        ids: Vec<u32>,
        camera_3d: Option<CaptureCamera3d>,
    },
    Reachability {
        from_landmark: String,
        to_landmark: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SpatialFinding3d {
    pub kind: String,
    pub ids: Vec<u32>,
    pub measure: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpatialCheckReport {
    pub tick: u32,
    pub has_3d: bool,
    pub ok: bool,
    pub findings: Vec<SpatialFinding3d>,
}

type BodyBounds = (u32, ColliderRole3d, Aabb3);

fn fmt4(v: Fx) -> String {
    format!("{:.4}", v.0 as f64 / 65536.0)
}

fn delta_vec(a: WorldPos3, b: WorldPos3) -> Vec3Fx {
    let d = a.delta_raw(b);
    let mut s = Sat::default();
    Vec3Fx::new(s.narrow(d[0]), s.narrow(d[1]), s.narrow(d[2]))
}

fn fnd(kind: &str, ids: Vec<u32>, measure: String, message: String) -> SpatialFinding3d {
    SpatialFinding3d {
        kind: kind.into(),
        ids,
        measure,
        message,
    }
}

fn item_bounds(d3: &DrawList3d, sp: &SpatialWorld3d) -> BTreeMap<u32, Aabb3> {
    let mut out = BTreeMap::new();
    for b in &sp.bodies {
        out.entry(b.draw_id)
            .and_modify(|a: &mut Aabb3| *a = a.union(b.shape.bounds()))
            .or_insert_with(|| b.shape.bounds());
    }
    let half = Fx::ratio(1, 2);
    for (id, _, item) in d3.items() {
        if out.contains_key(id) {
            continue;
        }
        let pair = match *item {
            DrawItem3d::Primitive { pose, scale, .. }
            | DrawItem3d::Mesh { pose, scale, .. }
            | DrawItem3d::SkinnedMesh { pose, scale, .. } => Some((pose.pos, scale * half)),
            DrawItem3d::Billboard { pos, size, .. } => Some((
                pos,
                Vec3Fx::new(size.x * half, size.y * half, Fx::ratio(1, 4)),
            )),
            _ => None,
        };
        if let Some((pos, h)) = pair {
            let c = delta_vec(WorldPos3::ORIGIN, pos);
            out.insert(*id, Aabb3::from_center_half_extents(c, h));
        }
    }
    out
}

fn check_grounding(
    bounds: &[BodyBounds],
    ids: &[u32],
    lo: Fx,
    hi: Fx,
    out: &mut Vec<SpatialFinding3d>,
) {
    for (i, &(id, role, bb)) in bounds.iter().enumerate() {
        if (ids.is_empty() && role != ColliderRole3d::Dynamic)
            || (!ids.is_empty() && !ids.contains(&id))
        {
            continue;
        }
        let cy = bb.center().y;
        let sup = bounds
            .iter()
            .enumerate()
            .filter(|&(j, &(_, sr, sb))| {
                j != i
                    && sr != ColliderRole3d::Trigger
                    && bb.min.x < sb.max.x
                    && sb.min.x < bb.max.x
                    && bb.min.z < sb.max.z
                    && sb.min.z < bb.max.z
                    && sb.max.y <= cy
            })
            .max_by_key(|&(_, &(_, _, sb))| sb.max.y);
        match sup {
            None => {
                let msg = format!("body {id} unsupported");
                out.push(fnd("grounding", vec![id], "unsupported".into(), msg));
            }
            Some((_, &(_, _, sb))) => {
                let gap = bb.signed_clearance(sb, 1);
                if gap < lo || gap > hi {
                    let (m, msg) = (fmt4(gap), format!("body {id} gap {}", fmt4(gap)));
                    out.push(fnd("grounding", vec![id], m, msg));
                }
            }
        }
    }
}

fn check_intersections(
    bounds: &[BodyBounds],
    ids: &[u32],
    tol: Fx,
    out: &mut Vec<SpatialFinding3d>,
) {
    for i in 0..bounds.len() {
        let (id_a, ra, ba) = bounds[i];
        if ra == ColliderRole3d::Trigger {
            continue;
        }
        for &(id_b, rb, bb) in &bounds[i + 1..] {
            if rb == ColliderRole3d::Trigger || id_a == id_b {
                continue;
            }
            if (ids.is_empty() && ra != ColliderRole3d::Dynamic && rb != ColliderRole3d::Dynamic)
                || (!ids.is_empty() && !ids.contains(&id_a) && !ids.contains(&id_b))
            {
                continue;
            }
            let ox = ba.max.x.min(bb.max.x).sub(ba.min.x.max(bb.min.x));
            let oy = ba.max.y.min(bb.max.y).sub(ba.min.y.max(bb.min.y));
            let oz = ba.max.z.min(bb.max.z).sub(ba.min.z.max(bb.min.z));
            let d = ox.min(oy).min(oz);
            if d > tol {
                let m = fmt4(d);
                let msg = format!("overlap {id_a}/{id_b}: {m}");
                out.push(fnd("intersection", vec![id_a, id_b], m, msg));
            }
        }
    }
}

fn check_framing(
    d3: &DrawList3d,
    sp: &SpatialWorld3d,
    ids: &[u32],
    spec: Option<&CaptureCamera3d>,
    out: &mut Vec<SpatialFinding3d>,
) -> Result<(), AgentError> {
    let cam = resolve_camera(d3, sp, spec.unwrap_or(&CaptureCamera3d::Active))?;
    let asp = Fx::ratio(16, 9);
    let fr = match cam.projection {
        Projection3d::Perspective { fov_y, near, far } => {
            Frustum3::from_perspective(cam.orientation, fov_y, asp, near, far)
        }
        Projection3d::Orthographic {
            half_height: hh,
            near,
            far,
        } => Frustum3::from_orthographic(cam.orientation, hh.mul(asp), hh, near, far),
    };
    let rel = |p: Vec3Fx| delta_vec(cam.eye, WorldPos3::from_units(p.x, p.y, p.z));
    for (id, bb) in item_bounds(d3, sp) {
        if !ids.is_empty() && !ids.contains(&id) {
            continue;
        }
        let box_rel = Aabb3 {
            min: rel(bb.min),
            max: rel(bb.max),
        };
        if !fr.intersects_aabb(box_rel) {
            let msg = format!("id {id} outside frustum");
            out.push(fnd("framing", vec![id], "outside_frustum".into(), msg));
        }
    }
    Ok(())
}

pub fn check_session_3d(
    s: &dyn DynSession,
    checks: &[SpatialRule3d],
) -> Result<SpatialCheckReport, AgentError> {
    let (mut d3, mut sp) = (DrawList3d::new(), SpatialWorld3d::new());
    s.draw_3d(&mut d3);
    s.spatial_3d(&mut sp);
    let has_3d = !d3.items().is_empty() || !d3.cameras().is_empty() || !sp.bodies.is_empty();
    let mut out = Vec::new();
    if has_3d {
        let bounds: Vec<_> = sp
            .bodies
            .iter()
            .map(|b| (b.draw_id, b.role, b.shape.bounds()))
            .collect();
        if checks.is_empty() {
            check_grounding(&bounds, &[], to_fx(-0.02), to_fx(0.05), &mut out);
            check_intersections(&bounds, &[], to_fx(0.01), &mut out);
        }
        for rule in checks {
            match rule {
                SpatialRule3d::Grounding {
                    ids,
                    min_clearance: lo,
                    max_clearance: hi,
                } => {
                    let (lo, hi) = (to_fx(lo.unwrap_or(-0.02)), to_fx(hi.unwrap_or(0.05)));
                    check_grounding(&bounds, ids, lo, hi, &mut out);
                }
                SpatialRule3d::Intersections { ids, tolerance } => {
                    check_intersections(&bounds, ids, to_fx(tolerance.unwrap_or(0.01)), &mut out)
                }
                SpatialRule3d::Framing { ids, camera_3d } => {
                    check_framing(&d3, &sp, ids, camera_3d.as_ref(), &mut out)?
                }
                SpatialRule3d::Reachability {
                    from_landmark,
                    to_landmark,
                } => {
                    for name in [from_landmark, to_landmark] {
                        if !sp.landmarks.iter().any(|l| l.name == *name) {
                            let msg = format!("unknown landmark {name:?}");
                            out.push(fnd(
                                "reachability",
                                Vec::new(),
                                "missing_landmark".into(),
                                msg,
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok(SpatialCheckReport {
        tick: s.tick(),
        has_3d,
        ok: out.is_empty(),
        findings: out,
    })
}
