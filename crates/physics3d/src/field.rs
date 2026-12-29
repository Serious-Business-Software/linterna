//! Ground that can be dug, as part of a physics world. The world is its only owner.

use crate::field_contacts::field_contacts;
use crate::field_sets::{is_ground, sides};
use crate::types::*;
use crate::world::FixedPhysics3d;
use field3d::{Edited3, Field3, FieldEdit3, FieldError3};
use fixed::{Aabb3, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use std::cmp::Reverse;

/// What an edit of the ground in a physics world did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldEdited3d {
    pub ground: Edited3,
    /// The bodies whose box touches the changed ground, and those that slept in the ground near it, in the order of
    /// their ids. After a fill they may be buried: they are pushed out, unless the game does something else with them.
    pub bodies: Vec<Body3dId>,
}

impl FixedPhysics3d {
    /// The zero point of the world, from which ground is measured, as seen from the origin of this physics world.
    pub(crate) fn zero_point(&self) -> Option<Vec3Fx> {
        let far = self.cfg.origin.delta_raw(WorldPos3::ORIGIN);
        (far.iter().all(|v| v.abs() <= 1 << 30))
            .then(|| self.cfg.origin.delta_to(WorldPos3::ORIGIN))
    }

    /// Whether the body of a collider can have it. Ground stands still and alone.
    pub(crate) fn may_hold(&self, def: &Collider3dDef) -> bool {
        let ground =
            |cid: &Collider3dId| matches!(self.colliders[cid].def.shape, ColliderShape3d::Field(_));
        self.bodies.get(&def.body).is_some_and(|body| {
            if !matches!(def.shape, ColliderShape3d::Field(_)) {
                return !body.colliders.iter().any(ground);
            }
            let here = (def.local_pos, def.local_rot) == (Vec3Fx::ZERO, QuatFx::IDENTITY);
            let still = body.kind == BodyKind3d::Static && body.pose == Pose3::default();
            here && still
                && !def.is_sensor
                && body.colliders.is_empty()
                && self.zero_point().is_some()
        })
    }

    /// Adds ground that can be dug, with a static body of its own. `None` if the origin of this physics world is more
    /// than 16,384 metres from the zero point of the world.
    pub fn add_field(&mut self, field: Field3, friction: Fx) -> Option<Body3dId> {
        self.zero_point()?;
        let body = self.add_body(Body3dDef {
            kind: BodyKind3d::Static,
            pose: Pose3::default(),
            velocity: Velocity3::default(),
        });
        self.add_collider(Collider3dDef {
            body,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Field(field),
            filter: CollisionFilter::ALL,
            friction,
            restitution: Fx::ZERO,
            is_sensor: false,
        })?;
        Some(body)
    }

    /// The ground of a body that [`FixedPhysics3d::add_field`] made.
    pub fn field(&self, body: Body3dId) -> Option<&Field3> {
        let first = self.bodies.get(&body)?.colliders.first()?;
        match &self.colliders.get(first)?.def.shape {
            ColliderShape3d::Field(field) => Some(field),
            _ => None,
        }
    }

    /// Digs, fills or paints the ground of a body, and wakes the bodies beside the change. Nothing changes if the edit
    /// is refused.
    pub fn edit_field(
        &mut self,
        body: Body3dId,
        edit: &FieldEdit3,
    ) -> Result<FieldEdited3d, FieldError3> {
        let zero = self.zero_point().ok_or(FieldError3::Missing)?;
        let first = self.bodies.get(&body).and_then(|b| b.colliders.first());
        let collider = first.and_then(|cid| self.colliders.get_mut(cid));
        let Some(ColliderShape3d::Field(field)) = collider.map(|c| &mut c.def.shape) else {
            return Err(FieldError3::Missing);
        };
        let ground = field.edit(edit)?;
        // It shares what it holds with the first.
        let field = field.clone();
        let mut bodies = Vec::new();
        if let Some(mut area) = ground.bounds {
            let grow = Vec3Fx::splat(self.cfg.contact_slop.max(Fx::ratio(1, 64)));
            area.min = area.min.sub_sat(grow).add_sat(zero);
            area.max = area.max.add_sat(grow).add_sat(zero);
            let near = self.colliders.values();
            // What sleeps in the ground may have a new way out, and that is looked for as far as 32 cells away.
            let far = Vec3Fx::splat(field.def().cell.size().mul_sat(Fx::from_int(32)));
            let wide = Aabb3 {
                min: area.min.sub_sat(far),
                max: area.max.add_sat(far),
            };
            let near = near.filter(|c| {
                c.def.body != body
                    && (c.world_aabb.overlaps(area)
                        || self.bodies[&c.def.body].sleeping
                            && c.world_aabb.overlaps(wide)
                            && field.way_out(c.world_aabb.center().sub_sat(zero)).is_some())
            });
            bodies.extend(near.map(|c| c.def.body));
            bodies.sort_unstable();
            bodies.dedup();
        }
        for id in &bodies {
            if let Some(b) = self.bodies.get_mut(id)
                && b.sleeping
            {
                b.sleeping = false;
                self.sleep_ticks.insert(*id, 0);
            }
        }
        Ok(FieldEdited3d { ground, bodies })
    }

    /// How many bytes of ground this world keeps that `other`, such as a snapshot of it, does not share with it. See
    /// [`Field3::bytes_beside`]. Ground that only one of them has does not count.
    pub fn bytes_beside(&self, other: &FixedPhysics3d) -> u64 {
        let both = |id: &Body3dId| Some(self.field(*id)?.bytes_beside(other.field(*id)?));
        self.bodies.keys().filter_map(both).sum()
    }

    /// See [`crate::Physics3dBackend::field_push_out`]. Of two sides that push against each other, the one that pushes
    /// up counts.
    pub(crate) fn field_push_out(
        &self,
        shape: &Convex3,
        pose: Pose3,
        filter: CollisionFilter,
        most: Fx,
    ) -> Option<Vec3Fx> {
        let zero = self.zero_point()?;
        let pos = self.cfg.origin.delta_to(pose.position).sub_sat(zero);
        let mut found: Vec<(Vec3Fx, Fx)> = Vec::new();
        for c in self.colliders.values() {
            if let ColliderShape3d::Field(field) = &c.def.shape
                && filter.allows(c.def.filter)
            {
                let ball = matches!(shape, Convex3::Sphere { .. });
                for side in sides(field_contacts(field, shape, pos, pose.rotation), ball) {
                    let depth = side.iter().map(|c| c.depth).max();
                    found.push((side[0].normal, depth.unwrap_or(Fx::ZERO)));
                }
            }
        }
        found.sort_by_key(|(normal, _)| Reverse(normal.y));
        let mut kept: Vec<(Vec3Fx, Fx)> = Vec::new();
        for (normal, depth) in found {
            if (kept.iter()).all(|(other, _)| other.dot(normal) > Fx::ratio(-1, 2)) {
                kept.push((normal, depth));
            }
        }
        let mut out = Vec3Fx::ZERO;
        // Each side in turn, a few times: what one of them adds can be too little for another.
        for (normal, depth) in kept.iter().cycle().take(4 * kept.len()) {
            let left = depth.sub_sat(out.dot(*normal)).max(Fx::ZERO);
            out = out.add_sat(normal.scale_sat(left));
        }
        let far = out.length();
        if far <= Fx::ZERO {
            return None;
        }
        if far > most {
            out = out.scale_sat(most.div_sat(far));
        }
        if let Some(hit) = self.cast_at(shape, pose, out, filter, |c| !is_ground(c)) {
            // It stops a hundredth of the way before what it meets.
            out = out.scale_sat(hit.fraction.sub_sat(Fx::ratio(1, 100)).max(Fx::ZERO));
        }
        Some(out)
    }
}
