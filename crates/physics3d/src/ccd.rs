use crate::field_cast::sweep_field;
use crate::field_sets::is_ground;
use crate::queries::cast_hf;
use crate::solver::{BodyProps, inv_i_mul, pv};
use crate::types::*;
use crate::world::{BodyRecord, ColliderRecord, FixedPhysics3d};
use fixed::{Aabb3, Fx, QuatFx, Vec3Fx};
use geom3d::{CastHit3, cast_against_trimesh3, cast_convex3};
use std::collections::{BTreeMap, BTreeSet};

struct CcdHit {
    frac: Fx,
    ca: Collider3dId,
    cb: Collider3dId,
    body_a: Body3dId,
    body_b: Body3dId,
    normal: Vec3Fx,
    point: Vec3Fx,
}

impl FixedPhysics3d {
    pub(crate) fn has_awake_ccd(&self) -> bool {
        self.bodies
            .values()
            .any(|b| matches!(b.kind, BodyKind3d::Dynamic { ccd: true, .. }) && !b.sleeping)
    }

    pub(crate) fn integrate_ccd(
        &mut self,
        props: &BTreeMap<Body3dId, BodyProps>,
        dt: Fx,
        events: &mut Vec<Physics3dEvent>,
    ) {
        let mut rem_dt = dt;
        let mut skip_zero: BTreeSet<(Collider3dId, Collider3dId)> = BTreeSet::new();
        // Hits on ground that can be dug have a number of their own: each one ends the motion of a body into one side.
        let mut left = [4, 32];
        while rem_dt > Fx::ZERO && left.iter().all(|n| *n > 0) {
            let Some(hit) = self.earliest_ccd_hit(rem_dt, &skip_zero) else {
                self.advance_awake(props, rem_dt);
                break;
            };
            let ground = [hit.ca, hit.cb].map(|id| is_ground(&self.colliders[&id]));
            left[usize::from(ground[0] || ground[1])] -= 1;
            let adv_dt = rem_dt.mul_sat(hit.frac.sub_sat(Fx(16)).max(Fx::ZERO));
            if adv_dt > Fx::ZERO {
                self.advance_awake(props, adv_dt);
                self.refresh_aabbs();
                skip_zero.clear();
            } else if ground == [false; 2] {
                skip_zero.insert((hit.ca, hit.cb));
            }
            for bid in [hit.body_a, hit.body_b] {
                if let Some(b) = self.bodies.get_mut(&bid)
                    && matches!(b.kind, BodyKind3d::Dynamic { .. })
                    && b.sleeping
                {
                    b.sleeping = false;
                    self.sleep_ticks.insert(bid, 0);
                }
            }
            let pt = if ground == [false; 2] {
                hit.point
                    .add_sat(body_dp(&self.bodies[&hit.body_b], adv_dt))
            } else {
                // The body stops a little before the hit, and the point stays under the same part of it.
                let body = &self.bodies[if ground[0] { &hit.body_b } else { &hit.body_a }];
                let to_hit = body_dp(body, rem_dt).scale_sat(hit.frac);
                hit.point.sub_sat(to_hit.sub_sat(body_dp(body, adv_dt)))
            };
            if let Some(jn) = self.resolve_ccd_impulse(props, &hit, pt) {
                events.push(Physics3dEvent::Contact {
                    a: hit.ca,
                    b: hit.cb,
                    normal: hit.normal,
                    impulse: jn,
                });
            }
            if adv_dt == Fx::ZERO && ground != [false; 2] {
                // It touches this side, and a turning body can still move into it. That part of its motion ends here.
                let (body, out) = if ground[0] {
                    (hit.body_b, hit.normal.neg())
                } else {
                    (hit.body_a, hit.normal)
                };
                if let Some(b) = self.bodies.get_mut(&body) {
                    let into = b.velocity.linear.dot(out).min(Fx::ZERO);
                    b.velocity.linear = b.velocity.linear.sub_sat(out.scale_sat(into));
                }
            }
            rem_dt = rem_dt.sub_sat(adv_dt);
            if left.contains(&0) && self.colliders.values().any(is_ground) {
                self.advance_the_free(props, rem_dt);
                break;
            }
        }
    }

    /// After too many hits in one tick, only the fast bodies that would hit something wait for the next one.
    fn advance_the_free(&mut self, props: &BTreeMap<Body3dId, BodyProps>, dt: Fx) {
        let mut wait = BTreeMap::new();
        for hit in self.ccd_hits(dt, &BTreeSet::new()) {
            for id in [hit.body_a, hit.body_b] {
                let body = &self.bodies[&id];
                if is_ccd(body) {
                    wait.insert(id, body.pose);
                }
            }
        }
        self.advance_awake(props, dt);
        for (id, pose) in wait {
            if let Some(body) = self.bodies.get_mut(&id) {
                body.pose = pose;
            }
        }
    }

    fn earliest_ccd_hit(
        &self,
        dt: Fx,
        skip_zero: &BTreeSet<(Collider3dId, Collider3dId)>,
    ) -> Option<CcdHit> {
        self.ccd_hits(dt, skip_zero)
            .into_iter()
            .min_by_key(|h| h.frac)
    }

    /// Visit candidate CCD pairs in collider order for a drift of dt seconds
    /// at current velocities. Swept bounds may overlap without an impact.
    pub fn visit_ccd_pairs(&self, dt: Fx, mut visit: impl FnMut(Collider3dId, Collider3dId)) {
        let active = |c: &ColliderRecord| !c.def.is_sensor && is_ccd(&self.bodies[&c.def.body]);
        let delta = |c: &ColliderRecord| body_dp(&self.bodies[&c.def.body], dt);
        // A sweep costs less than repeatedly computing both swept boxes
        // once more than a couple of CCD bodies are awake.
        if self.visit_sparse_pairs::<2>(active, |a, ca, b, cb| {
            if ca.def.body != cb.def.body
                && !ca.def.is_sensor
                && !cb.def.is_sensor
                && ca.def.filter.allows(cb.def.filter)
            {
                let (u, v) = (delta(ca), delta(cb));
                if u != v && swept_box(ca.world_aabb, u).overlaps(swept_box(cb.world_aabb, v)) {
                    visit(a, b);
                }
            }
        }) {
            return;
        }
        self.visit_spatial_pairs(
            |c| (swept_box(c.world_aabb, delta(c)), active(c)),
            |ca, cb| !ca.def.is_sensor && !cb.def.is_sensor && delta(ca) != delta(cb),
            visit,
        );
    }

    /// The first hit of each pair in this time.
    fn ccd_hits(&self, dt: Fx, skip_zero: &BTreeSet<(Collider3dId, Collider3dId)>) -> Vec<CcdHit> {
        let mut hits = Vec::new();
        self.visit_ccd_pairs(dt, |ca_id, cb_id| {
            let (ca, cb) = (&self.colliders[&ca_id], &self.colliders[&cb_id]);
            let ba = &self.bodies[&ca.def.body];
            let bb = &self.bodies[&cb.def.body];
            let (dp_a, dp_b) = (body_dp(ba, dt), body_dp(bb, dt));
            let (pa, ra) = self.collider_pose(&ba.pose, &ca.def);
            let (pb, rb) = self.collider_pose(&bb.pose, &cb.def);
            let Some((frac, normal, point)) = sweep_pair(ca, (pa, ra), dp_a, cb, (pb, rb), dp_b)
            else {
                return;
            };
            if frac == Fx::ZERO
                && (skip_zero.contains(&(ca_id, cb_id))
                    || dp_a.sub_sat(dp_b).dot(normal) >= Fx::ZERO)
            {
                return;
            }
            hits.push(CcdHit {
                frac,
                ca: ca_id,
                cb: cb_id,
                body_a: ca.def.body,
                body_b: cb.def.body,
                normal,
                point,
            });
        });
        hits
    }

    fn resolve_ccd_impulse(
        &mut self,
        props: &BTreeMap<Body3dId, BodyProps>,
        hit: &CcdHit,
        pt: Vec3Fx,
    ) -> Option<Fx> {
        let (ba, bb) = (&self.bodies[&hit.body_a], &self.bodies[&hit.body_b]);
        let (pa_p, pb_p) = (&props[&hit.body_a], &props[&hit.body_b]);
        let ra = pt.sub_sat(self.cfg.origin.delta_to(ba.pose.position));
        let rb = pt.sub_sat(self.cfg.origin.delta_to(bb.pose.position));
        let vn = pv(ba, ra).sub_sat(pv(bb, rb)).dot(hit.normal);
        if vn >= Fx::ZERO {
            return None;
        }
        let ka = inv_i_mul(pa_p, ba.pose.rotation, ra.cross(hit.normal)).dot(ra.cross(hit.normal));
        let kb = inv_i_mul(pb_p, bb.pose.rotation, rb.cross(hit.normal)).dot(rb.cross(hit.normal));
        let denom = pa_p.inv_m.add_sat(pb_p.inv_m).add_sat(ka).add_sat(kb);
        if denom <= Fx::ZERO {
            return None;
        }
        let e = if vn < Fx::from_int(-1) {
            self.colliders[&hit.ca]
                .def
                .restitution
                .max(self.colliders[&hit.cb].def.restitution)
        } else {
            Fx::ZERO
        };
        let jn = Fx::ONE.add_sat(e).mul_sat(vn.neg()).div_sat(denom);
        let j = hit.normal.scale_sat(jn);
        for (bid, p, r, sign) in [
            (hit.body_a, pa_p, ra, Fx::ONE),
            (hit.body_b, pb_p, rb, Fx::ONE.neg()),
        ] {
            if p.inv_m > Fx::ZERO
                && let Some(b) = self.bodies.get_mut(&bid)
            {
                let js = j.scale_sat(sign);
                let dw = inv_i_mul(p, b.pose.rotation, r.cross(js));
                b.velocity.linear = b.velocity.linear.add_sat(js.scale_sat(p.inv_m));
                b.velocity.angular = b.velocity.angular.add_sat(dw);
            }
        }
        Some(jn)
    }
}

fn is_ccd(b: &BodyRecord) -> bool {
    matches!(b.kind, BodyKind3d::Dynamic { ccd: true, .. }) && !b.sleeping
}

fn body_dp(b: &BodyRecord, dt: Fx) -> Vec3Fx {
    if matches!(b.kind, BodyKind3d::Dynamic { .. }) && !b.sleeping {
        b.velocity.linear.scale_sat(dt)
    } else {
        Vec3Fx::ZERO
    }
}

fn swept_box(b: Aabb3, dp: Vec3Fx) -> Aabb3 {
    b.union(Aabb3 {
        min: b.min.add_sat(dp),
        max: b.max.add_sat(dp),
    })
}

fn sweep_pair(
    ca: &ColliderRecord,
    (pa, ra): (Vec3Fx, QuatFx),
    dp_a: Vec3Fx,
    cb: &ColliderRecord,
    (pb, rb): (Vec3Fx, QuatFx),
    dp_b: Vec3Fx,
) -> Option<(Fx, Vec3Fx, Vec3Fx)> {
    use ColliderShape3d as S;
    let flip = matches!(
        (&ca.def.shape, &cb.def.shape),
        (
            S::TriMesh(_) | S::HeightField(_) | S::Field(_),
            S::Convex(_)
        )
    );
    let ((sa, pos_a, rot_a, da), (sb, pos_b, rot_b, db)) = if flip {
        ((&cb.def.shape, pb, rb, dp_b), (&ca.def.shape, pa, ra, dp_a))
    } else {
        ((&ca.def.shape, pa, ra, dp_a), (&cb.def.shape, pb, rb, dp_b))
    };
    let S::Convex(moving) = sa else {
        return None;
    };
    let inv = rot_b.conjugate();
    let (lp, lr, ld) = (
        inv.rotate(pos_a.sub_sat(pos_b)),
        inv.mul(rot_a),
        inv.rotate(da.sub_sat(db)),
    );
    let h: CastHit3 = match sb {
        S::Convex(t) => cast_convex3(moving, lp, lr, ld, t, Vec3Fx::ZERO, QuatFx::IDENTITY)?,
        S::TriMesh(m) => cast_against_trimesh3(moving, lp, lr, ld, m)?,
        S::HeightField(hf) => cast_hf(moving, lp, lr, ld, hf)?,
        S::Field(f) => sweep_field(f, moving, lp, lr, ld)?,
    };
    let wn = rot_b.rotate(h.normal);
    let wp = pos_b.add_sat(rot_b.rotate(h.point));
    if flip && matches!(sb, S::Field(_)) {
        // The ground stands still, so the point on it is where it is.
        Some((h.fraction, wn.neg(), wp))
    } else if flip {
        Some((
            h.fraction,
            wn.neg(),
            wp.add_sat(da.sub_sat(db).scale_sat(h.fraction)),
        ))
    } else {
        Some((h.fraction, wn, wp))
    }
}
