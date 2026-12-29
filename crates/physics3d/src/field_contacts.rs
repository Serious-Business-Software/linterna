//! Contacts between a shape and ground that can be dug.
//!
//! The ground is many small triangles, often a hundred or more under one crate. The general test between a shape and a
//! triangle would take most of a tick for that, and it knows nothing of the triangles beside the one it tests, so a
//! body would catch on sides that are not there. Each kind of shape has a test of its own here instead.

use crate::field_cast::tip;
use field3d::{Field3, FieldTri3};
use fixed::{Aabb3, Affine3, Fx, QuatFx, Vec3Fx};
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
    let (mut tris, mut out) = (Vec::new(), Vec::new());
    let bounds = bounds(shape, pos, rot);
    if matches!(shape, Convex3::Hull { .. }) {
        field.triangles_in(bounds, &mut tris);
    } else {
        field.faces_in(bounds, &mut tris);
    }
    meet(shape, pos, rot, &tris, &mut out);
    if let Some(way) = inside(field, shape, pos, rot) {
        // What pushes it deeper gives way.
        out.retain(|c| c.normal.dot_wide(way.normal) >= 0);
        out.push(way);
    }
    out
}

fn bounds(shape: &Convex3, pos: Vec3Fx, rot: QuatFx) -> Aabb3 {
    let place = Affine3::from_trs(pos, rot, Vec3Fx::ONE);
    shape.local_aabb().transformed_bounds(place)
}

/// One contact if a shape and the ground touch at all, which is what a sensor asks. The search is over with the first
/// triangle that is met, so a large zone costs little.
pub(crate) fn first_contact(
    field: &Field3,
    shape: &Convex3,
    pos: Vec3Fx,
    rot: QuatFx,
) -> Option<Contact3> {
    if let Some(way) = inside(field, shape, pos, rot) {
        return Some(way);
    }
    let (all, ground) = (bounds(shape, pos, rot), field.bounds());
    let (low, high) = (raw(all.min), raw(all.max));
    let (start, end) = (raw(ground.min), raw(ground.max));
    let low = [0, 1, 2].map(|i| low[i].max(start[i]));
    let high = [0, 1, 2].map(|i| high[i].min(end[i]));
    // Eight cells at a time.
    let part = i64::from(field.def().cell.size().0) * 8;
    let steps = |i: usize| (low[i]..=high[i]).step_by(part as usize);
    let (mut tris, mut out) = (Vec::new(), Vec::new());
    for y in steps(1) {
        for (x, z) in steps(0).flat_map(|x| steps(2).map(move |z| (x, z))) {
            let from = [x, y, z];
            let to = [0, 1, 2].map(|i| (from[i] + part).min(high[i]));
            let [min, max] = [from, to].map(|p| {
                let [x, y, z] = p.map(|v| Fx(v as i32));
                Vec3Fx::new(x, y, z)
            });
            tris.clear();
            field.faces_in(Aabb3 { min, max }, &mut tris);
            for tri in &tris {
                meet(shape, pos, rot, std::slice::from_ref(tri), &mut out);
                if !out.is_empty() {
                    return out.pop();
                }
            }
        }
    }
    None
}

/// The contacts with these triangles.
fn meet(shape: &Convex3, pos: Vec3Fx, rot: QuatFx, tris: &[FieldTri3], out: &mut Vec<Contact3>) {
    match *shape {
        Convex3::Sphere { radius } => round([pos; 2], radius, tris, out),
        Convex3::CapsuleY {
            half_height,
            radius,
        } => {
            let up = rot.rotate(Vec3Fx::Y).scale_sat(half_height.max(Fx::ZERO));
            let (low, high) = (pos.sub_sat(up), pos.add_sat(up));
            // The ends by themselves, so that a capsule lies on two points and not on the nearest alone.
            for ends in [[low, high], [low; 2], [high; 2]] {
                round(ends, radius, tris, out);
            }
        }
        Convex3::Box3 { half_extents } => cuboid(half_extents, pos, rot, tris, out),
        Convex3::Hull { .. } => out.extend(tris.iter().filter_map(|t| {
            convex_vs_triangle(shape, pos, rot, t.points, t.normal, t.shared)
                .filter(|c| c.normal.dot_wide(t.normal) > 0)
        })),
    }
}

/// A point that is surely in a shape, as seen from its zero point. The points of a hull can all lie to one side of that.
pub(crate) fn middle(shape: &Convex3) -> Vec3Fx {
    let Convex3::Hull { points } = shape else {
        return Vec3Fx::ZERO;
    };
    let all = points.iter().map(|p| raw(*p));
    let sum = all.fold([0; 3], |s, p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]]);
    let [x, y, z] = sum.map(|v| Fx((v / points.len().max(1) as i64) as i32));
    Vec3Fx::new(x, y, z)
}

/// The contact of a shape whose centre is in the ground: the nearest way out, until all of it is out. It acts on the
/// centre and does not turn the shape. The surface is no longer around it, so nothing else would hold it.
pub(crate) fn inside(
    field: &Field3,
    shape: &Convex3,
    pos: Vec3Fx,
    rot: QuatFx,
) -> Option<Contact3> {
    let centre = pos.add_sat(rot.rotate(middle(shape)));
    let (normal, far) = field.way_out(centre)?;
    let lowest = tip(shape, pos, rot, normal.neg());
    let depth = far.add_sat(centre.sub_sat(lowest).dot(normal));
    let half = normal.scale_sat(Fx(depth.0 / 2));
    Some(Contact3 {
        normal,
        depth,
        point_a: pos.sub_sat(half),
        point_b: pos.add_sat(half),
    })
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

/// The part of a triangle in the box around the zero point with half the sides `half`: at most nine corners. Two
/// triangles that share a side get the same points on it.
fn clip(tri: [V; 3], half: V) -> Vec<V> {
    let mut poly = Vec::with_capacity(9);
    poly.extend(tri);
    for (axis, out) in SIDES {
        let far = |p: &V| out * p[axis] - half[axis];
        if poly.iter().all(|p| far(p) <= 0) {
            continue;
        }
        let whole = std::mem::replace(&mut poly, Vec::with_capacity(9));
        for (i, b) in whole.iter().enumerate() {
            let a = &whole[(i + whole.len() - 1) % whole.len()];
            if (far(a) > 0) != (far(b) > 0) {
                let (a, b) = if far(a) > 0 { (b, a) } else { (a, b) };
                let (d, all) = (-far(a), far(b) - far(a));
                poly.push([0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * d / all));
            }
            if far(b) <= 0 {
                poly.push(*b);
            }
        }
    }
    poly
}

/// The sides of a box: the axis, and which way along it is out.
const SIDES: [(usize, i64); 6] = [(0, 1), (0, -1), (1, 1), (1, -1), (2, 1), (2, -1)];
const ONE: i64 = 1 << 16;

/// The part of a triangle that is in a box.
struct Piece {
    normal: V,
    /// Out of the ground, in the world.
    out: Vec3Fx,
    /// Corners, each with the nearest side of the box that is not turned against the triangle, and how near it is.
    points: Vec<(V, i64, usize)>,
    /// Whether one of its corners touches a side of the box from within, so that the rest of it does not matter.
    done: bool,
}

/// A box touches the ground in two ways. A peak or an edge of the ground meets a side of the box, and the side gives
/// the direction. Or a corner or an edge of the box meets a slope, and the slope gives it.
fn cuboid(half: Vec3Fx, pos: Vec3Fx, rot: QuatFx, tris: &[FieldTri3], out: &mut Vec<Contact3>) {
    let units = [Vec3Fx::X, Vec3Fx::Y, Vec3Fx::Z].map(|a| rot.rotate(a));
    let (h, axes) = (raw(half), units.map(raw));
    let turned = |v: V| axes.map(|a| dot(a, v) >> 16);
    let world = |p: V| {
        let at = [0, 1, 2].map(|i| (0..3).map(|k| axes[k][i] * p[k]).sum::<i64>() >> 16);
        let [x, y, z] = at.map(|v| Fx(v as i32));
        pos.add_sat(Vec3Fx::new(x, y, z))
    };
    let mut add = |normal: Vec3Fx, depth: i64, ground: V| {
        let (depth, point_b) = (Fx(depth as i32), world(ground));
        out.push(Contact3 {
            normal,
            depth,
            point_a: point_b.sub_sat(normal.scale_sat(depth)),
            point_b,
        });
    };
    let mut pieces = Vec::new();
    for tri in tris {
        let t = tri.points.map(|p| turned(raw(p.sub_sat(pos))));
        let n = turned(raw(tri.normal));
        let reach = (0..3).map(|i| h[i] * n[i].abs()).sum::<i64>() >> 16;
        let plane = dot(n, t[0]) >> 16;
        if plane <= -reach || plane >= reach {
            continue;
        }
        // The corners of the box that are lowest as seen from the triangle, where they are under it.
        for corner in 0..8 {
            let sign = [0, 1, 2].map(|i| 1 - 2 * (corner >> i & 1));
            if (0..3).any(|i| sign[i] * n[i] > ONE / 8) {
                continue;
            }
            let c = [0, 1, 2].map(|i| sign[i] * h[i]);
            let depth = plane - (dot(n, c) >> 16);
            let foot = [0, 1, 2].map(|i| c[i] + ((n[i] * depth) >> 16));
            let under = |i: usize| {
                let along = sub(t[(i + 1) % 3], t[i]);
                // A box can be so large that this needs more than 64 bits.
                let side = cross(along, sub(foot, t[i]));
                let side = (0..3).map(|k| i128::from(side[k]) * i128::from(n[k]));
                side.sum::<i128>() >= i128::from(-4 * ONE * largest(along))
            };
            if depth > 0 && depth <= reach && (0..3).all(under) {
                add(tri.normal, depth, foot);
            }
        }
        let near = |p: V| {
            let fits = |i: &usize| -SIDES[*i].1 * n[SIDES[*i].0] >= -ONE / 16;
            let sides = (0..6)
                .filter(fits)
                .map(|i| (h[SIDES[i].0] - SIDES[i].1 * p[SIDES[i].0], i));
            sides.min().map_or((p, 0, 0), |(near, i)| (p, near, i))
        };
        pieces.push(Piece {
            normal: n,
            out: tri.normal,
            points: clip(t, h).into_iter().map(near).collect(),
            done: false,
        });
    }
    // A corner is a peak if no triangle around it goes on deeper into the box from there.
    let mut corners: Vec<(V, usize, usize, i64, bool)> = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        let deepest = SIDES.map(|(axis, out)| {
            let deep = piece.points.iter().map(|(p, ..)| h[axis] - out * p[axis]);
            deep.max().unwrap_or(0)
        });
        let corner =
            |&(p, near, side): &(V, i64, usize)| (p, side, i, near, deepest[side] <= near + 2);
        corners.extend(piece.points.iter().map(corner));
    }
    corners.sort_unstable();
    for around in corners.chunk_by(|a, b| a.0 == b.0) {
        let (p, side, _, near, _) = around[0];
        if near > 0 && around.iter().all(|c| c.1 == side && c.4) {
            let (axis, way) = SIDES[side];
            add(
                if way > 0 {
                    units[axis].neg()
                } else {
                    units[axis]
                },
                near,
                p,
            );
            around.iter().for_each(|c| pieces[c.2].done = true);
        }
    }
    let little = h[0].min(h[1]).min(h[2]) / 8;
    for piece in pieces
        .iter()
        .filter(|piece| !piece.done && piece.points.len() > 2)
    {
        let (n, count) = (piece.normal, piece.points.len() as i64);
        let reach = (0..3).map(|i| h[i] * n[i].abs()).sum::<i64>() >> 16;
        let middle = piece
            .points
            .iter()
            .fold([0; 3], |s, (p, ..)| [0, 1, 2].map(|i| s[i] + p[i]));
        let middle = (middle.map(|v| v / count), i64::MAX / 2, 0);
        for &(p, near, _) in piece.points.iter().chain([&middle]) {
            // How far the box must go along the normal until this point of the ground is out of it. Much farther than
            // to the nearest side means that the triangle is the flank of something under that side.
            let way = |i: usize| (((h[i] + n[i].signum() * p[i]).max(0)) << 16) / n[i].abs();
            let steep = (0..3).filter(|i| n[*i].abs() > ONE / 64);
            let depth = steep.map(way).min().unwrap_or(0);
            if depth > 2 && depth <= reach && depth <= little.max(2 * near) {
                add(piece.out, depth, p);
            }
        }
    }
}

/// At most four contacts that hold a shape as well as all of them, with one normal: the middle of those that `lead`.
pub(crate) fn spread(mut all: Vec<Contact3>, lead: impl Fn(Vec3Fx) -> bool) -> Vec<Contact3> {
    let Some(deepest) = all.iter().map(|c| c.depth).max() else {
        return all;
    };
    let normals = all.iter().map(|c| c.normal).filter(|n| lead(*n));
    let normal = normals
        .fold(Vec3Fx::ZERO, Vec3Fx::add_sat)
        .normalize_or_zero();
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
    for c in &mut found {
        if c.normal != normal {
            // How far out it is along the shared normal.
            c.depth = c.depth.mul_sat(c.normal.dot(normal).min(Fx::ONE));
            c.normal = normal;
        }
    }
    found
}
