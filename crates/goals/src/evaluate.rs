//! Evaluations: one candidate's runs over a range of run indices, its goal results, loss and digest (rules 5, 15,
//! 16 and 20).

use crate::digest::digest;
use crate::error::GoalsError;
use crate::exec::{Batch, Executor, run_one};
use crate::param::Candidate;
use crate::record::{RunRecord, hash_in, hash_out};
use crate::resolve::ResolvedFile;
use crate::runner::GoalRunner;
use crate::status::{GoalResult, loss, try_goal_result};
use fixed::StateHash;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// One candidate's evaluation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evaluation {
    pub candidate: Candidate,
    /// By profile, then run index; each record's `candidate` is the candidate's number in its batch.
    pub records: Vec<RunRecord>,
    /// In the file's goal order.
    pub goals: Vec<GoalResult>,
    pub loss: u64,
    #[serde(serialize_with = "hash_out", deserialize_with = "hash_in")]
    pub digest: StateHash,
}

/// Evaluates `candidate` on runs `runs` of every profile the file's runs play.
pub fn evaluate(
    file: &ResolvedFile,
    runner: &GoalRunner,
    exec: &mut dyn Executor,
    candidate: &Candidate,
    runs: Range<u32>,
) -> Result<Evaluation, GoalsError> {
    let mut all = evaluate_many(file, runner, exec, std::slice::from_ref(candidate), runs)?;
    Ok(all.remove(0))
}

/// Evaluates several candidates in one batch (so an executor can spread all their runs at once). Items are ordered
/// by candidate, then profile, then run index; record `candidate` numbers are the indices in `candidates`.
pub fn evaluate_many(
    file: &ResolvedFile,
    runner: &GoalRunner,
    exec: &mut dyn Executor,
    candidates: &[Candidate],
    runs: Range<u32>,
) -> Result<Vec<Evaluation>, GoalsError> {
    if runs.is_empty() || candidates.is_empty() {
        return Err(GoalsError::invalid(
            "runs",
            "an evaluation needs runs and a candidate",
        ));
    }
    // The statistics' integer headroom assumes at most this many values per profile.
    if runs.len() > crate::MAX_RUNS as usize {
        return Err(GoalsError::invalid(
            "runs",
            "an evaluation runs at most 1000000 runs per profile",
        ));
    }
    let mut items = Vec::new();
    for c in 0..candidates.len() as u32 {
        for profile in &file.run_profiles {
            items.extend(runs.clone().map(|run| (c, *profile, run)));
        }
    }
    let batch = Batch {
        items,
        candidates: candidates.to_vec(),
    };
    let records = exec.run(runner, file, &batch)?;
    if records.len() != batch.items.len() {
        let reason = format!("{} records for {} items", records.len(), batch.items.len());
        return Err(GoalsError::Other(reason));
    }
    let per = batch.items.len() / candidates.len().max(1);
    let mut out = Vec::with_capacity(candidates.len());
    for (c, chunk) in records
        .chunks(per.max(1))
        .enumerate()
        .take(candidates.len())
    {
        recheck(runner, file, &batch, chunk)?;
        let goals = file
            .goals
            .iter()
            .map(|g| try_goal_result(file, g, chunk))
            .collect::<Result<Vec<GoalResult>, GoalsError>>()?;
        out.push(Evaluation {
            candidate: candidates[c].clone(),
            records: chunk.to_vec(),
            loss: loss(file, &goals),
            goals,
            digest: digest(chunk)?,
        });
    }
    Ok(out)
}

/// Rule 5: the lowest-index run of each profile is run again here, and its record must be identical; a bot that
/// keeps state across runs (a global counter, a cache) fails with `Nondeterministic`.
fn recheck(
    runner: &GoalRunner,
    file: &ResolvedFile,
    batch: &Batch,
    records: &[RunRecord],
) -> Result<(), GoalsError> {
    for profile in &file.run_profiles {
        let first = records
            .iter()
            .filter(|r| r.profile == *profile)
            .min_by_key(|r| r.run);
        if let Some(r) = first {
            let again = run_one(runner, file, batch, (r.candidate, r.profile, r.run))?;
            if again != *r {
                return Err(GoalsError::Nondeterministic { run: r.run });
            }
        }
    }
    Ok(())
}

/// An evaluation from records already run (a prefix of a cached evaluation, or two ranges merged): the records sorted
/// by profile, then run index, with their goal results, loss and digest.
pub fn assemble(
    file: &ResolvedFile,
    candidate: &Candidate,
    mut records: Vec<RunRecord>,
) -> Result<Evaluation, GoalsError> {
    records.sort_by_key(|r| (r.profile, r.run));
    let goals = file
        .goals
        .iter()
        .map(|g| try_goal_result(file, g, &records))
        .collect::<Result<Vec<GoalResult>, GoalsError>>()?;
    Ok(Evaluation {
        candidate: candidate.clone(),
        loss: loss(file, &goals),
        goals,
        digest: digest(&records)?,
        records,
    })
}
