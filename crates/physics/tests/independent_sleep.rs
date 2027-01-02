//! Bodies that touch nothing and hang on nothing count towards sleep each on its own. These tests hold that against
//! the rule worked out by hand, and against the same scene in a world where a joint far away is always there.

use physics::*;

const SCENES: u32 = 24;
const TICKS: u32 = 160;
const BODIES: u64 = 9;
const FAR_STATIC: u64 = 900;
const FAR_HANGING: u64 = 901;

fn world(needed: u32) -> (Box<dyn PhysicsBackend>, PhysicsConfig) {
    world_pulled(needed, Fx::ZERO)
}

fn world_pulled(needed: u32, down: Fx) -> (Box<dyn PhysicsBackend>, PhysicsConfig) {
    let mut config = PhysicsConfig {
        gravity: Vec2Fx::new(Fx::ZERO, down.neg()),
        ..PhysicsConfig::default()
    };
    config.sleep.consecutive_ticks = needed;
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    (registry.create(&id, &config).unwrap(), config)
}

fn insert(id: u64, kind: BodyKind, x: Fx, y: Fx, velocity: Velocity) -> PhysicsCommand {
    let pose = Pose {
        position: WorldPos::from_units(x, y),
        ..Pose::default()
    };
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose,
            velocity,
        },
    )
}

fn dynamic(can_sleep: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep,
    }
}

fn circle(id: u64) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(id),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Circle {
                radius: Fx::ONE.div(Fx::from_int(2)),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

/// A joint a long way off. It touches none of the scene, but no step of the world is then without joints.
fn far_joint() -> Vec<PhysicsCommand> {
    let far = Fx::from_int(60);
    vec![
        insert(FAR_STATIC, BodyKind::Static, far, far, Velocity::default()),
        insert(
            FAR_HANGING,
            dynamic(true),
            far,
            far.sub(Fx::ONE),
            Velocity::default(),
        ),
        PhysicsCommand::InsertJoint(
            JointId(1),
            JointDef {
                bodies: [BodyId(FAR_STATIC), BodyId(FAR_HANGING)],
                anchors: [Vec2Fx::ZERO, Vec2Fx::new(Fx::ZERO, Fx::ONE)],
                collide_connected: false,
                kind: JointKind::Revolute,
            },
        ),
    ]
}

fn pick(seed: u32, tick: u32, n: u32, below: u32) -> u32 {
    fixed::rand_below(fixed::rand(seed, tick, n, 77), below)
}

/// At rest, just under, at and just over the threshold, or fast enough to reach a neighbour.
fn some_velocity(config: &PhysicsConfig, seed: u32, tick: u32, n: u32) -> Velocity {
    let limit = config.sleep.linear_threshold.raw();
    let fast = Fx::from_int(3).raw();
    let x = [0, limit - 1, limit, limit + 1, fast, -fast][pick(seed, tick, n, 6) as usize];
    let turn = config.sleep.angular_threshold.raw();
    let angular = [0, 0, turn, -turn, turn + 1, -turn - 1][pick(seed, tick, n + 100, 6) as usize];
    Velocity {
        linear: Vec2Fx::new(Fx(x), Fx::ZERO),
        angular: Fx(angular),
    }
}

#[test]
fn a_lone_body_sleeps_on_the_tick_its_speed_has_been_low_long_enough() {
    for needed in [1, 2, 7, 30] {
        let (mut world, config) = world(needed);
        let (linear, angular) = (
            config.sleep.linear_threshold.raw(),
            config.sleep.angular_threshold.raw(),
        );
        // The velocity, whether the body may sleep, and whether it should.
        let cases = [
            (0, 0, true, true),
            (linear, 0, true, true),
            (-linear, angular, true, true),
            (linear + 1, 0, true, false),
            (0, -angular, true, true),
            (0, angular + 1, true, false),
            (0, -angular - 1, true, false),
            (0, 0, false, false),
        ];
        let velocity = |x: i32, turn: i32| Velocity {
            linear: Vec2Fx::new(Fx(x), Fx::ZERO),
            angular: Fx(turn),
        };
        let commands: Vec<_> = (1u64..)
            .zip(cases)
            .map(|(id, (x, turn, can, _))| {
                let y = Fx::from_int(id as i32 * 4);
                insert(id, dynamic(can), Fx::ZERO, y, velocity(x, turn))
            })
            .collect();
        world.step(&commands).unwrap();
        for tick in 1..=needed + 3 {
            for (id, (x, turn, _, sleeps)) in (1u64..).zip(cases) {
                let body = world.body(BodyId(id)).unwrap();
                let asleep = sleeps && tick >= needed;
                assert_eq!(body.sleeping, asleep, "body {id}, {tick} of {needed}");
                let want = if asleep {
                    Velocity::default()
                } else {
                    velocity(x, turn)
                };
                assert_eq!(body.velocity, want, "body {id}, {tick} of {needed}");
            }
            world.step(&[]).unwrap();
        }
    }
}

#[test]
fn scenes_go_the_same_way_with_a_joint_far_away() {
    let (mut free_ticks, mut touching_ticks) = (0, 0);
    let (mut fell_asleep, mut woken_by_a_neighbour) = (0, 0);
    for seed in 0..SCENES {
        let needed = [1, 4, 30][seed as usize % 3];
        // Half of them have a weak pull, which takes bodies over the threshold without a command.
        let down = Fx([0, 1536][seed as usize / 3 % 2]);
        let (mut plain, config) = world_pulled(needed, down);
        let (mut jointed, _) = world_pulled(needed, down);
        let mut commands = Vec::new();
        for id in 1..=BODIES {
            let n = id as u32;
            // Three rows of three, near enough for a fast one to run into the next.
            let x = Fx::from_int(((id - 1) % 3) as i32 * 2);
            let y = Fx::from_int(((id - 1) / 3) as i32 * 3);
            let kind = if pick(seed, 0, n + 200, 9) == 0 {
                BodyKind::Kinematic
            } else {
                dynamic(pick(seed, 0, n + 300, 6) != 0)
            };
            let velocity = if matches!(kind, BodyKind::Kinematic) {
                Velocity::default()
            } else {
                some_velocity(&config, seed, 0, n)
            };
            commands.push(insert(id, kind, x, y, velocity));
            commands.push(circle(id));
        }
        plain.step(&commands).unwrap();
        commands.extend(far_joint());
        jointed.step(&commands).unwrap();

        let mut asleep = [false; BODIES as usize];
        for tick in 1..TICKS {
            let mut commands = Vec::new();
            let mut poked = None;
            if pick(seed, tick, 0, 3) == 0 {
                let id = 1 + u64::from(pick(seed, tick, 1, BODIES as u32));
                let velocity = some_velocity(&config, seed, tick, 2);
                if plain.body(BodyId(id)).is_some() && pick(seed, 0, id as u32 + 200, 9) != 0 {
                    commands.push(PhysicsCommand::SetVelocity(BodyId(id), velocity));
                    poked = Some(id);
                }
            }
            if tick == 90 {
                commands.push(PhysicsCommand::RemoveBody(BodyId(5)));
                poked = None;
                commands.retain(|c| !matches!(c, PhysicsCommand::SetVelocity(..)));
            }
            let result = plain.step(&commands).unwrap();
            jointed.step(&commands).unwrap();
            let rows = result.solver.awake_rows + result.solver.sleeping_rows;
            if rows == 0 {
                free_ticks += 1;
            } else {
                touching_ticks += 1;
            }
            for id in 1..=BODIES {
                let state = plain.body(BodyId(id));
                assert_eq!(
                    state,
                    jointed.body(BodyId(id)),
                    "scene {seed}, tick {tick}, body {id}"
                );
                let now = state.is_some_and(|s| s.sleeping);
                let was = std::mem::replace(&mut asleep[id as usize - 1], now);
                fell_asleep += u32::from(now && !was);
                let woken = was && !now && state.is_some() && poked != Some(id);
                woken_by_a_neighbour += u32::from(woken);
            }
        }
    }
    // The scenes must reach all of it, or they would show nothing.
    assert!(free_ticks > 500, "{free_ticks} ticks without a contact");
    assert!(
        touching_ticks > 200,
        "{touching_ticks} ticks with a contact"
    );
    assert!(fell_asleep > 50, "{fell_asleep} fell asleep");
    assert!(
        woken_by_a_neighbour > 5,
        "{woken_by_a_neighbour} woken by a neighbour"
    );
}

#[test]
fn one_fast_tick_starts_the_count_again() {
    let (mut world, config) = world(10);
    let slow = Velocity::default();
    let fast = Velocity {
        linear: Vec2Fx::new(Fx(config.sleep.linear_threshold.raw() + 1), Fx::ZERO),
        ..Velocity::default()
    };
    let set = |velocity| PhysicsCommand::SetVelocity(BodyId(1), velocity);
    world
        .step(&[insert(1, dynamic(true), Fx::ZERO, Fx::ZERO, slow)])
        .unwrap();
    for _ in 1..9 {
        world.step(&[]).unwrap();
    }
    // Nine slow ticks, a fast one, then ten slow ones.
    world.step(&[set(fast)]).unwrap();
    world.step(&[set(slow)]).unwrap();
    for _ in 1..10 {
        assert!(!world.body(BodyId(1)).unwrap().sleeping);
        world.step(&[]).unwrap();
    }
    assert!(world.body(BodyId(1)).unwrap().sleeping);
}

/// In weak gravity a body is slow at first, then fast, and slow again once it has landed, and no command tells it so.
/// The slow ticks before the fall must not count towards the sleep after it.
#[test]
fn ticks_before_a_slow_fall_do_not_count_after_it() {
    let mut landed = 0;
    for gap in (40..=1000).step_by(60) {
        for pull in [800, 1536, 3000] {
            let (mut plain, config) = world_pulled(30, Fx(pull));
            let (mut jointed, _) = world_pulled(30, Fx(pull));
            let floor = Fx::from_int(-1);
            let still = Velocity::default();
            let mut commands = vec![
                insert(1, BodyKind::Static, Fx::ZERO, floor, still),
                circle(1),
                insert(2, dynamic(true), Fx::ZERO, Fx(gap), still),
                circle(2),
            ];
            plain.step(&commands).unwrap();
            commands.extend(far_joint());
            jointed.step(&commands).unwrap();
            let (mut count, mut before, mut fast) = (1, 0, false);
            for tick in 2..300 {
                plain.step(&[]).unwrap();
                jointed.step(&[]).unwrap();
                let body = plain.body(BodyId(2)).unwrap();
                let at = format!("gap {gap}, pull {pull}, tick {tick}");
                assert_eq!(Some(body), jointed.body(BodyId(2)), "{at}");
                let speed = body.velocity.linear.length_raw();
                if speed <= config.sleep.linear_threshold.raw() as u32 {
                    count += 1;
                } else {
                    before = before.max(count);
                    (count, fast) = (0, true);
                }
                assert_eq!(body.sleeping, count >= 30, "{at}: {count} slow ticks");
            }
            landed += u32::from(fast && before > 0 && count >= 30);
        }
    }
    assert!(landed > 10, "{landed} fell fast and then slept");
}

#[test]
fn a_restored_world_keeps_every_count() {
    let (mut world, _) = world(30);
    let commands: Vec<_> = (1u64..=6)
        .map(|id| {
            let at = Fx::from_int(id as i32 * 4);
            insert(id, dynamic(true), at, Fx::ZERO, Velocity::default())
        })
        .collect();
    for (tick, command) in commands.iter().enumerate() {
        world.step(std::slice::from_ref(command)).unwrap();
        for _ in 0..tick {
            world.step(&[]).unwrap();
        }
    }
    let (mut restored, _) = self::world(30);
    restored.restore(&world.snapshot()).unwrap();
    let mut asleep = 0;
    for _ in 0..40 {
        world.step(&[]).unwrap();
        restored.step(&[]).unwrap();
        assert_eq!(world.state_hash(), restored.state_hash());
        let now = (1..=6)
            .filter(|&id| world.body(BodyId(id)).unwrap().sleeping)
            .count();
        // They came in on different ticks, so they go to sleep one by one.
        assert!(now == asleep || now == asleep + 1);
        asleep = now;
    }
    assert_eq!(asleep, 6);
}
