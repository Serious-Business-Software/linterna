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
fn sample(
    count: usize,
    ccd: bool,
    moving: bool,
    varied: bool,
    rotating: bool,
) -> serde_json::Value {
    let factory = FixedFactory::default();
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..Default::default()
    };
    let mut world = factory.create(factory.id(), &config).unwrap();
    let mut batch = fixture(count, ccd);
    if rotating {
        for command in &mut batch {
            if let PhysicsCommand::InsertBody(_, body) = command {
                body.velocity.angular = Fx::ONE;
            }
        }
    }
    if moving {
        for command in &mut batch {
            if let PhysicsCommand::InsertBody(id, body) = command {
                body.velocity.linear.x = if varied && id.0 % 2 == 0 {
                    Fx::ratio(7, 8)
                } else {
                    Fx::ONE
                };
            }
        }
    }
    world.step(&batch).unwrap();
    // Commands bypass cached flight. Sleep-enabled drifters also bypass separate_batch.
    let commands = [PhysicsCommand::ApplyImpulse {
        body: BodyId(1),
        linear: Vec2Fx::ZERO,
        angular: Fx::ZERO,
    }];
    let mut times = [0u64; 100];
    for _ in 0..10 {
        world.step(&commands).unwrap();
    }
    let start = ALLOC.stats();
    for t in &mut times {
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
    serde_json::json!({"turn_ccd":sample(32,true,false,false,true),"convoy":sample(64,true,true,false,false),"mixed":sample(64,true,true,true,false),"idle_ccd":sample(128,true,false,false,false),"gravity":gravity,"fall":fall,"rotation":rotation,"spin":spin,"drift":sample(512,false,false,false,false)}).to_string()
}
