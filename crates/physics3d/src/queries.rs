use crate::backend::Physics3dBackend;
use crate::field::FieldEdited3d;
use crate::field_cast::cast_field;
use crate::types::*;
use crate::world::{ColliderRecord, FixedPhysics3d};
use field3d::{Field3, FieldEdit3, FieldError3};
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

    fn add_joint(&mut self, def: Joint3dDef) -> Option<Joint3dId> {
        self.add_joint(def)
    }

    fn remove_joint(&mut self, id: Joint3dId) -> bool {
        self.remove_joint(id)
    }

    fn body_state(&self, id: Body3dId) -> Option<Body3dState> {
        self.body_state(id)
    }

    fn set_body_velocity(&mut self, id: Body3dId, vel: Velocity3) -> bool {
        if self.set_body_velocity(id, vel) {
            self.sleep_ticks.insert(id, 0);
            true
        } else {
            false
        }
    }

    fn set_kinematic_target(&mut self, id: Body3dId, target: Pose3) -> bool {
        self.set_kinematic_target(id, target)
    }

    fn body_frame_displacement(&self, id: Body3dId) -> Vec3Fx {
        self.body_frame_displacement(id)
    }

    fn body_frame_poses(&self, id: Body3dId) -> Option<(Pose3, Pose3)> {
        self.body_frame_poses(id)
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
        let mut direction = None;
        let mut best: Option<WorldRayHit3> = None;
        for (&cid, c) in self.candidates(1, |bounds| ray.aabb_entry(bounds).is_some()) {
            if c.def.is_sensor || !filter.allows(c.def.filter) {
                continue;
            }
            if ray
                .aabb_entry(c.world_aabb)
                .is_none_or(|distance| best.is_some_and(|b| distance > b.distance))
            {
                continue;
            }
            let (pos, rot) = self.collider_pose(&self.bodies[&c.def.body].pose, &c.def);
            let inv = rot.conjugate();
            let dir_u = *direction.get_or_insert_with(|| dir.normalize_or_zero());
            let (lo, ld) = (inv.rotate(orig_rel.sub_sat(pos)), inv.rotate(dir_u));
            let Some(lr) = Ray3::new(lo, ld, max_dist) else {
                continue;
            };
            let hit = local_hit(&c.def.shape, lr, ld);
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

    /// Cast a small bundle of parallel rays in origin order. Equivalent to
    /// individual raycasts, including nearest-hit tie breaking.
    fn raycast_parallel<const N: usize>(
        &self,
        origins: [WorldPos3; N],
        dir: Vec3Fx,
        max_dist: Fx,
        filter: CollisionFilter,
    ) -> [Option<WorldRayHit3>; N] {
        let mut best: [Option<WorldRayHit3>; N] = [None; N];
        let Some(template) = Ray3::new(Vec3Fx::ZERO, dir, max_dist) else {
            return best;
        };
        let rays = origins.map(|origin| Ray3 {
            origin: self.cfg.origin.delta_to(origin),
            ..template
        });
        let mut direction = None;
        for (&cid, c) in self.candidates(N, |bounds| {
            rays.iter().any(|r| r.aabb_entry(bounds).is_some())
        }) {
            if c.def.is_sensor || !filter.allows(c.def.filter) {
                continue;
            }
            let mut local = None;
            for (ray, nearest) in rays.iter().zip(&mut best) {
                if ray
                    .aabb_entry(c.world_aabb)
                    .is_none_or(|d| nearest.is_some_and(|b| d > b.distance))
                {
                    continue;
                }
                // Preserve the scalar path's two distinct normalizations.
                let (pos, rot, ld, Some(mut lr)) = *local.get_or_insert_with(|| {
                    let (pos, rot) = self.collider_pose(&self.bodies[&c.def.body].pose, &c.def);
                    let ld = rot
                        .conjugate()
                        .rotate(*direction.get_or_insert_with(|| dir.normalize_or_zero()));
                    (pos, rot, ld, Ray3::new(Vec3Fx::ZERO, ld, max_dist))
                }) else {
                    break;
                };
                lr.origin = rot.conjugate().rotate(ray.origin.sub_sat(pos));
                if let Some(h) = local_hit(&c.def.shape, lr, ld)
                    && nearest.is_none_or(|b| h.toi < b.distance)
                {
                    *nearest = Some(WorldRayHit3 {
                        collider: cid,
                        body: c.def.body,
                        distance: h.toi,
                        point: self.cfg.origin.offset(pos.add_sat(rot.rotate(h.point))),
                        normal: rot.rotate(h.normal),
                    });
                }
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
        self.cast_at(shape, pose, delta, filter, |_| true)
    }

    fn add_field(&mut self, field: Field3, friction: Fx) -> Option<Body3dId> {
        self.add_field(field, friction)
    }

    fn field(&self, body: Body3dId) -> Option<&Field3> {
        self.field(body)
    }

    fn edit_field(
        &mut self,
        body: Body3dId,
        edit: &FieldEdit3,
    ) -> Result<FieldEdited3d, FieldError3> {
        self.edit_field(body, edit)
    }

    fn field_push_out(
        &self,
        shape: &Convex3,
        pose: Pose3,
        filter: CollisionFilter,
        most: Fx,
    ) -> Option<Vec3Fx> {
        self.field_push_out(shape, pose, filter, most)
    }

    fn hash_into(&self, hasher: &mut StateHasher) {
        self.hash_world(hasher);
    }
}

impl FixedPhysics3d {
    /// Sweeps a shape against the colliders that `at` accepts.
    pub(crate) fn cast_at(
        &self,
        shape: &Convex3,
        pose: Pose3,
        delta: Vec3Fx,
        filter: CollisionFilter,
        at: impl Fn(&ColliderRecord) -> bool,
    ) -> Option<WorldCastHit3> {
        let start_rel = self.cfg.origin.delta_to(pose.position);
        let box_at = |p: Vec3Fx| {
            shape
                .local_aabb()
                .transformed_bounds(Affine3::from_trs(p, pose.rotation, Vec3Fx::ONE))
        };
        let swept = box_at(start_rel).union(box_at(start_rel.add_sat(delta)));
        let mut best: Option<WorldCastHit3> = None;
        for (&cid, c) in self.candidates(1, |bounds| swept.overlaps(bounds)) {
            if c.def.is_sensor
                || !filter.allows(c.def.filter)
                || !swept.overlaps(c.world_aabb)
                || !at(c)
            {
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
                ColliderShape3d::Field(f) => cast_field(f, shape, lp, lr, ld),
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
}

pub(crate) fn cast_hf(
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
    let mut best: Option<CastHit3> = None;
    hf.visit_cast_triangles(swept, |pts, shared| {
        let hull = Convex3::Hull {
            points: pts.to_vec(),
        };
        if let Some(mut hit) =
            cast_convex3(shape, lp, lr, ld, &hull, Vec3Fx::ZERO, QuatFx::IDENTITY)
        {
            let normal = tri_normal(pts, hf.is_positive_z());
            let (closest, on_shared) = geom3d::closest_on_triangle(hit.point, pts, shared);
            if (on_shared || hit.point == closest) && hit.normal.dot_wide(normal) > 0 {
                hit.normal = normal;
            }
            if best.is_none_or(|b| hit.fraction < b.fraction) {
                best = Some(hit);
            }
        }
    });
    best
}

fn tri_normal(pts: [Vec3Fx; 3], wide: bool) -> Vec3Fx {
    let delta = |a: Fx, b: Fx| {
        if wide {
            i128::from(a.0) - i128::from(b.0)
        } else {
            i128::from(a.sub_sat(b).0)
        }
    };
    let edge = |p: Vec3Fx| {
        (
            delta(p.x, pts[0].x),
            delta(p.y, pts[0].y),
            delta(p.z, pts[0].z),
        )
    };
    let ((ax, ay, az), (bx, by, bz)) = (edge(pts[1]), edge(pts[2]));
    let cr = [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx];
    let peak = cr.iter().map(|c| c.unsigned_abs()).max().unwrap_or(0);
    let k = (128 - peak.leading_zeros()).saturating_sub(30);
    Vec3Fx::new(
        Fx((cr[0] >> k) as i32),
        Fx((cr[1] >> k) as i32),
        Fx((cr[2] >> k) as i32),
    )
    .normalize_or_zero()
}
fn local_hit(shape: &ColliderShape3d, lr: Ray3, ld: Vec3Fx) -> Option<RayHit3> {
    let lo = lr.origin;
    let max_dist = lr.max_dist;
    match shape {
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
        ColliderShape3d::Field(f) => f.raycast(lr),
    }
}
