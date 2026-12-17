//! The report (rule 20): provenance, the goal table, the search log and the reported evaluations with their records,
//! as `report.json` (`goals::reproduce` re-runs them).

use crate::error::GoalsError;
use crate::evaluate::Evaluation;
use crate::file::{Target, Unit};
use crate::keep::{Kept, select, write_replays};
use crate::param::Candidate;
use crate::resolve::ResolvedFile;
use crate::runner::GoalRunner;
use crate::search_log::SearchLog;
use crate::status::{GoalResult, Status};
use crate::tune::{StopReason, TuneResult, TuneStep};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// A checkout's state, from `git status --porcelain` run by the caller; `Unknown` where git or the checkout is
/// unavailable, which `reproduce` treats like a dirty tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tree {
    Clean,
    Dirty,
    Unknown,
}

/// What the caller knows about the code that made the report (the `goals` crate spawns no processes).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub engine_commit: String,
    pub engine_tree: Tree,
    pub game_crate: String,
    pub game_commit: String,
    pub game_tree: Tree,
    /// A hash of `Cargo.lock`.
    pub cargo_lock: String,
    pub rustc: String,
}

/// One reported evaluation's digest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DigestRef {
    pub name: String,
    pub runs: [u32; 2],
    pub digest: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    #[serde(flatten)]
    pub source: Source,
    pub file: ResolvedFile,
    pub digests: Vec<DigestRef>,
}

/// One goal's line in the table: the base (`before`, for a tune) and the reported candidate (`after`), both on the
/// reported runs, plus the chosen candidate's status on the search range (for a tune).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalRow {
    pub name: String,
    pub profile: String,
    pub metric: String,
    pub target: Target,
    pub unit: Unit,
    pub weight: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<GoalResult>,
    pub after: GoalResult,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<Status>,
}

/// An evaluation the report stands on, with every record, so `reproduce` can name a differing run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reported {
    pub name: String,
    pub runs: [u32; 2],
    pub evaluation: Evaluation,
}

/// Wall-clock facts, which no digest or comparison reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timing {
    pub started: String,
    pub seconds: u64,
    pub runs_per_second: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub version: u32,
    pub game: String,
    pub bot: String,
    pub provenance: Provenance,
    /// The reported candidate and the config values it writes.
    pub candidate: Candidate,
    pub values: Vec<(String, Value)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<StopReason>,
    /// Runs charged to the tune's budget, and the budget.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spent: Option<[u64; 2]>,
    pub goals: Vec<GoalRow>,
    pub warnings: Vec<String>,
    pub search_log: Vec<TuneStep>,
    pub evaluations: Vec<Reported>,
    /// The final evaluation's kept runs (rule 19), once `keep_replays` ran.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Kept>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timing: Option<Timing>,
}

fn rows(
    file: &ResolvedFile,
    before: Option<&Evaluation>,
    after: &Evaluation,
    search: Option<&Evaluation>,
) -> Vec<GoalRow> {
    let profiles: Vec<&String> = file.file.profiles.keys().collect();
    let each = file.goals.iter().enumerate();
    each.map(|(i, g)| GoalRow {
        name: g.name.clone(),
        profile: profiles[usize::from(g.profile)].clone(),
        metric: file.metric_names[usize::from(g.metric)].clone(),
        target: g.target,
        unit: g.unit,
        weight: g.weight,
        before: before.map(|e| e.goals[i].clone()),
        after: after.goals[i].clone(),
        search: search.map(|e| e.goals[i].status),
    })
    .collect()
}

impl Report {
    fn new(
        file: &ResolvedFile,
        runner: &GoalRunner,
        source: Source,
        reported: Vec<Reported>,
        goals: Vec<GoalRow>,
    ) -> Result<Report, GoalsError> {
        let candidate = reported
            .last()
            .map(|r| r.evaluation.candidate.clone())
            .unwrap_or_else(|| Candidate::base(file.file.params.len()));
        let values = candidate
            .overrides(&file.file.params)
            .map_err(|e| GoalsError::invalid("params", e))?;
        let mut warnings: Vec<String> = goals
            .iter()
            .filter_map(|g| g.after.warning.clone())
            .collect();
        for g in &goals {
            if g.search == Some(Status::Met) && g.after.status != Status::Met {
                warnings.push(format!(
                    "goal {} was Met on the search runs but not on the held-out runs",
                    g.name
                ));
            }
        }
        let digests = reported
            .iter()
            .map(|r| DigestRef {
                name: r.name.clone(),
                runs: r.runs,
                digest: r.evaluation.digest.to_hex(),
            })
            .collect();
        Ok(Report {
            version: 1,
            game: runner.game.to_string(),
            bot: runner.bot.to_string(),
            provenance: Provenance {
                source,
                file: file.clone(),
                digests,
            },
            candidate,
            values,
            stop: None,
            spent: None,
            goals,
            warnings,
            search_log: Vec::new(),
            evaluations: reported,
            kept: Vec::new(),
            timing: None,
        })
    }

    /// The report of one evaluation on runs `runs` (`linterna goals evaluate`).
    pub fn evaluation(
        file: &ResolvedFile,
        runner: &GoalRunner,
        source: Source,
        e: &Evaluation,
        runs: [u32; 2],
        timing: Option<Timing>,
    ) -> Result<Report, GoalsError> {
        let reported = vec![Reported {
            name: "evaluation".into(),
            runs,
            evaluation: e.clone(),
        }];
        let mut report = Report::new(file, runner, source, reported, rows(file, None, e, None))?;
        report.timing = timing;
        Ok(report)
    }

    /// The report of a tune: the held-out evaluations of the base and the chosen candidate are its headline (rule 24).
    pub fn tune(
        file: &ResolvedFile,
        runner: &GoalRunner,
        source: Source,
        result: &TuneResult,
        log: &SearchLog,
        timing: Option<Timing>,
    ) -> Result<Report, GoalsError> {
        let [base, chosen] = &result.held_out;
        let runs = result.held_out_steps[0].range;
        let reported = vec![
            Reported {
                name: "held_out_base".into(),
                runs,
                evaluation: base.clone(),
            },
            Reported {
                name: "held_out_chosen".into(),
                runs,
                evaluation: chosen.clone(),
            },
        ];
        let goals = rows(file, Some(base), chosen, Some(&result.evaluation));
        let mut report = Report::new(file, runner, source, reported, goals)?;
        report.stop = Some(result.stop);
        report.spent = Some([result.spent, file.file.budget.max_runs.unwrap_or(0)]);
        report.search_log = log.steps.clone();
        report.timing = timing;
        Ok(report)
    }

    /// Keeps runs of the final evaluation (the last reported) and writes their replays under `dir` (rule 19).
    pub fn keep_replays(&mut self, runner: &GoalRunner, dir: &Path) -> Result<(), GoalsError> {
        let Some(last) = self.evaluations.last() else {
            return Ok(());
        };
        let file = &self.provenance.file;
        let mut kept = select(file, &last.evaluation);
        write_replays(file, runner, &last.evaluation, &mut kept, dir)?;
        self.kept = kept;
        Ok(())
    }

    pub fn from_json(text: &str) -> Result<Report, GoalsError> {
        serde_json::from_str(text).map_err(|e| GoalsError::File {
            path: "report.json".into(),
            reason: e.to_string(),
        })
    }

    /// Writes `report.json` into `dir` and returns its path.
    pub fn write_json(&self, dir: &Path) -> Result<PathBuf, GoalsError> {
        let path = dir.join("report.json");
        let text =
            serde_json::to_string_pretty(self).map_err(|e| GoalsError::Other(e.to_string()))?;
        std::fs::write(&path, text + "\n").map_err(|e| GoalsError::File {
            path: path.display().to_string(),
            reason: e.to_string(),
        })?;
        Ok(path)
    }
}
