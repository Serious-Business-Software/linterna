//! Deterministic survival playtest bots driven through `agent::Engine`.

pub mod actions;
pub mod careless;
pub mod greedy;
pub mod grid;
pub mod sneaky;

use std::collections::BTreeMap;

use agent::{Command, Engine, NoProgress, Response, StepInputs};
use anyhow::{anyhow, bail};
use serde::Serialize;

use crate::cli::{BotChoice, SurvivalBotsArgs};
use grid::{NavGrid, Obs};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotKind {
    Sneaky,
    Careless,
    Greedy,
}

impl BotKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sneaky => "sneaky",
            Self::Careless => "careless",
            Self::Greedy => "greedy",
        }
    }
}

pub fn run_cli(args: SurvivalBotsArgs) -> anyhow::Result<()> {
    let kinds: &[BotKind] = match args.bot {
        BotChoice::Sneaky => &[BotKind::Sneaky],
        BotChoice::Careless => &[BotKind::Careless],
        BotChoice::Greedy => &[BotKind::Greedy],
        BotChoice::All => &[BotKind::Sneaky, BotKind::Careless, BotKind::Greedy],
    };
    let cfg = BotRunConfig {
        seeds: args.seeds,
        days: args.days,
        sets: args.set,
    };
    let mut reports = Vec::with_capacity(kinds.len());
    for &kind in kinds {
        reports.push(run_bot(kind, &cfg)?);
    }
    if args.json {
        println!("{}", serde_json::to_string_pretty(&reports)?);
    } else {
        for report in &reports {
            print!("{}", format_table(report));
        }
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct BotRunConfig {
    pub seeds: u32,
    pub days: u32,
    pub sets: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SeedResult {
    pub seed: u32,
    pub clock: u32,
    pub day_ticks: u32,
    pub days_survived: f64,
    pub survived_night_1: bool,
    pub died_before_day_3: bool,
    pub dead: bool,
    pub death_cause: Option<String>,
    pub gunshots: u32,
    pub run_steps: u32,
    pub barricades: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct BotReport {
    pub bot: String,
    pub seeds: usize,
    pub survived_night_1: usize,
    pub died_before_day_3: usize,
    pub median_days: f64,
    pub min_days: f64,
    pub max_days: f64,
    pub causes_of_death: BTreeMap<String, usize>,
    pub runs: Vec<SeedResult>,
}

pub fn run_bot(kind: BotKind, cfg: &BotRunConfig) -> anyhow::Result<BotReport> {
    if cfg.seeds == 0 || cfg.days == 0 {
        bail!("seeds and days must be positive");
    }
    let seeds: Vec<u32> = (1..=cfg.seeds).collect();
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(seeds.len());
    let mut results = Vec::with_capacity(seeds.len());
    std::thread::scope(|scope| -> anyhow::Result<()> {
        let handles: Vec<_> = seeds
            .chunks(seeds.len().div_ceil(workers))
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|&s| run_seed(kind, s, cfg))
                        .collect::<anyhow::Result<Vec<_>>>()
                })
            })
            .collect();
        for h in handles {
            results.extend(h.join().map_err(|_| anyhow!("bot worker panicked"))??);
        }
        Ok(())
    })?;
    results.sort_by_key(|r| r.seed);
    Ok(aggregate(kind.name(), results))
}

fn run_seed(kind: BotKind, seed: u32, cfg: &BotRunConfig) -> anyhow::Result<SeedResult> {
    let mut engine = Engine::new(crate::registry::agent_registry_with_previews());
    let session = match engine.execute(
        Command::Open {
            game: "survival".into(),
            seed,
            config: None,
            sets: cfg.sets.clone(),
        },
        &NoProgress,
    )? {
        Response::Opened { session, .. } => session,
        other => bail!("unexpected open response: {other:?}"),
    };
    let mut grid = NavGrid::from_seed(seed);
    let mut sneaky_mem = sneaky::SneakyMem::default();
    let mut greedy_mem = greedy::GreedyMem::default();
    let (mut gunshots, mut run_steps, mut barricades) = (0u32, 0u32, 0u32);
    loop {
        let obs = match engine.execute(
            Command::State {
                session: session.clone(),
                pointer: None,
            },
            &NoProgress,
        )? {
            Response::State { value, .. } => Obs::from_json(&value)?,
            other => bail!("unexpected state response: {other:?}"),
        };
        let limit = cfg.days.saturating_mul(obs.day_ticks);
        if obs.dead || obs.clock >= limit {
            let _ = engine.execute(Command::Close { session }, &NoProgress);
            return Ok(SeedResult {
                seed,
                clock: obs.clock,
                day_ticks: obs.day_ticks,
                days_survived: f64::from(obs.clock) / f64::from(obs.day_ticks.max(1)),
                survived_night_1: obs.clock >= obs.day_ticks,
                died_before_day_3: obs.dead && obs.clock < obs.day_ticks.saturating_mul(2),
                dead: obs.dead,
                death_cause: obs.death_cause,
                gunshots,
                run_steps,
                barricades,
            });
        }
        grid.sync_doors(&obs.doors);
        let mut act = match kind {
            BotKind::Sneaky => sneaky::decide(&grid, &obs, &mut sneaky_mem, false),
            BotKind::Careless => careless::decide(&grid, &obs),
            BotKind::Greedy => greedy::decide(&grid, &obs, &mut greedy_mem),
        };
        let rem = limit - obs.clock;
        if act.ticks > rem {
            act.ticks = rem;
            if let StepInputs::PerTick(ref mut list) = act.inputs {
                list.truncate(rem as usize);
            }
        }
        if let Response::Stepped { events, .. } = engine.execute(
            Command::Step {
                session: session.clone(),
                ticks: act.ticks,
                inputs: act.inputs,
            },
            &NoProgress,
        )? {
            for ev in events {
                match ev.kind.as_str() {
                    "gunshot" => gunshots += 1,
                    "footstep" if ev.value >= 100 => run_steps += 1,
                    "barricade_finish" => barricades += 1,
                    _ => {}
                }
            }
        }
    }
}

fn aggregate(bot: &str, runs: Vec<SeedResult>) -> BotReport {
    let mut days: Vec<f64> = runs.iter().map(|r| r.days_survived).collect();
    days.sort_by(f64::total_cmp);
    let n = days.len();
    let median_days = if n.is_multiple_of(2) {
        (days[n / 2 - 1] + days[n / 2]) / 2.0
    } else {
        days[n / 2]
    };
    let mut causes = BTreeMap::new();
    for r in runs.iter().filter(|r| r.dead) {
        let cause = r.death_cause.clone().unwrap_or_else(|| "unknown".into());
        *causes.entry(cause).or_default() += 1;
    }
    BotReport {
        bot: bot.into(),
        seeds: n,
        survived_night_1: runs.iter().filter(|r| r.survived_night_1).count(),
        died_before_day_3: runs.iter().filter(|r| r.died_before_day_3).count(),
        median_days,
        min_days: days[0],
        max_days: days[n - 1],
        causes_of_death: causes,
        runs,
    }
}

pub fn format_table(r: &BotReport) -> String {
    let causes = if r.causes_of_death.is_empty() {
        "none".into()
    } else {
        r.causes_of_death
            .iter()
            .map(|(k, v)| format!("{k}:{v}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "Bot: {}\n  seeds: {}\n  survived_night_1: {}/{}\n  died_before_day_3: {}/{}\n  days_survived (median/min/max): {:.2} / {:.2} / {:.2}\n  causes_of_death: {}\n",
        r.bot,
        r.seeds,
        r.survived_night_1,
        r.seeds,
        r.died_before_day_3,
        r.seeds,
        r.median_days,
        r.min_days,
        r.max_days,
        causes
    )
}
