//! DG-5b2: `goals::conformance::executor`, the suite every executor runs, passes against `LocalPool` (contract
//! rules 20 and 21, test 16).

use goals::conformance::executor::{RUNNER, batch, check, file};
use goals::exec::{Executor, LocalPool};
use goals::{GoalsError, RunRecord};

#[test]
fn executor_conformance_local() {
    for jobs in [1, 4] {
        check(&mut LocalPool { jobs }).unwrap();
    }
}

/// An executor that drops the last record of every non-empty batch must fail the suite.
struct Lossy;

impl Executor for Lossy {
    fn run(
        &mut self,
        runner: &goals::runner::GoalRunner,
        file: &goals::ResolvedFile,
        batch: &goals::exec::Batch,
    ) -> Result<Vec<RunRecord>, GoalsError> {
        let mut records = LocalPool { jobs: 2 }.run(runner, file, batch)?;
        records.pop();
        Ok(records)
    }
}

/// An executor that swaps two records must fail the suite.
struct Shuffled;

impl Executor for Shuffled {
    fn run(
        &mut self,
        runner: &goals::runner::GoalRunner,
        file: &goals::ResolvedFile,
        batch: &goals::exec::Batch,
    ) -> Result<Vec<RunRecord>, GoalsError> {
        let mut records = LocalPool { jobs: 2 }.run(runner, file, batch)?;
        if records.len() > 2 {
            records.swap(1, 2);
        }
        Ok(records)
    }
}

#[test]
fn the_suite_catches_broken_executors() {
    assert!(check(&mut Lossy).unwrap_err().contains("records for"));
    assert!(check(&mut Shuffled).unwrap_err().contains("item 1"));
    let f = file(&[]);
    assert_eq!(f.run_profiles, vec![1]);
    assert_eq!(batch().items.len(), 48);
    assert_eq!(RUNNER.bot, "corridor-runner");
}
