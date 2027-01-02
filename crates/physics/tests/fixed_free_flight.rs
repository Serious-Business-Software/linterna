//! Bodies that no force moves and that cannot meet yet skip the solver. They must move as if it had run.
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
}

fn empty() -> World {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    FixedFactory::default()
        .create(&fixed_backend_id(), &config)
        .unwrap()
}

fn moving(linear: Vec2Fx) -> Velocity {
    Velocity {
        linear,
        angular: Fx::ZERO,
    }
}

fn body(id: u64, at: [Fx; 2], turned: u32, linear: Vec2Fx, can_sleep: bool) -> PhysicsCommand {
    let def = BodyDef {
        kind: BodyKind::Dynamic {
            mass: Fx::ONE,
            inertia: Fx::ONE,
            can_sleep,
            ccd: false,
        },
        pose: Pose {
            position: WorldPos::from_units(at[0], at[1]),
            rotation: Angle(turned),
        },
        velocity: moving(linear),
    };
    PhysicsCommand::InsertBody(BodyId(id), def)
}

fn shape(id: u64, body: u64, shape: ConvexShape, kind: ColliderKind) -> PhysicsCommand {
    let def = ColliderDef {
        body: BodyId(body),
        local_pose: LocalPose::default(),
        shape: ColliderShape::Convex(shape),
        filter: CollisionFilter::ALL,
        material: Material::default(),
        kind,
    };
    PhysicsCommand::InsertCollider(ColliderId(id), def)
}

/// Steps `world` and a copy that solves every tick. Returns whether shapes were near each other, or nothing when both
/// refuse the tick.
fn same_step(
    world: &mut World,
    full: &mut World,
    commands: &[PhysicsCommand],
    what: &str,
) -> Option<bool> {
    let before = world.snapshot();
    full.restore(&before).unwrap();
    let (a, b) = (world.step(commands), full.step(commands));
    assert_eq!(a, b, "{what}");
    assert_eq!(world.snapshot(), full.snapshot(), "{what}");
    match a {
        Ok(tick) => Some(tick.solver.pairs_tested > 0),
        Err(_) => {
            assert_eq!(world.snapshot(), before, "{what}");
            None
        }
    }
}

#[test]
fn random_worlds_move_as_if_solved() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let (mut apart, mut near) = (0, 0);
    for case in 0..120 {
        let (mut world, mut full) = (empty(), empty());
        let bodies = random.within(2, 9) as u64;
        // Some worlds lie where a chunk ends, and some where bodies soon leave the scene.
        let middle = [0, 1023, 16_340][random.within(0, 3) as usize];
        let wide = [8, 40][random.within(0, 2) as usize];
        let mut commands = Vec::new();
        for id in 1..=bodies {
            let at = [
                random.fx(middle - wide, middle + wide),
                random.fx(-wide, wide),
            ];
            let linear = match random.within(0, 4) {
                0 => Vec2Fx::new(Fx::from_int(2), Fx::ZERO),
                1 => Vec2Fx::new(Fx(random.within(-900, 900) as i32), Fx::ZERO),
                _ => Vec2Fx::new(random.fx(-8, 8), random.fx(-8, 8)),
            };
            let turned = random.within(0, 1 << 32) as u32;
            let size = Fx(random.within(6_554, 72_090) as i32);
            let form = if random.within(0, 2) == 0 {
                ConvexShape::Circle { radius: size }
            } else {
                ConvexShape::Box {
                    half_extents: Vec2Fx::new(size, Fx::ONE),
                }
            };
            let kind = match random.within(0, 6) {
                0 => ColliderKind::Sensor,
                _ => ColliderKind::Solid,
            };
            commands.push(body(id, at, turned, linear, random.within(0, 2) == 0));
            commands.push(shape(id, id, form, kind));
        }
        world.step(&commands).unwrap();
        for tick in 0..150 {
            let id = BodyId(random.within(1, bodies as i64 + 1) as u64);
            let turn = moving(Vec2Fx::new(random.fx(-8, 8), random.fx(-8, 8)));
            let changes = [PhysicsCommand::SetVelocity(id, turn)];
            let changes = if random.within(0, 60) == 0 {
                &changes[..]
            } else {
                &[]
            };
            let what = format!("case {case}, tick {tick}");
            match same_step(&mut world, &mut full, changes, &what) {
                Some(true) => near += 1,
                Some(false) => apart += 1,
                None => break,
            }
        }
    }
    assert!(apart > 5_000 && near > 1_000, "{apart} apart, {near} near");
}

/// Shapes that only touch already count as near. The gaps differ by the smallest step, so some close exactly.
#[test]
fn shapes_that_come_to_touch_are_seen_in_the_same_tick() {
    for upright in [false, true] {
        for gap in 900..917 {
            let (mut world, mut full) = (empty(), empty());
            let along = |by: Fx, across: Fx| {
                if upright {
                    Vec2Fx::new(across, by)
                } else {
                    Vec2Fx::new(by, across)
                }
            };
            let half = Vec2Fx::new(Fx::ONE, Fx::ONE);
            let square = || ConvexShape::Box { half_extents: half };
            let (from, to) = (
                along(Fx::ZERO, Fx::ZERO),
                along(Fx((2 << 16) + gap), Fx::ZERO),
            );
            let (fast, slow) = (Fx(300_480), Fx(300_000));
            world
                .step(&[
                    body(1, [from.x, from.y], 0, along(fast, Fx::ZERO), false),
                    shape(1, 1, square(), ColliderKind::Solid),
                    body(2, [to.x, to.y], 0, along(slow, Fx::ZERO), false),
                    shape(2, 2, square(), ColliderKind::Solid),
                ])
                .unwrap();
            let mut first = None;
            for tick in 0..140 {
                let what = format!("gap {gap}, tick {tick}");
                if same_step(&mut world, &mut full, &[], &what) == Some(true) {
                    first = first.or(Some(tick));
                }
            }
            assert!(first.is_some_and(|tick| tick > 90), "gap {gap}: {first:?}");
        }
    }
}
