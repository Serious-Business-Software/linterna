//! A tick with commands may also skip the solver, if no simple shapes are near each other. It must do what a solved tick
//! does. Setting a body's velocity to what it is changes nothing, so such a tick must match a solved tick without
//! commands, and a restored world always solves its next tick without commands.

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

/// Body 1 never sleeps or is fixed. In most worlds the others differ from the plain kind in one way, `odd`, or in none.
fn commands(random: &mut Random, bodies: u64, middle: i64, odd: i64) -> Vec<PhysicsCommand> {
    let mut commands = Vec::new();
    for id in 1..=bodies {
        let is = |way: i64| odd == way && id % 2 == 0;
        let kind = if is(1) {
            [BodyKind::Static, BodyKind::Kinematic][random.within(0, 2) as usize]
        } else {
            BodyKind::Dynamic {
                mass: Fx::ONE,
                inertia: Fx::ONE,
                can_sleep: is(2),
                ccd: is(3),
            }
        };
        let moves = matches!(kind, BodyKind::Dynamic { .. });
        let slow = random.one_in(3);
        let velocity = if moves && !slow {
            Velocity {
                linear: Vec2Fx::new(random.fx(-6, 6), random.fx(-6, 6)),
                angular: [Fx::ZERO, random.fx(-2, 2)][random.within(0, 2) as usize],
            }
        } else {
            Velocity::default()
        };
        let form = random.within(0, 3);
        let size = Vec2Fx::new(Fx(random.within(6_554, 90_000) as i32), Fx::ONE);
        let shape = match form {
            0 => ConvexShape::Circle { radius: size.x },
            1 => ConvexShape::Aabb { half_extents: size },
            _ => ConvexShape::Box { half_extents: size },
        };
        let turned = if form == 2 && !random.one_in(4) {
            0
        } else {
            random.within(0, 1 << 32) as u32
        };
        let position =
            WorldPos::from_units(random.fx(middle - 12, middle + 12), random.fx(-12, 12));
        let pose = Pose {
            position,
            rotation: Angle(turned),
        };
        commands.push(PhysicsCommand::InsertBody(
            BodyId(id),
            BodyDef {
                kind,
                pose,
                velocity,
            },
        ));
        let offset = if odd == 4 {
            Vec2Fx::new(random.fx(-2, 2), Fx::ZERO)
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
                kind: if is(5) {
                    ColliderKind::Sensor
                } else {
                    ColliderKind::Solid
                },
            },
        ));
    }
    commands
}

#[test]
fn a_command_that_changes_nothing_moves_the_world_as_if_solved() {
    let mut random = Random(0xD1B5_4A32_D192_ED03);
    let (mut apart, mut near, mut refused) = (0, 0, 0);
    for case in 0..500 {
        let id = [fixed_backend_id(), fixed_backend_id_latest()][case % 2].clone();
        let mut config = PhysicsConfig::default();
        config.gravity = match random.within(0, 3) {
            0 => Vec2Fx::ZERO,
            1 => Vec2Fx::new(random.fx(-3, 3), random.fx(-3, 3)),
            _ => config.gravity,
        };
        if random.one_in(4) {
            config.limits.max_motion = Fx::ratio(1, 3);
        }
        // Some worlds lie where a chunk ends, and some where bodies soon leave the scene.
        let middle = [0, 1023, 16_371][random.within(0, 3) as usize];
        let bodies = random.within(1, 6) as u64;
        let odd = random.within(0, 7);
        let (mut edited, mut full) = (world(&id, &config), world(&id, &config));
        if edited
            .step(&commands(&mut random, bodies, middle, odd))
            .is_err()
        {
            continue;
        }
        for tick in 0..120 {
            let what = format!("case {case}, tick {tick}");
            let before = edited.snapshot();
            full.restore(&before).unwrap();
            let velocity = edited.body(BodyId(1)).unwrap().velocity;
            let same = [PhysicsCommand::SetVelocity(BodyId(1), velocity)];
            let (a, b) = (edited.step(&same), full.step(&[]));
            assert_eq!(a, b, "{what}");
            assert_eq!(edited.snapshot(), full.snapshot(), "{what}");
            match a {
                Ok(tick) if tick.solver.pairs_tested > 0 => near += 1,
                Ok(_) => apart += 1,
                Err(_) => {
                    assert_eq!(edited.snapshot(), before, "{what}");
                    refused += 1;
                    break;
                }
            }
        }
    }
    assert!(
        apart > 10_000 && near > 1_000 && refused > 20,
        "{apart} apart, {near} near, {refused} refused"
    );
}

/// Shapes that only touch already count as near. The gaps differ by the smallest step, so some close exactly.
#[test]
fn shapes_that_come_to_touch_are_seen_in_the_same_tick() {
    for upright in [false, true] {
        for gap in 0..12 {
            let config = PhysicsConfig {
                gravity: Vec2Fx::ZERO,
                ..PhysicsConfig::default()
            };
            let id = fixed_backend_id_latest();
            let (mut edited, mut full) = (world(&id, &config), world(&id, &config));
            let mut random = Random(7);
            let mut first = commands(&mut random, 2, 0, 0);
            for command in &mut first {
                match command {
                    PhysicsCommand::InsertBody(id, def) => {
                        let far = id.0 == 2;
                        // The first body moves five smallest steps in each tick.
                        let at = Fx(if far { (2 << 16) + 40 + gap } else { 0 });
                        let speed = Fx(if far { 0 } else { 320 });
                        let along = |by: Fx| match upright {
                            true => Vec2Fx::new(Fx::ZERO, by),
                            false => Vec2Fx::new(by, Fx::ZERO),
                        };
                        def.pose = Pose {
                            position: WorldPos::from_units(along(at).x, along(at).y),
                            rotation: Angle(0),
                        };
                        def.velocity = Velocity {
                            linear: along(speed),
                            angular: Fx::ZERO,
                        };
                    }
                    PhysicsCommand::InsertCollider(_, def) => {
                        let half_extents = Vec2Fx::new(Fx::ONE, Fx::ONE);
                        def.shape = ColliderShape::Convex(ConvexShape::Box { half_extents });
                    }
                    _ => {}
                }
            }
            edited.step(&first).unwrap();
            let mut met = None;
            for tick in 0..20 {
                full.restore(&edited.snapshot()).unwrap();
                let velocity = edited.body(BodyId(1)).unwrap().velocity;
                let same = [PhysicsCommand::SetVelocity(BodyId(1), velocity)];
                let (a, b) = (edited.step(&same).unwrap(), full.step(&[]).unwrap());
                assert_eq!(a, b, "gap {gap}, tick {tick}");
                assert_eq!(edited.snapshot(), full.snapshot(), "gap {gap}, tick {tick}");
                if a.solver.pairs_tested > 0 {
                    met = met.or(Some(tick));
                }
            }
            assert!(met.is_some_and(|tick| tick > 3), "gap {gap}: {met:?}");
        }
    }
}

/// The last contact ends in the tick of a command, which must still report it.
#[test]
fn a_command_that_ends_a_contact_reports_its_end() {
    for id in [fixed_backend_id(), fixed_backend_id_latest()] {
        let config = PhysicsConfig {
            gravity: Vec2Fx::ZERO,
            ..PhysicsConfig::default()
        };
        let mut world = world(&id, &config);
        let mut random = Random(7);
        let mut first = commands(&mut random, 2, 0, 0);
        for command in &mut first {
            match command {
                PhysicsCommand::InsertBody(id, def) => {
                    let x = Fx::ratio(19, 10).mul(Fx::from_int(id.0 as i32));
                    def.pose = Pose {
                        position: WorldPos::from_units(x, Fx::ZERO),
                        rotation: Angle(0),
                    };
                    def.velocity = Velocity::default();
                }
                PhysicsCommand::InsertCollider(_, def) => {
                    def.shape = ColliderShape::Convex(ConvexShape::Circle { radius: Fx::ONE });
                }
                _ => {}
            }
        }
        assert_eq!(world.step(&first).unwrap().contacts.len(), 1);
        let ended = world
            .step(&[PhysicsCommand::RemoveBody(BodyId(2))])
            .unwrap();
        let edges: Vec<_> = ended.contacts.iter().map(|event| event.edge).collect();
        assert_eq!(edges, [ContactEdge::End]);
    }
}
