use crate::builder::{NavEdge3d, NavPoly3d};
use fixed::{Fx, Vec3Fx};

pub(crate) fn push_oriented_edge(
    polys: &mut [NavPoly3d],
    from: usize,
    to: usize,
    pa: Vec3Fx,
    pb: Vec3Fx,
    cost_q16: i64,
    link_idx: Option<usize>,
) {
    let (portal_a, portal_b) = if link_idx.is_some() {
        (pa, pb)
    } else {
        let c = polys[from].center;
        let (ax, az) = (
            i128::from(pa.x.0) - i128::from(c.x.0),
            i128::from(pa.z.0) - i128::from(c.z.0),
        );
        let (bx, bz) = (
            i128::from(pb.x.0) - i128::from(c.x.0),
            i128::from(pb.z.0) - i128::from(c.z.0),
        );
        if ax * bz - az * bx >= 0 {
            (pa, pb)
        } else {
            (pb, pa)
        }
    };
    polys[from].neighbors.push(NavEdge3d {
        to: to as u32,
        portal_a,
        portal_b,
        cost_q16,
        link_idx,
    });
}

pub(crate) fn link_poly_portals(polys: &mut [NavPoly3d], max_step: Fx) {
    let tolerance = i64::from(Fx::ratio(1, 16).0);
    let step = i64::from(max_step.0);
    let mut low = [i64::MAX; 2];
    let mut high = [i64::MIN; 2];
    let mut bounds: Vec<_> = polys
        .iter()
        .enumerate()
        .map(|(id, poly)| {
            let span = |axis: fn(Vec3Fx) -> Fx| {
                let [a, b, c] = poly.verts.map(|v| i64::from(axis(v).0));
                [a.min(b).min(c), a.max(b).max(c)]
            };
            let x = span(|v| v.x);
            let z = span(|v| v.z);
            for (axis, [lo, hi]) in [x, z].into_iter().enumerate() {
                low[axis] = low[axis].min(lo);
                high[axis] = high[axis].max(hi);
            }
            (x, z, span(|v| v.y), id)
        })
        .collect();
    // Sweep the longer horizontal extent so a narrow corridor along Z
    // can stop at the next gap just like a corridor along X.
    if !bounds.is_empty() && high[1] - low[1] > high[0] - low[0] {
        for (x, z, _, _) in &mut bounds {
            std::mem::swap(x, z);
        }
    }
    bounds.sort_unstable_by_key(|&(along, _, _, id)| (along[0], id));
    // The exact edge test accepts small horizontal gaps and vertical
    // steps. Keep both intervals inclusive, widening before addition.
    for (k, &(along, across, y, a)) in bounds.iter().enumerate() {
        for &(next, other, by, b) in &bounds[k + 1..] {
            if next[0] > along[1] + tolerance {
                break;
            }
            if other[0] > across[1] + tolerance
                || across[0] > other[1] + tolerance
                || by[0] > y[1] + step
                || y[0] > by[1] + step
            {
                continue;
            }
            // Project onto the same edge as the original index-order walk.
            connect(polys, a.min(b), a.max(b), max_step, i128::from(tolerance));
        }
    }
    // A* sees the original neighbor order, even for equal-cost routes.
    for poly in polys {
        poly.neighbors.sort_unstable_by_key(|edge| edge.to);
    }
}

fn connect(polys: &mut [NavPoly3d], i: usize, j: usize, max_step: Fx, tol: i128) {
    if let Some((pa, pb)) = shared_edge_or_step(&polys[i].verts, &polys[j].verts, max_step, tol) {
        let cost = i64::from(polys[i].center.sub_sat(polys[j].center).length().0).max(1);
        push_oriented_edge(polys, i, j, pa, pb, cost, None);
        push_oriented_edge(polys, j, i, pa, pb, cost, None);
    }
}

fn shared_edge_or_step(
    a: &[Vec3Fx; 3],
    b: &[Vec3Fx; 3],
    max_step: Fx,
    tol: i128,
) -> Option<(Vec3Fx, Vec3Fx)> {
    let lerp = |u: Vec3Fx, v: Vec3Fx, num: i128, den: i128| {
        let m = |x0: Fx, x1: Fx| {
            Fx((i128::from(x0.0) + ((i128::from(x1.0) - i128::from(x0.0)) * num) / den) as i32)
        };
        Vec3Fx::new(m(u.x, v.x), m(u.y, v.y), m(u.z, v.z))
    };
    for ea in 0..3 {
        let (a0, a1) = (a[ea], a[(ea + 1) % 3]);
        let (dx, dz) = (
            i128::from(a1.x.0) - i128::from(a0.x.0),
            i128::from(a1.z.0) - i128::from(a0.z.0),
        );
        let len2 = dx * dx + dz * dz;
        if len2 == 0 {
            continue;
        }
        let lim = (tol * tol * len2) as u128;
        for eb in 0..3 {
            let (b0, b1) = (b[eb], b[(eb + 1) % 3]);
            let proj = |q: Vec3Fx| {
                let (rx, rz) = (
                    i128::from(q.x.0) - i128::from(a0.x.0),
                    i128::from(q.z.0) - i128::from(a0.z.0),
                );
                (-rx * dz + rz * dx, rx * dx + rz * dz)
            };
            let ((p0, t0), (p1, t1)) = (proj(b0), proj(b1));
            let p0_sq = p0.unsigned_abs().saturating_mul(p0.unsigned_abs());
            let p1_sq = p1.unsigned_abs().saturating_mul(p1.unsigned_abs());
            if p0_sq > lim || p1_sq > lim {
                continue;
            }
            let (s_lo, s_hi) = (t0.min(t1).max(0), t0.max(t1).min(len2));
            if s_hi <= s_lo {
                continue;
            }
            let ds = (s_hi - s_lo) as u128;
            if ds.saturating_mul(ds) <= lim {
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
            let step = i128::from(max_step.0);
            if (i128::from(pa.y.0) - i128::from(qa.y.0)).abs() <= step
                && (i128::from(pb.y.0) - i128::from(qb.y.0)).abs() <= step
            {
                return Some((
                    Vec3Fx::new(pa.x, pa.y.max(qa.y), pa.z),
                    Vec3Fx::new(pb.x, pb.y.max(qb.y), pb.z),
                ));
            }
        }
    }
    None
}
