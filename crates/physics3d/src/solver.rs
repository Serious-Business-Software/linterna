use crate::field_sets::is_ground;
use crate::types::*;
use crate::world::{BodyRecord, ColliderRecord, FixedPhysics3d, Manifold3, shape_bounds};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use geom3d::Convex3;
use std::collections::BTreeMap;

pub(crate) struct BodyProps {
    pub(crate) inv_m: Fx,
    pub(crate) inv_i: Vec3Fx,
}

struct Row {
    bodies: [Body3dId; 2],
    m_key: (Collider3dId, Collider3dId),
    set: u8,
    pt_idx: usize,
    r: [Vec3Fx; 2],
    dirs: [Vec3Fx; 3],
    eff: [Fx; 3],
    bias: Fx,
    friction: Fx,
    imp: [Fx; 3],
    /// The most that it pushes in one tick.
    limit: Fx,
}

impl FixedPhysics3d {
    pub fn step_simulation(&mut self) -> Vec<Physics3dEvent> {
        let pairs = self.broadphase_pairs();
        self.step_with_pairs(&pairs)
    }

    pub(crate) fn step_with_pairs(
        &mut self,
        pairs: &[(Collider3dId, Collider3dId)],
    ) -> Vec<Physics3dEvent> {
        let dt = Fx::ONE.div_sat(Fx::from_int(self.cfg.tick_hz.max(1) as i32));
        let damp = Fx::ratio(255, 256);
        // No constraint, joint or swept collision can consume inertia or
        // change another body's velocity. Integrate while each body is hot.
        let free = pairs.is_empty() && self.joints.is_empty() && !self.has_awake_ccd();
        let mut props: BTreeMap<Body3dId, BodyProps> = BTreeMap::new();
        for (&id, b) in &mut self.bodies {
            b.prev_pose = b.pose;
            let inv_m = match b.kind {
                BodyKind3d::Dynamic { mass, .. } if mass > Fx::ZERO => Fx::ONE.div_sat(mass),
                _ => Fx::ZERO,
            };
            if !free {
                let inv_i = body_inv_inertia(b, &self.colliders, inv_m);
                props.insert(id, BodyProps { inv_m, inv_i });
            }
            if inv_m > Fx::ZERO && !b.sleeping {
                let lin = b.velocity.linear.add_sat(self.cfg.gravity.scale_sat(dt));
                b.velocity.linear = lin.scale_sat(damp);
                b.velocity.angular = b.velocity.angular.scale_sat(damp);
                if free {
                    advance_body(b, dt);
                }
            }
        }
        if free {
            // Retire previous contacts exactly as an empty narrow phase does.
            self.manifolds.clear();
            self.more_sets.clear();
            self.refresh_aabbs();
            return Vec::new();
        }
        let manifolds = self.manifolds_for_pairs(pairs);
        let mut rows = build_rows(self, &manifolds, &props, dt);
        for row in &rows {
            let j = (0..3).fold(Vec3Fx::ZERO, |s, k| {
                s.add_sat(row.dirs[k].scale_sat(row.imp[k]))
            });
            imp(&mut self.bodies, &props, row, j);
        }
        for _ in 0..self.cfg.solver_iterations {
            for row in &mut rows {
                let vr = rel_vel(&self.bodies, row);
                let old_n = row.imp[0];
                let dn = row.eff[0].mul_sat(row.bias.sub_sat(vr.dot(row.dirs[0])));
                row.imp[0] = old_n.add_sat(dn).max(Fx::ZERO).min(row.limit);
                imp(
                    &mut self.bodies,
                    &props,
                    row,
                    row.dirs[0].scale_sat(row.imp[0].sub_sat(old_n)),
                );
                let vr2 = rel_vel(&self.bodies, row);
                let max_f = row.friction.mul_sat(row.imp[0]);
                for k in 1..3 {
                    let old_t = row.imp[k];
                    let dt_k = row.eff[k].mul_sat(vr2.dot(row.dirs[k]).neg());
                    row.imp[k] = old_t.add_sat(dt_k).clamp(max_f.neg(), max_f);
                    imp(
                        &mut self.bodies,
                        &props,
                        row,
                        row.dirs[k].scale_sat(row.imp[k].sub_sat(old_t)),
                    );
                }
            }
            self.solve_joints_vel(&props, dt);
        }
        let mut events = Vec::new();
        for row in &rows {
            let (a, b) = row.m_key;
            let set = match row.set {
                0 => self.manifolds.get_mut(&(a, b)),
                set => self.more_sets.get_mut(&(a, b, set)),
            };
            if let Some(m) = set
                && let Some(pt) = m.points.get_mut(row.pt_idx)
            {
                (pt.normal_impulse, pt.tangent_impulse) = (row.imp[0], [row.imp[1], row.imp[2]]);
            }
            // One event for a pair, from the first set that pushes.
            let known = row.set > 0
                && matches!(events.last(), Some(Physics3dEvent::Contact { a: x, b: y, .. }) if (*x, *y) == (a, b));
            if row.pt_idx == 0 && row.imp[0] > Fx::ZERO && !known {
                let (normal, impulse) = (row.dirs[0], row.imp[0]);
                events.push(Physics3dEvent::Contact {
                    a,
                    b,
                    normal,
                    impulse,
                });
            }
        }
        if self.has_awake_ccd() {
            self.integrate_ccd(&props, dt, &mut events);
        } else {
            self.advance_awake(&props, dt);
        }
        self.project_joints_pos(&props);
        self.refresh_aabbs();
        events
    }

    pub(crate) fn advance_awake(&mut self, props: &BTreeMap<Body3dId, BodyProps>, dt: Fx) {
        for (&id, b) in &mut self.bodies {
            if props[&id].inv_m > Fx::ZERO && !b.sleeping {
                advance_body(b, dt);
            }
        }
    }

    pub(crate) fn refresh_aabbs(&mut self) {
        let origin = self.cfg.origin;
        let mut refresh = |b: &BodyRecord, c: &mut ColliderRecord| {
            let center = origin.delta_to(b.pose.position);
            // With both rotations exactly identity the local offset
            // needs no rotation and the composed rotation is exact.
            let bounds =
                if b.pose.rotation == QuatFx::IDENTITY && c.def.local_rot == QuatFx::IDENTITY {
                    shape_bounds(
                        &c.def.shape,
                        center.add_sat(c.def.local_pos),
                        QuatFx::IDENTITY,
                    )
                } else {
                    let pos = center.add_sat(b.pose.rotation.rotate(c.def.local_pos));
                    shape_bounds(&c.def.shape, pos, b.pose.rotation.mul(c.def.local_rot))
                };
            if bounds != c.world_aabb {
                self.query_index.clear();
                c.world_aabb = bounds;
            }
        };

        // Stream matching entries instead of seeking each ID from the tree
        // root. At the first mismatch switch to keyed lookups for the suffix.
        let mut pending = self
            .bodies
            .values()
            .filter(|b| matches!(b.kind, BodyKind3d::Dynamic { .. }))
            .flat_map(|b| b.colliders.iter().map(move |&id| (id, b)))
            .peekable();
        for (&id, collider) in &mut self.colliders {
            let Some(&(wanted, body)) = pending.peek() else {
                return;
            };
            if wanted != id {
                break;
            }
            refresh(body, collider);
            pending.next();
        }
        for (id, b) in pending {
            if let Some(c) = self.colliders.get_mut(&id) {
                refresh(b, c);
            }
        }
    }
}

fn advance_body(b: &mut BodyRecord, dt: Fx) {
    let dp = b.velocity.linear.scale_sat(dt);
    b.pose.position = b.pose.position.offset(dp).rebase();
    let w_len = b.velocity.angular.length();
    if w_len > Fx::ratio(1, 2000) {
        let bits = ((i128::from(w_len.mul_sat(dt).0) * 683_565_275) >> 16) as i64 as u32;
        let dq = QuatFx::from_axis_angle(b.velocity.angular.normalize_or_zero(), Angle(bits));
        b.pose.rotation = dq.mul(b.pose.rotation);
    }
}

fn body_inv_inertia(
    b: &BodyRecord,
    cols: &BTreeMap<Collider3dId, ColliderRecord>,
    inv_m: Fx,
) -> Vec3Fx {
    let BodyKind3d::Dynamic { mass, .. } = b.kind else {
        return Vec3Fx::ZERO;
    };
    let Some(ColliderShape3d::Convex(c)) = b
        .colliders
        .first()
        .and_then(|cid| cols.get(cid))
        .map(|cr| &cr.def.shape)
    else {
        return Vec3Fx::splat(inv_m);
    };
    if mass <= Fx::ZERO {
        return Vec3Fx::ZERO;
    }
    let safe_inv = |i: Fx| {
        if i > Fx::ratio(1, 1000) {
            Fx::ONE.div_sat(i)
        } else {
            inv_m
        }
    };
    if let Convex3::Sphere { radius } = c {
        return Vec3Fx::splat(safe_inv(
            mass.mul_sat(Fx::ratio(2, 5))
                .mul_sat(radius.mul_sat(*radius)),
        ));
    }
    let d = c.local_aabb().max.sub_sat(c.local_aabb().min);
    let m12 = mass.div_sat(Fx::from_int(12));
    let inv = |u: Fx, v: Fx| safe_inv(m12.mul_sat(u.mul_sat(u).add_sat(v.mul_sat(v))));
    Vec3Fx::new(inv(d.y, d.z), inv(d.x, d.z), inv(d.x, d.y))
}

/// The two directions along a side with this normal, to which the impulses along it belong.
pub(crate) fn tangents(normal: Vec3Fx) -> [Vec3Fx; 2] {
    let ref_ax = if normal.y.abs() < Fx::ratio(9, 10) {
        Vec3Fx::Y
    } else {
        Vec3Fx::X
    };
    let t1 = normal.cross(ref_ax).normalize_or_zero();
    [t1, normal.cross(t1).normalize_or_zero()]
}

fn build_rows(
    w: &FixedPhysics3d,
    manifolds: &[(u8, Manifold3)],
    props: &BTreeMap<Body3dId, BodyProps>,
    dt: Fx,
) -> Vec<Row> {
    let beta = Fx::ratio(1, 5);
    let mut rows = Vec::new();
    let awake = |b: &BodyRecord| matches!(b.kind, BodyKind3d::Dynamic { .. }) && !b.sleeping;
    for (set, m) in manifolds.iter().filter(|(_, m)| {
        !m.is_sensor && (awake(&w.bodies[&m.body_a]) || awake(&w.bodies[&m.body_b]))
    }) {
        let (ba, bb) = (&w.bodies[&m.body_a], &w.bodies[&m.body_b]);
        let (pa_p, pb_p) = (&props[&m.body_a], &props[&m.body_b]);
        let (pa, pb) = (
            w.cfg.origin.delta_to(ba.pose.position),
            w.cfg.origin.delta_to(bb.pose.position),
        );
        let [t1, t2] = tangents(m.normal);
        let dirs = [m.normal, t1, t2];
        // What is buried comes out of the ground at about a metre and a half a second, and is not shot out.
        let ground = [m.a, m.b].iter().any(|id| is_ground(&w.colliders[id]));
        let most = if ground {
            Fx::ratio(1, 8)
        } else {
            Fx(i32::MAX)
        };
        for (pt_idx, pt) in m.points.iter().enumerate() {
            let r = [pt.point.sub_sat(pa), pt.point.sub_sat(pb)];
            let eff = dirs.map(|d| {
                let (rxa, rxb) = (r[0].cross(d), r[1].cross(d));
                let ka = inv_i_mul(pa_p, ba.pose.rotation, rxa).dot(rxa);
                let kb = inv_i_mul(pb_p, bb.pose.rotation, rxb).dot(rxb);
                let denom = pa_p.inv_m.add_sat(pb_p.inv_m).add_sat(ka).add_sat(kb);
                if denom > Fx::ZERO {
                    Fx::ONE.div_sat(denom)
                } else {
                    Fx::ZERO
                }
            });
            let vn0 = pv(ba, r[0]).sub_sat(pv(bb, r[1])).dot(m.normal);
            let pos_bias = beta
                .mul_sat(pt.depth.min(most).sub_sat(w.cfg.contact_slop).max(Fx::ZERO))
                .div_sat(dt)
                .min(Fx::from_int(8));
            let rest_bias = if vn0 < Fx::from_int(-1) {
                m.restitution.neg().mul_sat(vn0)
            } else {
                Fx::ZERO
            };
            // A body that is held down in the ground is pushed from both sides, a little harder in every tick. Without a
            // limit it would be shot away once one side lets go. It is stopped however fast it is, or bounces, and is
            // lifted softly.
            let limit = if ground && pt.depth > most {
                let more = rest_bias.max(Fx::from_int(8));
                eff[0].mul_sat(vn0.neg().max(Fx::ZERO).add_sat(more))
            } else {
                Fx(i32::MAX)
            };
            let t = pt.tangent_impulse;
            rows.push(Row {
                bodies: [m.body_a, m.body_b],
                m_key: (m.a, m.b),
                set: *set,
                pt_idx,
                r,
                dirs,
                eff,
                bias: pos_bias.max(rest_bias),
                friction: m.friction,
                imp: [pt.normal_impulse.min(limit), t[0], t[1]],
                limit,
            });
        }
    }
    rows
}

pub(crate) fn pv(b: &BodyRecord, r: Vec3Fx) -> Vec3Fx {
    b.velocity.linear.add_sat(b.velocity.angular.cross(r))
}

pub(crate) fn inv_i_mul(p: &BodyProps, rot: QuatFx, v: Vec3Fx) -> Vec3Fx {
    if p.inv_m <= Fx::ZERO {
        return Vec3Fx::ZERO;
    }
    let l = rot.conjugate().rotate(v);
    let s = Vec3Fx::new(
        l.x.mul_sat(p.inv_i.x),
        l.y.mul_sat(p.inv_i.y),
        l.z.mul_sat(p.inv_i.z),
    );
    rot.rotate(s)
}

fn rel_vel(bodies: &BTreeMap<Body3dId, BodyRecord>, r: &Row) -> Vec3Fx {
    pv(&bodies[&r.bodies[0]], r.r[0]).sub_sat(pv(&bodies[&r.bodies[1]], r.r[1]))
}

fn imp(
    bodies: &mut BTreeMap<Body3dId, BodyRecord>,
    props: &BTreeMap<Body3dId, BodyProps>,
    r: &Row,
    j: Vec3Fx,
) {
    for (idx, sign) in [(0, Fx::ONE), (1, Fx::ONE.neg())] {
        let p = &props[&r.bodies[idx]];
        if p.inv_m > Fx::ZERO
            && let Some(b) = bodies.get_mut(&r.bodies[idx])
            && !b.sleeping
        {
            let js = j.scale_sat(sign);
            let dw = inv_i_mul(p, b.pose.rotation, r.r[idx].cross(js));
            b.velocity.linear = b.velocity.linear.add_sat(js.scale_sat(p.inv_m));
            b.velocity.angular = b.velocity.angular.add_sat(dw);
        }
    }
}
