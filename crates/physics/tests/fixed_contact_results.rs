//! Contacts that changed nothing are not solved again. Piles, slides and joints must end up exactly where they did when
//! every row was solved in every pass, so each revision's results are recorded here.
//! Restoring a world makes its next tick a full one, so a world restored before every tick must match too.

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

/// A running hash of what a game can see.
struct Seen(u64);

impl Seen {
    fn add(&mut self, value: i64) {
        for byte in value.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
        }
    }

    fn vec(&mut self, value: Vec2Fx) {
        self.add(i64::from(value.x.raw()));
        self.add(i64::from(value.y.raw()));
    }

    fn tick(&mut self, world: &World, tick: &TickResult, bodies: u64) {
        for event in &tick.contacts {
            self.add(event.pair[0].0 as i64);
            self.add(event.pair[1].0 as i64);
            self.add(i64::from(event.edge == ContactEdge::Begin));
            self.vec(event.normal.unwrap_or_default());
        }
        for count in [
            tick.solver.awake_rows,
            tick.solver.sleeping_rows,
            tick.solver.solved_rows,
            tick.solver.pairs_tested,
        ] {
            self.add(i64::from(count));
        }
        for id in 1..=bodies {
            let Some(body) = world.body(BodyId(id)) else {
                continue;
            };
            let at = body.pose.position;
            for axis in 0..2 {
                self.add(i64::from(at.chunk[axis]));
                self.add(i64::from(at.local[axis].raw()));
            }
            self.add(i64::from(body.pose.rotation.0));
            self.vec(body.velocity.linear);
            self.add(i64::from(body.velocity.angular.raw()));
            self.add(i64::from(body.sleeping));
        }
    }
}

fn body(id: u64, kind: BodyKind, at: [Fx; 2], turned: u32, linear: Vec2Fx) -> PhysicsCommand {
    let def = BodyDef {
        kind,
        pose: Pose {
            position: WorldPos::from_units(at[0], at[1]),
            rotation: Angle(turned),
        },
        velocity: Velocity {
            linear,
            angular: Fx::ZERO,
        },
    };
    PhysicsCommand::InsertBody(BodyId(id), def)
}

fn shape(id: u64, shape: ConvexShape, material: Material) -> PhysicsCommand {
    let def = ColliderDef {
        body: BodyId(id),
        local_pose: LocalPose::default(),
        shape: ColliderShape::Convex(shape),
        filter: CollisionFilter::ALL,
        material,
        kind: ColliderKind::Solid,
    };
    PhysicsCommand::InsertCollider(ColliderId(id), def)
}

/// A floor, two walls and a pile of boxes and circles, some of them joined. The first body is the floor.
/// A calm pile is of upright boxes that never sleep, so its contacts come to rest and are still solved.
fn pile(random: &mut Random, bodies: u64, calm: bool) -> Vec<PhysicsCommand> {
    let friction = [Fx::ZERO, Fx::ratio(1, 2)][random.within(0, 2) as usize];
    let mut commands = Vec::new();
    for (id, x, y, wide, high) in [(1, 0, -1, 20, 1), (2, -12, 8, 1, 10), (3, 12, 8, 1, 10)] {
        let at = [Fx::from_int(x), Fx::from_int(y)];
        commands.push(body(id, BodyKind::Static, at, 0, Vec2Fx::ZERO));
        let half_extents = Vec2Fx::new(Fx::from_int(wide), Fx::from_int(high));
        let material = Material {
            friction,
            restitution: Fx::ZERO,
        };
        commands.push(shape(id, ConvexShape::Box { half_extents }, material));
    }
    for id in 4..=bodies {
        let column = (id % 4) as i32 * 4 - 6;
        let at = [
            Fx::from_int(column).add(Fx(random.within(-20_000, 20_000) as i32)),
            Fx::from_int((id / 4) as i32 * 2),
        ];
        let kind = BodyKind::Dynamic {
            mass: Fx::ONE,
            inertia: Fx::ONE,
            can_sleep: random.one_in(2) && !calm,
            ccd: false,
        };
        let turned = if random.one_in(3) && !calm {
            random.within(0, 1 << 32) as u32
        } else {
            0
        };
        let linear = if random.one_in(3) && !calm {
            Vec2Fx::new(random.fx(-4, 4), Fx::ZERO)
        } else {
            Vec2Fx::ZERO
        };
        commands.push(body(id, kind, at, turned, linear));
        let size = Fx(random.within(32_768, 65_536) as i32);
        let form = match random.within(0, 4) {
            0 if !calm => ConvexShape::Circle { radius: size },
            _ => ConvexShape::Box {
                half_extents: Vec2Fx::new(size, Fx::ratio(3, 4)),
            },
        };
        let bounce = random.within(0, 3) as usize * usize::from(!calm);
        let restitution = [Fx::ZERO, Fx::ZERO, Fx::ratio(3, 10)][bounce];
        commands.push(shape(
            id,
            form,
            Material {
                friction,
                restitution,
            },
        ));
    }
    if random.one_in(3) && !calm {
        let joint = JointDef {
            bodies: [BodyId(4), BodyId(5)],
            anchors: [Vec2Fx::ZERO; 2],
            collide_connected: true,
            kind: JointKind::Distance {
                length: Fx::from_int(4),
            },
        };
        commands.push(PhysicsCommand::InsertJoint(JointId(1), joint));
    }
    commands
}

/// Runs 24 piles. Returns the hash of everything seen, and in how many ticks with contacts nothing moved.
fn run(id: BackendId) -> (u64, u32) {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut seen = Seen(0xCBF2_9CE4_8422_2325);
    let mut still = 0;
    for case in 0..24 {
        let config = PhysicsConfig::default();
        let create = || FixedFactory::new(id.clone()).create(&id, &config).unwrap();
        let (mut world, mut full): (World, World) = (create(), create());
        let bodies = random.within(5, 16) as u64;
        let first = world
            .step(&pile(&mut random, bodies, case % 2 == 0))
            .unwrap();
        seen.tick(&world, &first, bodies);
        for tick in 0..240 {
            let id = BodyId(random.within(4, bodies as i64 + 1) as u64);
            let changes = match random.within(0, 160) {
                0 => vec![PhysicsCommand::SetVelocity(
                    id,
                    Velocity {
                        linear: Vec2Fx::new(random.fx(-3, 3), random.fx(0, 5)),
                        angular: Fx::ZERO,
                    },
                )],
                1 if world.body(BodyId(3)).is_some() => vec![PhysicsCommand::RemoveBody(BodyId(3))],
                _ => Vec::new(),
            };
            let what = format!("case {case}, tick {tick}");
            let places = |world: &World| {
                (1..=bodies)
                    .map(|id| world.body(BodyId(id)))
                    .collect::<Vec<_>>()
            };
            let before = places(&world);
            full.restore(&world.snapshot()).unwrap();
            let (a, b) = (world.step(&changes), full.step(&changes));
            assert_eq!(a, b, "{what}");
            assert_eq!(world.snapshot(), full.snapshot(), "{what}");
            let a = a.unwrap();
            still += u32::from(a.solver.awake_rows > 0 && places(&world) == before);
            seen.tick(&world, &a, bodies);
        }
    }
    (seen.0, still)
}

#[test]
fn piles_end_where_they_did_when_every_row_was_solved() {
    let runs = [fixed_backend_id(), fixed_backend_id_latest()].map(run);
    assert_eq!(
        runs.map(|(seen, _)| seen),
        [0x8CE2_CD92_99C6_FA9D, 0x6569_B76A_9349_F7A8],
        "recorded before rows were skipped: {runs:#x?}"
    );
    for (_, still) in runs {
        assert!(still > 300, "{still} ticks at rest");
    }
}
