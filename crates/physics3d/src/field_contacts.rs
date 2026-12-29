//! Contacts between a shape and ground that can be dug.
//!
//! The ground is many small triangles, often a hundred or more under one crate. The general test between a shape and a
//! triangle would take most of a tick for that, and it knows nothing of the triangles beside the one it tests, so a
//! body would catch on sides that are not there. Each kind of shape has a test of its own here instead.

use field3d::{Field3, FieldTri3};
use fixed::{Affine3, Fx, QuatFx, Vec3Fx};
use geom3d::{
    Contact3, Convex3, closest_on_triangle, convex_vs_triangle, segment_triangle_closest,
};
use std::cmp::Reverse;

type V = [i64; 3];

fn raw(v: Vec3Fx) -> V {
    [v.x, v.y, v.z].map(|c| i64::from(c.0))
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V, b: V) -> i64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [1, 2, 0].map(|i| a[i] * b[(i + 1) % 3] - a[(i + 1) % 3] * b[i])
}

fn largest(a: V) -> i64 {
    a[0].abs().max(a[1].abs()).max(a[2].abs())
}

/// All places where a shape and the ground touch, each with the way out of the ground and how far it is.
pub(crate) fn field_contacts(
    field: &Field3,
    shape: &Convex3,
    pos: Vec3Fx,
    rot: QuatFx,
) -> Vec<Contact3> {
    let place = Affine3::from_trs(pos, rot, Vec3Fx::ONE);
    let (mut tris, mut out) = (Vec::new(), Vec::new());
    let bounds = shape.local_aabb().transformed_bounds(place);
    if matches!(shape, Convex3::Box3 { .. } | Convex3::Hull { .. }) {
        field.triangles_in(bounds, &mut tris);
    } else {
        field.faces_in(bounds, &mut tris);
    }
    match *shape {
        Convex3::Sphere { radius } => round([pos; 2], radius, &tris, &mut out),
        Convex3::CapsuleY {
            half_height,
            radius,
        } => {
            let up = rot.rotate(Vec3Fx::Y).scale_sat(half_height.max(Fx::ZERO));
            let (low, high) = (pos.sub_sat(up), pos.add_sat(up));
            // The ends by themselves, so that a capsule lies on two points and not on the nearest alone.
            for ends in [[low, high], [low; 2], [high; 2]] {
                round(ends, radius, &tris, &mut out);
            }
        }
        _ => out.extend(tris.iter().filter_map(|t| {
            convex_vs_triangle(shape, pos, rot, t.points, t.normal, t.shared)
                .filter(|c| c.normal.dot_wide(t.normal) > 0)
        })),
    }
    out
}

/// The corner or the side of a triangle that a point on it lies on, as its two ends. `None` inside.
fn feature(p: Vec3Fx, tri: [Vec3Fx; 3]) -> Option<[V; 2]> {
    let (p, tri) = (raw(p), tri.map(raw));
    if let Some(corner) = tri.into_iter().find(|c| largest(sub(p, *c)) <= 2) {
        return Some([corner; 2]);
    }
    let mut sides = [0, 1, 2].map(|i| [tri[i], tri[(i + 1) % 3]]).into_iter();
    let side = sides.find(|[a, b]| {
        let along = sub(*b, *a);
        largest(cross(along, sub(p, *a))) <= 2 * largest(along)
    });
    side.map(|[a, b]| [a.min(b), a.max(b)])
}

/// A ball, or a capsule between two ends. The nearest triangle comes first. A triangle that is touched only at a
/// corner or a side of one that was looked at before is left out: the nearer one already holds the shape there.
fn round(ends: [Vec3Fx; 2], r: Fx, tris: &[FieldTri3], out: &mut Vec<Contact3>) {
    let most = u128::from(r.0.max(0).cast_unsigned()).pow(2);
    // Ground is touched from its front alone. What lies behind belongs to the other side of a wall.
    let before = |tri: &&FieldTri3| {
        let above = ends.map(|end| end.sub_sat(tri.points[0]).dot(tri.normal));
        above[0].max(above[1]) > Fx(-8) && above[0].min(above[1]) < r
    };
    let mut near: Vec<_> = tris
        .iter()
        .filter(before)
        .map(|tri| {
            let (at, on) = if ends[0] == ends[1] {
                let on = closest_on_triangle(ends[0], tri.points, [false; 3]).0;
                (ends[0], on)
            } else {
                segment_triangle_closest(ends[0], ends[1], tri.points)
            };
            (at.sub_sat(on).length_sq_raw(), at, on, tri)
        })
        .filter(|(far, ..)| *far < most)
        .collect();
    near.sort_by_key(|(far, ..)| *far);
    let mut passed: Vec<[V; 2]> = Vec::new();
    for (far, at, on, tri) in near {
        let pierced = far <= 64;
        let off = at.sub_sat(on);
        if !pierced && off.dot_wide(tri.normal) <= 0 {
            continue;
        }
        let known = feature(on, tri.points).is_some_and(|f| passed.contains(&f));
        let sides = [0, 1, 2].map(|i| [tri.points[i], tri.points[(i + 1) % 3]].map(raw));
        passed.extend(sides.map(|[a, b]| [a.min(b), a.max(b)]));
        passed.extend(sides.map(|[a, _]| [a; 2]));
        if known {
            continue;
        }
        let (normal, depth, tip) = if pierced {
            // The end that is deeper in the ground has to come out too.
            let behind = ends.map(|end| on.sub_sat(end).dot(tri.normal));
            let deeper = usize::from(behind[1] > behind[0]);
            let depth = r.add_sat(behind[deeper].max(Fx::ZERO));
            (tri.normal, depth, ends[deeper])
        } else {
            (off.normalize_or_zero(), r.sub_sat(off.length()), at)
        };
        let point_a = tip.sub_sat(normal.scale_sat(r));
        out.push(Contact3 {
            normal,
            depth,
            point_a,
            point_b: point_a.add_sat(normal.scale_sat(depth)),
        });
    }
}

/// Of all contacts, those that face about the same way as the deepest: at most four, far apart, with one normal.
pub(crate) fn one_side(mut all: Vec<Contact3>) -> Vec<Contact3> {
    all.sort_by_key(|c| Reverse(c.depth));
    if let Some(first) = all.first().map(|c| c.normal) {
        all.retain(|c| c.normal.dot(first) >= Fx::ratio(29, 32)); // 25 degrees
    }
    spread(all)
}

/// At most four contacts that hold a shape as well as all of them, with one normal.
fn spread(mut all: Vec<Contact3>) -> Vec<Contact3> {
    let Some(deepest) = all.iter().map(|c| c.depth).max() else {
        return all;
    };
    let normal = all.iter().fold(Vec3Fx::ZERO, |s, c| s.add_sat(c.normal));
    let normal = normal.normalize_or_zero();
    let count = all.len() as i64;
    let middle = all.iter().map(|c| raw(c.point_b));
    let middle = middle.fold([0; 3], |s, p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]]);
    let middle = middle.map(|v| v / count);
    let mut found: Vec<Contact3> = Vec::new();
    while found.len() < 4 {
        let points: Vec<V> = found.iter().map(|c| raw(c.point_b)).collect();
        let score = |c: &Contact3| {
            let p = raw(c.point_b);
            let far = |q: V| dot(sub(p, q), sub(p, q));
            match points[..] {
                // Of those about as deep as the deepest, the one farthest out.
                [] if c.depth < deepest.sub_sat(Fx::ratio(1, 200)) => -1,
                [] => far(middle) + 1,
                [a] => far(a),
                [a, b] => largest(cross(sub(b, a), sub(p, a))),
                [a, b, c] => {
                    // How much farther out than the triangle of the three: twice the area it would add.
                    let up = raw(normal).map(|v| v >> 4);
                    let area = |a, b, c| dot(cross(sub(b, a), sub(c, a)).map(|v| v >> 8), up);
                    let turn = area(a, b, c).signum();
                    let add = |a, b| -turn * area(a, b, p);
                    add(a, b).max(add(b, c)).max(add(c, a))
                }
                _ => 0,
            }
        };
        let best = (0..all.len()).max_by_key(|i| (score(&all[*i]), Reverse(*i)));
        let Some(best) = best.filter(|i| score(&all[*i]) > 0) else {
            break;
        };
        found.push(all.remove(best));
    }
    found.iter_mut().for_each(|c| c.normal = normal);
    found
}
