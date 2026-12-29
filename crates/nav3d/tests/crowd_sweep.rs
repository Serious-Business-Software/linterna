use fixed::{Fx, Vec3Fx, isqrt_u128};
use nav3d::{SteeringAgent3d, steer_crowd_3d};
// Exhaustive implementation before the sweep, retained as a reference.
const ONE_Q16: i128 = 65_536;
const HORIZON_Q16: i128 = 2 * ONE_Q16;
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

#[test]
fn swept_candidates_match_exhaustive_steering() {
    let mut seed = 7u32;
    let mut raw = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        Fx((seed as i32) >> 10)
    };
    let mut agents = Vec::new();
    let mut desired = Vec::new();
    for i in 0..192 {
        agents.push(SteeringAgent3d {
            pos: Vec3Fx::new(raw(), Fx::from_int(i % 3), raw()),
            vel: Vec3Fx::new(raw(), Fx::ZERO, raw()),
            radius: Fx(raw().0 >> 4),
            max_speed: Fx::from_int(i % 8),
        });
        desired.push(Vec3Fx::new(raw(), raw(), raw()));
    }
    agents[0].pos.x = Fx(i32::MIN);
    agents[1].pos.x = Fx(i32::MAX);
    agents[2].pos = agents[3].pos;
    for n in [0, 1, 3, 16, 192] {
        for vs in [&desired[..], &desired[..5], &[]] {
            for window in [Fx::ZERO, Fx::ONE, Fx::from_int(4)] {
                assert_eq!(
                    steer_crowd_3d(&agents[..n], vs, window),
                    exhaustive(&agents[..n], vs, window)
                );
            }
        }
    }
}
#[test]
fn incoming_neighbor_can_cross_a_large_gap_within_the_horizon() {
    let a = SteeringAgent3d {
        pos: Vec3Fx::ZERO,
        vel: Vec3Fx::ZERO,
        radius: Fx::ZERO,
        max_speed: Fx::ONE,
    };
    let b = SteeringAgent3d {
        pos: Vec3Fx::X.scale_sat(Fx::from_int(100)),
        vel: Vec3Fx::X.scale_sat(Fx::from_int(-60)),
        ..a
    };
    let mut agents = vec![a, b];
    agents.extend(
        [SteeringAgent3d {
            pos: Vec3Fx::Y.scale_sat(Fx::from_int(20)),
            ..a
        }; 8],
    );
    let result = steer_crowd_3d(&agents, &[], Fx::ONE);
    assert_ne!(result[0], Vec3Fx::ZERO);
    assert_eq!(result, exhaustive(&agents, &[], Fx::ONE));
}

#[test]
fn narrow_columns_match_exhaustive_with_crossing_and_coincident_agents() {
    for axis in [Vec3Fx::Z, Vec3Fx::X] {
        let mut agents: Vec<_> = (0..64)
            .rev()
            .map(|i| SteeringAgent3d {
                pos: axis.scale_sat(Fx::from_int(i * 3)),
                vel: axis.scale_sat(Fx::from_int(if i % 2 == 0 { 2 } else { -2 })),
                radius: Fx::ratio(1, 2),
                max_speed: Fx::from_int(3),
            })
            .collect();
        agents[5].pos = agents[6].pos;
        agents[9].pos.y = Fx::from_int(10);
        let desired = vec![axis; 32];
        let expected = exhaustive(&agents, &desired, Fx::ONE);
        assert_eq!(steer_crowd_3d(&agents, &desired, Fx::ONE), expected);
    }
}
