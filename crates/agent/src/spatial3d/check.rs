//! Automated 3D spatial sanity checks (grounding, intersections, framing, and reachability).

use super::{CaptureCamera3d, err_bad, resolve_camera, to_fx};
use crate::{AgentError, registry::DynSession};
use fixed::{Aabb3, Angle, Frustum3, Fx, Ray3, Sat, Vec3Fx, WorldPos3};
use game::d3::{
    ColliderRole3d, DrawItem3d, DrawList3d, Field3, Projection3d, SpatialWorld3d, blob_box_at,
};
use nav3d::{Nav3dError, NavAgent3d, NavMesh3d};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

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
    /// Landmark reachability for a character of the supplied size in world units.
    ReachabilityWithSize {
        from_landmark: String,
        to_landmark: String,
        height: f32,
        radius: f32,
    },
    /// Landmark reachability for a character with custom dimensions and movement limits.
    ReachabilityWithProfile {
        from_landmark: String,
        to_landmark: String,
        /// Character height in world units, positive after fixed-point rounding and at most 32767.
        height: f64,
        /// Character radius in world units, positive after fixed-point rounding and at most 32767.
        radius: f64,
        /// Maximum step height in world units, from 0 to 32767.
        #[schemars(range(min = 0, max = 32767))]
        max_step: f64,
        /// Maximum walkable slope in degrees, from 0 to 90.
        #[schemars(range(min = 0, max = 90))]
        max_slope_degrees: f64,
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
            DrawItem3d::Particles { ref cloud } => cloud.bounds(),
            DrawItem3d::SplatCloud {
                pose, scale, cloud, ..
            }
            | DrawItem3d::LiveSplatCloud {
                pose, scale, cloud, ..
            } => cloud.box_at(pose.pos, pose.rot, scale),
            DrawItem3d::GeneratedMesh {
                pose,
                scale,
                ref mesh,
                ..
            } => mesh.box_at(pose.pos, pose.rot, scale),
            DrawItem3d::RiggedMesh {
                pose,
                scale,
                ref mesh,
                skin_pose,
                ..
            } => mesh.box_at(d3.skin_slice(skin_pose), pose.pos, pose.rot, scale),
            DrawItem3d::Field { ref field, .. } => {
                let found = field.bounds();
                let middle = WorldPos3::ORIGIN.offset(found.center());
                Some((middle, found.half_extents()))
            }
            DrawItem3d::Blob { pose, ref blob, .. } => blob_box_at(blob, pose),
            _ => None,
        };
        if let Some((pos, h)) = pair {
            let c = delta_vec(WorldPos3::ORIGIN, pos);
            out.insert(*id, Aabb3::from_center_half_extents(c, h));
        }
    }
    out
}

/// How far above dug ground a body is, below zero if it is in it. `None` if there is no ground under it.
fn above_ground(fields: &[(u32, Field3)], body: Aabb3, near: Fx) -> Option<Fx> {
    let gap = |field: &Field3| {
        let middle = body.center();
        if let Some((_, deep)) = field.way_out(middle) {
            return Some(deep.neg());
        }
        let hit = field.raycast(Ray3::new(middle, Vec3Fx::Y.neg(), Fx::from_int(1000))?);
        let gap = hit.map(|hit| hit.toi.sub_sat(body.half_extents().y));
        // Level ground under the middle says how deep the body is sunk. On a slope the lowest point of a body that lies
        // on it is beside the middle, and so much lower at most. How far a body goes into a steep one is not told.
        if let Some(hit) = hit.filter(|hit| hit.normal.y >= Fx::ratio(31, 32))
            && let Some(gap) = gap.filter(|gap| *gap <= Fx::ZERO)
        {
            let (half, n) = (body.half_extents(), hit.normal);
            let beside = half.x.mul_sat(n.x.abs()).add_sat(half.z.mul_sat(n.z.abs()));
            return Some(gap.add_sat(beside.div_sat(n.y)).min(Fx::ZERO));
        }
        // A step or a slope beside the middle can hold it too. A steep wall or a ceiling cannot.
        let lower = Aabb3 {
            min: Vec3Fx::new(body.min.x, body.min.y.sub_sat(near), body.min.z),
            max: Vec3Fx::new(body.max.x, middle.y, body.max.z),
        };
        let mut found = Vec::new();
        field.faces_in(lower, &mut found);
        if found.iter().any(|tri| tri.normal.y >= Fx::ratio(1, 2)) {
            return Some(Fx::ZERO);
        }
        gap
    };
    fields.iter().filter_map(|(_, field)| gap(field)).min()
}

fn check_grounding(
    bounds: &[BodyBounds],
    fields: &[(u32, Field3)],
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
            .map(|(_, &(_, _, sb))| (sb.max.y, bb.signed_clearance(sb, 1)))
            .max_by_key(|&(top, _)| top)
            .map(|(_, gap)| gap);
        let ground = above_ground(fields, bb, hi.max(Fx::ZERO));
        match sup.into_iter().chain(ground).min() {
            None => {
                let msg = format!("body {id} unsupported");
                out.push(fnd("grounding", vec![id], "unsupported".into(), msg));
            }
            Some(gap) => {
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

fn nearest_reachable(mesh: &NavMesh3d, from: Vec3Fx, to: Vec3Fx) -> Option<Vec3Fx> {
    let (sp, s_pt) = mesh.closest_poly_with_extents(from, LANDMARK_EXTENT, LANDMARK_EXTENT)?;
    let polys = mesh.polys();
    let mut seen = vec![false; polys.len()];
    let mut q = VecDeque::from([sp]);
    seen[sp as usize] = true;
    let mut best = s_pt;
    let mut best_d2 = s_pt.sub_sat(to).length_sq_raw();
    while let Some(u) = q.pop_front() {
        for c in [polys[u as usize].center]
            .into_iter()
            .chain(polys[u as usize].verts)
        {
            let d2 = c.sub_sat(to).length_sq_raw();
            if d2 < best_d2 {
                best_d2 = d2;
                best = c;
            }
        }
        for e in &polys[u as usize].neighbors {
            if !seen[e.to as usize] {
                seen[e.to as usize] = true;
                q.push_back(e.to);
            }
        }
    }
    Some(best)
}

const DEFAULT_REACHABILITY_AGENT: NavAgent3d = NavAgent3d {
    radius: Fx::ratio(2, 5),
    height: Fx::ratio(18, 10),
    max_slope: Angle::from_degrees(45),
    max_step: Fx::ratio(35, 100),
};

const LANDMARK_EXTENT: Fx = DEFAULT_REACHABILITY_AGENT.height;

type ReachabilityMesh = Option<(NavAgent3d, Result<NavMesh3d, Nav3dError>)>;

fn reachability_fixed(value: f64) -> Fx {
    Fx((value * f64::from(Fx::ONE.0)).round() as i32)
}

fn reachability_dimension(rule: &str, field: &str, value: f64) -> Result<Fx, AgentError> {
    if (0.0..=32767.0).contains(&value) {
        let fixed = reachability_fixed(value);
        if fixed > Fx::ZERO {
            return Ok(fixed);
        }
    }
    Err(err_bad(
        format!("{rule} {field} must round to a positive fixed-point size at most 32767"),
        Vec::new(),
    ))
}

fn reachability_limit(field: &str, value: f64, max: f64) -> Result<Fx, AgentError> {
    if (0.0..=max).contains(&value) {
        Ok(reachability_fixed(value))
    } else {
        Err(err_bad(
            format!("reachability_with_profile {field} must be between 0 and {max}"),
            Vec::new(),
        ))
    }
}

fn sized_reachability_agent(
    rule: &str,
    height: f64,
    radius: f64,
) -> Result<NavAgent3d, AgentError> {
    Ok(NavAgent3d {
        height: reachability_dimension(rule, "height", height)?,
        radius: reachability_dimension(rule, "radius", radius)?,
        ..DEFAULT_REACHABILITY_AGENT
    })
}

fn check_reachability(
    sp: &SpatialWorld3d,
    nav: &mut ReachabilityMesh,
    agent: NavAgent3d,
    label: (&str, Option<std::fmt::Arguments<'_>>),
    from_landmark: &str,
    to_landmark: &str,
    out: &mut Vec<SpatialFinding3d>,
) {
    let (kind, details) = label;
    let finding = |measure: &str, mut message: String| {
        if let Some(details) = details {
            use std::fmt::Write;
            let _ = write!(message, " ({details})");
        }
        fnd(kind, Vec::new(), measure.into(), message)
    };
    let find_lm = |name: &str| {
        sp.landmarks
            .iter()
            .find(|l| l.name == name)
            .map(|l| delta_vec(WorldPos3::ORIGIN, l.pos))
    };
    let (a, b) = (find_lm(from_landmark), find_lm(to_landmark));
    for (name, hit) in [(from_landmark, a), (to_landmark, b)] {
        if hit.is_none() {
            let msg = format!("unknown landmark {name:?}");
            out.push(finding("missing_landmark", msg));
        }
    }
    let (Some(from_pos), Some(to_pos)) = (a, b) else {
        return;
    };
    if nav.as_ref().is_some_and(|(previous, _)| *previous != agent) {
        *nav = None;
    }
    let (_, result) = nav.get_or_insert_with(|| (agent, NavMesh3d::from_spatial(sp, &agent)));
    let mesh = match result {
        Ok(m) => m,
        Err(e) => {
            let msg = format!("{from_landmark} -> {to_landmark}: {e}");
            out.push(finding("no_navmesh", msg));
            return;
        }
    };
    let max_nodes = mesh.polys().len().saturating_mul(2).max(512);
    if let Err(err) = mesh.find_path_with_endpoint_extents(
        from_pos,
        to_pos,
        LANDMARK_EXTENT,
        LANDMARK_EXTENT,
        max_nodes,
    ) {
        let witness = nearest_reachable(mesh, from_pos, to_pos);
        let msg = match witness {
            Some(w) => format!(
                "{from_landmark} -> {to_landmark}: {err}; nearest reachable ({}, {}, {})",
                fmt4(w.x),
                fmt4(w.y),
                fmt4(w.z)
            ),
            None => format!("{from_landmark} -> {to_landmark}: {err}"),
        };
        out.push(finding("unreachable", msg));
    }
}

pub fn check_session_3d(
    s: &dyn DynSession,
    checks: &[SpatialRule3d],
) -> Result<SpatialCheckReport, AgentError> {
    let (mut d3, mut sp) = (DrawList3d::new(), SpatialWorld3d::new());
    s.draw_3d(&mut d3);
    s.spatial_3d(&mut sp);
    let has_3d = !d3.items().is_empty()
        || !d3.cameras().is_empty()
        || !sp.bodies.is_empty()
        || !sp.nav_tris.is_empty();
    let mut out = Vec::new();
    let mut nav = None;
    if has_3d {
        let bounds: Vec<_> = sp
            .bodies
            .iter()
            .map(|b| (b.draw_id, b.role, b.shape.bounds()))
            .collect();
        if checks.is_empty() {
            check_grounding(
                &bounds,
                &sp.fields,
                &[],
                to_fx(-0.02),
                to_fx(0.05),
                &mut out,
            );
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
                    check_grounding(&bounds, &sp.fields, ids, lo, hi, &mut out);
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
                } => check_reachability(
                    &sp,
                    &mut nav,
                    DEFAULT_REACHABILITY_AGENT,
                    ("reachability", None),
                    from_landmark,
                    to_landmark,
                    &mut out,
                ),
                SpatialRule3d::ReachabilityWithSize {
                    from_landmark,
                    to_landmark,
                    height,
                    radius,
                } => {
                    let kind = "reachability_with_size";
                    let agent =
                        sized_reachability_agent(kind, f64::from(*height), f64::from(*radius))?;
                    check_reachability(
                        &sp,
                        &mut nav,
                        agent,
                        (kind, Some(format_args!("height {height}, radius {radius}"))),
                        from_landmark,
                        to_landmark,
                        &mut out,
                    );
                }
                SpatialRule3d::ReachabilityWithProfile {
                    from_landmark,
                    to_landmark,
                    height,
                    radius,
                    max_step,
                    max_slope_degrees,
                } => {
                    let kind = "reachability_with_profile";
                    let agent = NavAgent3d {
                        max_step: reachability_limit("max_step", *max_step, 32767.0)?,
                        max_slope: Angle::from_degrees_fx(reachability_limit(
                            "max_slope_degrees",
                            *max_slope_degrees,
                            90.0,
                        )?),
                        ..sized_reachability_agent(kind, *height, *radius)?
                    };
                    check_reachability(
                        &sp,
                        &mut nav,
                        agent,
                        (
                            kind,
                            Some(format_args!(
                                "height {height}, radius {radius}, max step {max_step}, max slope {max_slope_degrees} degrees"
                            )),
                        ),
                        from_landmark,
                        to_landmark,
                        &mut out,
                    );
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
