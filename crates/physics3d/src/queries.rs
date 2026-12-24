use crate::backend::Physics3dBackend;
use crate::types::*;
use crate::world::FixedPhysics3d;
use fixed::{Aabb3, Affine3, Fx, QuatFx, Ray3, RayHit3, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::{CastHit3, Convex3, HeightField3, cast_against_trimesh3, cast_convex3};

impl Physics3dBackend for FixedPhysics3d {
    fn new_world(cfg: Physics3dConfig) -> Self {
        Self::new(cfg)
    }

    fn config(&self) -> &Physics3dConfig {
        &self.cfg
    }

    fn step(&mut self) -> Vec<Physics3dEvent> {
        self.step_world()
    }

    fn add_body(&mut self, def: Body3dDef) -> Body3dId {
        self.add_body(def)
    }

    fn remove_body(&mut self, id: Body3dId) -> bool {
        self.remove_body(id)
    }

    fn add_collider(&mut self, def: Collider3dDef) -> Option<Collider3dId> {
        let body = def.body;
        let cid = self.add_collider(def)?;
        if let Some(b) = self.bodies.get_mut(&body) {
            b.sleeping = false;
            self.sleep_ticks.insert(body, 0);
        }
        Some(cid)
    }

    fn body_state(&self, id: Body3dId) -> Option<Body3dState> {
        self.body_state(id)
    }

    fn set_body_velocity(&mut self, id: Body3dId, vel: Velocity3) -> bool {
        self.sleep_ticks.insert(id, 0);
        self.set_body_velocity(id, vel)
    }

    fn set_kinematic_target(&mut self, id: Body3dId, target: Pose3) -> bool {
        self.set_kinematic_target(id, target)
    }

    fn body_frame_displacement(&self, id: Body3dId) -> Vec3Fx {
        self.body_frame_displacement(id)
    }

    fn raycast(
        &self,
        origin: WorldPos3,
        dir: Vec3Fx,
        max_dist: Fx,
        filter: CollisionFilter,
    ) -> Option<WorldRayHit3> {
        let orig_rel = self.cfg.origin.delta_to(origin);
        let ray = Ray3::new(orig_rel, dir, max_dist)?;
        let dir_u = dir.normalize_or_zero();
        let mut best: Option<WorldRayHit3> = None;
        for (&cid, c) in &self.colliders {
            if c.def.is_sensor || !filter.allows(c.def.filter) {
                continue;
            }
            if ray
                .intersect_aabb(c.world_aabb)
                .is_none_or(|h| best.is_some_and(|b| h.toi > b.distance))
            {
                continue;
            }
            let (pos, rot) = self.collider_pose(&self.bodies[&c.def.body].pose, &c.def);
            let inv = rot.conjugate();
            let (lo, ld) = (inv.rotate(orig_rel.sub_sat(pos)), inv.rotate(dir_u));
            let Some(lr) = Ray3::new(lo, ld, max_dist) else {
                continue;
            };
            let hit = match &c.def.shape {
                ColliderShape3d::Convex(Convex3::Box3 { half_extents }) => {
                    lr.intersect_aabb(Aabb3::from_center_half_extents(Vec3Fx::ZERO, *half_extents))
                }
                ColliderShape3d::Convex(cv) => {
                    let d = ld.scale_sat(max_dist);
                    let pt_c = Convex3::Sphere { radius: Fx::ZERO };
                    cast_convex3(
                        &pt_c,
                        lo,
                        QuatFx::IDENTITY,
                        d,
                        cv,
                        Vec3Fx::ZERO,
                        QuatFx::IDENTITY,
                    )
                    .map(|h| RayHit3 {
                        toi: h.fraction.mul_sat(max_dist),
                        point: lo.add_sat(d.scale_sat(h.fraction)),
                        normal: h.normal,
                    })
                }
                ColliderShape3d::TriMesh(m) => m.raycast(lr).map(|(_, h)| h),
                ColliderShape3d::HeightField(hf) => hf.raycast(lr),
            };
            if let Some(h) = hit
                && best.is_none_or(|b| h.toi < b.distance)
            {
                best = Some(WorldRayHit3 {
                    collider: cid,
                    body: c.def.body,
                    distance: h.toi,
                    point: self.cfg.origin.offset(pos.add_sat(rot.rotate(h.point))),
                    normal: rot.rotate(h.normal),
                });
            }
        }
        best
    }

    fn shape_cast(
        &self,
        shape: &Convex3,
        pose: Pose3,
        delta: Vec3Fx,
        filter: CollisionFilter,
    ) -> Option<WorldCastHit3> {
        let start_rel = self.cfg.origin.delta_to(pose.position);
        let box_at = |p: Vec3Fx| {
            shape
                .local_aabb()
                .transformed_bounds(Affine3::from_trs(p, pose.rotation, Vec3Fx::ONE))
        };
        let swept = box_at(start_rel).union(box_at(start_rel.add_sat(delta)));
        let mut best: Option<WorldCastHit3> = None;
        for (&cid, c) in &self.colliders {
            if c.def.is_sensor || !filter.allows(c.def.filter) || !swept.overlaps(c.world_aabb) {
                continue;
            }
            let (pos, rot) = self.collider_pose(&self.bodies[&c.def.body].pose, &c.def);
            let inv = rot.conjugate();
            let (lp, lr, ld) = (
                inv.rotate(start_rel.sub_sat(pos)),
                inv.mul(pose.rotation),
                inv.rotate(delta),
            );
            let hit = match &c.def.shape {
                ColliderShape3d::Convex(t) => {
                    cast_convex3(shape, lp, lr, ld, t, Vec3Fx::ZERO, QuatFx::IDENTITY)
                }
                ColliderShape3d::TriMesh(m) => cast_against_trimesh3(shape, lp, lr, ld, m),
                ColliderShape3d::HeightField(hf) => cast_hf(shape, lp, lr, ld, hf),
            };
            if let Some(h) = hit
                && best.is_none_or(|b| h.fraction < b.fraction)
            {
                best = Some(WorldCastHit3 {
                    collider: cid,
                    body: c.def.body,
                    fraction: h.fraction,
                    point: self.cfg.origin.offset(pos.add_sat(rot.rotate(h.point))),
                    normal: rot.rotate(h.normal),
                });
            }
        }
        best
    }

    fn hash_into(&self, hasher: &mut StateHasher) {
        self.hash_world(hasher);
    }
}

fn cast_hf(
    shape: &Convex3,
    lp: Vec3Fx,
    lr: QuatFx,
    ld: Vec3Fx,
    hf: &HeightField3,
) -> Option<CastHit3> {
    let q = shape
        .local_aabb()
        .transformed_bounds(Affine3::from_trs(lp, lr, Vec3Fx::ONE));
    let swept = q.union(shape.local_aabb().transformed_bounds(Affine3::from_trs(
        lp.add_sat(ld),
        lr,
        Vec3Fx::ONE,
    )));
    if !swept.overlaps(hf.bounds()) {
        return None;
    }
    let (cs, mx, mz) = (i128::from(hf.cell_size().0), hf.cols() - 2, hf.rows() - 2);
    let cx0 = ((i128::from(swept.min.x.0).max(0) / cs) as usize).min(mx);
    let cx1 = ((i128::from(swept.max.x.0).max(0) / cs) as usize).min(mx);
    let cz0 = (((-i128::from(swept.max.z.0)).max(0) / cs) as usize).min(mz);
    let cz1 = (((-i128::from(swept.min.z.0)).max(0) / cs) as usize).min(mz);
    let pt = |ix: usize, iz: usize| {
        Vec3Fx::new(
            hf.cell_size().mul_sat(Fx::from_int(ix as i32)),
            hf.heights()[iz * hf.cols() + ix],
            hf.cell_size().mul_sat(Fx::from_int(-(iz as i32))),
        )
    };
    let mut best: Option<CastHit3> = None;
    for cz in cz0..=cz1 {
        for cx in cx0..=cx1 {
            let (p00, p10, p01, p11) = (
                pt(cx, cz),
                pt(cx + 1, cz),
                pt(cx, cz + 1),
                pt(cx + 1, cz + 1),
            );
            for tris in [[p00, p10, p11], [p00, p11, p01]] {
                let hull = Convex3::Hull {
                    points: tris.to_vec(),
                };
                if let Some(hit) =
                    cast_convex3(shape, lp, lr, ld, &hull, Vec3Fx::ZERO, QuatFx::IDENTITY)
                    && best.is_none_or(|b| hit.fraction < b.fraction)
                {
                    best = Some(hit);
                }
            }
        }
    }
    best
}
