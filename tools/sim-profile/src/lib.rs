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
use sim::{CpuSim, Simulator, Threads};
const DENSE: &str = include_str!("../../../scenarios/clump-1m.json");
const SPARSE: &str = include_str!("../../../scenarios/swarm-100k.json");
fn sample(text: &str, count: u32, ticks: usize, threads: Threads) -> serde_json::Value {
    let mut scenario = sim::load_scenario(text).unwrap();
    scenario.capacity = count;
    let mut world = CpuSim::new(&scenario.validate().unwrap(), threads);
    let mut times = vec![0u64; ticks];
    let mut hash = 0u64;
    for i in 0..3 {
        world.tick(scenario.input_at(i));
    }
    let start = ALLOC.stats();
    for t in &mut times {
        let input = scenario.input_at(world.tick_index());
        #[cfg(target_arch = "wasm32")]
        let timer = now();
        #[cfg(not(target_arch = "wasm32"))]
        let timer = std::time::Instant::now();
        let h = world.tick(input);
        #[cfg(target_arch = "wasm32")]
        {
            *t = ((now() - timer) * 1e6).round() as u64;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            *t = timer.elapsed().as_nanos() as u64;
        }
        hash = hash.wrapping_mul(257) ^ ((u64::from(h.a) << 32) | u64::from(h.b));
    }
    let stats = ALLOC.stats() - start;
    times.sort_unstable();
    serde_json::json!({"median_ns":times[ticks/2],"p99_ns":times[ticks-1],"bytes":stats.bytes_allocated,"allocations":stats.allocations,"state":hash.to_string()})
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn measure() -> String {
    serde_json::json!({"dense":sample(DENSE,16384,32,Threads::Single),"sparse":sample(SPARSE,16384,32,Threads::Single)}).to_string()
}
#[cfg(not(target_arch = "wasm32"))]
pub fn large() -> String {
    serde_json::json!({"single":sample(DENSE,1000000,12,Threads::Single),"multi":sample(DENSE,1000000,12,Threads::Multi)}).to_string()
}
