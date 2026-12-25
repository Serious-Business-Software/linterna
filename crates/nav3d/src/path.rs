use crate::builder::{Nav3dError, NavEdge3d, NavMesh3d};
use fixed::{Fx, Vec3Fx};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavPath3d {
    pub waypoints: Vec<Vec3Fx>,
    pub used_links: Vec<usize>,
}

impl NavMesh3d {
    pub fn find_path(
        &self,
        start: Vec3Fx,
        goal: Vec3Fx,
        max_nodes: usize,
    ) -> Result<NavPath3d, Nav3dError> {
        if max_nodes == 0 {
            return Err(Nav3dError::NodeBudgetExceeded);
        }
        let ext = self.agent().height.max(Fx::ONE);
        let Some((sp, s_pt)) = self.closest_poly(start, ext) else {
            return Err(Nav3dError::PolyNotFound);
        };
        let Some((gp, g_pt)) = self.closest_poly(goal, ext) else {
            return Err(Nav3dError::PolyNotFound);
        };
        if sp == gp {
            let wps = if s_pt == g_pt {
                vec![g_pt]
            } else {
                vec![s_pt, g_pt]
            };
            return Ok(NavPath3d {
                waypoints: wps,
                used_links: Vec::new(),
            });
        }
        let chain = astar_corridor(self, sp, gp, g_pt, max_nodes)?;
        Ok(build_funnel_path(&chain, s_pt, g_pt))
    }
}

fn astar_corridor(
    mesh: &NavMesh3d,
    sp: u32,
    gp: u32,
    goal: Vec3Fx,
    max_nodes: usize,
) -> Result<Vec<NavEdge3d>, Nav3dError> {
    let n = mesh.polys().len();
    let mut g_score = vec![i64::MAX; n];
    let mut parent: Vec<Option<(u32, usize)>> = vec![None; n];
    let mut closed = vec![false; n];
    let mut heap: BinaryHeap<Reverse<(i64, i64, u32)>> = BinaryHeap::new();
    let heur = |u: u32| i64::from(mesh.polys()[u as usize].center.sub_sat(goal).length().0);
    g_score[sp as usize] = 0;
    heap.push(Reverse((heur(sp), 0, sp)));
    let mut expanded = 0usize;
    while let Some(Reverse((_, g, u))) = heap.pop() {
        if u == gp {
            let mut edges = Vec::new();
            let mut cur = gp;
            while let Some((prev, ei)) = parent[cur as usize] {
                edges.push(mesh.polys()[prev as usize].neighbors[ei]);
                cur = prev;
            }
            edges.reverse();
            return Ok(edges);
        }
        if closed[u as usize] || g > g_score[u as usize] {
            continue;
        }
        if expanded >= max_nodes {
            return Err(Nav3dError::NodeBudgetExceeded);
        }
        expanded += 1;
        closed[u as usize] = true;
        for (ei, e) in mesh.polys()[u as usize].neighbors.iter().enumerate() {
            let ng = g.saturating_add(e.cost_q16);
            if ng < g_score[e.to as usize] {
                g_score[e.to as usize] = ng;
                parent[e.to as usize] = Some((u, ei));
                heap.push(Reverse((ng.saturating_add(heur(e.to)), ng, e.to)));
            }
        }
    }
    Err(Nav3dError::PathNotFound)
}

fn build_funnel_path(edges: &[NavEdge3d], start: Vec3Fx, goal: Vec3Fx) -> NavPath3d {
    let mut waypoints = Vec::new();
    let mut used_links = Vec::new();
    let mut seg_start = start;
    let mut seg_edges: Vec<NavEdge3d> = Vec::new();
    for &e in edges {
        if let Some(li) = e.link_idx {
            used_links.push(li);
            funnel_segment(&seg_edges, seg_start, e.portal_a, &mut waypoints);
            push_wp(&mut waypoints, e.portal_a);
            push_wp(&mut waypoints, e.portal_b);
            seg_start = e.portal_b;
            seg_edges.clear();
        } else {
            seg_edges.push(e);
        }
    }
    funnel_segment(&seg_edges, seg_start, goal, &mut waypoints);
    if waypoints.is_empty() {
        waypoints.push(start);
    }
    if *waypoints.last().unwrap() != goal {
        push_wp(&mut waypoints, goal);
    }
    NavPath3d {
        waypoints,
        used_links,
    }
}

fn funnel_segment(edges: &[NavEdge3d], start: Vec3Fx, end: Vec3Fx, out: &mut Vec<Vec3Fx>) {
    let mut portals = Vec::with_capacity(edges.len() + 2);
    portals.push((start, start));
    for e in edges {
        portals.push((e.portal_a, e.portal_b));
    }
    portals.push((end, end));
    let (mut apex_i, mut li, mut ri);
    (li, ri) = (0usize, 0usize);
    let (mut apex, mut left, mut right) = (start, start, start);
    let mut corners = vec![(0usize, start)];
    let mut i = 1usize;
    while i < portals.len() {
        let (nl, nr) = portals[i];
        if tri_xz(apex, right, nr) <= 0 {
            if xz_eq(apex, right) || xz_eq(apex, left) || tri_xz(apex, left, nr) > 0 {
                right = nr;
                ri = i;
            } else {
                push_corner(&mut corners, li, left);
                (apex, apex_i) = (left, li);
                (left, right, li, ri) = (apex, apex, apex_i, apex_i);
                i = apex_i + 1;
                continue;
            }
        }
        if tri_xz(apex, left, nl) >= 0 {
            if xz_eq(apex, left) || xz_eq(apex, right) || tri_xz(apex, nl, right) > 0 {
                left = nl;
                li = i;
            } else {
                push_corner(&mut corners, ri, right);
                (apex, apex_i) = (right, ri);
                (left, right, li, ri) = (apex, apex, apex_i, apex_i);
                i = apex_i + 1;
                continue;
            }
        }
        i += 1;
    }
    push_corner(&mut corners, portals.len() - 1, end);
    for win in corners.windows(2) {
        let ((i0, p0), (i1, p1)) = (win[0], win[1]);
        let mut dense = Vec::with_capacity(i1 - i0 + 1);
        push_wp(&mut dense, p0);
        for &(pa, pb) in &portals[(i0 + 1)..i1] {
            push_wp(&mut dense, intersect_portal_xz(p0, p1, pa, pb));
        }
        push_wp(&mut dense, p1);
        simplify_y_inflections(&dense, out);
    }
}

fn push_corner(corners: &mut Vec<(usize, Vec3Fx)>, idx: usize, pt: Vec3Fx) {
    if corners
        .last()
        .is_none_or(|&(pi, pp)| pi != idx && !xz_eq(pp, pt))
    {
        corners.push((idx, pt));
    }
}

fn push_wp(out: &mut Vec<Vec3Fx>, p: Vec3Fx) {
    if out.last() != Some(&p) {
        out.push(p);
    }
}

fn xz_eq(a: Vec3Fx, b: Vec3Fx) -> bool {
    a.x == b.x && a.z == b.z
}

fn tri_xz(a: Vec3Fx, b: Vec3Fx, c: Vec3Fx) -> i128 {
    let (ax, az) = (i128::from(b.x.0 - a.x.0), i128::from(b.z.0 - a.z.0));
    let (bx, bz) = (i128::from(c.x.0 - a.x.0), i128::from(c.z.0 - a.z.0));
    ax * bz - az * bx
}

fn intersect_portal_xz(p0: Vec3Fx, p1: Vec3Fx, pa: Vec3Fx, pb: Vec3Fx) -> Vec3Fx {
    let (dx, dz) = (i128::from(p1.x.0 - p0.x.0), i128::from(p1.z.0 - p0.z.0));
    let (ex, ez) = (i128::from(pb.x.0 - pa.x.0), i128::from(pb.z.0 - pa.z.0));
    let den = dx * ez - dz * ex;
    let num = if den == 0 {
        1
    } else {
        i128::from(p0.x.0 - pa.x.0) * dz - i128::from(p0.z.0 - pa.z.0) * dx
    };
    let (n, d) = if den == 0 {
        (1, 2)
    } else if den < 0 {
        ((-num).clamp(0, -den), -den)
    } else {
        (num.clamp(0, den), den)
    };
    let mix = |u: Fx, v: Fx| Fx((i128::from(u.0) + (i128::from(v.0 - u.0) * n) / d) as i32);
    Vec3Fx::new(mix(pa.x, pb.x), mix(pa.y, pb.y), mix(pa.z, pb.z))
}

fn simplify_y_inflections(pts: &[Vec3Fx], out: &mut Vec<Vec3Fx>) {
    if pts.is_empty() {
        return;
    }
    push_wp(out, pts[0]);
    let mut last_kept = pts[0];
    let tol = i128::from(Fx::ratio(1, 16).0);
    for k in 1..(pts.len().saturating_sub(1)) {
        let next = pts[k + 1];
        let full_xz = i128::from(next.sub_sat(last_kept).x.0).pow(2)
            + i128::from(next.sub_sat(last_kept).z.0).pow(2);
        let cur_xz = i128::from(pts[k].sub_sat(last_kept).x.0)
            * i128::from(next.sub_sat(last_kept).x.0)
            + i128::from(pts[k].sub_sat(last_kept).z.0) * i128::from(next.sub_sat(last_kept).z.0);
        let expected_y = if full_xz == 0 {
            i128::from(last_kept.y.0)
        } else {
            i128::from(last_kept.y.0) + (i128::from(next.y.0 - last_kept.y.0) * cur_xz) / full_xz
        };
        if (i128::from(pts[k].y.0) - expected_y).abs() > tol {
            push_wp(out, pts[k]);
            last_kept = pts[k];
        }
    }
    push_wp(out, *pts.last().unwrap());
}
