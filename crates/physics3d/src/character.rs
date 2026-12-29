use crate::{Body3dId, CollisionFilter, Physics3dBackend, Pose3};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::Convex3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Character3dConfig {
    pub half_height: Fx,
    pub radius: Fx,
    pub max_slope: Angle,
    pub max_step_height: Fx,
    pub snap_down: Fx,
    pub skin_width: Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character3dState {
    #[serde(with = "game::serde_pos3")]
    pub position: WorldPos3,
    pub grounded: bool,
    #[serde(with = "game::serde_vec3")]
    pub ground_normal: Vec3Fx,
    pub ground_body: Option<Body3dId>,
    pub hit_wall: bool,
    pub hit_ceiling: bool,
}

impl Character3dState {
    pub fn new(position: WorldPos3) -> Self {
        Self {
            position: position.rebase(),
            grounded: false,
            ground_normal: Vec3Fx::ZERO,
            ground_body: None,
            hit_wall: false,
            hit_ceiling: false,
        }
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        self.position.chunk.into_iter().for_each(|c| h.write_i32(c));
        self.position.local.into_iter().for_each(|l| h.write_fx(l));
        let f = u32::from(self.grounded)
            | (u32::from(self.hit_wall) << 1)
            | (u32::from(self.hit_ceiling) << 2);
        h.write_u32(f);
        [
            self.ground_normal.x,
            self.ground_normal.y,
            self.ground_normal.z,
        ]
        .into_iter()
        .for_each(|v| h.write_fx(v));
        h.write_u32(self.ground_body.map_or(0, |b| b.0 as u32));
    }
}

pub fn move_character_3d<B: Physics3dBackend>(
    world: &B,
    cfg: &Character3dConfig,
    state: &mut Character3dState,
    mut desired_delta: Vec3Fx,
    filter: CollisionFilter,
) {
    let cap = Convex3::CapsuleY {
        half_height: cfg.half_height,
        radius: cfg.radius,
    };
    let cx = Cx {
        w: world,
        cap,
        cfg,
        filter,
        min_dot: cfg.max_slope.cos().sub_sat(Fx(16)),
    };
    // New soil can cover a character. It comes out by half its radius a tick at most, so nothing thin is jumped over.
    let pose = Pose3 {
        position: state.position,
        rotation: QuatFx::IDENTITY,
    };
    if let Some(out) = world.field_push_out(&cx.cap, pose, filter, Fx(cfg.radius.0 / 2)) {
        state.position = state.position.offset(out).rebase();
        // It does not fall in this tick, since the soil holds it.
        desired_delta.y = desired_delta.y.max(Fx::ZERO);
    }
    let was_g = state.grounded;
    if was_g && let Some(gb) = state.ground_body {
        let carry = if let Some((prev, curr)) = world.body_frame_poses(gb) {
            if prev != curr {
                let rel = prev.position.delta_to(state.position);
                let dq = curr.rotation.mul(prev.rotation.conjugate());
                state
                    .position
                    .delta_to(curr.position.offset(dq.rotate(rel)))
            } else {
                Vec3Fx::ZERO
            }
        } else {
            world.body_frame_displacement(gb)
        };
        if carry != Vec3Fx::ZERO {
            state.position = cx.sweep(state.position, carry, false, None).0;
        }
    }
    (state.hit_wall, state.hit_ceiling) = (false, false);
    let mut step_g: Option<(Body3dId, Vec3Fx)> = None;
    let horiz = Vec3Fx::new(desired_delta.x, Fx::ZERO, desired_delta.z);
    if horiz != Vec3Fx::ZERO {
        (state.position, state.hit_wall) =
            cx.sweep(state.position, horiz, true, was_g.then_some(&mut step_g));
    }
    if (desired_delta.y > Fx::ZERO || step_g.is_none()) && desired_delta.y != Fx::ZERO {
        let vert = vy(desired_delta.y);
        let (next, hit) = cx.cast(state.position, vert);
        state.position = next;
        if let Some((t, n)) = hit {
            let rem = proj(vert.scale_sat(Fx::ONE.sub_sat(t)), n);
            if vert.y > Fx::ZERO {
                state.hit_ceiling = n.y <= Fx::ratio(-7, 10);
                state.position = cx.sweep(next, rem, false, None).0;
            } else if n.y < cx.min_dot {
                state.position = cx.sweep(next, rem, false, None).0;
            }
        }
    }
    if desired_delta.y <= Fx::ZERO {
        if let Some((body, n)) = step_g {
            (state.grounded, state.ground_normal, state.ground_body) = (true, n, Some(body));
            return;
        }
        let s = cfg.skin_width;
        let pd = if was_g {
            cfg.snap_down.add_sat(s)
        } else {
            s.mul_sat(Fx::from_int(2))
        };
        let p = Pose3 {
            position: state.position,
            rotation: QuatFx::IDENTITY,
        };
        if let Some(hit) = world.shape_cast(&cx.cap, p, vy(pd.neg()), filter)
            && hit.normal.y >= cx.min_dot
        {
            let drop = pd.mul_sat(hit.fraction).sub_sat(s).max(Fx::ZERO);
            state.position = state.position.offset(vy(drop.neg())).rebase();
            (state.grounded, state.ground_normal, state.ground_body) =
                (true, hit.normal, Some(hit.body));
            return;
        }
    }
    (state.grounded, state.ground_normal, state.ground_body) = (false, Vec3Fx::ZERO, None);
}

fn vy(y: Fx) -> Vec3Fx {
    Vec3Fx::new(Fx::ZERO, y, Fx::ZERO)
}

fn proj(v: Vec3Fx, n: Vec3Fx) -> Vec3Fx {
    let into = v.dot(n);
    if into < Fx::ZERO {
        v.sub_sat(n.scale_sat(into))
    } else {
        v
    }
}

fn proj_wall(v: Vec3Fx, n: Vec3Fx) -> Vec3Fx {
    let fn_ = Vec3Fx::new(n.x, Fx::ZERO, n.z).normalize_or_zero();
    if fn_ == Vec3Fx::ZERO {
        Vec3Fx::ZERO
    } else {
        proj(v, fn_)
    }
}

struct Cx<'a, B> {
    w: &'a B,
    cap: Convex3,
    cfg: &'a Character3dConfig,
    filter: CollisionFilter,
    min_dot: Fx,
}

impl<B: Physics3dBackend> Cx<'_, B> {
    fn cast(&self, pos: WorldPos3, delta: Vec3Fx) -> (WorldPos3, Option<(Fx, Vec3Fx)>) {
        self.cast_guarded(pos, delta, &[])
    }

    fn cast_guarded(
        &self,
        pos: WorldPos3,
        delta: Vec3Fx,
        planes: &[Vec3Fx],
    ) -> (WorldPos3, Option<(Fx, Vec3Fx)>) {
        let dist = delta.length();
        if dist <= Fx::ZERO {
            return (pos, None);
        }
        let p = Pose3 {
            position: pos,
            rotation: QuatFx::IDENTITY,
        };
        let Some(hit) = self.w.shape_cast(&self.cap, p, delta, self.filter) else {
            return (pos.offset(delta).rebase(), None);
        };
        let skin = self.cfg.skin_width;
        let into_n = delta
            .dot(hit.normal)
            .neg()
            .max(dist.div_sat(Fx::from_int(4)));
        let safe_t = hit.fraction.sub_sat(skin.div_sat(into_n)).max(Fx::ZERO);
        let mut next = pos.offset(delta.scale_sat(safe_t)).rebase();
        if hit.fraction == Fx::ZERO
            && delta.dot(hit.normal) < Fx::ZERO
            && !planes.iter().any(|pn| hit.normal.dot(*pn) < Fx::ZERO)
        {
            next = next.offset(hit.normal.scale_sat(skin)).rebase();
        }
        (next, Some((safe_t, hit.normal)))
    }

    fn sweep(
        &self,
        mut pos: WorldPos3,
        mut rem: Vec3Fx,
        wall_mode: bool,
        mut step_out: Option<&mut Option<(Body3dId, Vec3Fx)>>,
    ) -> (WorldPos3, bool) {
        let (mut hit_wall, mut tried_step) = (false, false);
        let mut planes: Vec<Vec3Fx> = Vec::new();
        for _ in 0..4 {
            if rem.length_sq_raw() <= 16 {
                break;
            }
            let start = pos;
            let (next, hit) = self.cast_guarded(pos, rem, &planes);
            pos = next;
            let Some((t, n)) = hit else { break };
            let left = rem.scale_sat(Fx::ONE.sub_sat(t));
            let is_wall = wall_mode && n.y < self.min_dot;
            if is_wall {
                if !tried_step && let Some(out) = step_out.as_deref_mut() {
                    tried_step = true;
                    if let Some((stepped, g)) = self.step_up(start, rem) {
                        let flat = self.sweep(pos, proj_wall(left, n), false, None).0;
                        let prog = |p: WorldPos3| {
                            let d = start.delta_to(p);
                            i128::from(d.x.0) * i128::from(rem.x.0)
                                + i128::from(d.z.0) * i128::from(rem.z.0)
                        };
                        if prog(stepped) > prog(flat) {
                            *out = Some(g);
                            return (stepped, false);
                        }
                    }
                }
                hit_wall = true;
                rem = proj_wall(left, n);
            } else {
                rem = proj(left, n);
            }
            let cn = if is_wall {
                Vec3Fx::new(n.x, Fx::ZERO, n.z).normalize_or_zero()
            } else {
                n
            };
            if let Some(&pn) = planes.iter().find(|&&pn| rem.dot(pn) < Fx::ZERO) {
                if pn.dot(cn) > Fx::ratio(95, 100) {
                    rem = if is_wall {
                        proj_wall(rem, pn)
                    } else {
                        proj(rem, pn)
                    };
                } else if is_wall {
                    break;
                } else {
                    let crease = pn.cross(cn).normalize_or_zero();
                    rem = crease.scale_sat(left.dot(crease));
                    if planes.iter().any(|&p2| rem.dot(p2) < Fx::ZERO) {
                        break;
                    }
                }
            }
            if cn != Vec3Fx::ZERO {
                planes.push(cn);
            }
        }
        (pos, hit_wall)
    }

    fn step_up(&self, start: WorldPos3, horiz: Vec3Fx) -> Option<(WorldPos3, (Body3dId, Vec3Fx))> {
        let c = self.cfg;
        let lifted = self.cast(start, vy(c.max_step_height)).0;
        let lh = start.delta_to(lifted).y;
        if lh <= c.skin_width {
            return None;
        }
        let fwd = self.cast(lifted, horiz).0;
        let down = vy(lh.add_sat(c.skin_width).neg());
        let p = Pose3 {
            position: fwd,
            rotation: QuatFx::IDENTITY,
        };
        let hit = self.w.shape_cast(&self.cap, p, down, self.filter)?;
        let mut wn = (hit.normal.y >= self.min_dot).then_some(hit.normal);
        if wn.is_none() && hit.normal.y > Fx::ZERO {
            let lead = horiz
                .normalize_or_zero()
                .scale_sat(c.radius.mul_sat(Fx::ratio(4, 5)));
            let pd = lh
                .add_sat(c.half_height)
                .add_sat(c.radius)
                .add_sat(c.skin_width);
            if let Some(rh) = self
                .w
                .raycast(fwd.offset(lead), vy(Fx::ONE.neg()), pd, self.filter)
                && rh.normal.y >= self.min_dot
            {
                wn = Some(rh.normal);
            }
        }
        wn.map(|n| {
            let drop = down
                .y
                .mul_sat(hit.fraction)
                .add_sat(c.skin_width)
                .min(Fx::ZERO);
            (fwd.offset(vy(drop)).rebase(), (hit.body, n))
        })
    }
}
