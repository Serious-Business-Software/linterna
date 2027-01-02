//! Bodies that touch nothing and hang on nothing go to sleep each on its own. These tests hold that against the rule
//! worked out by hand, and against the same scene in a world where a joint far away is always there.

use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;

const SCENES: u32 = 24;
const TICKS: u32 = 120;
const BODIES: u32 = 8;

fn world(needed: u32, down: Fx) -> FixedPhysics3d {
    FixedPhysics3d::new(Physics3dConfig {
        gravity: Vec3Fx::new(Fx::ZERO, down.neg(), Fx::ZERO),
        sleep_ticks: needed,
        ..Physics3dConfig::standard(60, WorldPos3::ORIGIN)
    })
}

fn body(w: &mut FixedPhysics3d, kind: BodyKind3d, at: [Fx; 3], velocity: Velocity3) -> Body3dId {
    w.add_body(Body3dDef {
        kind,
        pose: Pose3 {
            position: WorldPos3::from_units(at[0], at[1], at[2]),
            rotation: QuatFx::IDENTITY,
        },
        velocity,
    })
}

fn dynamic(can_sleep: bool) -> BodyKind3d {
    BodyKind3d::Dynamic {
        mass: Fx::ONE,
        ccd: false,
        can_sleep,
    }
}

fn ball(w: &mut FixedPhysics3d, body: Body3dId, radius: Fx, is_sensor: bool) {
    w.add_collider(Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Sphere { radius }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(3, 5),
        restitution: Fx::ZERO,
        is_sensor,
    })
    .unwrap();
}

/// A joint a long way off. It touches none of the scene, but no step of the world is then without joints.
fn far_joint(w: &mut FixedPhysics3d) {
    let far = Fx::from_int(60);
    let high = far.add(Fx::ONE);
    let hook = body(
        w,
        BodyKind3d::Static,
        [far, high, far],
        Velocity3::default(),
    );
    let hanging = body(w, dynamic(true), [far, far, far], Velocity3::default());
    w.add_joint(Joint3dDef {
        body_a: hook,
        body_b: hanging,
        anchor_a: Vec3Fx::ZERO,
        anchor_b: Vec3Fx::Y,
        kind: JointKind3d::Ball,
    })
    .unwrap();
}

fn velocity(x: i32, turn: i32) -> Velocity3 {
    Velocity3 {
        linear: Vec3Fx::new(Fx(x), Fx::ZERO, Fx::ZERO),
        angular: Vec3Fx::new(Fx::ZERO, Fx(turn), Fx::ZERO),
    }
}

fn pick(seed: u32, tick: u32, n: u32, below: u32) -> u32 {
    fixed::rand_below(fixed::rand(seed, tick, n, 78), below)
}

/// At rest, just under, at and just over the threshold, or fast enough to reach a neighbour.
fn some_velocity(config: &Physics3dConfig, seed: u32, tick: u32, n: u32) -> Velocity3 {
    let limit = config.sleep_linear.raw();
    let fast = Fx::from_int(3).raw();
    let x = [0, limit - 1, limit, limit + 1, fast, -fast][pick(seed, tick, n, 6) as usize];
    let turn = config.sleep_angular.raw();
    let turn = [0, 0, turn, -turn, turn + 1, -turn - 1][pick(seed, tick, n + 100, 6) as usize];
    velocity(x, turn)
}

/// The count of slow ticks the world keeps for a body, which only its saved form shows.
fn count(w: &FixedPhysics3d, id: Body3dId) -> u64 {
    let saved = serde_json::to_value(w).unwrap();
    let counts = saved["sleep_ticks"].as_object().unwrap();
    counts[&id.0.to_string()].as_u64().unwrap()
}

#[test]
fn a_lone_body_sleeps_on_the_tick_its_speed_has_been_low_long_enough() {
    let (mut at_limit, mut kept_awake, mut slowed) = (0, 0, 0);
    for needed in [0, 1, 2, 9] {
        let mut w = world(needed, Fx::ZERO);
        let (linear, angular) = (w.config().sleep_linear, w.config().sleep_angular);
        // Each has a twin that may not sleep, which shows the speed it has before sleep takes it away.
        let mut pairs = Vec::new();
        for (i, more) in (0..).zip((-2..60).chain([400])) {
            for (k, v) in [
                velocity(linear.raw() + more, 0),
                velocity(0, -angular.raw() - more),
                velocity(-linear.raw(), angular.raw() + more),
            ]
            .into_iter()
            .enumerate()
            {
                let x = Fx::from_int(k as i32 * 4);
                let [id, twin] = [(true, 0), (false, 4)].map(|(can, z)| {
                    let at = [x, Fx::from_int(i * 4), Fx::from_int(z)];
                    body(&mut w, dynamic(can), at, v)
                });
                pairs.push((id, twin, 0, false));
            }
        }
        for tick in 1..=3 * needed + 20 {
            // New speeds wake a body, but only a fast tick starts its count again.
            for (n, (id, twin, _, asleep)) in (0..).zip(&mut pairs) {
                if pick(needed, tick, n, 8) == 0 {
                    let v = some_velocity(w.config(), needed, tick, n + 1000);
                    assert!(w.set_body_velocity(*id, v) && w.set_body_velocity(*twin, v));
                    *asleep = false;
                }
            }
            w.step_world();
            for (id, twin, slow_ticks, asleep) in &mut pairs {
                let (state, free) = (w.body_state(*id).unwrap(), w.body_state(*twin).unwrap());
                assert!(!free.sleeping);
                let speeds = [free.velocity.linear, free.velocity.angular].map(Vec3Fx::length);
                let slow = speeds[0] <= linear && speeds[1] <= angular;
                if !*asleep {
                    slowed += u32::from(slow && *slow_ticks == 0 && tick > 1);
                    *slow_ticks = if slow { *slow_ticks + 1 } else { 0 };
                    *asleep = *slow_ticks >= needed;
                }
                at_limit += u32::from(slow && (speeds[0] == linear || speeds[1] == angular));
                kept_awake += u32::from(!slow);
                assert_eq!(
                    state.sleeping, *asleep,
                    "tick {tick} of {needed}, {speeds:?}"
                );
                let want = if *asleep {
                    Velocity3::default()
                } else {
                    free.velocity
                };
                assert_eq!(state.velocity, want, "tick {tick} of {needed}");
            }
        }
    }
    assert!(at_limit > 0 && kept_awake > 0, "{at_limit} {kept_awake}");
    assert!(slowed > 0, "none slowed down to the threshold");
}

#[test]
fn a_sensor_that_overlaps_a_body_does_not_keep_it_awake() {
    let mut w = world(5, Fx::ZERO);
    let zone = body(
        &mut w,
        dynamic(false),
        [Fx::ZERO; 3],
        velocity(Fx::ratio(1, 2).raw(), 0),
    );
    ball(&mut w, zone, Fx::from_int(3), true);
    let inside = body(&mut w, dynamic(true), [Fx::ZERO; 3], Velocity3::default());
    ball(&mut w, inside, Fx::ONE, false);
    for tick in 1..=8 {
        w.step_world();
        assert!(w.manifolds().values().any(|m| m.is_sensor));
        let state = w.body_state(inside).unwrap();
        if tick <= 5 {
            assert_eq!(state.sleeping, tick == 5, "tick {tick}");
        }
        assert!(!w.body_state(zone).unwrap().sleeping);
    }
}

#[test]
fn scenes_go_the_same_way_with_a_joint_far_away() {
    let (mut free_ticks, mut touching_ticks) = (0, 0);
    let (mut fell_asleep, mut woken_by_a_neighbour) = (0, 0);
    for seed in 0..SCENES {
        let needed = [1, 4, 20][seed as usize % 3];
        // Half of them have a weak pull, which takes bodies over the threshold without a command.
        let down = Fx([0, 20_000][seed as usize / 3 % 2]);
        let mut plain = world(needed, down);
        let mut jointed = world(needed, down);
        let mut ids = Vec::new();
        for n in 0..BODIES {
            let at = [
                Fx::from_int((n % 4) as i32 * 2),
                Fx::from_int((n / 4) as i32 * 3),
                Fx::ZERO,
            ];
            let (kind, v) = match pick(seed, 0, n + 200, 9) {
                0 => (BodyKind3d::Static, Velocity3::default()),
                1 => (dynamic(false), some_velocity(plain.config(), seed, 0, n)),
                _ => (dynamic(true), some_velocity(plain.config(), seed, 0, n)),
            };
            let id = body(&mut plain, kind, at, v);
            assert_eq!(body(&mut jointed, kind, at, v), id);
            for w in [&mut plain, &mut jointed] {
                ball(w, id, Fx::ratio(1, 2), false);
            }
            ids.push((id, kind));
        }
        far_joint(&mut jointed);
        let mut asleep = [false; BODIES as usize];
        for tick in 1..=TICKS {
            let mut poked = None;
            if pick(seed, tick, 0, 4) == 0 {
                let (id, kind) = ids[pick(seed, tick, 1, ids.len() as u32) as usize];
                if kind != BodyKind3d::Static {
                    let v = some_velocity(plain.config(), seed, tick, 2);
                    plain.set_body_velocity(id, v);
                    jointed.set_body_velocity(id, v);
                    poked = Some(id);
                }
            }
            if tick == 80 {
                let (gone, _) = ids.remove(3);
                assert!(plain.remove_body(gone) && jointed.remove_body(gone));
            }
            plain.step_world();
            jointed.step_world();
            if plain.manifolds().is_empty() {
                free_ticks += 1;
            } else {
                touching_ticks += 1;
            }
            for &(id, _) in &ids {
                let at = format!("scene {seed}, tick {tick}, body {}", id.0);
                let state = plain.body_state(id).unwrap();
                assert_eq!(Some(state), jointed.body_state(id), "{at}");
                assert_eq!(count(&plain, id), count(&jointed, id), "{at}");
                let was = std::mem::replace(&mut asleep[id.0 as usize - 1], state.sleeping);
                fell_asleep += u32::from(state.sleeping && !was);
                woken_by_a_neighbour += u32::from(was && !state.sleeping && poked != Some(id));
            }
        }
    }
    // The scenes must reach all of it, or they would show nothing.
    assert!(free_ticks > 500, "{free_ticks} ticks without a contact");
    assert!(touching_ticks > 200, "{touching_ticks} with one");
    assert!(fell_asleep > 50, "{fell_asleep} fell asleep");
    assert!(woken_by_a_neighbour > 5, "{woken_by_a_neighbour} woken");
}
