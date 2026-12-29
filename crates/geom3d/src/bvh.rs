use crate::gjk::{cross, norm_q30, raw, sub, vec3_q30};
use crate::shapes::{Contact3, Convex3};
use crate::tri::{Geom3dError, convex_vs_triangle, ray_triangle};
use fixed::{Aabb3, Affine3, QuatFx, Ray3, RayHit3, Vec3Fx};

#[derive(Clone, Debug, PartialEq, Eq)]
struct BvhNode {
    bounds: Aabb3,
    left: u32,
    right: u32,
    count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriMesh3 {
    vertices: Vec<Vec3Fx>,
    triangles: Vec<[u32; 3]>,
    tri_aabbs: Vec<Aabb3>,
    normals: Vec<Vec3Fx>,
    shared: Vec<[bool; 3]>,
    order: Vec<u32>,
    nodes: Vec<BvhNode>,
}

impl TriMesh3 {
    pub fn build(vertices: Vec<Vec3Fx>, triangles: Vec<[u32; 3]>) -> Result<Self, Geom3dError> {
        if triangles.is_empty() {
            return Err(Geom3dError::EmptyMesh);
        }
        let (mut tri_aabbs, mut normals) = (
            Vec::with_capacity(triangles.len()),
            Vec::with_capacity(triangles.len()),
        );
        let mut edges = Vec::with_capacity(3 * triangles.len());
        for (ti, &t) in triangles.iter().enumerate() {
            if t.iter().any(|&i| i as usize >= vertices.len()) {
                return Err(Geom3dError::IndexOutOfBounds);
            }
            let pts = t.map(|i| vertices[i as usize]);
            let cr = cross(sub(raw(pts[1]), raw(pts[0])), sub(raw(pts[2]), raw(pts[0])));
            let n_q30 = norm_q30(cr).ok_or(Geom3dError::DegenerateTriangle)?;
            normals.push(vec3_q30(n_q30));
            tri_aabbs.push(Aabb3::from_points(&pts).unwrap_or_default());
            for (side, (u, v)) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]
                .into_iter()
                .enumerate()
            {
                edges.push(((u.min(v), u.max(v)), ti, side));
            }
        }
        // Group all incident faces together, including non-manifold edges.
        // Keep a separate orientation check for each face in the group.
        edges.sort_unstable_by_key(|e| e.0);
        let mut shared = vec![[false; 3]; triangles.len()];
        for group in edges.chunk_by(|a, b| a.0 == b.0) {
            for &(_, ti, side) in group {
                shared[ti][side] = group
                    .iter()
                    .any(|&(_, other, _)| other != ti && normals[ti].dot_wide(normals[other]) > 0);
            }
        }
        drop(edges);
        let mut order: Vec<u32> = (0..triangles.len() as u32).collect();
        let mut nodes = Vec::new();
        Self::build_node(&tri_aabbs, &mut order, 0, triangles.len(), &mut nodes);
        Ok(Self {
            vertices,
            triangles,
            tri_aabbs,
            normals,
            shared,
            order,
            nodes,
        })
    }

    pub fn bounds(&self) -> Aabb3 {
        self.nodes[0].bounds
    }

    pub fn vertices(&self) -> &[Vec3Fx] {
        &self.vertices
    }

    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    pub(crate) fn tri(&self, ti: u32) -> ([Vec3Fx; 3], Vec3Fx, [bool; 3]) {
        (
            self.triangles[ti as usize].map(|v| self.vertices[v as usize]),
            self.normals[ti as usize],
            self.shared[ti as usize],
        )
    }

    pub(crate) fn query_aabb(&self, q: Aabb3, out: &mut Vec<u32>) {
        let mut stack = vec![0u32];
        while let Some(ni) = stack.pop() {
            let n = &self.nodes[ni as usize];
            if !q.overlaps(n.bounds) {
                continue;
            }
            if n.count > 0 {
                for &ti in &self.order[n.left as usize..(n.left + n.count) as usize] {
                    if q.overlaps(self.tri_aabbs[ti as usize]) {
                        out.push(ti);
                    }
                }
            } else {
                stack.extend([n.right, n.left]);
            }
        }
    }

    fn build_node(
        aabbs: &[Aabb3],
        order: &mut [u32],
        start: usize,
        end: usize,
        nodes: &mut Vec<BvhNode>,
    ) -> u32 {
        let mut bounds = aabbs[order[start] as usize];
        for &ti in &order[start + 1..end] {
            bounds = bounds.union(aabbs[ti as usize]);
        }
        let idx = nodes.len() as u32;
        if end - start <= 4 {
            nodes.push(BvhNode {
                bounds,
                left: start as u32,
                right: 0,
                count: (end - start) as u32,
            });
            return idx;
        }
        let sz = bounds.max.sub_sat(bounds.min);
        let ax = usize::from(sz.y > sz.x).max(usize::from(sz.z > sz.x && sz.z > sz.y) * 2);
        let mid = (start + end) / 2;
        order[start..end].select_nth_unstable_by_key(mid - start, |&ti| {
            let c = aabbs[ti as usize].center();
            ([c.x.0, c.y.0, c.z.0][ax], ti)
        });
        nodes.push(BvhNode {
            bounds,
            left: 0,
            right: 0,
            count: 0,
        });
        let l = Self::build_node(aabbs, order, start, mid, nodes);
        let r = Self::build_node(aabbs, order, mid, end, nodes);
        (nodes[idx as usize].left, nodes[idx as usize].right) = (l, r);
        idx
    }

    pub fn raycast(&self, ray: Ray3) -> Option<(u32, RayHit3)> {
        let entry = |id: u32| {
            ray.intersect_aabb(self.nodes[id as usize].bounds)
                .map(|h| (id, h.toi))
        };
        // Median splits halve a u32 triangle range. At most one sibling
        // per level waits while we descend into the nearer child.
        let mut stack = [entry(0)?; u32::BITS as usize + 1];
        let mut len = 1;
        let mut best: Option<(u32, RayHit3, usize)> = None;
        while len > 0 {
            len -= 1;
            let (ni, start) = stack[len];
            // Boxes round to nearest while triangle hits truncate. Keep one
            // raw unit of slack so an earlier equal-time leaf can still win.
            if best.is_some_and(|(_, h, _)| start.0 > h.toi.0.saturating_add(1)) {
                continue;
            }
            let n = &self.nodes[ni as usize];
            if n.count > 0 {
                for at in n.left as usize..(n.left + n.count) as usize {
                    let ti = self.order[at];
                    let pts = self.triangles[ti as usize].map(|v| self.vertices[v as usize]);
                    // Leaf ranges follow the original left-first traversal.
                    if let Some(h) = ray_triangle(ray, pts, self.normals[ti as usize])
                        && best.is_none_or(|(_, b, i)| (h.toi, at) < (b.toi, i))
                    {
                        best = Some((ti, h, at));
                    }
                }
            } else {
                match (entry(n.left), entry(n.right)) {
                    (Some(l), Some(r)) => {
                        let (near, far) = if l.1 <= r.1 { (l, r) } else { (r, l) };
                        stack[len] = far;
                        stack[len + 1] = near;
                        len += 2;
                    }
                    (Some(h), None) | (None, Some(h)) => {
                        stack[len] = h;
                        len += 1;
                    }
                    _ => {}
                }
            }
        }
        best.map(|(id, h, _)| (id, h))
    }

    pub fn contacts_convex(
        &self,
        shape: &Convex3,
        pos: Vec3Fx,
        rot: QuatFx,
        out: &mut Vec<Contact3>,
    ) {
        let q = shape
            .local_aabb()
            .transformed_bounds(Affine3::from_trs(pos, rot, Vec3Fx::ONE));
        let mut stack = vec![0u32];
        while let Some(ni) = stack.pop() {
            let n = &self.nodes[ni as usize];
            if !q.overlaps(n.bounds) {
                continue;
            }
            if n.count > 0 {
                for &ti in &self.order[n.left as usize..(n.left + n.count) as usize] {
                    if !q.overlaps(self.tri_aabbs[ti as usize]) {
                        continue;
                    }
                    let pts = self.triangles[ti as usize].map(|v| self.vertices[v as usize]);
                    if let Some(c) = convex_vs_triangle(
                        shape,
                        pos,
                        rot,
                        pts,
                        self.normals[ti as usize],
                        self.shared[ti as usize],
                    ) {
                        out.push(c);
                    }
                }
            } else {
                stack.extend([n.right, n.left]);
            }
        }
    }
}
