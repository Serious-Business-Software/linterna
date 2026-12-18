//! The `goals` command (design by goals, rule 27): evaluate or tune a goals file, by path or inline, writing the
//! report into the root's deterministic folder and answering with its goal table and kept replays.

use super::{Engine, default_config, error};
use crate::{AgentError, ErrorCode, GoalsAction, KeptReplay, Response};
use goals::GoalsError;
use goals::exec::LocalPool;
use goals::output::{default_folder, holds_other_report, stem, write_all};
use goals::report::{Report, Source, Tree};
use goals::{Candidate, GoalsFile, ResolvedFile};
use serde_json::Value;
use std::path::Path;

/// The most runs one `goals` command may spend, held-out reserve included; larger budgets belong to the command line.
pub const AGENT_MAX_RUNS: u64 = 20_000;

/// The most ticks one `goals` command may simulate (its runs times the file's tick limit): 20,000 one-minute runs at
/// 60 ticks a second. Long runs, not only many, make a command too big for the agent.
pub const AGENT_MAX_TICKS: u64 = 72_000_000;

/// The provenance of a report the agent writes, from the game's type path and the root: `"unknown"` throughout
/// (with the game's crate) unless the front end sets its own with [`Engine::with_goals_source`].
pub fn unknown_source(type_path: &str, _root: &Path) -> Source {
    let unknown = || "unknown".to_string();
    Source {
        engine_commit: unknown(),
        engine_tree: Tree::Unknown,
        game_crate: type_path
            .split("::")
            .next()
            .unwrap_or("unknown")
            .to_string(),
        game_commit: unknown(),
        game_tree: Tree::Unknown,
        cargo_lock: unknown(),
        rustc: unknown(),
    }
}

fn goals_error(e: GoalsError) -> AgentError {
    let code = match e {
        GoalsError::Invalid { .. } => ErrorCode::BadConfig,
        GoalsError::File { .. } | GoalsError::Other(_) => ErrorCode::Io,
        _ => ErrorCode::Replay,
    };
    error(code, e.to_string())
}

fn over_cap(what: &str, runs: u64) -> AgentError {
    let message = format!(
        "{what} is {runs} runs, over the agent's cap of {AGENT_MAX_RUNS} (held-out reserve included); use `linterna goals` for larger budgets"
    );
    error(ErrorCode::Limit, message)
}

/// Refuses work past [`AGENT_MAX_RUNS`], counted as rule 22a counts it (the profiles the goals name), before the
/// file's own validation so the answer names the cap.
fn check_cap(action: GoalsAction, file: &GoalsFile) -> Result<(), AgentError> {
    let profiles: std::collections::BTreeSet<&str> =
        file.goals.iter().map(|g| g.profile.as_str()).collect();
    let n = u64::from(file.budget.runs_per_eval) * profiles.len() as u64;
    if let Some(max) = file.budget.max_runs.filter(|&m| m > AGENT_MAX_RUNS) {
        return Err(over_cap("budget.max_runs", max));
    }
    match action {
        GoalsAction::Evaluate if n > AGENT_MAX_RUNS => Err(over_cap("the evaluation", n)),
        GoalsAction::Tune if 5 * n > AGENT_MAX_RUNS => Err(over_cap(
            "the base evaluation with its held-out reserve",
            5 * n,
        )),
        _ => Ok(()),
    }
}

/// Refuses work whose runs could simulate more than [`AGENT_MAX_TICKS`]: an evaluation's runs, or a tune's whole
/// budget, times the resolved tick limit.
fn check_ticks(action: GoalsAction, file: &ResolvedFile) -> Result<(), AgentError> {
    let n = u64::from(file.file.budget.runs_per_eval) * file.run_profiles.len() as u64;
    let runs = match action {
        GoalsAction::Tune => file.file.budget.max_runs.unwrap_or(5 * n),
        _ => n,
    };
    let ticks = runs.saturating_mul(u64::from(file.max_ticks));
    if ticks > AGENT_MAX_TICKS {
        let message = format!(
            "the work is {runs} runs of up to {} ticks ({ticks} ticks), over the agent's cap of {AGENT_MAX_TICKS} ticks; use `linterna goals` for longer runs",
            file.max_ticks
        );
        return Err(error(ErrorCode::Limit, message));
    }
    Ok(())
}

impl Engine {
    /// Reads the goals document (exactly one of `path`, inside the root, and `inline`), finds its bot and resolves it.
    fn goals_file(
        &self,
        action: GoalsAction,
        path: Option<&Path>,
        inline: Option<Value>,
    ) -> Result<(String, goals::GoalRunner, ResolvedFile, &crate::GameEntry), AgentError> {
        let (name, doc) = match (path, inline) {
            (Some(path), None) => {
                let path = self.resolve(path)?;
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| super::io_error("read", &path, &e))?;
                let doc: Value = serde_json::from_str(&text)
                    .map_err(|e| error(ErrorCode::BadConfig, format!("{}: {e}", path.display())))?;
                (Some(stem(&path)), doc)
            }
            (None, Some(doc)) => (None, doc),
            _ => {
                let message = "goals takes exactly one of `path` (a goals file) and `goals` (the document inline)";
                return Err(error(ErrorCode::BadInputs, message.to_string()));
            }
        };
        let file: GoalsFile = serde_json::from_value(doc)
            .map_err(|e| error(ErrorCode::BadConfig, format!("the goals document: {e}")))?;
        check_cap(action, &file)?;
        let entry = self.registry.get(&file.game)?;
        let bot = file.players.first().map_or("", |p| p.bot.as_str());
        let Some(runner) = entry.bots.iter().find(|r| r.bot == bot).copied() else {
            return Err(AgentError {
                code: ErrorCode::BadConfig,
                message: format!("game {:?} has no bot {bot:?}", entry.name),
                valid: entry.bots.iter().map(|r| r.bot.to_string()).collect(),
            });
        };
        let resolved = runner
            .load(&file, &default_config(entry)?)
            .map_err(|errors| {
                let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
                error(
                    ErrorCode::BadConfig,
                    format!("the goals document has problems: {}", lines.join("; ")),
                )
            })?;
        check_ticks(action, &resolved)?;
        Ok((
            name.unwrap_or_else(|| format!("inline-{}", file.game)),
            runner,
            resolved,
            entry,
        ))
    }

    /// `goals`: evaluates the base config or tunes, writes the report and answers with its table and kept replays.
    pub(super) fn goals(
        &mut self,
        action: GoalsAction,
        path: Option<&Path>,
        inline: Option<Value>,
    ) -> Result<Response, AgentError> {
        let (name, runner, file, entry) = self.goals_file(action, path, inline)?;
        let root = match &self.files {
            Some(files) => files.root().to_path_buf(),
            None => {
                std::env::current_dir().map_err(|e| super::io_error("read", Path::new("."), &e))?
            }
        };
        let source = (self.goals_source)(entry.type_path, &root);
        let mut pool = LocalPool::new(file.file.budget.jobs.map(goals::exec::cap_jobs));
        let mut report = match action {
            GoalsAction::Evaluate => {
                let n = file.file.budget.runs_per_eval;
                let candidate = Candidate::base(file.file.params.len());
                let e = goals::evaluate::evaluate(&file, &runner, &mut pool, &candidate, 0..n)
                    .map_err(goals_error)?;
                Report::evaluation(&file, &runner, source, &e, [0, n], None)
            }
            GoalsAction::Tune => {
                let mut log = goals::search_log::SearchLog::default();
                let result = goals::tune::tune(&file, &runner, &mut pool, &mut |s| log.push(s))
                    .map_err(goals_error)?;
                log.finish(&result);
                Report::tune(&file, &runner, source, &result, &log, None)
            }
        }
        .map_err(goals_error)?;
        let folder = default_folder(&root, &name, &report);
        if holds_other_report(&folder, &report).map_err(goals_error)? {
            let message = format!(
                "{} holds a different report; move it away first",
                folder.display()
            );
            return Err(error(ErrorCode::Io, message));
        }
        let mut warnings = report.warnings.clone();
        let path = write_all(&mut report, &runner, &folder, &mut |n| {
            if n.starts_with("heat map") {
                warnings.push(n);
            }
        })
        .map_err(goals_error)?;
        let kept = report.kept.iter().filter_map(|k| {
            let path = k.path.as_ref()?;
            Some(KeptReplay {
                path: folder.join(path),
                tick: k.stop_tick,
                profile: k.profile.clone(),
                run: k.run,
                reasons: k.reasons.clone(),
            })
        });
        Ok(Response::Goals {
            report: path,
            goals: serde_json::to_value(&report.goals).unwrap_or(Value::Null),
            stop: report
                .stop
                .and_then(|s| serde_json::to_value(s).ok()?.as_str().map(String::from)),
            kept: kept.collect(),
            warnings,
        })
    }
}
