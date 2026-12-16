//! Rolling profiler aggregation over recent ticks: nested scope median, 99th percentile, tick
//! share, slowest-first ordering, rolling window eviction, and `MonotonicClock`.

use game::profile::{ProfileClock, ScopeSample, TickProfile};
use runtime::profiler::{MonotonicClock, Profiler};

fn sample(
    name: &'static str,
    parent: Option<u16>,
    depth: u16,
    start_ns: u64,
    duration_ns: u64,
) -> ScopeSample {
    ScopeSample {
        name,
        parent,
        depth,
        start_ns,
        duration_ns,
    }
}

#[test]
fn profiler_computes_nested_median_p99_and_share_sorted_slowest_first() {
    let mut profiler = Profiler::with_window(100);
    for tick in 0..100u32 {
        let physics = match tick {
            99 => 900_000,
            98 => 800_000,
            _ => 600_000,
        };
        let broad = if tick >= 98 { 500_000 } else { 200_000 };
        let narrow = 300_000;
        let ai = if tick >= 98 { 400_000 } else { 150_000 };
        let total = 1_000_000;
        let profile = TickProfile {
            scopes: vec![
                sample("ai", None, 0, 0, ai),
                sample("work", Some(0), 1, 10, 50_000),
                sample("physics", None, 0, 200_000, physics),
                // Two separate calls to "narrow" in one tick sum per tick (150k + 150k = 300k).
                sample("narrow", Some(2), 1, 210_000, narrow / 2),
                sample("broad", Some(2), 1, 400_000, broad),
                sample("narrow", Some(2), 1, 610_000, narrow / 2),
                // Same child name "work" under physics stays distinct from ai/work.
                sample("work", Some(2), 1, 770_000, 100_000),
            ],
            dropped: u32::from(tick == 0),
        };
        profiler.record_tick(tick, total, profile);
    }

    let summary = profiler.summary();
    assert_eq!(summary.ticks, 100);
    assert_eq!(summary.tick_median_ns, 1_000_000);
    assert_eq!(summary.tick_p99_ns, 1_000_000);
    assert_eq!(summary.dropped_scopes, 1);

    let names: Vec<(&str, u16)> = summary.scopes.iter().map(|s| (s.name, s.depth)).collect();
    assert_eq!(
        names,
        vec![
            ("physics", 0),
            ("narrow", 1),
            ("broad", 1),
            ("work", 1),
            ("ai", 0),
            ("work", 1),
        ]
    );

    let physics = &summary.scopes[0];
    assert_eq!(physics.median_ns, 600_000);
    assert_eq!(physics.p99_ns, 800_000);
    assert_eq!(physics.max_ns, 900_000);
    assert_eq!(physics.share_per_mille, 605);

    let narrow = &summary.scopes[1];
    assert_eq!(narrow.median_ns, 300_000);
    assert_eq!(narrow.share_per_mille, 300);

    let lines = summary.lines();
    assert!(lines[0].contains("100 ticks"));
    assert!(lines[0].contains("1 dropped"));
    assert!(lines[1].starts_with("physics: 0.60 ms"));
    assert!(lines[2].starts_with("  narrow: 0.30 ms"));
    assert!(lines[2].contains("(30.0%)"));
    assert_eq!(summary.describe(), lines.join("; "));
}

#[test]
fn rolling_window_evicts_old_ticks_and_empty_summary_is_clean() {
    let mut profiler = Profiler::with_window(2);
    let empty = profiler.summary();
    assert_eq!(empty.ticks, 0);
    assert_eq!(empty.lines().len(), 2);
    assert!(empty.describe().contains("no profile scopes recorded"));

    profiler.record_tick(
        0,
        100_000,
        TickProfile {
            scopes: vec![sample("old", None, 0, 0, 80_000)],
            dropped: 0,
        },
    );
    profiler.record_tick(
        1,
        100_000,
        TickProfile {
            scopes: vec![sample("recent", None, 0, 0, 40_000)],
            dropped: 0,
        },
    );
    profiler.record_tick(
        2,
        100_000,
        TickProfile {
            scopes: vec![sample("recent", None, 0, 0, 60_000)],
            dropped: 0,
        },
    );
    assert_eq!(profiler.recorded_ticks(), 2);
    let summary = profiler.summary();
    assert_eq!(summary.scopes.len(), 1);
    assert_eq!(summary.scopes[0].name, "recent");

    profiler.clear();
    assert_eq!(profiler.recorded_ticks(), 0);
}

#[test]
fn monotonic_clock_never_goes_backwards() {
    let clock = MonotonicClock::new();
    let a = clock.now_ns();
    let b = clock.now_ns();
    assert!(b >= a);
}
