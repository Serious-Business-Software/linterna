use fixed::{Angle, Fx, Ray3, Vec3Fx, isqrt_u128};
use game::StateHasher;
use game::d3::SpatialWorld3d;
use geom3d::TriMesh3;
use geom3d::tri::closest_on_triangle;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavAgent3d {
    #[serde(with = "game::serde_fx")]
    pub radius: Fx,
    #[serde(with = "game::serde_fx")]
    pub height: Fx,
    #[serde(with = "angle_serde")]
    pub max_slope: Angle,
    #[serde(with = "game::serde_fx")]
    pub max_step: Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffMeshLink3d {
    #[serde(with = "game::serde_vec3")]
    pub start: Vec3Fx,
    #[serde(with = "game::serde_vec3")]
    pub end: Vec3Fx,
    pub bidirectional: bool,
    #[serde(with = "game::serde_fx")]
    pub cost_scale: Fx,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Nav3dError {
    #[error("invalid navigation agent dimensions")]
    InvalidAgent,
    #[error("navigation geometry contains no triangles")]
    EmptyGeometry,
    #[error("no walkable surfaces passed clearance checks")]
    NoWalkableSurfaces,
    #[error("position is not near any navigation polygon")]
    PolyNotFound,
    #[error("no navigation path connects start and goal")]
    PathNotFound,
    #[error("navigation search exceeded max_nodes budget")]
    NodeBudgetExceeded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavEdge3d {
    pub to: u32,
    #[serde(with = "game::serde_vec3")]
    pub portal_a: Vec3Fx,
    #[serde(with = "game::serde_vec3")]
    pub portal_b: Vec3Fx,
    pub cost_q16: i64,
    pub link_idx: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavPoly3d {
    #[serde(with = "tri_serde")]
    pub verts: [Vec3Fx; 3],
    #[serde(with = "game::serde_vec3")]
    pub center: Vec3Fx,
    #[serde(with = "game::serde_vec3")]
    pub normal: Vec3Fx,
    pub neighbors: Vec<NavEdge3d>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NavMesh3d {
    agent: NavAgent3d,
    polys: Vec<NavPoly3d>,
    links: Vec<OffMeshLink3d>,
    // Geometry is immutable after construction. Links change only adjacency.
    #[serde(skip)]
    index: std::sync::OnceLock<PolyIndex>,
}

impl PartialEq for NavMesh3d {
    fn eq(&self, other: &Self) -> bool {
        self.agent == other.agent && self.polys == other.polys && self.links == other.links
    }
}
impl Eq for NavMesh3d {}

// Sort lower bounds along the longer horizontal axis. The largest
// triangle span bounds how far back a candidate can start.
#[derive(Clone, Debug)]
struct PolyIndex {
    along_x: bool,
    max_span: i64,
    starts: Vec<(Fx, u32)>,
}

impl PolyIndex {
    fn new(polys: &[NavPoly3d]) -> Self {
        let mut lo = [i32::MAX; 2];
        let mut hi = [i32::MIN; 2];
        for poly in polys {
            for (axis, f) in [poly.center.x, poly.center.z].iter().enumerate() {
                lo[axis] = lo[axis].min(f.0);
                hi[axis] = hi[axis].max(f.0);
            }
        }
        let along_x = hi[0].abs_diff(lo[0]) > hi[1].abs_diff(lo[1]);
        let mut max_span = 0;
        let mut starts = Vec::with_capacity(polys.len());
        for (id, poly) in polys.iter().enumerate() {
            let [a, b, c] = poly.verts.map(|v| if along_x { v.x } else { v.z });
            let min = a.min(b).min(c);
            let max = a.max(b).max(c);
            max_span = max_span.max(i64::from(max.0) - i64::from(min.0));
            starts.push((min, id as u32));
        }
        starts.sort_unstable_by_key(|&(start, _)| start);
        Self {
            along_x,
            max_span,
            starts,
        }
    }
    fn candidates(&self, p: Vec3Fx, limit: Fx) -> &[(Fx, u32)] {
        let center = if self.along_x { p.x } else { p.z };
        let low = i64::from(center.sub_sat(limit).0) - self.max_span;
        let high = center.add_sat(limit);
        let first = self.starts.partition_point(|&(v, _)| i64::from(v.0) < low);
        let end = self.starts.partition_point(|&(v, _)| v <= high);
        &self.starts[first..end]
    }
}

impl NavMesh3d {
    pub fn agent(&self) -> NavAgent3d {
        self.agent
    }
    pub fn polys(&self) -> &[NavPoly3d] {
        &self.polys
    }
    pub fn links(&self) -> &[OffMeshLink3d] {
        &self.links
    }

    pub fn from_trimesh(
        mesh: &TriMesh3,
        agent: &NavAgent3d,
        links: &[OffMeshLink3d],
    ) -> Result<Self, Nav3dError> {
        if agent.radius <= Fx::ZERO || agent.height <= Fx::ZERO || agent.max_step < Fx::ZERO {
            return Err(Nav3dError::InvalidAgent);
        }
        if mesh.triangles().is_empty() {
            return Err(Nav3dError::EmptyGeometry);
        }
        let verts = mesh.vertices();
        let cos_min = agent.max_slope.cos().0.max(0) as u128;
        let eps = Fx::ratio(1, 32);
        let max_y = mesh.bounds().max.y;
        let up = Ray3::new(Vec3Fx::ZERO, Vec3Fx::Y, agent.height.sub_sat(eps));
        let mut polys = Vec::new();
        for &t in mesh.triangles() {
            let pts = t.map(|vi| verts[vi as usize]);
            let Some(normal) = walkable_normal(pts, cos_min) else {
                continue;
            };
            let center = Vec3Fx::new(
                avg3(pts[0].x, pts[1].x, pts[2].x),
                avg3(pts[0].y, pts[1].y, pts[2].y),
                avg3(pts[0].z, pts[1].z, pts[2].z),
            );
            if agent.height > eps
                && let Some(ray) = up.and_then(|ray| headroom_ray(ray, center, eps, max_y))
                && mesh.raycast(ray).is_some()
            {
                continue;
            }
            polys.push(NavPoly3d {
                verts: pts,
                center,
                normal,
                neighbors: Vec::new(),
            });
        }
        if polys.is_empty() {
            return Err(Nav3dError::NoWalkableSurfaces);
        }
        crate::portals::link_poly_portals(&mut polys, agent.max_step);
        Ok(Self {
            agent: *agent,
            polys,
            links: Vec::new(),
            index: Default::default(),
        }
        .with_off_mesh_links(links))
    }

    pub fn from_spatial(spatial: &SpatialWorld3d, agent: &NavAgent3d) -> Result<Self, Nav3dError> {
        crate::spatial::build_from_spatial(spatial, agent)
    }

    pub fn add_off_mesh_link(&mut self, link: OffMeshLink3d) {
        let li = self.links.len();
        self.links.push(link);
        let ext = self.agent.height.max(Fx::ONE);
        let (Some((a, pa)), Some((b, pb))) = (
            self.closest_poly(link.start, ext),
            self.closest_poly(link.end, ext),
        ) else {
            return;
        };
        if a == b {
            return;
        }
        let scale = link.cost_scale.max(Fx::ratio(1, 8));
        let cost = i64::from(pa.sub_sat(pb).length().mul_sat(scale).0).max(1);
        for (u, v, s, e) in [(a, b, link.start, link.end), (b, a, link.end, link.start)]
            .into_iter()
            .take(1 + usize::from(link.bidirectional))
        {
            crate::portals::push_oriented_edge(
                &mut self.polys,
                u as usize,
                v as usize,
                s,
                e,
                cost,
                Some(li),
            );
        }
    }

    pub fn with_off_mesh_links(mut self, links: &[OffMeshLink3d]) -> Self {
        for &l in links {
            self.add_off_mesh_link(l);
        }
        self
    }

    /// Large meshes cache a horizontal index on the first bounded query.
    /// Negative extents request an unbounded scan.
    pub fn closest_poly(&self, p: Vec3Fx, vertical_extents: Fx) -> Option<(u32, Vec3Fx)> {
        let horizontal = vertical_extents.max(self.agent.radius.mul_sat(Fx::from_int(2)));
        self.closest_poly_inside(p, horizontal, vertical_extents)
    }

    /// Projects a point within the given horizontal radius and vertical distance.
    /// Both distances must be nonnegative and are independent of the mesh's agent size.
    pub fn closest_poly_with_extents(
        &self,
        p: Vec3Fx,
        horizontal: Fx,
        vertical: Fx,
    ) -> Option<(u32, Vec3Fx)> {
        if horizontal < Fx::ZERO || vertical < Fx::ZERO {
            return None;
        }
        self.closest_poly_inside(p, horizontal, vertical)
    }

    fn closest_poly_inside(
        &self,
        p: Vec3Fx,
        h_lim: Fx,
        vertical_extents: Fx,
    ) -> Option<(u32, Vec3Fx)> {
        if vertical_extents < Fx::ZERO || self.polys.len() < 256 {
            return Self::closest_in(p, vertical_extents, h_lim, self.polys.iter().enumerate());
        }
        let index = self.index.get_or_init(|| PolyIndex::new(&self.polys));
        let candidates = index
            .candidates(p, h_lim)
            .iter()
            .map(|&(_, id)| (id as usize, &self.polys[id as usize]));
        Self::closest_in(p, vertical_extents, h_lim, candidates)
    }

    fn closest_in<'a>(
        p: Vec3Fx,
        vertical_extents: Fx,
        h_lim: Fx,
        candidates: impl Iterator<Item = (usize, &'a NavPoly3d)>,
    ) -> Option<(u32, Vec3Fx)> {
        let h_sq = i128::from(h_lim.0).pow(2);
        let mut best: Option<(u128, u32, Vec3Fx)> = None;
        for (i, poly) in candidates {
            // A projection stays inside the triangle bounds. The horizontal
            // square encloses the accepted disk. Negative extents are unbounded.
            if vertical_extents >= Fx::ZERO {
                let [a, b, c] = poly.verts;
                let outside = |v: Fx, span: Fx, x: Fx, y: Fx, z: Fx| {
                    x.min(y).min(z) > v.add_sat(span) || x.max(y).max(z) < v.sub_sat(span)
                };
                if outside(p.x, h_lim, a.x, b.x, c.x)
                    || outside(p.z, h_lim, a.z, b.z, c.z)
                    || outside(p.y, vertical_extents, a.y, b.y, c.y)
                {
                    continue;
                }
            }
            let (cp, _) = closest_on_triangle(p, poly.verts, [false; 3]);
            if vertical_extents >= Fx::ZERO {
                if (i128::from(cp.y.0) - i128::from(p.y.0)).abs() > i128::from(vertical_extents.0) {
                    continue;
                }
                let (dx, dz) = (
                    i128::from(cp.x.0) - i128::from(p.x.0),
                    i128::from(cp.z.0) - i128::from(p.z.0),
                );
                if dx * dx + dz * dz > h_sq {
                    continue;
                }
            }
            let (d2, pid) = (p.sub_sat(cp).length_sq_raw(), i as u32);
            if best.is_none_or(|(bd, bp, _)| (d2, pid) < (bd, bp)) {
                best = Some((d2, pid, cp));
            }
        }
        best.map(|(_, pid, cp)| (pid, cp))
    }

    pub fn describe_spatial(&self, out: &mut SpatialWorld3d) {
        for p in &self.polys {
            out.push_nav_tri(p.verts, true);
        }
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        [self.agent.radius, self.agent.height, self.agent.max_step]
            .into_iter()
            .for_each(|v| h.write_fx(v));
        h.write_u32(self.agent.max_slope.bits());
        h.write_u32(self.polys.len() as u32);
        for p in &self.polys {
            for v in p.verts {
                [v.x, v.y, v.z].into_iter().for_each(|c| h.write_fx(c));
            }
            h.write_u32(p.neighbors.len() as u32);
            p.neighbors.iter().for_each(|e| {
                h.write_u32(e.to);
                h.write_u32(e.cost_q16 as u32);
            });
        }
    }
}

mod angle_serde {
    use super::*;
    pub fn serialize<S: Serializer>(a: &Angle, s: S) -> Result<S::Ok, S::Error> {
        a.bits().serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Angle, D::Error> {
        u32::deserialize(d).map(Angle::from_bits)
    }
}

mod tri_serde {
    use super::*;
    pub fn serialize<S: Serializer>(v: &[Vec3Fx; 3], s: S) -> Result<S::Ok, S::Error> {
        v.map(|p| [p.x.0, p.y.0, p.z.0]).serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[Vec3Fx; 3], D::Error> {
        let raw = <[[i32; 3]; 3]>::deserialize(d)?;
        Ok(raw.map(|r| Vec3Fx::new(Fx(r[0]), Fx(r[1]), Fx(r[2]))))
    }
}

fn avg3(a: Fx, b: Fx, c: Fx) -> Fx {
    Fx(((i64::from(a.0) + i64::from(b.0) + i64::from(c.0)) / 3) as i32)
}

fn walkable_normal(pts: [Vec3Fx; 3], cos_min: u128) -> Option<Vec3Fx> {
    let sub = |u: Vec3Fx, v: Vec3Fx| {
        [
            i128::from(u.x.0) - i128::from(v.x.0),
            i128::from(u.y.0) - i128::from(v.y.0),
            i128::from(u.z.0) - i128::from(v.z.0),
        ]
    };
    let (e1, e2) = (sub(pts[1], pts[0]), sub(pts[2], pts[0]));
    let (mut cx, mut cy, mut cz) = (
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    );
    if cy <= 0 {
        return None;
    }
    let pk = cx
        .unsigned_abs()
        .max(cy.unsigned_abs())
        .max(cz.unsigned_abs());
    let top = 127u32.saturating_sub(pk.leading_zeros());
    if top > 46 {
        let s = top - 46;
        (cx, cy, cz) = (cx >> s, cy >> s, cz >> s);
    }
    let mag2 = cx.unsigned_abs().pow(2) + cy.unsigned_abs().pow(2) + cz.unsigned_abs().pow(2);
    if (cy.unsigned_abs().pow(2)) << 32 < (cos_min * cos_min).saturating_mul(mag2) {
        return None;
    }
    let len = isqrt_u128(mag2).max(1) as i128;
    let to_fx = |v: i128| Fx(((v << 16) / len) as i32);
    Some(Vec3Fx::new(to_fx(cx), to_fx(cy), to_fx(cz)))
}

// A vertical ray above the root bounds cannot hit a ceiling. Keep equality
// because a face at the ray origin can still obstruct the agent.
fn headroom_ray(up: Ray3, center: Vec3Fx, eps: Fx, max_y: Fx) -> Option<Ray3> {
    let origin = Vec3Fx {
        y: center.y.add_sat(eps),
        ..center
    };
    (origin.y <= max_y).then_some(Ray3 { origin, ..up })
}

#[test]
fn headroom_keeps_exact_boundary_and_saturated_origins() {
    let eps = Fx::ratio(1, 32);
    let up = Ray3::new(Vec3Fx::ZERO, Vec3Fx::Y, Fx::ONE).unwrap();
    let at = |y| Vec3Fx::new(Fx::ONE, y, Fx::ONE);
    assert_eq!(
        headroom_ray(up, at(Fx::ZERO), eps, eps).unwrap().origin,
        at(eps)
    );
    assert!(headroom_ray(up, at(Fx(1)), eps, eps).is_none());
    let top = Fx(i32::MAX);
    assert_eq!(headroom_ray(up, at(top), eps, top).unwrap().origin, at(top));
}
