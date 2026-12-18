//! `reproduce` (rule 20): re-runs a report's evaluations and compares records and digests, naming the first run
//! whose record differs.

use crate::error::GoalsError;
use crate::evaluate::evaluate;
use crate::exec::Executor;
use crate::report::{Report, Tree};
use crate::runner::GoalRunner;

/// The first reported run whose record differs on re-running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub evaluation: String,
    pub profile: u16,
    pub run: u32,
}

/// What `reproduce` found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reproduction {
    pub mismatch: Option<Mismatch>,
    pub warnings: Vec<String>,
}

/// Re-runs every reported evaluation and compares records and digests (rule 20).
pub fn reproduce(
    report: &Report,
    runner: &GoalRunner,
    exec: &mut dyn Executor,
) -> Result<Reproduction, GoalsError> {
    let source = &report.provenance.source;
    let mut warnings = Vec::new();
    if source.engine_tree != Tree::Clean || source.game_tree != Tree::Clean {
        warnings.push("the report was made from a dirty or unknown working tree, so reproduce cannot check the code".into());
    }
    let file = &runner.reload(&report.provenance.file)?;
    let digests = &report.provenance.digests;
    let named = digests.len() == report.evaluations.len()
        && digests
            .iter()
            .zip(&report.evaluations)
            .all(|(d, r)| d.name == r.name && d.runs == r.runs);
    if !named {
        return Err(GoalsError::invalid(
            "provenance.digests",
            "must name each evaluation, with its runs, in order",
        ));
    }
    for (r, d) in report.evaluations.iter().zip(&report.provenance.digests) {
        let again = evaluate(
            file,
            runner,
            exec,
            &r.evaluation.candidate,
            r.runs[0]..r.runs[1],
        )?;
        let stored = &r.evaluation.records;
        if again.digest.to_hex() == d.digest && again.records == *stored {
            continue;
        }
        let i =
            (0..stored.len().min(again.records.len())).find(|i| stored[*i] != again.records[*i]);
        let at = i.map_or(stored.len().min(again.records.len()), |i| i);
        let record = stored.get(at).or(again.records.get(at));
        let (profile, run) = record.map_or((0, r.runs[0]), |x| (x.profile, x.run));
        let mismatch = Mismatch {
            evaluation: r.name.clone(),
            profile,
            run,
        };
        return Ok(Reproduction {
            mismatch: Some(mismatch),
            warnings,
        });
    }
    Ok(Reproduction {
        mismatch: None,
        warnings,
    })
}
