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
}
impl Device for Sink {
    fn now_micros(&mut self) -> u64 {
        self.clock
    }
    fn unix_millis(&mut self) -> u64 {
        0
    }
    fn buttons(&mut self) -> Buttons {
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

fn main() {
    let initial = ALLOC.stats();
    let mut game = dropline::runner(7).expect("Drop Line");
    let mut device = Sink::default();
    let rate = u64::from(game.refresh_rate());
    let mut peak = 0;
    let mut warmed = initial;
    const WARM: u64 = 60;
    const FRAMES: u64 = 1200;
    for i in 0..WARM + FRAMES {
        device.clock = i * 1_000_000 / rate;
        device.crank = Some(CrankReading {
            angle: ((i * 900) % 36000) as u32,
            docked: false,
        });
        assert!(game.frame(&mut device));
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
    println!(
        "{}",
        serde_json::json!({
            "frames": FRAMES, "warmup": WARM, "ticks": game.session().tick_index(),
            "state": [hash.a,hash.b], "shows":device.shows,
            "sampled_live_max_bytes": peak,
            "live_end_bytes": live.bytes_allocated - live.bytes_deallocated,
            "allocated_bytes": work.bytes_allocated, "freed_bytes":work.bytes_deallocated,
            "allocations": work.allocations, "reallocations":work.reallocations
        })
    );
}
