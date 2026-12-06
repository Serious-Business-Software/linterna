//! `app bench-frames`: the normal runner loop, full screen and uncapped, with the timings printed as JSON.

use crate::cli::{BenchArgs, RunArgs, ThreadMode};
use crate::runner::{Bench, run_with};
use crate::stats::StatsSummary;
use serde_json::{Value, json};

/// The result line. `frames` is the number of frames that were presented and measured.
pub fn report_json(
    scenario: &str,
    present_mode: &str,
    resolution: [u32; 2],
    frame: &StatsSummary,
    tick: &StatsSummary,
    sim: &str,
) -> Value {
    let times = |s: &StatsSummary| json!({"median": s.median_ns, "p99": s.p99_ns, "max": s.max_ns});
    json!({
        "scenario": scenario,
        "frames": frame.count,
        "present_mode": present_mode,
        "resolution": resolution,
        "frame_ns": times(frame),
        "tick_ns": times(tick),
        "sim": sim,
    })
}

/// `report` with `time_ratio` added: game time per real time over the measured frames (below 1.0 when dilated).
pub fn with_time_ratio(mut report: Value, ratio: f64) -> Value {
    if let Some(o) = report.as_object_mut() {
        o.insert("time_ratio".into(), json!(ratio));
    }
    report
}

/// What a frame means for the benchmark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchStep {
    /// Nothing was presented, so the frame does not count.
    Skipped,
    /// A warmup frame; its time is discarded.
    Warmup,
    /// The last warmup frame: clear the statistics now, measuring starts with the next frame.
    StartMeasuring,
    Measuring,
    /// The last measured frame: print the report and exit.
    Done,
}

/// Counts presented frames: `warmup` discarded ones, then `frames` measured ones.
pub struct BenchCounter {
    warmup: u32,
    frames: u32,
    presented: u32,
}

impl BenchCounter {
    pub fn new(warmup: u32, frames: u32) -> BenchCounter {
        BenchCounter {
            warmup,
            frames,
            presented: 0,
        }
    }

    pub fn on_frame(&mut self, presented: bool) -> BenchStep {
        if !presented {
            return BenchStep::Skipped;
        }
        self.presented += 1;
        match self.presented {
            n if n == self.target() => BenchStep::Done,
            n if n < self.warmup => BenchStep::Warmup,
            n if n == self.warmup => BenchStep::StartMeasuring,
            _ => BenchStep::Measuring,
        }
    }

    pub fn presented(&self) -> u32 {
        self.presented
    }

    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// Whether all warmup and measured frames were presented.
    pub fn is_done(&self) -> bool {
        self.presented >= self.target()
    }

    /// Warmup plus measured frames.
    pub fn target(&self) -> u32 {
        self.warmup.saturating_add(self.frames)
    }
}

pub fn run_bench(args: BenchArgs) -> anyhow::Result<()> {
    let label = args
        .scenario
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let sim = match args.threads {
        ThreadMode::Single => "cpu-single",
        ThreadMode::Multi => "cpu-multi",
    };
    let run = RunArgs {
        scenario: args.scenario,
        threads: args.threads,
        camera: args.camera,
        uncapped: true,
        scripted: true,
        exit_after_frames: None,
    };
    let bench = Bench {
        counter: BenchCounter::new(args.warmup, args.frames),
        label,
        sim,
    };
    run_with(run, Some(bench))
}
