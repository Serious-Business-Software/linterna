use app::bench_frames::report_json;
use app::cli::{CameraMode, Subcommands, ThreadMode, Tool};
use app::stats::{FrameStats, StatsSummary};
use clap::Parser;

#[test]
fn bench_frames_defaults_to_1200_frames_240_warmup_arena_multi() {
    let Subcommands::BenchFrames(a) =
        Tool::try_parse_from(["app", "bench-frames", "--scenario", "s.json"])
            .unwrap()
            .command
    else {
        panic!("not bench-frames");
    };
    assert_eq!(
        (a.frames, a.warmup, a.camera, a.threads),
        (1200, 240, CameraMode::Arena, ThreadMode::Multi)
    );
}

#[test]
fn bench_frames_takes_its_options() {
    let argv = [
        "app",
        "bench-frames",
        "--scenario",
        "s",
        "--frames",
        "600",
        "--warmup",
        "120",
        "--camera",
        "follow",
    ];
    let Subcommands::BenchFrames(a) = Tool::try_parse_from(argv).unwrap().command else {
        panic!("not bench-frames");
    };
    assert_eq!(
        (a.frames, a.warmup, a.camera),
        (600, 120, CameraMode::Follow)
    );
}

#[test]
fn the_report_has_exactly_the_documented_shape() {
    let frame = StatsSummary {
        median_ns: 8_000_000,
        p99_ns: 12_000_000,
        max_ns: 20_000_000,
        count: 600,
    };
    let tick = StatsSummary {
        median_ns: 5_000_000,
        p99_ns: 6_000_000,
        max_ns: 7_000_000,
        count: 300,
    };
    let v = report_json(
        "swarm-100k",
        "Immediate",
        [3456, 2234],
        &frame,
        &tick,
        "cpu-multi",
    );
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    let mut want = vec![
        "scenario",
        "frames",
        "present_mode",
        "resolution",
        "frame_ns",
        "tick_ns",
        "sim",
    ];
    want.sort();
    let mut got = keys.clone();
    got.sort();
    assert_eq!(got, want);
    assert_eq!(v["scenario"], "swarm-100k");
    assert_eq!(v["frames"], 600);
    assert_eq!(v["present_mode"], "Immediate");
    assert_eq!(v["resolution"], serde_json::json!([3456, 2234]));
    assert_eq!(
        v["frame_ns"],
        serde_json::json!({"median": 8_000_000, "p99": 12_000_000, "max": 20_000_000})
    );
    assert_eq!(
        v["tick_ns"],
        serde_json::json!({"median": 5_000_000, "p99": 6_000_000, "max": 7_000_000})
    );
    assert_eq!(v["sim"], "cpu-multi");
}

#[test]
fn a_stats_window_can_be_sized_to_hold_a_whole_benchmark() {
    let mut s = FrameStats::with_window(1200);
    for i in 0..1200 {
        s.record(i);
    }
    assert_eq!(s.summary().count, 1200);
}

#[test]
fn the_counter_discards_warmup_then_measures_then_finishes() {
    use app::bench_frames::{BenchCounter, BenchStep::*};
    let mut c = BenchCounter::new(2, 3);
    let steps: Vec<_> = (0..5).map(|_| c.on_frame(true)).collect();
    assert_eq!(steps, [Warmup, StartMeasuring, Measuring, Measuring, Done]);
    assert_eq!((c.presented(), c.target()), (5, 5));
}

#[test]
fn unpresented_frames_do_not_count() {
    use app::bench_frames::{BenchCounter, BenchStep::*};
    let mut c = BenchCounter::new(1, 1);
    assert_eq!(c.on_frame(false), Skipped);
    assert_eq!(c.on_frame(false), Skipped);
    assert_eq!(c.presented(), 0);
    assert_eq!(c.on_frame(true), StartMeasuring);
    assert_eq!(c.on_frame(false), Skipped);
    assert_eq!(c.on_frame(true), Done);
}

#[test]
fn with_no_warmup_the_first_frame_is_already_measured() {
    use app::bench_frames::{BenchCounter, BenchStep::*};
    let mut c = BenchCounter::new(0, 2);
    assert_eq!((c.on_frame(true), c.on_frame(true)), (Measuring, Done));
}

#[test]
fn zero_frames_is_rejected() {
    let argv = ["app", "bench-frames", "--scenario", "s", "--frames", "0"];
    assert!(Tool::try_parse_from(argv).is_err());
}

#[test]
fn a_failed_benchmark_prints_nothing_on_stdout_and_exits_non_zero() {
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_app"))
        .args(["bench-frames", "--scenario", "/nonexistent/none.json"])
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(run.stdout.is_empty());
}

#[test]
fn is_done_is_true_only_once_the_target_frames_were_presented() {
    use app::bench_frames::BenchCounter;
    let mut c = BenchCounter::new(1, 2);
    assert!(!c.is_done());
    c.on_frame(true);
    c.on_frame(false);
    c.on_frame(true);
    assert!(!c.is_done());
    c.on_frame(true);
    assert!(c.is_done());
}
