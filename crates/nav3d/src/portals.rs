use crate::builder::{NavEdge3d, NavPoly3d};
use fixed::{Fx, Vec3Fx};
use std::collections::BTreeSet;

pub(crate) fn push_oriented_edge(
    polys: &mut [NavPoly3d],
    from: usize,
    to: usize,
    pa: Vec3Fx,
    pb: Vec3Fx,
    cost_q16: i64,
    link_idx: Option<usize>,
) {
    let a = pa.sub_sat(polys[from].center);
    let b = pb.sub_sat(polys[from].center);
    let cross_xz = i128::from(a.x.0) * i128::from(b.z.0) - i128::from(a.z.0) * i128::from(b.x.0);
    let (portal_a, portal_b) = if cross_xz >= 0 { (pa, pb) } else { (pb, pa) };
    polys[from].neighbors.push(NavEdge3d {
        to: to as u32,
        portal_a,
        portal_b,
        cost_q16,
        link_idx,
    });
}

pub(crate) fn link_poly_portals(polys: &mut [NavPoly3d], max_step: Fx) {
    let (n, tol, mut linked) = (polys.len(), i128::from(Fx::ratio(1, 16).0), BTreeSet::new());
    for i in 0..n {
        for j in (i + 1)..n {
            if let Some((pa, pb)) =
                shared_edge_or_step(&polys[i].verts, &polys[j].verts, max_step, tol)
                && linked.insert((i, j))
            {
                let cost = i64::from(polys[i].center.sub_sat(polys[j].center).length().0).max(1);
                push_oriented_edge(polys, i, j, pa, pb, cost, None);
                push_oriented_edge(polys, j, i, pa, pb, cost, None);
            }
        }
    }
}

fn shared_edge_or_step(
    a: &[Vec3Fx; 3],
    b: &[Vec3Fx; 3],
    max_step: Fx,
    tol: i128,
) -> Option<(Vec3Fx, Vec3Fx)> {
    let lerp = |u: Vec3Fx, v: Vec3Fx, num: i128, den: i128| {
        let m =
            |x0: Fx, x1: Fx| Fx((i128::from(x0.0) + (i128::from(x1.0 - x0.0) * num) / den) as i32);
        Vec3Fx::new(m(u.x, v.x), m(u.y, v.y), m(u.z, v.z))
    };
    for ea in 0..3 {
        let (a0, a1) = (a[ea], a[(ea + 1) % 3]);
        let (dx, dz) = (i128::from(a1.x.0 - a0.x.0), i128::from(a1.z.0 - a0.z.0));
        let len2 = dx * dx + dz * dz;
        if len2 == 0 {
            continue;
        }
        let lim = tol * tol * len2;
        for eb in 0..3 {
            let (b0, b1) = (b[eb], b[(eb + 1) % 3]);
            let proj = |q: Vec3Fx| {
                let (rx, rz) = (i128::from(q.x.0 - a0.x.0), i128::from(q.z.0 - a0.z.0));
                (-rx * dz + rz * dx, rx * dx + rz * dz)
            };
            let ((p0, t0), (p1, t1)) = (proj(b0), proj(b1));
            if p0 * p0 > lim || p1 * p1 > lim {
                continue;
            }
            let (s_lo, s_hi) = (t0.min(t1).max(0), t0.max(t1).min(len2));
            if s_hi <= s_lo || (s_hi - s_lo) * (s_hi - s_lo) <= lim {
                continue;
            }
            let (pa, pb) = (lerp(a0, a1, s_lo, len2), lerp(a0, a1, s_hi, len2));
            let q = |s: i128| {
                if t1 == t0 {
                    b0
                } else {
                    lerp(b0, b1, s - t0, t1 - t0)
                }
            };
            let (qa, qb) = (q(s_lo), q(s_hi));
            if (pa.y.0 - qa.y.0).abs() <= max_step.0 && (pb.y.0 - qb.y.0).abs() <= max_step.0 {
                return Some((
                    Vec3Fx::new(pa.x, pa.y.max(qa.y), pa.z),
                    Vec3Fx::new(pb.x, pb.y.max(qb.y), pb.z),
                ));
            }
        }
    }
    None
}
