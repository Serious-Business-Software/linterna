use fixed::{Angle, Fx, Ray3, Vec3Fx, isqrt_u128};
use game::d3::SpatialWorld3d;
use geom3d::TriMesh3;
use geom3d::tri::closest_on_triangle;
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavAgent3d {
    pub radius: Fx,
    pub height: Fx,
    pub max_slope: Angle,
    pub max_step: Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OffMeshLink3d {
    pub start: Vec3Fx,
    pub end: Vec3Fx,
    pub bidirectional: bool,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavEdge3d {
    pub to: u32,
    pub portal_a: Vec3Fx,
    pub portal_b: Vec3Fx,
    pub cost_q16: i64,
    pub link_idx: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavPoly3d {
    pub verts: [Vec3Fx; 3],
    pub center: Vec3Fx,
    pub normal: Vec3Fx,
    pub neighbors: Vec<NavEdge3d>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavMesh3d {
    agent: NavAgent3d,
    polys: Vec<NavPoly3d>,
    links: Vec<OffMeshLink3d>,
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
                && let Some(ray) = Ray3::new(
                    center.add_sat(Vec3Fx::new(Fx::ZERO, eps, Fx::ZERO)),
                    Vec3Fx::Y,
                    agent.height.sub_sat(eps),
                )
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
        Ok(Self {
            agent: *agent,
            polys,
            links: links.to_vec(),
        })
    }

    pub fn closest_poly(&self, p: Vec3Fx, vertical_extents: Fx) -> Option<(u32, Vec3Fx)> {
        let h_lim = vertical_extents.max(self.agent.radius.mul_sat(Fx::from_int(2)));
        let h_sq = i128::from(h_lim.0).pow(2);
        let mut best: Option<(u128, u32, Vec3Fx)> = None;
        for (i, poly) in self.polys.iter().enumerate() {
            let (cp, _) = closest_on_triangle(p, poly.verts, [false; 3]);
            if vertical_extents >= Fx::ZERO {
                if (cp.y.0 - p.y.0).abs() > vertical_extents.0 {
                    continue;
                }
                let (dx, dz) = (i128::from(cp.x.0 - p.x.0), i128::from(cp.z.0 - p.z.0));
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
}

fn avg3(a: Fx, b: Fx, c: Fx) -> Fx {
    Fx(((i64::from(a.0) + i64::from(b.0) + i64::from(c.0)) / 3) as i32)
}

fn walkable_normal(pts: [Vec3Fx; 3], cos_min: u128) -> Option<Vec3Fx> {
    let sub = |u: Vec3Fx, v: Vec3Fx| {
        [
            i128::from(u.x.0 - v.x.0),
            i128::from(u.y.0 - v.y.0),
            i128::from(u.z.0 - v.z.0),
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
