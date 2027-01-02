#![forbid(unsafe_code)]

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
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use physics3d::*;
fn world(count: i32, shuffled: bool) -> (FixedPhysics3d, Vec<Body3dId>) {
    let mut cfg = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
    cfg.gravity = Vec3Fx::ZERO;
    let mut w = FixedPhysics3d::new(cfg);
    let mut last = Vec::new();
    for i in 0..count {
        let i = if shuffled { (i * 73) % count } else { i };
        let body = w.add_body(Body3dDef {
            kind: BodyKind3d::Dynamic {
                mass: Fx::ONE,
                can_sleep: false,
                ccd: false,
            },
            pose: Pose3 {
                position: WorldPos3::from_units(
                    Fx::from_int(8 * (i % 64)),
                    Fx::ZERO,
                    Fx::from_int(8 * (i / 64)),
                ),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3 {
                linear: Vec3Fx::X * Fx::ONE,
                angular: Vec3Fx::ZERO,
            },
        });
        w.add_collider(Collider3dDef {
            body,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(geom3d::Convex3::Box3 {
                half_extents: Vec3Fx::splat(Fx::ONE),
            }),
            filter: CollisionFilter::ALL,
            friction: Fx::ONE,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();
        last.push(body);
    }
    (w, last)
}

fn sample(count: i32, shuffled: bool) -> serde_json::Value {
    let (mut world, _) = world(count, shuffled);
    let mut times = [0u64; 100];
    for _ in 0..10 {
        world.step_world();
    }
    let start = ALLOC.stats();
    for t in &mut times {
        #[cfg(target_arch = "wasm32")]
        let timer = now();
        #[cfg(not(target_arch = "wasm32"))]
        let timer = std::time::Instant::now();
        std::hint::black_box(world.step_world());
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
    let mut h = game::StateHasher::new();
    world.hash_world(&mut h);
    let state = format!("{:?}", h.finish());
    serde_json::json!({"median_ns":times[49],"p99_ns":times[98],"bytes":stats.bytes_allocated,"allocations":stats.allocations,"reallocations":stats.reallocations,"state":state.to_string()})
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn measure() -> String {
    serde_json::json!({"permuted":sample(1024,true),"ordered":sample(1024,false),"scattered":sample(128,true),"small":sample(128,false)}).to_string()
}
