//! Removing several bodies in one batch looks up their colliders, and only changed bodies are brought in line.
//! Worlds in which bodies and colliders come, go and come back must end up where they did when every removal
//! searched everything, so each revision's results are recorded here.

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

    fn tick(&mut self, world: &World, tick: &TickResult, bodies: &[u64]) {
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
        for &id in bodies {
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

const KEYED: u64 = 1 << 63;

/// The IDs that live in one world: numbered bodies count up, keyed ones come back.
struct Ids {
    live: Vec<u64>,
    next_body: u64,
    next_collider: u64,
}

impl Ids {
    fn insert(&mut self, random: &mut Random, id: u64, commands: &mut Vec<PhysicsCommand>) {
        let fixed = random.one_in(4);
        let kind = if fixed {
            BodyKind::Static
        } else {
            BodyKind::Dynamic {
                mass: Fx::ONE,
                inertia: Fx::ONE,
                can_sleep: random.one_in(2),
                ccd: false,
            }
        };
        let def = BodyDef {
            kind,
            pose: Pose {
                position: WorldPos::from_units(random.fx(-8, 8), random.fx(0, 8)),
                rotation: Angle(0),
            },
            velocity: Velocity::default(),
        };
        commands.push(PhysicsCommand::InsertBody(BodyId(id), def));
        for _ in 0..random.within(0, 4) {
            self.collider(random, id, commands);
        }
        self.live.push(id);
    }

    fn collider(&mut self, random: &mut Random, body: u64, commands: &mut Vec<PhysicsCommand>) {
        self.next_collider += 1;
        let keyed = if random.one_in(2) { KEYED } else { 0 };
        let def = ColliderDef {
            body: BodyId(body),
            local_pose: LocalPose {
                offset: Vec2Fx::new(random.fx(-1, 1), random.fx(-1, 1)),
                ..LocalPose::default()
            },
            shape: ColliderShape::Convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx::ONE, Fx::ratio(1, 2)),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        };
        let id = ColliderId(keyed | self.next_collider);
        commands.push(PhysicsCommand::InsertCollider(id, def));
    }
}

/// Runs 30 worlds in which bodies and colliders come and go, several at a time. Returns the hash of everything seen,
/// how many bodies were removed together with others, and how many refused batches left the world alone.
fn run(id: BackendId) -> (u64, u32, u32) {
    let mut random = Random(0xA076_1D64_78BD_642F);
    let mut seen = Seen(0xCBF2_9CE4_8422_2325);
    let (mut together, mut refused) = (0, 0);
    for case in 0..30 {
        let config = PhysicsConfig::default();
        let mut world: World = FixedFactory::new(id.clone()).create(&id, &config).unwrap();
        let mut ids = Ids {
            live: Vec::new(),
            next_body: 0,
            next_collider: 0,
        };
        for tick in 0..160 {
            let mut commands = Vec::new();
            if tick == 0 || random.one_in(12) {
                let kept = ids.live.clone();
                // A keyed collider may move to another body, and either body may go right after.
                for number in 1..=ids.next_collider {
                    let id = ColliderId(KEYED | number);
                    let moved = world.topology().unwrap().collider(id).cloned();
                    let Some(mut def) = moved.filter(|_| random.one_in(6)) else {
                        continue;
                    };
                    let to = random.within(0, ids.live.len() as i64) as usize;
                    def.body = BodyId(ids.live[to]);
                    commands.push(PhysicsCommand::RemoveCollider(id));
                    commands.push(PhysicsCommand::InsertCollider(id, def));
                }
                let gone = random.within(0, 5).min(ids.live.len() as i64);
                for _ in 0..gone {
                    let at = random.within(0, ids.live.len() as i64) as usize;
                    let old = ids.live.swap_remove(at);
                    // A collider may come to a body just before the body goes.
                    if random.one_in(3) {
                        ids.collider(&mut random, old, &mut commands);
                    }
                    commands.push(PhysicsCommand::RemoveBody(BodyId(old)));
                    // A keyed body may come back in the same batch, with colliders of its own.
                    if old & KEYED != 0 && random.one_in(2) {
                        ids.insert(&mut random, old, &mut commands);
                    }
                }
                together += u32::from(gone > 1) * gone as u32;
                for _ in 0..random.within(1, 5) {
                    ids.next_body += 1;
                    let keyed = if random.one_in(3) { KEYED } else { 0 };
                    let new = keyed | ids.next_body;
                    ids.insert(&mut random, new, &mut commands);
                }
                if random.one_in(8) {
                    commands.push(PhysicsCommand::RemoveBody(BodyId(u64::MAX)));
                    let before = world.snapshot();
                    world.step(&commands).unwrap_err();
                    assert_eq!(world.snapshot(), before, "case {case}, tick {tick}");
                    refused += 1;
                    ids.live = kept;
                    commands.clear();
                }
            }
            let result = world.step(&commands).unwrap();
            seen.tick(&world, &result, &ids.live);
            let topology = world.topology().unwrap();
            for number in 1..=ids.next_collider {
                for id in [ColliderId(number), ColliderId(KEYED | number)] {
                    let owner = topology.collider(id).map(|def| def.body);
                    assert!(owner.is_none_or(|body| topology.body(body).is_some()));
                    seen.add(owner.map_or(-1, |body| body.0 as i64));
                }
            }
        }
    }
    (seen.0, together, refused)
}

#[test]
fn bodies_come_and_go_together_as_they_did_one_by_one() {
    let runs = [fixed_backend_id(), fixed_backend_id_latest()].map(run);
    assert_eq!(
        runs.map(|(seen, _, _)| seen),
        [0x0F06_8C01_2B3E_D887, 0xE0C1_641E_0C7B_638F],
        "recorded when each removal searched all colliders: {runs:#x?}"
    );
    for (_, together, refused) in runs {
        assert!(together > 400 && refused > 20, "{together} {refused}");
    }
}
