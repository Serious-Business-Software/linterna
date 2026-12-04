//! `linterna survival-bench`: headless per-tick simulation benchmark with hunting zombies.

use anyhow::bail;
use game::{Game, StateHasher};
use serde::Serialize;
use survival::{SurvivalRun, ZombieState, bench_horde_state, step_bench_tick};
use web_time::Instant;

use crate::cli::SurvivalBenchArgs;

/// Target sim-only median budget in microseconds (half of the 16.6 ms 60 fps frame budget).
pub const SIM_MEDIAN_BUDGET_US: u64 = 8_000;

#[derive(Clone, Debug, Serialize)]
pub struct SurvivalBenchReport {
    pub seed: u32,
    pub zombies: u32,
    pub hunting: usize,
    pub ticks: u32,
    pub median_us: u64,
    pub p99_us: u64,
    pub max_us: u64,
    pub over_budget: bool,
    pub hash: String,
}

pub fn run_bench(seed: u32, zombies: u32, ticks: u32) -> anyhow::Result<SurvivalBenchReport> {
    if ticks == 0 {
        bail!("ticks must be positive");
    }
    let mut state = bench_horde_state(seed, zombies);
    let mut samples_ns = Vec::with_capacity(ticks as usize);
    for step in 0..ticks {
        let start = Instant::now();
        step_bench_tick(&mut state, step);
        samples_ns.push(start.elapsed().as_nanos() as u64);
    }
    samples_ns.sort_unstable();
    let n = samples_ns.len();
    let to_us = |ns: u64| ns.div_ceil(1_000);
    let median_us = to_us(samples_ns[n / 2]);
    let p99_idx = ((n * 99).div_ceil(100)).saturating_sub(1).min(n - 1);
    let p99_us = to_us(samples_ns[p99_idx]);
    let max_us = to_us(samples_ns[n - 1]);
    let hunting = state
        .zombies
        .iter()
        .filter(|z| matches!(z.state, ZombieState::Chase | ZombieState::Attack))
        .count();
    let mut hasher = StateHasher::new();
    SurvivalRun::hash(&state, &mut hasher);
    Ok(SurvivalBenchReport {
        seed,
        zombies,
        hunting,
        ticks,
        median_us,
        p99_us,
        max_us,
        over_budget: median_us > SIM_MEDIAN_BUDGET_US,
        hash: hasher.finish().to_hex(),
    })
}

pub fn run_cli(args: SurvivalBenchArgs) -> anyhow::Result<()> {
    let report = run_bench(args.seed, args.zombies, args.ticks)?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "survival-bench: zombies={} hunting={} ticks={} median={}us p99={}us max={}us hash={}",
            report.zombies,
            report.hunting,
            report.ticks,
            report.median_us,
            report.p99_us,
            report.max_us,
            report.hash,
        );
        if report.over_budget {
            println!(
                "WARNING: median {}us exceeds {}us sim budget (60 fps target)",
                report.median_us, SIM_MEDIAN_BUDGET_US
            );
        }
    }
    Ok(())
}
