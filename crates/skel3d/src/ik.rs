use crate::anim::Pose3dEval;
use crate::data::{Bone3dId, MAX_BONES_3D, SkeletonData3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};

/// How many bones of a row are looked at together. As many such stretches make the longest row that there can be, so that
/// two short lists on the stack are enough for any skeleton and asking where a bone is allocates nothing.
const STRETCH: usize = 256;
const _: () = assert!(STRETCH * STRETCH == MAX_BONES_3D);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TwoBoneIk3d {
    pub upper: Bone3dId,
    pub lower: Bone3dId,
    pub effector: Bone3dId,
    pub target_local: Vec3Fx,
    pub pole_local: Vec3Fx,
    pub weight: Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LookAtIk3d {
    pub bone: Bone3dId,
    pub target_local: Vec3Fx,
    pub max_angle: Angle,
    pub weight: Fx,
}

impl Pose3dEval {
    pub fn world_pos(&self, id: Bone3dId) -> Vec3Fx {
        self.world_affine(id).translation
    }

    pub fn world_rot(&self, id: Bone3dId) -> QuatFx {
        self.world_trs(id).1
    }

    pub(crate) fn world_trs(&self, id: Bone3dId) -> (Affine3, QuatFx) {
        self.compose_chain::<true>(id)
    }

    pub(crate) fn world_affine(&self, id: Bone3dId) -> Affine3 {
        self.compose_chain::<false>(id).0
    }

    fn compose_chain<const ROTATION: bool>(&self, id: Bone3dId) -> (Affine3, QuatFx) {
        // Rounding depends on the order, so the matrices are joined from the root down, but bones only know the way up.
        // One walk up marks every so many bones, and then each stretch is walked again, the one at the root first.
        let there = |id: Bone3dId| Some(id).filter(|b| usize::from(b.0) < self.local.len());
        let up = |id: Bone3dId| self.parents.get(usize::from(id.0)).copied().flatten();
        let mut marks = [Bone3dId(0); STRETCH];
        let (mut len, mut cur) = (0usize, there(id));
        // More bones above one than there are would be a ring, which only a broken save has.
        while let Some(bone) = cur.filter(|_| len < self.local.len().min(MAX_BONES_3D)) {
            if len.is_multiple_of(STRETCH) {
                marks[len / STRETCH] = bone;
            }
            len += 1;
            cur = up(bone).and_then(there);
        }
        let (mut aff, mut rot) = (Affine3::IDENTITY, QuatFx::IDENTITY);
        for k in (0..len.div_ceil(STRETCH)).rev() {
            let mut stretch = [marks[k]; STRETCH];
            let count = (len - k * STRETCH).min(STRETCH);
            for i in 1..count {
                stretch[i] = up(stretch[i - 1]).unwrap_or_default();
            }
            for bone in stretch[..count].iter().rev() {
                let l = self.local[usize::from(bone.0)];
                aff = aff.then(Affine3::from_trs(l.pos, l.rot, l.scale));
                if ROTATION {
                    rot = rot.mul(l.rot);
                }
            }
        }
        (aff, rot)
    }

    pub fn apply_two_bone_ik(&mut self, rig: &SkeletonData3d, ik: &TwoBoneIk3d) {
        let w = Fx(ik.weight.0.clamp(0, Fx::ONE.0));
        let (u, l, e) = (
            usize::from(ik.upper.0),
            usize::from(ik.lower.0),
            usize::from(ik.effector.0),
        );
        if w == Fx::ZERO
            || u >= self.local.len()
            || l >= self.local.len()
            || e >= self.local.len()
            || u == l
            || l == e
            || u == e
        {
            return;
        }
        let (upper, r_u_cur) = self.world_trs(ik.upper);
        let p_u = upper.translation;
        let (p_l_cur, p_e_cur) = (self.world_pos(ik.lower), self.world_pos(ik.effector));
        let (seg1, seg2) = (p_l_cur.sub_sat(p_u), p_e_cur.sub_sat(p_l_cur));
        let (len1, len2) = (seg1.length(), seg2.length());
        if len1 == Fx::ZERO || len2 == Fx::ZERO {
            return;
        }
        let to_t = ik.target_local.sub_sat(p_u);
        let t_unit = to_t
            .normalize_q30()
            .map(q30_to_fx)
            .unwrap_or_else(|| r_u_cur.rotate(Vec3Fx::NEG_Z));
        let min_d = Fx(len1.0.abs_diff(len2.0).max(256).min(i32::MAX as u32) as i32);
        let dist = to_t.length().clamp(min_d, len1.add_sat(len2));
        let alpha = law_cos(len1, dist, len2).acos_angle();
        let (sin_a, cos_a) = alpha.sin_cos();

        let bend_unit = pick_bend_axis(t_unit, ik.pole_local.sub_sat(p_u), seg1, r_u_cur);
        let p_l_new = p_u
            .add_sat(t_unit.scale_sat(len1.mul_sat(cos_a)))
            .add_sat(bend_unit.scale_sat(len1.mul_sat(sin_a)));
        let p_e_new = p_u.add_sat(t_unit.scale_sat(dist));

        let q_u = quat_from_to(seg1, p_l_new.sub_sat(p_u), bend_unit);
        let r_u_solved = q_u.mul(r_u_cur);
        let l_local_cur = self.local[l].rot;
        let seg2_after_u = r_u_solved.mul(r_u_cur.conjugate()).rotate(seg2);
        let q_l = quat_from_to(seg2_after_u, p_e_new.sub_sat(p_l_new), bend_unit);
        let r_l_solved = q_l.mul(r_u_solved.mul(l_local_cur));

        let up_parent_rot = rig
            .bones()
            .get(u)
            .and_then(|b| b.parent)
            .map_or(QuatFx::IDENTITY, |p| self.world_rot(p));
        let u_local_solved = up_parent_rot.conjugate().mul(r_u_solved);
        let l_local_solved = r_u_solved.conjugate().mul(r_l_solved);
        self.local[u].rot = self.local[u].rot.slerp(u_local_solved, w);
        self.local[l].rot = self.local[l].rot.slerp(l_local_solved, w);
    }

    pub fn apply_look_at_ik(&mut self, rig: &SkeletonData3d, ik: &LookAtIk3d) {
        let w = Fx(ik.weight.0.clamp(0, Fx::ONE.0));
        let bi = usize::from(ik.bone.0);
        if w == Fx::ZERO || bi >= self.local.len() {
            return;
        }
        let (bone, b_rot) = self.world_trs(ik.bone);
        let b_pos = bone.translation;
        let Some(to_q30) = ik.target_local.sub_sat(b_pos).normalize_q30() else {
            return;
        };
        let cur_fwd = b_rot.rotate(Vec3Fx::NEG_Z);
        let Some(cur_q30) = cur_fwd.normalize_q30() else {
            return;
        };
        let dot_q60 = [0, 1, 2]
            .into_iter()
            .map(|i| i128::from(cur_q30[i]) * i128::from(to_q30[i]))
            .sum::<i128>();
        let half = 1i128 << 43;
        let cos_raw = if dot_q60 >= 0 {
            (dot_q60 + half) >> 44
        } else {
            -((-dot_q60 + half) >> 44)
        };
        let theta =
            Fx(cos_raw.clamp(-i128::from(Fx::ONE.0), i128::from(Fx::ONE.0)) as i32).acos_angle();
        let clamped = Angle(theta.0.min(ik.max_angle.0));
        let fallback = b_rot.rotate(Vec3Fx::Y);
        let cross = cur_fwd.cross(q30_to_fx(to_q30));
        let axis = if cross.normalize_q30().is_some() {
            cross
        } else {
            perp_fallback(cur_fwd, fallback)
        };
        let target_world = QuatFx::from_axis_angle(axis, clamped).mul(b_rot);
        let final_world = b_rot.slerp(target_world, w);
        let parent_rot = rig
            .bones()
            .get(bi)
            .and_then(|b| b.parent)
            .map_or(QuatFx::IDENTITY, |p| self.world_rot(p));
        self.local[bi].rot = parent_rot.conjugate().mul(final_world);
    }
}

fn q30_to_fx(q: [i32; 3]) -> Vec3Fx {
    let f = |v: i32| {
        let round = if v >= 0 {
            (v + (1 << 13)) >> 14
        } else {
            -((-v + (1 << 13)) >> 14)
        };
        Fx(round)
    };
    Vec3Fx::new(f(q[0]), f(q[1]), f(q[2]))
}

fn law_cos(a: Fx, b: Fx, c: Fx) -> Fx {
    let (a, b, c) = (i128::from(a.0), i128::from(b.0), i128::from(c.0));
    let den = 2 * a * b;
    if den == 0 {
        return Fx::ONE;
    }
    let num = (a * a + b * b - c * c) << 16;
    let q = if num >= 0 { num / den } else { -((-num) / den) };
    Fx(q.clamp(-i128::from(Fx::ONE.0), i128::from(Fx::ONE.0)) as i32)
}

fn ortho_unit(v: Vec3Fx, axis: Vec3Fx) -> Option<Vec3Fx> {
    let proj = axis.scale_sat(v.dot(axis));
    let perp = v.sub_sat(proj);
    (perp.length_sq_raw() > 16)
        .then(|| perp.normalize_q30().map(q30_to_fx))
        .flatten()
}

fn pick_bend_axis(t_unit: Vec3Fx, to_pole: Vec3Fx, seg1: Vec3Fx, r_u: QuatFx) -> Vec3Fx {
    ortho_unit(to_pole, t_unit)
        .or_else(|| ortho_unit(seg1, t_unit))
        .or_else(|| ortho_unit(r_u.rotate(Vec3Fx::Y), t_unit))
        .unwrap_or_else(|| perp_fallback(t_unit, Vec3Fx::X))
}

fn perp_fallback(dir: Vec3Fx, hint: Vec3Fx) -> Vec3Fx {
    for cand in [hint, Vec3Fx::Y, Vec3Fx::X, Vec3Fx::Z] {
        let c = dir.cross(cand);
        if let Some(u) = c.normalize_q30() {
            return q30_to_fx(u);
        }
    }
    Vec3Fx::Y
}

fn quat_from_to(from: Vec3Fx, to: Vec3Fx, fallback: Vec3Fx) -> QuatFx {
    let (Some(a), Some(b)) = (from.normalize_q30(), to.normalize_q30()) else {
        return QuatFx::IDENTITY;
    };
    let [ax, ay, az] = a.map(i128::from);
    let [bx, by, bz] = b.map(i128::from);
    let dot = ax * bx + ay * by + az * bz;
    let w = (1i128 << 60) + dot;
    if w <= (1i128 << 34) {
        return QuatFx::from_axis_angle(perp_fallback(from, fallback), Angle::HALF_TURN);
    }
    let (cx, cy, cz) = (ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx);
    let peak = [cx, cy, cz, w]
        .into_iter()
        .map(i128::unsigned_abs)
        .max()
        .unwrap_or(0);
    if peak == 0 {
        return QuatFx::IDENTITY;
    }
    let top = 127 - peak.leading_zeros();
    let shift = |v: i128| -> i32 {
        if top > 29 {
            (v >> (top - 29)) as i32
        } else {
            (v << (29 - top)) as i32
        }
    };
    QuatFx::from_q30_normalized(shift(cx), shift(cy), shift(cz), shift(w))
}
