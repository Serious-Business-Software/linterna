use crate::solver::{BodyProps, inv_i_mul, pv};
use crate::types::*;
use crate::world::{BodyRecord, FixedPhysics3d, JointRecord};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use std::collections::BTreeMap;

impl FixedPhysics3d {
    pub(crate) fn solve_joints_vel(&mut self, props: &BTreeMap<Body3dId, BodyProps>, dt: Fx) {
        let beta = Fx::ratio(1, 4).div_sat(dt);
        let jids: Vec<Joint3dId> = self.joints.keys().copied().collect();
        for jid in jids {
            let j = self.joints[&jid];
            let Some((qa, qb, ra, rb, dp)) = self.joint_frame(j, props) else {
                continue;
            };
            let mut cx = JCtx {
                bodies: &mut self.bodies,
                props,
                j,
                r: [ra, rb],
            };
            match j.def.kind {
                JointKind3d::Ball => cx.lin3(dp, beta),
                JointKind3d::Fixed => {
                    cx.lin3(dp, beta);
                    cx.ang3(ang_err(qa, qb, j.rest_rot), beta);
                }
                JointKind3d::Hinge { limits, .. } => {
                    cx.lin3(dp, beta);
                    let (ua, ub) = (qa.rotate(j.axis_a), qb.rotate(j.axis_b));
                    let (e, t1) = (ua.cross(ub), qa.rotate(j.perp_a));
                    for d in [t1, ua.cross(t1).normalize_or_zero()] {
                        cx.lin_or_ang(d, beta.mul_sat(e.dot(d)), 0, false, false);
                    }
                    if let Some(lims) = limits {
                        let (cur, lo, hi) = hinge_lims(ua, t1, qb.rotate(j.perp_b), lims);
                        if cur < lo {
                            cx.lin_or_ang(
                                ua,
                                beta.mul_sat(bits_rad(lo - cur)).neg(),
                                -1,
                                false,
                                false,
                            );
                        } else if cur > hi {
                            cx.lin_or_ang(ua, beta.mul_sat(bits_rad(cur - hi)), 1, false, false);
                        }
                    }
                }
                JointKind3d::Slider { limits, .. } => {
                    let (u, t1) = (qa.rotate(j.axis_a), qa.rotate(j.perp_a));
                    for d in [t1, u.cross(t1).normalize_or_zero()] {
                        cx.lin_or_ang(d, beta.mul_sat(dp.dot(d)), 0, true, false);
                    }
                    cx.ang3(ang_err(qa, qb, j.rest_rot), beta);
                    if let Some([lo, hi]) = limits {
                        let s = dp.dot(u);
                        if s < lo {
                            cx.lin_or_ang(u, beta.mul_sat(lo - s).neg(), -1, true, false);
                        } else if s > hi {
                            cx.lin_or_ang(u, beta.mul_sat(s - hi), 1, true, false);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn project_joints_pos(&mut self, props: &BTreeMap<Body3dId, BodyProps>) {
        let jids: Vec<Joint3dId> = self.joints.keys().copied().collect();
        for _ in 0..self.cfg.position_iterations.max(2) {
            for &jid in &jids {
                let j = self.joints[&jid];
                let Some((qa, qb, ra, rb, dp)) = self.joint_frame(j, props) else {
                    continue;
                };
                let mut cx = JCtx {
                    bodies: &mut self.bodies,
                    props,
                    j,
                    r: [ra, rb],
                };
                match j.def.kind {
                    JointKind3d::Ball => cx.proj(dp, true),
                    JointKind3d::Fixed => {
                        cx.proj(dp, true);
                        cx.proj(ang_err(qa, qb, j.rest_rot), false);
                    }
                    JointKind3d::Hinge { limits, .. } => {
                        cx.proj(dp, true);
                        cx.proj(qa.rotate(j.axis_a).cross(qb.rotate(j.axis_b)), false);
                        if let Some(lims) = limits {
                            let (qa2, qb2) = (
                                cx.bodies[&j.def.body_a].pose.rotation,
                                cx.bodies[&j.def.body_b].pose.rotation,
                            );
                            let u2 = qa2.rotate(j.axis_a);
                            let (cur, lo, hi) =
                                hinge_lims(u2, qa2.rotate(j.perp_a), qb2.rotate(j.perp_b), lims);
                            if cur < lo {
                                cx.proj(u2.scale_sat(bits_rad(lo - cur).neg()), false);
                            } else if cur > hi {
                                cx.proj(u2.scale_sat(bits_rad(cur - hi)), false);
                            }
                        }
                    }
                    JointKind3d::Slider { limits, .. } => {
                        let u = qa.rotate(j.axis_a);
                        cx.proj(dp.sub_sat(u.scale_sat(dp.dot(u))), true);
                        if let Some([lo, hi]) = limits {
                            let s = dp.dot(u);
                            if s < lo {
                                cx.proj(u.scale_sat(s - lo), true);
                            } else if s > hi {
                                cx.proj(u.scale_sat(s - hi), true);
                            }
                        }
                        cx.proj(ang_err(qa, qb, j.rest_rot), false);
                    }
                }
            }
        }
    }

    fn joint_frame(
        &self,
        j: JointRecord,
        props: &BTreeMap<Body3dId, BodyProps>,
    ) -> Option<(QuatFx, QuatFx, Vec3Fx, Vec3Fx, Vec3Fx)> {
        let (ba, bb) = (&self.bodies[&j.def.body_a], &self.bodies[&j.def.body_b]);
        if !is_act(ba, &props[&j.def.body_a]) && !is_act(bb, &props[&j.def.body_b]) {
            return None;
        }
        let (qa, qb) = (ba.pose.rotation, bb.pose.rotation);
        let (ra, rb) = (qa.rotate(j.def.anchor_a), qb.rotate(j.def.anchor_b));
        let o = self.cfg.origin;
        let dp = o
            .delta_to(bb.pose.position)
            .add_sat(rb)
            .sub_sat(o.delta_to(ba.pose.position).add_sat(ra));
        Some((qa, qb, ra, rb, dp))
    }
}

struct JCtx<'a> {
    bodies: &'a mut BTreeMap<Body3dId, BodyRecord>,
    props: &'a BTreeMap<Body3dId, BodyProps>,
    j: JointRecord,
    r: [Vec3Fx; 2],
}

impl JCtx<'_> {
    fn lin3(&mut self, dp: Vec3Fx, beta: Fx) {
        for (d, e) in [(Vec3Fx::X, dp.x), (Vec3Fx::Y, dp.y), (Vec3Fx::Z, dp.z)] {
            self.lin_or_ang(d, beta.mul_sat(e), 0, true, false);
        }
    }

    fn ang3(&mut self, err: Vec3Fx, beta: Fx) {
        for (d, e) in [(Vec3Fx::X, err.x), (Vec3Fx::Y, err.y), (Vec3Fx::Z, err.z)] {
            self.lin_or_ang(d, beta.mul_sat(e), 0, false, false);
        }
    }

    fn proj(&mut self, err: Vec3Fx, lin: bool) {
        let len = err.length();
        if len > Fx(8) {
            self.lin_or_ang(err.normalize_or_zero(), len, 0, lin, true);
        }
    }

    fn lin_or_ang(&mut self, d: Vec3Fx, target: Fx, clamp: i8, lin: bool, pos_mode: bool) {
        let (a, b) = (self.j.def.body_a, self.j.def.body_b);
        let (pa, pb) = (&self.props[&a], &self.props[&b]);
        let (qa, qb) = (self.bodies[&a].pose.rotation, self.bodies[&b].pose.rotation);
        let denom = if lin {
            let (ca, cb) = (self.r[0].cross(d), self.r[1].cross(d));
            pa.inv_m + pb.inv_m + inv_i_mul(pa, qa, ca).dot(ca) + inv_i_mul(pb, qb, cb).dot(cb)
        } else {
            inv_i_mul(pa, qa, d).dot(d) + inv_i_mul(pb, qb, d).dot(d)
        };
        if denom <= Fx::ZERO {
            return;
        }
        let cur = if pos_mode {
            Fx::ZERO
        } else if lin {
            pv(&self.bodies[&a], self.r[0])
                .sub_sat(pv(&self.bodies[&b], self.r[1]))
                .dot(d)
        } else {
            self.bodies[&a]
                .velocity
                .angular
                .sub_sat(self.bodies[&b].velocity.angular)
                .dot(d)
        };
        let mut lam = target.sub_sat(cur).div_sat(denom);
        if clamp < 0 {
            lam = lam.min(Fx::ZERO);
        } else if clamp > 0 {
            lam = lam.max(Fx::ZERO);
        }
        let imp = d.scale_sat(lam);
        for (id, p, ri, s) in [
            (a, pa, self.r[0], Fx::ONE),
            (b, pb, self.r[1], Fx::ONE.neg()),
        ] {
            if is_act(&self.bodies[&id], p) {
                let body = self.bodies.get_mut(&id).expect("body");
                let js = imp.scale_sat(s);
                let ang = if lin { ri.cross(js) } else { js };
                let dw = inv_i_mul(p, body.pose.rotation, ang);
                if pos_mode {
                    if lin {
                        body.pose.position =
                            body.pose.position.offset(js.scale_sat(p.inv_m)).rebase();
                    }
                    body.pose.rotation = small_quat(dw).mul(body.pose.rotation);
                } else {
                    if lin {
                        body.velocity.linear = body.velocity.linear.add_sat(js.scale_sat(p.inv_m));
                    }
                    body.velocity.angular = body.velocity.angular.add_sat(dw);
                }
            }
        }
    }
}

fn is_act(b: &BodyRecord, p: &BodyProps) -> bool {
    p.inv_m > Fx::ZERO && !b.sleeping
}

fn ang_err(qa: QuatFx, qb: QuatFx, rest_rot: QuatFx) -> Vec3Fx {
    let [x, y, z, _] = qb.mul(qa.mul(rest_rot).conjugate()).components_q30();
    Vec3Fx::new(Fx(x >> 13), Fx(y >> 13), Fx(z >> 13))
}

fn hinge_lims(u: Vec3Fx, ta: Vec3Fx, tb: Vec3Fx, lims: [Angle; 2]) -> (i64, i64, i64) {
    let cur = Angle::ZERO.shortest_delta(Angle::atan2(tb.dot(u.cross(ta)), tb.dot(ta)));
    let (l0, l1) = (
        Angle::ZERO.shortest_delta(lims[0]),
        Angle::ZERO.shortest_delta(lims[1]),
    );
    (cur, l0.min(l1), l0.max(l1))
}

fn bits_rad(bits: i64) -> Fx {
    Fx(((bits * 411_775) >> 32) as i32)
}

fn small_quat(v: Vec3Fx) -> QuatFx {
    let len = v.length();
    if len <= Fx(8) {
        return QuatFx::IDENTITY;
    }
    let bits = ((i128::from(len.0) * 683_565_275) >> 16) as i64 as u32;
    QuatFx::from_axis_angle(v.normalize_or_zero(), Angle(bits))
}
