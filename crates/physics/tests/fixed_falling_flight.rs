//! Bodies that fall or turn together, and cannot meet, skip the solver. They must move as if it had run.
//! Restoring a world makes its next tick a full one, so a world restored before every tick is the one to match.

use physics::*;

type World = Box<dyn PhysicsBackend>;

struct Random(u64);

impl Random {
    /// A number from `low` to just below `high`.
    fn within(&mut self, low: i64, high: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (self.0 >> 20) as i64 % (high - low)
    }

    fn fx(&mut self, low: i64, high: i64) -> Fx {
        Fx(self.within(low << 16, high << 16) as i32)
    }

    fn one_in(&mut self, n: i64) -> bool {
        self.within(0, n) == 0
    }
}

fn world(id: &BackendId, config: &PhysicsConfig) -> World {
    FixedFactory::new(id.clone()).create(id, config).unwrap()
}

fn commands(random: &mut Random, bodies: u64, middle: i64, sleeps: bool) -> Vec<PhysicsCommand> {
    let together = Vec2Fx::new(random.fx(-5, 5), random.fx(-5, 8));
    let wide = [10, 40][random.within(0, 2) as usize];
    // Sometimes one body is a little faster than the others, or much faster.
    let odd_one = [Fx::ZERO, Fx::ZERO, Fx(1), random.fx(-4, 4)][random.within(0, 4) as usize];
    let mut commands = Vec::new();
    for id in 1..=bodies {
        let at = [
            random.fx(middle - wide, middle + wide),
            random.fx(-wide, wide),
        ];
        let linear = if id == bodies {
            together.add(Vec2Fx::new(odd_one, Fx::ZERO))
        } else {
            together
        };
        let angular = match random.within(0, 3) {
            0 => Fx::ZERO,
            _ => random.fx(-3, 3),
        };
        let kind = BodyKind::Dynamic {
            mass: Fx::ONE,
            inertia: Fx::ONE,
            can_sleep: sleeps && random.one_in(2),
            ccd: false,
        };
        let pose = Pose {
            position: WorldPos::from_units(at[0], at[1]),
            rotation: Angle(random.within(0, 1 << 32) as u32),
        };
        let velocity = Velocity { linear, angular };
        commands.push(PhysicsCommand::InsertBody(
            BodyId(id),
            BodyDef {
                kind,
                pose,
                velocity,
            },
        ));
        let size = Fx(random.within(6_554, 90_000) as i32);
        let shape = match random.within(0, 8) {
            0 => ConvexShape::Capsule {
                half_segment: size,
                radius: Fx::ratio(1, 2),
            },
            1 | 2 => ConvexShape::Circle { radius: size },
            _ => ConvexShape::Box {
                half_extents: Vec2Fx::new(size, Fx::ONE),
            },
        };
        let offset = if random.one_in(3) {
            Vec2Fx::new(random.fx(-2, 2), random.fx(-2, 2))
        } else {
            Vec2Fx::ZERO
        };
        commands.push(PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                body: BodyId(id),
                local_pose: LocalPose {
                    offset,
                    ..LocalPose::default()
                },
                shape: ColliderShape::Convex(shape),
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ));
    }
    commands
}

#[test]
fn falling_and_turning_worlds_move_as_if_solved() {
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    let (mut apart, mut near, mut refused) = (0, 0, 0);
    for case in 0..240 {
        let id = [fixed_backend_id(), fixed_backend_id_latest()][case % 2].clone();
        let mut config = PhysicsConfig::default();
        config.gravity = match random.within(0, 4) {
            0 => Vec2Fx::ZERO,
            1 => Vec2Fx::new(random.fx(-9, 9), random.fx(-9, 9)),
            2 => Vec2Fx::new(Fx(random.within(-40, 40) as i32), Fx(-1)),
            _ => config.gravity,
        };
        if random.one_in(4) {
            config.limits.max_motion = Fx::ratio(1, 3);
        }
        let (mut fast, mut full) = (world(&id, &config), world(&id, &config));
        let bodies = random.within(1, 7) as u64;
        // Some worlds lie where a chunk ends, and some where bodies soon leave the scene.
        let middle = [0, 1023, 16_372][random.within(0, 3) as usize];
        let sleeps = random.one_in(5);
        let first = commands(&mut random, bodies, middle, sleeps);
        if fast.step(&first).is_err() {
            continue;
        }
        for tick in 0..240 {
            let turn = Velocity {
                linear: Vec2Fx::new(random.fx(-5, 5), random.fx(-5, 5)),
                angular: random.fx(-2, 2),
            };
            let body = BodyId(random.within(1, bodies as i64 + 1) as u64);
            let change = [PhysicsCommand::SetVelocity(body, turn)];
            let changes = if random.one_in(200) { &change[..] } else { &[] };
            let what = format!("case {case}, tick {tick}");
            let before = fast.snapshot();
            full.restore(&before).unwrap();
            let (a, b) = (fast.step(changes), full.step(changes));
            assert_eq!(a, b, "{what}");
            assert_eq!(fast.snapshot(), full.snapshot(), "{what}");
            match a {
                Ok(tick) if tick.solver.pairs_tested > 0 => near += 1,
                Ok(_) => apart += 1,
                Err(_) => {
                    assert_eq!(fast.snapshot(), before, "{what}");
                    refused += 1;
                    break;
                }
            }
        }
    }
    assert!(
        apart > 10_000 && near > 1_000 && refused > 4,
        "{apart} apart, {near} near, {refused} refused"
    );
}

/// Long boxes that turn while they come closer. Upright they are narrow, so only a full turn shows how near they are.
#[test]
fn long_boxes_that_turn_and_come_closer_meet_in_the_same_tick() {
    for speed in 1..12 {
        let config = PhysicsConfig {
            gravity: Vec2Fx::ZERO,
            ..PhysicsConfig::default()
        };
        let id = fixed_backend_id_latest();
        let (mut fast, mut full) = (world(&id, &config), world(&id, &config));
        let mut commands = Vec::new();
        for (id, x, linear) in [(1, 0, 0), (2, 11, -speed)] {
            commands.push(PhysicsCommand::InsertBody(
                BodyId(id),
                BodyDef {
                    kind: BodyKind::Dynamic {
                        mass: Fx::ONE,
                        inertia: Fx::ONE,
                        can_sleep: false,
                        ccd: false,
                    },
                    pose: Pose {
                        position: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
                        rotation: Angle(0),
                    },
                    velocity: Velocity {
                        linear: Vec2Fx::new(Fx::from_int(linear), Fx::ZERO),
                        angular: Fx::ratio(3, 10),
                    },
                },
            ));
            commands.push(PhysicsCommand::InsertCollider(
                ColliderId(id),
                ColliderDef {
                    body: BodyId(id),
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::Convex(ConvexShape::Box {
                        half_extents: Vec2Fx::new(Fx::ratio(1, 5), Fx::from_int(3)),
                    }),
                    filter: CollisionFilter::ALL,
                    material: Material::default(),
                    kind: ColliderKind::Solid,
                },
            ));
        }
        fast.step(&commands).unwrap();
        for tick in 0..600 / speed {
            full.restore(&fast.snapshot()).unwrap();
            let what = format!("speed {speed}, tick {tick}");
            assert_eq!(fast.step(&[]), full.step(&[]), "{what}");
            assert_eq!(fast.snapshot(), full.snapshot(), "{what}");
        }
    }
}
