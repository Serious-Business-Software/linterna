#![forbid(unsafe_code)]
use fixed::*;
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
fn sample<T>(cases: &[T], mut operation: impl FnMut(&T) -> i32) -> serde_json::Value {
    let mut times = [0u64; 100];
    let mut state = 0u32;
    let mut work = || {
        for case in std::hint::black_box(cases) {
            let value = std::hint::black_box(operation(case));
            state = state.rotate_left(5).wrapping_add(value as u32);
        }
    };
    for _ in 0..10 {
        work();
    }
    let start = ALLOC.stats();
    for t in &mut times {
        #[cfg(target_arch = "wasm32")]
        let timer = now();
        #[cfg(not(target_arch = "wasm32"))]
        let timer = std::time::Instant::now();
        work();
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
    serde_json::json!({"median_ns":times[49],"p99_ns":times[98],"bytes":stats.bytes_allocated,"allocations":stats.allocations,"reallocations":stats.reallocations,"state":state})
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn measure() -> String {
    let mut rays = Vec::new();
    let mut joints = Vec::new();
    let mut nearby = Vec::new();
    let mut seed = 73u32;
    let mut next = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed
    };
    let bounds = Aabb3 {
        min: Vec3Fx::new(Fx(-65536), Fx(-65536), Fx(-65536)),
        max: Vec3Fx::new(Fx::ONE, Fx::ONE, Fx::ONE),
    };
    for _ in 0..2048 {
        let origin = Vec3Fx::new(Fx::from_int(-3), Fx::ZERO, Fx::ZERO);
        let dir = Vec3Fx::new(
            Fx::ONE,
            Fx((next() as i32) >> 16),
            Fx((next() as i32) >> 16),
        );
        rays.push(Ray3::new(origin, dir, Fx::from_int(10)).unwrap());
        let mut rot = || QuatFx::from_yaw_pitch_roll(Angle(next()), Angle(next()), Angle(next()));
        joints.push((rot(), rot(), Fx((next() >> 16) as i32)));
    }
    // Neighbouring keys of a slowly turning joint, spanning a full turn.
    for i in 0..2048u32 {
        let angle = Angle(i << 21);
        let a = QuatFx::from_axis_angle(Vec3Fx::Y, angle);
        let b = QuatFx::from_axis_angle(Vec3Fx::Y, angle.wrapping_add(Angle(1 << 21)));
        nearby.push((a, b, Fx((i << 5) as i32)));
    }
    let hits = sample(&rays, |ray| {
        ray.intersect_aabb(bounds)
            .map_or(-1, |h| h.toi.raw() ^ h.point.y.raw() ^ h.point.z.raw())
    });
    let interpolate = |&(a, b, t): &(QuatFx, QuatFx, Fx)| {
        a.slerp(b, t)
            .components_q30()
            .into_iter()
            .fold(0, |x, y| x ^ y)
    };
    let blend = sample(&joints, interpolate);
    let close = sample(&nearby, interpolate);
    serde_json::json!({"rays":hits,"joints":blend,"nearby":close}).to_string()
}
