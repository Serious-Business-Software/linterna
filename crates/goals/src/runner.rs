//! `GoalRunner`: a registered game and bot, type-erased so the command line and the agent run goals without knowing
//! `G` (rule 25), with rule 2's game checks, rule 22's candidate check, runs, kept replays (rule 19) and queries.

use crate::bot::{Bot, game_seed};
use crate::error::GoalsError;
use crate::file::{GoalsFile, MetricSpec};
use crate::metrics::record_run;
use crate::param::Candidate;
use crate::record::RunRecord;
use crate::resolve::{ResolvedFile, resolve};
use game::Game;
use game::query::{Condition, count, first_tick};
use game::replay::load_game_replay;
use serde_json::Value;
use std::path::Path;

/// A query's answer over one replay: the first tick the condition holds, if any, and how many ticks it holds.
pub type QueryAnswer = (Option<u32>, u32);

/// A registered game plus bot. `Copy` and built by a `const fn`, so it fits the engine's `const GAMES` registry.
#[derive(Clone, Copy)]
pub struct GoalRunner {
    /// `Game::NAME`.
    pub game: &'static str,
    /// The bot's registered name, which a goals file's slots name.
    pub bot: &'static str,
    pub about: &'static str,
    /// The game's `TICK_RATE`, for unit conversion at load.
    pub tick_rate: u32,
    /// Rule 2: resolves a file whose game and bot are this runner's, given the game's default config, with the game's
    /// checks (the base config through `init`, and every state pointer present in the initial state).
    pub check: fn(&GoalsFile, &Value) -> Result<ResolvedFile, Vec<GoalsError>>,
    /// Whether `init` accepts a candidate's config (rule 22: a refused candidate is never run).
    pub accepts: fn(&ResolvedFile, &Candidate) -> Result<(), String>,
    /// One run, unrecorded (rule 8); the unit every executor calls. The record's `candidate` is 0: the caller, which
    /// knows the candidate's number, sets it.
    pub run_item: fn(&ResolvedFile, &Candidate, u16, u32) -> Result<RunRecord, GoalsError>,
    /// The same run with recording, saved as a `GameReplay` (JSON) at the path (rule 19).
    pub replay: fn(&ResolvedFile, &Candidate, u16, u32, &Path) -> Result<RunRecord, GoalsError>,
    /// RQ's `first_tick` and `count` of a condition over a saved replay.
    pub query: fn(&Path, &str) -> Result<QueryAnswer, GoalsError>,
}

/// The runner for game `G` played by bot `B`, registered as `bot`.
pub const fn runner<G: Game, B: Bot<G>>(bot: &'static str, about: &'static str) -> GoalRunner {
    GoalRunner {
        game: G::NAME,
        bot,
        about,
        tick_rate: G::TICK_RATE,
        check: check::<G>,
        accepts: accepts::<G>,
        run_item: run_item::<G, B>,
        replay: replay::<G, B>,
        query: query::<G>,
    }
}

impl GoalRunner {
    /// Loads a goals file for this runner: refuses another game or another bot, then runs `check` with the game's
    /// default config, listing every problem.
    pub fn load(
        &self,
        file: &GoalsFile,
        default_config: &Value,
    ) -> Result<ResolvedFile, Vec<GoalsError>> {
        let mut errors = Vec::new();
        if file.game != self.game {
            let reason = format!("{:?} is not this runner's game {:?}", file.game, self.game);
            errors.push(GoalsError::invalid("game", reason));
        }
        for (i, slot) in file.players.iter().enumerate() {
            if slot.bot != self.bot {
                let reason = format!(
                    "{:?} is not a bot of {:?} (it has {:?})",
                    slot.bot, self.game, self.bot
                );
                errors.push(GoalsError::invalid(format!("players[{i}].bot"), reason));
            }
        }
        match ((self.check)(file, default_config), errors.is_empty()) {
            (Ok(resolved), true) => Ok(resolved),
            (Ok(_), false) => Err(errors),
            (Err(more), _) => {
                errors.extend(more);
                Err(errors)
            }
        }
    }

    /// Re-resolves a stored resolution (a report's or a shard's) from its source, `stored.file`, whose `config` is
    /// the base config it used, and requires the same result: only a resolution this runner makes itself runs, so a
    /// tick limit, goal or profile edited after resolving is refused rather than trusted.
    pub fn reload(&self, stored: &ResolvedFile) -> Result<ResolvedFile, GoalsError> {
        let base = stored
            .file
            .config
            .clone()
            .unwrap_or_else(|| Value::Object(Default::default()));
        let again = self.load(&stored.file, &base).map_err(|errors| {
            let list: Vec<String> = errors.iter().map(|e| e.to_string()).collect();
            let reason = format!("does not resolve from its source: {}", list.join("; "));
            GoalsError::invalid("file", reason)
        })?;
        if again != *stored {
            let reason =
                "differs from what its source resolves to, so it was edited after resolving";
            return Err(GoalsError::invalid("file", reason));
        }
        Ok(again)
    }
}

/// The candidate's config: the resolved base config with the candidate's values applied by `apply_overrides`.
pub fn candidate_config(file: &ResolvedFile, candidate: &Candidate) -> Result<Value, String> {
    let mut config = file.file.config.clone().unwrap_or(Value::Null);
    let sets: Vec<String> = candidate
        .overrides(&file.file.params)?
        .into_iter()
        .map(|(pointer, value)| format!("{pointer}={value}"))
        .collect();
    game::overrides::apply_overrides(&mut config, &sets).map_err(|e| e.to_string())?;
    Ok(config)
}

/// The game's initial state for `config`, or why `init` refused it.
fn init<G: Game>(config: &Value, seed: u32) -> Result<G::State, String> {
    let parsed: G::Config = serde_json::from_value(config.clone()).map_err(|e| e.to_string())?;
    G::init(&parsed, game_seed(seed, 0)).map_err(|e| e.to_string())
}

fn check<G: Game>(
    file: &GoalsFile,
    default_config: &Value,
) -> Result<ResolvedFile, Vec<GoalsError>> {
    resolve(
        file.clone(),
        G::TICK_RATE,
        default_config.clone(),
        &|file| {
            let config = file.config.clone().unwrap_or(Value::Null);
            let state = init::<G>(&config, file.seed)
                .map_err(|e| vec![GoalsError::invalid("config", e)])?;
            let state = serde_json::to_value(&state)
                .map_err(|e| vec![GoalsError::invalid("config", e.to_string())])?;
            let mut errors = Vec::new();
            let mut need = |field: String, pointer: &str| {
                if state.pointer(pointer).is_none() {
                    errors.push(GoalsError::invalid(
                        field,
                        format!("{pointer:?} is not in the game's state"),
                    ));
                }
            };
            for (name, metric) in &file.metrics {
                if let MetricSpec::Final(p) | MetricSpec::Progress(p) = metric {
                    need(format!("metrics.{name}"), p);
                }
            }
            for (i, map) in file.report.heat_maps.iter().enumerate() {
                if let Some(p) = &map.pointer {
                    need(format!("report.heat_maps[{i}].pointer"), p);
                }
            }
            match errors.is_empty() {
                true => Ok(()),
                false => Err(errors),
            }
        },
    )
}

fn accepts<G: Game>(file: &ResolvedFile, candidate: &Candidate) -> Result<(), String> {
    init::<G>(&candidate_config(file, candidate)?, file.file.seed).map(|_| ())
}

fn config_of(file: &ResolvedFile, candidate: &Candidate) -> Result<Value, GoalsError> {
    candidate_config(file, candidate).map_err(|e| GoalsError::invalid("params", e))
}

fn run_item<G: Game, B: Bot<G>>(
    file: &ResolvedFile,
    candidate: &Candidate,
    profile: u16,
    run: u32,
) -> Result<RunRecord, GoalsError> {
    let config = config_of(file, candidate)?;
    Ok(record_run::<G, B>(file, &config, 0, profile, run, false)?.0)
}

fn replay<G: Game, B: Bot<G>>(
    file: &ResolvedFile,
    candidate: &Candidate,
    profile: u16,
    run: u32,
    path: &Path,
) -> Result<RunRecord, GoalsError> {
    let config = config_of(file, candidate)?;
    let (record, replay) = record_run::<G, B>(file, &config, 0, profile, run, true)?;
    let replay =
        replay.ok_or_else(|| GoalsError::Other("a recorded run returned no replay".into()))?;
    let text =
        serde_json::to_string_pretty(&replay).map_err(|e| GoalsError::Other(e.to_string()))?;
    std::fs::write(path, text).map_err(|e| GoalsError::File {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;
    Ok(record)
}

fn query<G: Game>(path: &Path, condition: &str) -> Result<QueryAnswer, GoalsError> {
    let file_error = |reason: String| GoalsError::File {
        path: path.display().to_string(),
        reason,
    };
    let text = std::fs::read_to_string(path).map_err(|e| file_error(e.to_string()))?;
    let replay = load_game_replay(&text).map_err(|e| file_error(e.to_string()))?;
    let cond =
        Condition::parse(condition).map_err(|e| GoalsError::invalid("condition", e.to_string()))?;
    let failed = |e: game::query::QueryError| GoalsError::invalid("condition", e.to_string());
    let first = first_tick::<G>(&replay, &cond).map_err(failed)?;
    Ok((first, count::<G>(&replay, &cond).map_err(failed)?))
}
