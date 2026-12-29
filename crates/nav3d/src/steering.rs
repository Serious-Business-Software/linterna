use crate::path::NavPath3d;
use fixed::{Fx, Vec3Fx, isqrt_u128};
use serde::{Deserialize, Serialize};

const ONE_Q16: i128 = 65_536;
const HORIZON_Q16: i128 = 2 * ONE_Q16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SteeringAgent3d {
    #[serde(with = "game::serde_vec3")]
    pub pos: Vec3Fx,
    #[serde(with = "game::serde_vec3")]
    pub vel: Vec3Fx,
    #[serde(with = "game::serde_fx")]
    pub radius: Fx,
    #[serde(with = "game::serde_fx")]
    pub max_speed: Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavSteer3d {
    pub cursor: usize,
    #[serde(with = "game::serde_fx")]
    pub waypoint_radius: Fx,
    #[serde(with = "game::serde_fx")]
    pub vertical_window: Fx,
}

impl NavSteer3d {
    pub fn new(waypoint_radius: Fx, vertical_window: Fx) -> Self {
        Self {
            cursor: 0,
            waypoint_radius: waypoint_radius.max(Fx::ZERO),
            vertical_window: vertical_window.max(Fx::ratio(1, 4)),
        }
    }

    pub fn reset(&mut self) {
        self.cursor = 0;
    }

    pub fn is_finished(&self, pos: Vec3Fx, path: &NavPath3d) -> bool {
        let Some(&goal) = path.waypoints.last() else {
            return true;
        };
        self.cursor + 1 >= path.waypoints.len()
            && reached_waypoint(pos, goal, self.waypoint_radius, self.vertical_window)
    }

    pub fn follow(&mut self, agent: &SteeringAgent3d, path: &NavPath3d) -> Vec3Fx {
        let n = path.waypoints.len();
        if n == 0 || agent.max_speed <= Fx::ZERO {
            return Vec3Fx::ZERO;
        }
        if self.cursor >= n {
            self.cursor = n - 1;
        }
        while self.cursor + 1 < n
            && reached_waypoint(
                agent.pos,
                path.waypoints[self.cursor],
                self.waypoint_radius,
                self.vertical_window,
            )
        {
            self.cursor += 1;
        }
        steer_toward(agent.pos, path.waypoints[self.cursor], agent.max_speed)
    }
}

fn reached_waypoint(pos: Vec3Fx, wp: Vec3Fx, wp_r: Fx, v_win: Fx) -> bool {
    let dy = (i128::from(pos.y.0) - i128::from(wp.y.0)).abs();
    if dy > i128::from(v_win.0) {
        return false;
    }
    let dx = i128::from(pos.x.0) - i128::from(wp.x.0);
    let dz = i128::from(pos.z.0) - i128::from(wp.z.0);
    let r = i128::from(wp_r.0);
    dx * dx + dz * dz <= r * r
}

pub fn follow_path_3d(agent: &SteeringAgent3d, path: &NavPath3d, waypoint_radius: Fx) -> Vec3Fx {
    let n = path.waypoints.len();
    if n == 0 || agent.max_speed <= Fx::ZERO {
        return Vec3Fx::ZERO;
    }
    let wp_r = waypoint_radius.max(Fx::ZERO);
    let mut target_idx = if n == 1 {
        0
    } else {
        let mut best_seg = 0usize;
        let mut best_d2 = u128::MAX;
        for (i, w) in path.waypoints.windows(2).enumerate() {
            let d2 = point_seg_dist_sq(agent.pos, w[0], w[1]);
            if d2 <= best_d2 {
                best_d2 = d2;
                best_seg = i;
            }
        }
        best_seg + 1
    };
    while target_idx + 1 < n && agent.pos.sub_sat(path.waypoints[target_idx]).length() <= wp_r {
        target_idx += 1;
    }
    steer_toward(agent.pos, path.waypoints[target_idx], agent.max_speed)
}

pub fn avoid_neighbors_3d(
    agent: &SteeringAgent3d,
    desired_vel: Vec3Fx,
    neighbors: &[SteeringAgent3d],
) -> Vec3Fx {
    avoid_inner(agent, desired_vel, neighbors, None, 0)
}

pub fn avoid_neighbors_with_window(
    agent: &SteeringAgent3d,
    desired_vel: Vec3Fx,
    neighbors: &[SteeringAgent3d],
    vertical_window: Fx,
) -> Vec3Fx {
    avoid_inner(agent, desired_vel, neighbors, Some(vertical_window), 0)
}

// A neighbor contributes its actual velocity, while the steering agent
// contributes its clamped desired velocity. Cover both paths over the full
// horizon so the same bounds work for either direction of an encounter.
fn swept_span(pos: Fx, actual: Fx, desired: Fx, radius: Fx) -> [i64; 2] {
    let travel = |v: Fx| ((i128::from(v.0) * HORIZON_Q16) >> 16) as i64;
    let (a, b) = (travel(actual), travel(desired));
    // Round each share of the 5/4 safety radius up, including half the
    // minimum clearance, and allow one raw unit for fixed-point rounding.
    let pad = ((5 * i64::from(radius.0.max(0)) + 3) / 4).max(8192) + 1;
    let p = i64::from(pos.0);
    [p + a.min(b).min(0) - pad, p + a.max(b).max(0) + pad]
}

pub fn steer_crowd_3d(
    agents: &[SteeringAgent3d],
    desired_vels: &[Vec3Fx],
    vertical_window: Fx,
) -> Vec<Vec3Fx> {
    // Tiny groups and crowds stacked at one XZ location cannot repay
    // the cost of a sweep. The latter also includes stacked floors.
    if agents.len() <= 8
        || agents
            .iter()
            .all(|a| a.pos.x == agents[0].pos.x && a.pos.z == agents[0].pos.z)
    {
        return exhaustive(agents, desired_vels, vertical_window);
    }
    let mut desired = Vec::with_capacity(agents.len());
    let mut spans = Vec::with_capacity(agents.len());
    let mut low = [i64::MAX; 2];
    let mut high = [i64::MIN; 2];
    for (i, ag) in agents.iter().enumerate() {
        let des = clamp_speed(
            desired_vels.get(i).copied().unwrap_or(Vec3Fx::ZERO),
            ag.max_speed,
        );
        desired.push(des);
        let x = swept_span(ag.pos.x, ag.vel.x, des.x, ag.radius);
        let z = swept_span(ag.pos.z, ag.vel.z, des.z, ag.radius);
        for (axis, [lo, hi]) in [x, z].into_iter().enumerate() {
            low[axis] = low[axis].min(lo);
            high[axis] = high[axis].max(hi);
        }
        spans.push((x, z, i));
    }
    // Sweep along the longer horizontal extent. In a narrow column the
    // other axis may overlap every agent, making the sweep quadratic.
    if high[1] - low[1] > high[0] - low[0] {
        for (x, z, _) in &mut spans {
            std::mem::swap(x, z);
        }
    }
    spans.sort_unstable_by_key(|&(along, _, i)| (along[0], i));
    let mut pushes = vec![(0i128, 0i128); agents.len()];
    for (k, &(along, across, i)) in spans.iter().enumerate() {
        for &(next, other, j) in &spans[k + 1..] {
            if next[0] > along[1] {
                break;
            }
            if other[0] > across[1] || across[0] > other[1] {
                continue;
            }
            // Direction matters. Keep original input indices for coincident
            // agents and accumulate wide integers before clamping once.
            for (a, b) in [(i, j), (j, i)] {
                let sign = if a < b { 1 } else { -1 };
                let (px, pz) =
                    avoid_pair(&agents[a], desired[a], &agents[b], vertical_window, sign);
                pushes[a].0 += px;
                pushes[a].1 += pz;
            }
        }
    }
    for ((vel, agent), (x, z)) in desired.iter_mut().zip(agents).zip(pushes) {
        *vel = apply_avoid(*vel, x, z, agent.max_speed);
    }
    desired
}

fn exhaustive(
    agents: &[SteeringAgent3d],
    desired_vels: &[Vec3Fx],
    vertical_window: Fx,
) -> Vec<Vec3Fx> {
    agents
        .iter()
        .enumerate()
        .map(|(i, ag)| {
            let des = desired_vels.get(i).copied().unwrap_or(Vec3Fx::ZERO);
            let mut ax = 0i128;
            let mut az = 0i128;
            let des_c = clamp_speed(des, ag.max_speed);
            for (j, nb) in agents.iter().enumerate() {
                if i == j {
                    continue;
                }
                let sign = if i < j { 1 } else { -1 };
                let (px, pz) = avoid_pair(ag, des_c, nb, vertical_window, sign);
                ax += px;
                az += pz;
            }
            apply_avoid(des_c, ax, az, ag.max_speed)
        })
        .collect()
}

fn avoid_inner(
    agent: &SteeringAgent3d,
    desired_vel: Vec3Fx,
    neighbors: &[SteeringAgent3d],
    window: Option<Fx>,
    tie_sign: i128,
) -> Vec3Fx {
    if agent.max_speed <= Fx::ZERO {
        return Vec3Fx::ZERO;
    }
    let des_c = clamp_speed(desired_vel, agent.max_speed);
    let mut ax = 0i128;
    let mut az = 0i128;
    for nb in neighbors {
        let v_win = window.unwrap_or_else(|| {
            agent
                .radius
                .max(Fx::ZERO)
                .add_sat(nb.radius.max(Fx::ZERO))
                .mul_sat(Fx::from_int(2))
                .max(Fx::ONE)
        });
        let (px, pz) = avoid_pair(agent, des_c, nb, v_win, tie_sign);
        ax += px;
        az += pz;
    }
    apply_avoid(des_c, ax, az, agent.max_speed)
}

fn avoid_pair(
    a: &SteeringAgent3d,
    des: Vec3Fx,
    b: &SteeringAgent3d,
    v_win: Fx,
    tie_sign: i128,
) -> (i128, i128) {
    let dy = (i128::from(a.pos.y.0) - i128::from(b.pos.y.0)).abs();
    if dy >= i128::from(v_win.0.max(1)) {
        return (0, 0);
    }
    let dx = i128::from(a.pos.x.0) - i128::from(b.pos.x.0);
    let dz = i128::from(a.pos.z.0) - i128::from(b.pos.z.0);
    let r_sum = i128::from(a.radius.0.max(0)) + i128::from(b.radius.0.max(0));
    let safe = (r_sum * 5 / 4).max(16_384);
    let max_spd = i128::from(a.max_speed.0.max(0));
    let (mut ax, mut az) = (0i128, 0i128);
    let dist = isqrt_u128((dx * dx + dz * dz) as u128) as i128;
    if dist < safe {
        let (ux, uz) = if dist > 0 {
            ((dx << 16) / dist, (dz << 16) / dist)
        } else {
            (tie_sign * ONE_Q16, 0)
        };
        let mag = ((safe - dist) * max_spd * 2) / safe;
        ax += (ux * mag) >> 16;
        az += (uz * mag) >> 16;
    }
    let dvx = i128::from(des.x.0) - i128::from(b.vel.x.0);
    let dvz = i128::from(des.z.0) - i128::from(b.vel.z.0);
    let dv_sq = dvx * dvx + dvz * dvz;
    let dot_rv = dx * dvx + dz * dvz;
    if dv_sq > 0 && dot_rv < 0 {
        let t = (((-dot_rv) << 16) / dv_sq).min(HORIZON_Q16);
        let cx = dx + ((dvx * t) >> 16);
        let cz = dz + ((dvz * t) >> 16);
        let c_dist = isqrt_u128((cx * cx + cz * cz) as u128) as i128;
        if c_dist < safe {
            let (px, pz) = if c_dist > 256 {
                ((cx << 16) / c_dist, (cz << 16) / c_dist)
            } else {
                let dv_len = isqrt_u128(dv_sq as u128) as i128;
                let s = if tie_sign == 0 { 1 } else { tie_sign };
                (s * (dvz << 16) / dv_len, -s * (dvx << 16) / dv_len)
            };
            let pen = ((safe - c_dist) << 16) / safe;
            let tw = ((HORIZON_Q16 - t).max(16_384) << 16) / HORIZON_Q16;
            let mag = ((((max_spd * pen) >> 16) * tw) >> 16) * 2;
            ax += (px * mag) >> 16;
            az += (pz * mag) >> 16;
        }
    }
    (ax, az)
}

fn apply_avoid(des: Vec3Fx, ax: i128, az: i128, max_speed: Fx) -> Vec3Fx {
    let raw = Vec3Fx::new(
        Fx((i128::from(des.x.0) + ax).clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32),
        des.y,
        Fx((i128::from(des.z.0) + az).clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32),
    );
    clamp_speed(raw, max_speed)
}

fn steer_toward(pos: Vec3Fx, target: Vec3Fx, max_speed: Fx) -> Vec3Fx {
    let d = target.sub_sat(pos);
    let len = i128::from(d.length_raw());
    if len <= 1024 || max_speed <= Fx::ZERO {
        return Vec3Fx::ZERO;
    }
    let ms = i128::from(max_speed.0);
    Vec3Fx::new(
        Fx((i128::from(d.x.0) * ms / len) as i32),
        Fx((i128::from(d.y.0) * ms / len) as i32),
        Fx((i128::from(d.z.0) * ms / len) as i32),
    )
}

fn clamp_speed(v: Vec3Fx, max_speed: Fx) -> Vec3Fx {
    if max_speed <= Fx::ZERO {
        return Vec3Fx::ZERO;
    }
    let len = v.length_raw();
    let max_raw = max_speed.0 as u64;
    if len <= max_raw || len == 0 {
        return v;
    }
    let scale = |c: Fx| Fx(((i128::from(c.0) * i128::from(max_raw)) / i128::from(len)) as i32);
    Vec3Fx::new(scale(v.x), scale(v.y), scale(v.z))
}

fn point_seg_dist_sq(p: Vec3Fx, a: Vec3Fx, b: Vec3Fx) -> u128 {
    let abx = i128::from(b.x.0) - i128::from(a.x.0);
    let aby = i128::from(b.y.0) - i128::from(a.y.0);
    let abz = i128::from(b.z.0) - i128::from(a.z.0);
    let ab_sq = abx * abx + aby * aby + abz * abz;
    let t = if ab_sq == 0 {
        0
    } else {
        let apx = i128::from(p.x.0) - i128::from(a.x.0);
        let apy = i128::from(p.y.0) - i128::from(a.y.0);
        let apz = i128::from(p.z.0) - i128::from(a.z.0);
        (((apx * abx + apy * aby + apz * abz) << 16) / ab_sq).clamp(0, ONE_Q16)
    };
    let dx = i128::from(p.x.0) - (i128::from(a.x.0) + ((abx * t) >> 16));
    let dy = i128::from(p.y.0) - (i128::from(a.y.0) + ((aby * t) >> 16));
    let dz = i128::from(p.z.0) - (i128::from(a.z.0) + ((abz * t) >> 16));
    (dx * dx + dy * dy + dz * dz) as u128
}
