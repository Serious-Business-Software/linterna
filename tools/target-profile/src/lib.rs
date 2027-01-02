#![forbid(unsafe_code)]
//! Host allocation probe. The display sink borrows rows without allocating. Saves stay in memory.
use handheld::{
    Buttons, CrankReading, Device, Files, RowSpans, pretend::Folder, render_mono::Frame,
};
use stats_alloc::{INSTRUMENTED_SYSTEM, StatsAlloc};

#[global_allocator]
static ALLOC: &StatsAlloc<std::alloc::System> = &INSTRUMENTED_SYSTEM;

// Pretend::show copies each changed row into its own Vec, which would
// charge the test fixture's display allocations to the game.
#[derive(Default)]
struct Sink {
    clock: u64,
    crank: Option<CrankReading>,
    folder: Folder,
    shows: u32,
    #[cfg(feature = "fishing")]
    action: bool,
}
impl Device for Sink {
    fn now_micros(&mut self) -> u64 {
        self.clock
    }
    fn unix_millis(&mut self) -> u64 {
        0
    }
    fn buttons(&mut self) -> Buttons {
        #[cfg(feature = "fishing")]
        if self.action {
            return Buttons {
                held: handheld::keys::A,
                pressed: handheld::keys::A,
            };
        }
        Buttons::default()
    }
    fn crank(&mut self) -> Option<CrankReading> {
        self.crank
    }
    fn show(&mut self, frame: &Frame, rows: RowSpans) {
        self.shows += 1;
        for row in rows.flatten() {
            std::hint::black_box(frame.row(row));
        }
    }
    fn files(&mut self) -> &mut dyn Files {
        &mut self.folder
    }
    fn log(&mut self, line: &str) {
        eprintln!("{line}");
    }
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=performance)]
    fn now() -> f64;
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn measure() -> String {
    const WARM: u64 = 60;
    const FRAMES: u64 = 1200;
    let mut times = Vec::with_capacity(FRAMES as usize);
    let mut pixels = 0_u32;
    let initial = ALLOC.stats();
    let mut game = dropline::runner(7).expect("Drop Line");
    let mut device = Sink::default();
    let rate = u64::from(game.refresh_rate());
    let mut peak = 0;
    let mut warmed = initial;

    for i in 0..WARM + FRAMES {
        #[cfg(feature = "fishing")]
        {
            device.action = i == 1;
        }
        #[cfg(feature = "fishing")]
        let turn = (i % 320).min(320 - i % 320);
        #[cfg(not(feature = "fishing"))]
        let turn = i;
        device.clock = i * 1_000_000 / rate;
        device.crank = Some(CrankReading {
            angle: ((turn * 900) % 36000) as u32,
            docked: false,
        });
        #[cfg(target_arch = "wasm32")]
        let start = now();
        #[cfg(not(target_arch = "wasm32"))]
        let start = std::time::Instant::now();
        assert!(game.frame(&mut device));
        #[cfg(target_arch = "wasm32")]
        let ns = ((now() - start) * 1e6).round() as u64;
        #[cfg(not(target_arch = "wasm32"))]
        let ns = start.elapsed().as_nanos() as u64;
        if i >= WARM {
            times.push(ns);
        }
        for byte in game.picture().bytes() {
            pixels = pixels.wrapping_mul(16777619) ^ u32::from(*byte);
        }
        let sample = ALLOC.stats() - initial;
        peak = peak.max(
            sample
                .bytes_allocated
                .saturating_sub(sample.bytes_deallocated),
        );
        if i + 1 == WARM {
            warmed = ALLOC.stats();
        }
    }
    let end = ALLOC.stats();
    let work = end - warmed;
    let live = end - initial;
    let hash = game.session().hash();
    times.sort_unstable();
    serde_json::json!({
        "frame_p99_ns": times[1187], "frame_median_ns":times[599], "frame_max_ns":times[1199],
        "pixels":pixels,"frames": FRAMES, "warmup": WARM, "ticks": game.session().tick_index(),
        "state": [hash.a,hash.b], "shows":device.shows,
        "sampled_live_max_bytes": peak,
        "live_end_bytes": live.bytes_allocated - live.bytes_deallocated,
        "allocated_bytes": work.bytes_allocated, "freed_bytes":work.bytes_deallocated,
        "allocations": work.allocations, "reallocations":work.reallocations
    })
    .to_string()
}

#[cfg(feature = "scaling")]
mod scaling;
#[cfg(feature = "scaling")]
pub use scaling::scaling;
