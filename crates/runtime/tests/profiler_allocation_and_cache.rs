//! Profiler allocation and caching checks: steady-state `record_from` recycles the evicted tick's
//! scope `Vec` allocation back into `ScopeRecorder` (zero per-tick heap reallocation once full),
//! and `Profiler::cached_summary` recomputes at most once every `SUMMARY_REFRESH_FRAMES` (10) calls.

use game::profile::{ProfileClock, ScopeRecorder, ScopeSample, TickProfile};
use runtime::profiler::{Profiler, SUMMARY_REFRESH_FRAMES};
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

struct StepClock(AtomicU64);

impl ProfileClock for StepClock {
    fn now_ns(&self) -> u64 {
        self.0.fetch_add(1_000, Ordering::Relaxed)
    }
}

fn single_scope_profile(duration_ns: u64) -> TickProfile {
    TickProfile {
        scopes: vec![ScopeSample {
            name: "tick",
            parent: None,
            depth: 0,
            start_ns: 0,
            duration_ns,
        }],
        dropped: 0,
    }
}

#[test]
fn record_from_reuses_evicted_tick_scope_vec_without_reallocating() {
    const WINDOW: usize = 4;
    let mut profiler = Profiler::with_window(WINDOW);
    let mut recorder = ScopeRecorder::new(Arc::new(StepClock(AtomicU64::new(0))));

    // Fill the rolling window plus one extra buffer swapped into the recorder.
    for tick in 0..=(WINDOW as u32) {
        recorder.reset();
        let t = recorder.enter("tick");
        let p = recorder.enter("physics");
        recorder.exit(p);
        recorder.exit(t);
        profiler.record_from(tick, 10_000, &mut recorder);
    }

    // Snapshot the pool of heap buffer pointers across the window plus the recorder's current buffer.
    let mut pool: HashSet<*const ScopeSample> = profiler
        .recent_ticks(WINDOW)
        .map(|rec| rec.profile.scopes.as_ptr())
        .collect();
    // Run one more tick so the recorder's current recycled buffer enters the window too.
    recorder.reset();
    let t = recorder.enter("tick");
    let p = recorder.enter("physics");
    recorder.exit(p);
    recorder.exit(t);
    profiler.record_from((WINDOW + 1) as u32, 10_000, &mut recorder);
    pool.insert(
        profiler
            .recent_ticks(1)
            .next()
            .unwrap()
            .profile
            .scopes
            .as_ptr(),
    );
    assert!(
        pool.len() <= WINDOW + 1,
        "steady state must only circulate window+1 buffers, saw {}",
        pool.len()
    );

    // Over 25 subsequent ticks with the same scope count, every recorded Vec pointer must come
    // from the existing pool (zero fresh heap allocations).
    for tick in ((WINDOW + 2) as u32)..((WINDOW + 27) as u32) {
        recorder.reset();
        let t = recorder.enter("tick");
        let p = recorder.enter("physics");
        recorder.exit(p);
        recorder.exit(t);
        profiler.record_from(tick, 10_000, &mut recorder);

        let latest = profiler.recent_ticks(1).next().unwrap();
        assert_eq!(latest.profile.scopes.len(), 2);
        assert!(
            pool.contains(&latest.profile.scopes.as_ptr()),
            "tick {tick} allocated a fresh Vec instead of reusing an evicted buffer"
        );
    }
}

#[test]
fn cached_summary_recomputes_at_most_every_ten_frames_and_invalidates_on_clear() {
    assert_eq!(SUMMARY_REFRESH_FRAMES, 10);
    let mut profiler = Profiler::with_window(16);
    profiler.record_tick(0, 100_000, single_scope_profile(100_000));

    // Frame 0 computes initial summary (1 tick, 100_000 ns).
    let first = profiler.cached_summary();
    assert_eq!(first.ticks, 1);
    assert_eq!(first.tick_median_ns, 100_000);

    // Record much slower ticks, but frames 1..9 (9 frames after frame 0) keep the cached summary.
    for tick in 1..=9u32 {
        profiler.record_tick(tick, 900_000, single_scope_profile(900_000));
        assert_eq!(
            profiler.cached_summary().ticks,
            1,
            "summary must stay cached until SUMMARY_REFRESH_FRAMES frames have elapsed (frame {tick})"
        );
    }

    // Frame 10 (10th frame after frame 0) recomputes and picks up the new ticks.
    profiler.record_tick(10, 900_000, single_scope_profile(900_000));
    let refreshed = profiler.cached_summary();
    assert_eq!(refreshed.ticks, 11);
    assert_eq!(refreshed.tick_median_ns, 900_000);

    // clear() invalidates the cache immediately so a reset session never draws stale timings.
    profiler.clear();
    let cleared = profiler.cached_summary();
    assert_eq!(cleared.ticks, 0);
    assert!(cleared.scopes.is_empty());
}
