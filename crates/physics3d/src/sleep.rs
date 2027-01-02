use crate::field_sets::is_ground;
use crate::types::*;
use crate::world::FixedPhysics3d;
use fixed::{QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use std::collections::{BTreeMap, BTreeSet};

impl FixedPhysics3d {
    pub fn step_world(&mut self) -> Vec<Physics3dEvent> {
        // Waking changes sleep state only. No poses or bounds change before
        // narrow phase, so both stages can consume the same sorted pairs.
        let pairs = self.broadphase_pairs();
        if self.bodies.values().any(|b| b.sleeping) {
            self.wake_touching_islands(&pairs);
        }
        let mut events = self.step_with_pairs(&pairs);
        let mut curr_sensors = BTreeSet::new();
        for m in self.manifolds.values().filter(|m| m.is_sensor) {
            if self.colliders[&m.a].def.is_sensor {
                curr_sensors.insert((m.a, m.b));
            }
            if self.colliders[&m.b].def.is_sensor {
                curr_sensors.insert((m.b, m.a));
            }
        }
        for &(sensor, other) in curr_sensors.difference(&self.active_sensors) {
            events.push(Physics3dEvent::SensorEntered { sensor, other });
        }
        for &(sensor, other) in self.active_sensors.difference(&curr_sensors) {
            events.push(Physics3dEvent::SensorExited { sensor, other });
        }
        self.active_sensors = curr_sensors;
        self.update_sleeping();
        events
    }

    pub fn hash_world(&self, h: &mut StateHasher) {
        let wu64 = |h: &mut StateHasher, v: u64| {
            h.write_u32(v as u32);
            h.write_u32((v >> 32) as u32);
        };
        let wv3 = |h: &mut StateHasher, v: Vec3Fx| {
            h.write_fx(v.x);
            h.write_fx(v.y);
            h.write_fx(v.z);
        };
        let wp3 = |h: &mut StateHasher, p: WorldPos3| {
            for c in p.chunk {
                h.write_i32(c);
            }
            for l in p.local {
                h.write_fx(l);
            }
        };
        let wq = |h: &mut StateHasher, q: QuatFx| {
            for c in q.components_q30() {
                h.write_i32(c);
            }
        };
        wu64(h, self.next_body);
        wu64(h, self.next_collider);
        wu64(h, self.next_joint);
        for (&id, b) in &self.bodies {
            wu64(h, id.0);
            match b.kind {
                BodyKind3d::Dynamic {
                    mass,
                    ccd,
                    can_sleep,
                } => {
                    h.write_u32(0);
                    h.write_fx(mass);
                    h.write_u32(u32::from(ccd) | (u32::from(can_sleep) << 1));
                }
                BodyKind3d::Kinematic => h.write_u32(1),
                BodyKind3d::Static => h.write_u32(2),
            }
            wp3(h, b.pose.position);
            wq(h, b.pose.rotation);
            wp3(h, b.prev_pose.position);
            wq(h, b.prev_pose.rotation);
            wv3(h, b.velocity.linear);
            wv3(h, b.velocity.angular);
            h.write_u32(u32::from(b.sleeping));
            h.write_u32(self.sleep_ticks.get(&id).copied().unwrap_or(0));
        }
        for (&cid, c) in &self.colliders {
            wu64(h, cid.0);
            wv3(h, c.world_aabb.min);
            wv3(h, c.world_aabb.max);
            if let ColliderShape3d::Field(field) = &c.def.shape {
                let ground = field.hash();
                h.write_u32(ground.a);
                h.write_u32(ground.b);
            }
        }
        let firsts = self.manifolds.iter().map(|(&(a, b), m)| (a, b, m));
        let more = self.more_sets.iter().map(|(&(a, b, _), m)| (a, b, m));
        for (a, b, m) in firsts.chain(more) {
            wu64(h, a.0);
            wu64(h, b.0);
            wv3(h, m.normal);
            for p in &m.points {
                wv3(h, p.point);
                h.write_fx(p.depth);
                h.write_fx(p.normal_impulse);
                h.write_fx(p.tangent_impulse[0]);
                h.write_fx(p.tangent_impulse[1]);
            }
        }
        for &(s, o) in &self.active_sensors {
            wu64(h, s.0);
            wu64(h, o.0);
        }
        for (&jid, j) in &self.joints {
            wu64(h, jid.0);
            wu64(h, j.def.body_a.0);
            wu64(h, j.def.body_b.0);
            wv3(h, j.def.anchor_a);
            wv3(h, j.def.anchor_b);
            wq(h, j.rest_rot);
        }
    }

    fn wake_touching_islands(&mut self, pairs: &[(Collider3dId, Collider3dId)]) {
        let mut adj: BTreeMap<Body3dId, Vec<Body3dId>> = BTreeMap::new();
        let mut queue = Vec::new();
        let active = |id: Body3dId| {
            let r = &self.bodies[&id];
            match r.kind {
                BodyKind3d::Dynamic { .. } => !r.sleeping,
                BodyKind3d::Kinematic => {
                    r.prev_pose != r.pose || r.velocity != Velocity3::default()
                }
                BodyKind3d::Static => false,
            }
        };
        // Where there is ground that can be dug, a body that lies still wakes only what it touches. Two bodies beside
        // each other would otherwise wake each other for ever. Other worlds keep the rule that their replays have.
        let ground = self.colliders.values().any(is_ground);
        let still = |id: Body3dId| {
            let r = &self.bodies[&id];
            let speeds = [r.velocity.linear, r.velocity.angular].map(Vec3Fx::length);
            match r.kind {
                BodyKind3d::Kinematic => !active(id),
                _ => speeds[0] <= self.cfg.sleep_linear && speeds[1] <= self.cfg.sleep_angular,
            }
        };
        for &(a, b) in pairs {
            let (ca, cb) = (&self.colliders[&a], &self.colliders[&b]);
            if ca.def.is_sensor || cb.def.is_sensor {
                continue;
            }
            if ground
                && still(ca.def.body)
                && still(cb.def.body)
                && !self.manifolds.contains_key(&(a, b))
            {
                continue;
            }
            let (ba, bb) = (ca.def.body, cb.def.body);
            adj.entry(ba).or_default().push(bb);
            adj.entry(bb).or_default().push(ba);
            if active(ba) && self.bodies[&bb].sleeping {
                queue.push(bb);
            }
            if active(bb) && self.bodies[&ba].sleeping {
                queue.push(ba);
            }
        }
        for j in self.joints.values() {
            let (ba, bb) = (j.def.body_a, j.def.body_b);
            adj.entry(ba).or_default().push(bb);
            adj.entry(bb).or_default().push(ba);
            if active(ba) && self.bodies[&bb].sleeping {
                queue.push(bb);
            }
            if active(bb) && self.bodies[&ba].sleeping {
                queue.push(ba);
            }
        }
        while let Some(id) = queue.pop() {
            if let Some(b) = self.bodies.get_mut(&id)
                && matches!(b.kind, BodyKind3d::Dynamic { .. })
                && b.sleeping
            {
                b.sleeping = false;
                self.sleep_ticks.insert(id, 0);
                if let Some(nbs) = adj.get(&id) {
                    queue.extend(nbs.iter().copied());
                }
            }
        }
    }

    fn update_sleeping(&mut self) {
        // After the first tick a world with no sleepable dynamics often
        // has exactly one zero counter per body. Check both keys and values
        // so a newly inserted body or a restored counter still gets updated.
        if self.joints.is_empty()
            && self.manifolds.is_empty()
            && self.sleep_ticks.len() == self.bodies.len()
            && self
                .bodies
                .iter()
                .zip(&self.sleep_ticks)
                .all(|((id, b), (key, ticks))| {
                    id == key
                        && *ticks == 0
                        && !matches!(
                            b.kind,
                            BodyKind3d::Dynamic {
                                can_sleep: true,
                                ..
                            }
                        )
                })
        {
            return;
        }
        let (sl, sa, st) = (
            self.cfg.sleep_linear,
            self.cfg.sleep_angular,
            self.cfg.sleep_ticks,
        );
        let mut adj: BTreeMap<Body3dId, Vec<Body3dId>> = BTreeMap::new();
        for m in self.manifolds.values().filter(|m| !m.is_sensor) {
            adj.entry(m.body_a).or_default().push(m.body_b);
            adj.entry(m.body_b).or_default().push(m.body_a);
        }
        for j in self.joints.values() {
            adj.entry(j.def.body_a).or_default().push(j.def.body_b);
            adj.entry(j.def.body_b).or_default().push(j.def.body_a);
        }
        // Without contacts or joints every dynamic body is its own island.
        // Decide sleep in place while its counter is already available.
        let isolated = adj.is_empty();
        for (&id, b) in &mut self.bodies {
            let BodyKind3d::Dynamic {
                can_sleep: true, ..
            } = b.kind
            else {
                self.sleep_ticks.insert(id, 0);
                continue;
            };
            if !b.sleeping {
                let still = b.velocity.linear.length() <= sl && b.velocity.angular.length() <= sa;
                let ticks = self.sleep_ticks.entry(id).or_default();
                *ticks = if still { ticks.saturating_add(1) } else { 0 };
                if isolated && *ticks >= st {
                    b.sleeping = true;
                }
            }
            if isolated && b.sleeping {
                b.velocity = Velocity3::default();
            }
        }
        if isolated {
            return;
        }
        let mut seen = BTreeSet::new();
        let dyn_ids: Vec<Body3dId> = self
            .bodies
            .iter()
            .filter_map(|(&id, b)| matches!(b.kind, BodyKind3d::Dynamic { .. }).then_some(id))
            .collect();
        for root in dyn_ids {
            if !seen.insert(root) {
                continue;
            }
            let (mut stack, mut island) = (vec![root], vec![root]);
            while let Some(cur) = stack.pop() {
                for &nb in adj.get(&cur).into_iter().flatten() {
                    if matches!(self.bodies[&nb].kind, BodyKind3d::Dynamic { .. })
                        && seen.insert(nb)
                    {
                        island.push(nb);
                        stack.push(nb);
                    }
                }
            }
            let all_ready = island.iter().all(|id| {
                matches!(
                    self.bodies[id].kind,
                    BodyKind3d::Dynamic {
                        can_sleep: true,
                        ..
                    }
                ) && (self.bodies[id].sleeping
                    || self.sleep_ticks.get(id).copied().unwrap_or(0) >= st)
            });
            if all_ready {
                for id in island {
                    if let Some(b) = self.bodies.get_mut(&id) {
                        b.sleeping = true;
                        b.velocity = Velocity3::default();
                    }
                }
            }
        }
    }
}
