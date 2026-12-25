use crate::builder::{Nav3dError, NavAgent3d, NavMesh3d};
use fixed::{Aabb3, Fx, Vec3Fx};
use game::d3::{ColliderRole3d, SpatialWorld3d};
use geom3d::TriMesh3;
use std::collections::BTreeSet;

pub(crate) fn build_from_spatial(
    spatial: &SpatialWorld3d,
    agent: &NavAgent3d,
) -> Result<NavMesh3d, Nav3dError> {
    if agent.radius <= Fx::ZERO || agent.height <= Fx::ZERO || agent.max_step < Fx::ZERO {
        return Err(Nav3dError::InvalidAgent);
    }
    let (mut verts, mut tris) = (Vec::new(), Vec::new());
    for nt in spatial.nav_tris.iter().filter(|t| t.walkable) {
        let b = verts.len() as u32;
        verts.extend(nt.verts);
        tris.push([b, b + 1, b + 2]);
    }
    let boxes: Vec<(ColliderRole3d, Aabb3)> = spatial
        .bodies
        .iter()
        .filter(|b| b.role != ColliderRole3d::Trigger)
        .map(|b| (b.role, b.shape.bounds()))
        .filter(|(_, a)| a.max.x > a.min.x && a.max.y > a.min.y && a.max.z > a.min.z)
        .collect();
    if spatial.nav_tris.is_empty() {
        let (r_in, eps) = (
            agent.radius.sub_sat(Fx::ratio(1, 32)).max(Fx::ZERO),
            Fx::ratio(1, 32),
        );
        for (bi, &(role, bb)) in boxes.iter().enumerate() {
            if role != ColliderRole3d::Static {
                continue;
            }
            let (top_y, hi, lo, step_top) = (
                bb.max.y,
                bb.max.y.add_sat(agent.height),
                bb.max.y.add_sat(eps),
                bb.max.y.add_sat(agent.max_step),
            );
            let blockers: Vec<[i32; 4]> = boxes
                .iter()
                .enumerate()
                .filter(|&(oi, &(_, ob))| {
                    oi != bi
                        && ob.min.y < hi
                        && ob.max.y > lo
                        && (ob.max.y > step_top || ob.min.y > step_top)
                })
                .map(|(_, &(_, ob))| {
                    [
                        ob.min.x.sub_sat(r_in).0,
                        ob.max.x.add_sat(r_in).0,
                        ob.min.z.sub_sat(r_in).0,
                        ob.max.z.add_sat(r_in).0,
                    ]
                })
                .collect();
            let (mut xs, mut zs) = (
                BTreeSet::from([bb.min.x.0, bb.max.x.0]),
                BTreeSet::from([bb.min.z.0, bb.max.z.0]),
            );
            for b in &blockers {
                [b[0], b[1]]
                    .into_iter()
                    .filter(|&x| x > bb.min.x.0 && x < bb.max.x.0)
                    .for_each(|x| {
                        xs.insert(x);
                    });
                [b[2], b[3]]
                    .into_iter()
                    .filter(|&z| z > bb.min.z.0 && z < bb.max.z.0)
                    .for_each(|z| {
                        zs.insert(z);
                    });
            }
            let (xv, zv): (Vec<i32>, Vec<i32>) =
                (xs.into_iter().collect(), zs.into_iter().collect());
            for wx in xv.windows(2) {
                for wz in zv.windows(2) {
                    if blockers
                        .iter()
                        .any(|b| wx[0] >= b[0] && wx[1] <= b[1] && wz[0] >= b[2] && wz[1] <= b[3])
                    {
                        continue;
                    }
                    let base = verts.len() as u32;
                    verts.extend([
                        Vec3Fx::new(Fx(wx[0]), top_y, Fx(wz[0])),
                        Vec3Fx::new(Fx(wx[0]), top_y, Fx(wz[1])),
                        Vec3Fx::new(Fx(wx[1]), top_y, Fx(wz[1])),
                        Vec3Fx::new(Fx(wx[1]), top_y, Fx(wz[0])),
                    ]);
                    tris.extend([[base, base + 1, base + 2], [base, base + 2, base + 3]]);
                }
            }
        }
    }
    if tris.is_empty() {
        return Err(Nav3dError::EmptyGeometry);
    }
    let mesh = TriMesh3::build(verts, tris).map_err(|_| Nav3dError::EmptyGeometry)?;
    NavMesh3d::from_trimesh(&mesh, agent, &[])
}
