//! Shapes that move against ground that can be dug.

use crate::field_contacts::{field_contacts, middle};
use crate::field_sets::sides;
use field3d::{Field3, FieldTri3};
use fixed::{Aabb3, Affine3, Fx, QuatFx, Vec3Fx};
use geom3d::{CastHit3, Convex3, cast_convex3, closest_on_triangle, segment_triangle_closest};

/// Motion along a side that is touched is free up to this part of its length into it, so that no rounding stops it.
const ALONG: i64 = 256;

/// Where a moving shape first meets the ground. Sides that it touches from the start stop it only if it moves into
/// them: a character that stands on the floor can walk, and one that touches a wall can leave it.
pub(crate) fn cast_field(
    field: &Field3,
    shape: &Convex3,
    pos: Vec3Fx,
    rot: QuatFx,
    delta: Vec3Fx,
) -> Option<CastHit3> {
    let bounds = |p| {
        let place = Affine3::from_trs(p, rot, Vec3Fx::ONE);
        shape.local_aabb().transformed_bounds(place)
    };
    if !bounds(pos)
        .union(bounds(pos.add_sat(delta)))
        .overlaps(field.bounds())
    {
        return None;
    }
    let into = |n: Vec3Fx| delta.dot_wide(n) < 0;
    let far_into = |n: Vec3Fx| {
        delta.dot_wide(n) < 0 && i64::from(delta.dot(n).0) * -ALONG > i64::from(delta.length().0)
    };
    let ball = matches!(shape, Convex3::Sphere { .. });
    let touched = sides(field_contacts(field, shape, pos, rot), ball);
    let first = touched
        .iter()
        .map(|side| side[0])
        .filter(|c| far_into(c.normal));
    if let Some(c) = first.min_by_key(|c| delta.dot(c.normal)) {
        return Some(CastHit3 {
            fraction: Fx::ZERO,
            point: c.point_b,
            normal: c.normal,
        });
    }
    // A long way is taken in parts, so that only the ground beside it is looked at and not all in its box.
    let part = |v: Vec3Fx, k: i64, n: i64| {
        let [x, y, z] = [v.x, v.y, v.z].map(|c| Fx((i64::from(c.0) * k / n) as i32));
        Vec3Fx::new(x, y, z)
    };
    let longest = [delta.x, delta.y, delta.z].map(|c| i64::from(c.0).abs());
    let count = longest.into_iter().max().unwrap_or(0) / (2 << 16) + 1;
    let mut tris: Vec<FieldTri3> = Vec::new();
    for k in 0..count {
        let start = pos.add_sat(part(delta, k, count));
        let step = part(delta, k + 1, count).sub_sat(part(delta, k, count));
        let area = bounds(start).union(bounds(start.add_sat(step)));
        if !area.overlaps(field.bounds()) {
            continue;
        }
        tris.clear();
        field.faces_in(area, &mut tris);
        // The sooner a shape can be at a triangle, the sooner it is tested, and the rest is left out after a hit.
        let mut order: Vec<(i64, &FieldTri3)> = (tris.iter())
            .filter(|tri| into(tri.normal))
            .filter_map(|tri| Some((soonest(shape, start, rot, step, bounds(start), tri)?, tri)))
            .collect();
        order.sort_by_key(|(sooner, _)| *sooner);
        let mut best: Option<CastHit3> = None;
        for (sooner, tri) in order {
            if best.is_some_and(|b| i64::from(b.fraction.0) <= sooner + 4) {
                break;
            }
            let Some(mut hit) = cast_triangle(shape, start, rot, step, tri) else {
                continue;
            };
            let free = |n: Vec3Fx| n.dot(tri.normal) > Fx::ratio(1, 2);
            if k == 0 && hit.fraction == Fx::ZERO && touched.iter().any(|s| free(s[0].normal)) {
                continue;
            }
            // Between two triangles that are nearly level there is no edge to meet.
            let flat = hit.normal.dot(tri.normal) >= Fx::ratio(29, 32);
            if flat || !into(hit.normal) || hit.normal.dot_wide(tri.normal) <= 0 {
                hit.normal = tri.normal;
            }
            if best.is_none_or(|b| hit.fraction < b.fraction) {
                best = Some(hit);
            }
        }
        if let Some(mut hit) = best {
            hit.fraction = Fx(((k * 65_536 + i64::from(hit.fraction.0)) / count) as i32);
            return Some(hit);
        }
    }
    None
}

/// The part of the way before which a shape is surely not at a triangle. `None` if it does not get there at all.
fn soonest(
    shape: &Convex3,
    start: Vec3Fx,
    rot: QuatFx,
    step: Vec3Fx,
    from: Aabb3,
    tri: &FieldTri3,
) -> Option<i64> {
    let raw = |v: Vec3Fx| [v.x, v.y, v.z].map(|c| i64::from(c.0));
    let (low, high, step_raw) = (raw(from.min), raw(from.max), raw(step));
    let points = tri.points.map(raw);
    let (mut first, mut last) = (0, 1 << 16);
    for i in 0..3 {
        let [a, b, c] = points.map(|p| p[i]);
        let (near, far) = (a.min(b).min(c) - high[i], a.max(b).max(c) - low[i]);
        match step_raw[i] {
            0 if near > 0 || far < 0 => return None,
            0 => {}
            by => {
                let (a, b) = ((near << 16) / by, (far << 16) / by);
                (first, last) = (first.max(a.min(b)), last.min(a.max(b) + 1));
            }
        }
    }
    let above = |way: Vec3Fx| {
        let off = tip(shape, start, rot, way).sub_sat(tri.points[0]);
        i64::from(off.dot(tri.normal).0)
    };
    let sinks = -i64::from(step.dot(tri.normal).0);
    // Two raw units are left for rounding.
    let low = above(tri.normal.neg()) - 2;
    if first > last || low > sinks || above(tri.normal) <= 0 {
        return None;
    }
    Some(first.max((low << 16) / sinks.max(1)))
}

fn cast_triangle(
    shape: &Convex3,
    start: Vec3Fx,
    rot: QuatFx,
    step: Vec3Fx,
    tri: &FieldTri3,
) -> Option<CastHit3> {
    let (ends, r) = match shape {
        Convex3::Sphere { radius } => ([start; 2], *radius),
        Convex3::CapsuleY {
            half_height,
            radius,
        } => {
            let up = rot.rotate(Vec3Fx::Y).scale_sat(*half_height);
            ([start.sub_sat(up), start.add_sat(up)], *radius)
        }
        _ => {
            let hull = Convex3::Hull {
                points: tri.points.to_vec(),
            };
            return cast_convex3(
                shape,
                start,
                rot,
                step,
                &hull,
                Vec3Fx::ZERO,
                QuatFx::IDENTITY,
            );
        }
    };
    // As long as the two are apart, the shape can go on at least until it reaches the plane between them.
    let mut gone = 0;
    let mut hit = None;
    for _ in 0..24 {
        let [a, b] = ends.map(|end| end.add_sat(step.scale_sat(Fx(gone as i32))));
        let (on_shape, point) = if a == b {
            (a, closest_on_triangle(a, tri.points, [false; 3]).0)
        } else {
            segment_triangle_closest(a, b, tri.points)
        };
        let off = on_shape.sub_sat(point);
        let (far, mut normal) = (off.length(), off.normalize_or_zero());
        if far <= Fx(8) {
            normal = tri.normal;
        }
        hit = Some(CastHit3 {
            fraction: Fx(gone as i32),
            point,
            normal,
        });
        let gap = i64::from(far.sub_sat(r).0);
        if gap <= 2 {
            break;
        }
        let nearer = -i64::from(step.dot(normal).0);
        if nearer <= 0 {
            return None;
        }
        gone += ((gap << 16) / nearer).max(1);
        if gone > 1 << 16 {
            return None;
        }
    }
    hit
}

/// The point of a shape that is farthest in a direction.
pub(crate) fn tip(shape: &Convex3, pos: Vec3Fx, rot: QuatFx, way: Vec3Fx) -> Vec3Fx {
    let local = rot.conjugate().rotate(way).normalize_q30();
    pos.add_sat(rot.rotate(shape.support_point(local.unwrap_or_default())))
}

/// The inner half of a shape. While a body rests or rolls on the ground, its core touches nothing.
fn core(shape: &Convex3) -> Convex3 {
    let half = |v: Fx| Fx(v.0 / 2);
    match shape {
        Convex3::Sphere { radius } => Convex3::Sphere {
            radius: half(*radius),
        },
        Convex3::CapsuleY {
            half_height,
            radius,
        } => Convex3::CapsuleY {
            half_height: *half_height,
            radius: half(*radius),
        },
        Convex3::Box3 { half_extents: h } => {
            let less = half(h.x.min(h.y).min(h.z));
            Convex3::Box3 {
                half_extents: h.sub_sat(Vec3Fx::splat(less)),
            }
        }
        Convex3::Hull { points } => {
            let middle = middle(shape);
            let inner = |p: &Vec3Fx| p.add_sat(middle).scale_sat(Fx::ratio(1, 2));
            Convex3::Hull {
                points: points.iter().map(inner).collect(),
            }
        }
    }
}

/// Where a fast body has to stop. The core is what may never get into the ground, so the sides that the body rests on
/// or rolls along do not count. From where the core would meet the ground, the way back is to where the whole does.
pub(crate) fn sweep_field(
    field: &Field3,
    shape: &Convex3,
    pos: Vec3Fx,
    rot: QuatFx,
    delta: Vec3Fx,
) -> Option<CastHit3> {
    let core = core(shape);
    let mut hit = cast_field(field, &core, pos, rot, delta)?;
    let down = hit.normal.neg();
    let more = tip(shape, pos, rot, down).sub_sat(tip(&core, pos, rot, down));
    let more = more.dot(down).max(Fx::ZERO);
    let back = more.div_sat(delta.dot(down).max(Fx(1)));
    let sooner = hit.fraction.sub_sat(back).max(Fx::ZERO);
    // The point goes back with the shape, and from the core out to the side of the whole.
    let less = delta.scale_sat(hit.fraction.sub_sat(sooner));
    hit.point = hit.point.sub_sat(less).add_sat(down.scale_sat(more));
    if let Convex3::Sphere { radius } = shape {
        let centre = pos.add_sat(delta.scale_sat(sooner));
        hit.point = centre.add_sat(down.scale_sat(*radius));
    }
    hit.fraction = sooner;
    Some(hit)
}
