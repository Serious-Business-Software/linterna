#![forbid(unsafe_code)]
use physics::*;
mod first;
#[global_allocator]
static ALLOC: &stats_alloc::StatsAlloc<std::alloc::System> = &stats_alloc::INSTRUMENTED_SYSTEM;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=performance)]
    fn now() -> f64;
}
fn fixture(count: usize, ccd: bool) -> Vec<PhysicsCommand> {
    let mut batch = Vec::new();
    for i in 0..count {
        let body = BodyId(i as u64 + 1);
        let pose = Pose {
            position: WorldPos::from_units(
                Fx::from_int((i % 32) as i32 * 4),
                Fx::from_int((i / 32) as i32 * 4),
            ),
            rotation: Angle(0),
        };
        let speed = if ccd { Fx::ZERO } else { Fx::ONE };
        batch.push(PhysicsCommand::InsertBody(
            body,
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd,
                    can_sleep: !ccd,
                },
                pose,
                velocity: Velocity {
                    linear: Vec2Fx::new(speed, Fx::ZERO),
                    angular: Fx::ZERO,
                },
            },
        ));
        batch.push(PhysicsCommand::InsertCollider(
            ColliderId(body.0),
            ColliderDef {
                body,
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(Fx::ONE, Fx::ONE),
                }),
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ));
    }
    batch
}
enum Motion {
    Idle,
    Convoy,
    Mixed,
    Turn,
    TurnWithWall,
    TurnOffset,
    TileMap,
    ConvoyWithWall,
    OffsetWall,
    MixedWithWall,
    Platform,
}
fn sample(count: usize, ccd: bool, motion: Motion) -> serde_json::Value {
    let factory = FixedFactory::default();
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..Default::default()
    };
    let mut world = factory.create(factory.id(), &config).unwrap();
    let mut batch = fixture(count, ccd);
    if matches!(motion, Motion::TileMap) {
        let id = BodyId(count as u64 + 1);
        let tile = TileCoord { x: 0, y: 8 };
        batch.push(PhysicsCommand::InsertBody(
            id,
            BodyDef {
                kind: BodyKind::Static,
                pose: Pose::default(),
                velocity: Velocity::default(),
            },
        ));
        batch.push(PhysicsCommand::InsertCollider(
            ColliderId(id.0),
            ColliderDef {
                body: id,
                local_pose: LocalPose::default(),
                shape: ColliderShape::TileMap {
                    bounds: TileRect {
                        min: tile,
                        size: [1, 1],
                    },
                    solid: vec![tile],
                },
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ));
    }
    if matches!(
        motion,
        Motion::Turn | Motion::TurnWithWall | Motion::TurnOffset
    ) {
        for command in &mut batch {
            if let PhysicsCommand::InsertBody(id, body) = command {
                if matches!(motion, Motion::TurnWithWall | Motion::TurnOffset)
                    && id.0 == count as u64
                {
                    body.kind = BodyKind::Static;
                } else {
                    body.velocity.angular = Fx::ONE;
                }
            }
        }
    }
    if matches!(motion, Motion::Convoy | Motion::Mixed) {
        for command in &mut batch {
            if let PhysicsCommand::InsertBody(id, body) = command {
                body.velocity.linear.x = if matches!(motion, Motion::Mixed) && id.0 % 2 == 0 {
                    Fx::ratio(7, 8)
                } else {
                    Fx::ONE
                };
            }
        }
    }
    if matches!(motion, Motion::OffsetWall | Motion::TurnOffset) {
        for command in &mut batch {
            if let PhysicsCommand::InsertCollider(id, def) = command
                && id.0 == count as u64
            {
                def.local_pose.offset.y = Fx::ONE;
            }
        }
    }
    let platform = matches!(motion, Motion::Platform);
    if platform
        || matches!(
            motion,
            Motion::ConvoyWithWall | Motion::MixedWithWall | Motion::OffsetWall
        )
    {
        for command in &mut batch {
            if let PhysicsCommand::InsertBody(id, body) = command {
                if id.0 == count as u64 {
                    body.kind = if platform {
                        BodyKind::Kinematic
                    } else {
                        BodyKind::Static
                    };
                    body.pose.position = WorldPos::from_units(Fx::ZERO, Fx::from_int(12));
                } else if !platform {
                    body.velocity.linear.x =
                        if matches!(motion, Motion::MixedWithWall) && id.0 % 2 == 0 {
                            Fx::ratio(7, 8)
                        } else {
                            Fx::ONE
                        };
                }
            }
        }
    }
    world.step(&batch).unwrap();
    // Commands bypass cached flight. Sleep-enabled drifters also bypass separate_batch.
    let commands = |tick: usize| {
        if platform {
            [PhysicsCommand::SetKinematicTarget(
                BodyId(count as u64),
                Pose {
                    position: WorldPos::from_units(
                        Fx::ratio((tick % 2) as i32, 16),
                        Fx::from_int(12),
                    ),
                    rotation: Angle(0),
                },
            )]
        } else {
            [PhysicsCommand::ApplyImpulse {
                body: BodyId(1),
                linear: Vec2Fx::ZERO,
                angular: Fx::ZERO,
            }]
        }
    };
    let mut times = [0u64; 100];
    for tick in 0..10 {
        world.step(&commands(tick)).unwrap();
    }
    let start = ALLOC.stats();
    for (tick, t) in times.iter_mut().enumerate() {
        let commands = commands(tick);
        #[cfg(target_arch = "wasm32")]
        let timer = now();
        #[cfg(not(target_arch = "wasm32"))]
        let timer = std::time::Instant::now();
        std::hint::black_box(world.step(&commands).unwrap());
        #[cfg(target_arch = "wasm32")]
        {
            *t = ((now() - timer) * 1e6).round() as u64;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            *t = timer.elapsed().as_nanos() as u64;
        }
    }
    let stats = ALLOC.stats() - start;
    times.sort_unstable();
    let state = world.snapshot().iter().fold(0u64, |acc, &b| {
        acc.wrapping_mul(257).wrapping_add(u64::from(b))
    });
    serde_json::json!({"median_ns":times[49],"p99_ns":times[98],"bytes":stats.bytes_allocated,"allocations":stats.allocations,"reallocations":stats.reallocations,"state":state.to_string()})
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn measure() -> String {
    let [gravity, fall] = first::first(false);
    let [rotation, spin] = first::first(true);
    serde_json::json!({
        "turn_offset": sample(65, true, Motion::TurnOffset),
        "offset": sample(65, true, Motion::OffsetWall),
        "wall_mixed": sample(65, true, Motion::MixedWithWall),
        "wall_convoy": sample(65, true, Motion::ConvoyWithWall),
        "platform": sample(65, true, Motion::Platform),
        "tile": sample(64, false, Motion::TileMap),
        "turn_wall": sample(33, true, Motion::TurnWithWall),
        "turn_ccd": sample(32, true, Motion::Turn),
        "convoy": sample(64, true, Motion::Convoy),
        "mixed": sample(64, true, Motion::Mixed),
        "idle_ccd": sample(128, true, Motion::Idle),
        "gravity": gravity, "fall": fall, "rotation": rotation, "spin": spin,
        "drift": sample(512, false, Motion::Idle)
    })
    .to_string()
}
