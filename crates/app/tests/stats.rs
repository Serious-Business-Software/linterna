use app::stats::FrameStats;

const MS: u64 = 1_000_000;

#[test]
fn one_to_one_hundred_ms_gives_median_50_and_p99_99() {
    let mut s = FrameStats::default();
    for ms in 1..=100 {
        s.record(ms * MS);
    }
    let sum = s.summary();
    assert_eq!(sum.median_ns, 50 * MS);
    assert_eq!(sum.p99_ns, 99 * MS);
    assert_eq!(sum.max_ns, 100 * MS);
    assert_eq!(sum.count, 100);
}

#[test]
fn only_the_last_600_frames_count() {
    let mut s = FrameStats::default();
    s.record(900 * MS);
    for _ in 0..600 {
        s.record(MS);
    }
    let sum = s.summary();
    assert_eq!(sum.count, 600);
    assert_eq!(sum.max_ns, MS);
    assert_eq!(sum.median_ns, MS);
}

#[test]
fn an_empty_window_summarises_to_zero() {
    let sum = FrameStats::default().summary();
    assert_eq!(
        (sum.median_ns, sum.p99_ns, sum.max_ns, sum.count),
        (0, 0, 0, 0)
    );
}

#[test]
fn describe_prints_the_three_times_in_milliseconds() {
    let mut s = FrameStats::default();
    s.record(8_500_000);
    assert_eq!(
        s.summary().describe(),
        "median 8.50 ms p99 8.50 ms max 8.50 ms"
    );
}
