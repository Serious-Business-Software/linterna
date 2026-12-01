use app::bench_frames::{report_json, with_time_ratio};
use app::clock::{TickClock, time_ratio};
use app::stats::{StatsSummary, speed_note};

#[test]
fn the_title_note_appears_only_when_dilated() {
    assert_eq!(speed_note(1.0), "");
    assert_eq!(speed_note(0.4), "  speed 0.40x");
    assert_eq!(speed_note(0.996), "  speed 1.00x");
}

#[test]
fn the_ratio_is_game_time_over_real_time() {
    assert_eq!(time_ratio(0, 0), 1.0);
    assert_eq!(time_ratio(1_000, 0), 1.0);
    assert!((time_ratio(1_000, 600) - 0.4).abs() < 1e-12);
    assert_eq!(time_ratio(1_000, 5_000), 0.0);
}

#[test]
fn the_bench_report_gains_the_ratio_and_keeps_the_percentiles() {
    let s = StatsSummary {
        median_ns: 10,
        p99_ns: 20,
        max_ns: 30,
        count: 5,
    };
    let base = report_json("swarm-1m", "Immediate", [10, 10], &s, &s, "cpu-multi");
    let v = with_time_ratio(base.clone(), 0.25);
    assert_eq!(v["time_ratio"], 0.25);
    assert_eq!(v["frame_ns"]["median"], 10);
    assert_eq!(v["frame_ns"]["p99"], 20);
    let mut without = v.clone();
    without.as_object_mut().unwrap().remove("time_ratio");
    assert_eq!(without, base);
}

#[test]
fn a_measured_window_ratio_comes_from_the_clock_totals() {
    let mut c = TickClock::with_max_ticks(60, 2);
    let (real0, dropped0) = (c.real_ns(), c.dropped_ns());
    for _ in 0..10 {
        c.advance(66_666_664);
    }
    let r = time_ratio(c.real_ns() - real0, c.dropped_ns() - dropped0);
    assert!((r - 0.5).abs() < 1e-9, "ratio {r}");
}
