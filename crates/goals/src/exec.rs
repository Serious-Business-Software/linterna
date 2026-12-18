//! Executors: what runs a batch of runs (rule 17), locally on threads here and on remote hosts in `goals_remote`.

use crate::error::GoalsError;
use crate::param::Candidate;
use crate::record::RunRecord;
use crate::resolve::ResolvedFile;
use crate::runner::GoalRunner;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Work to do: runs of candidates, each fully determined by (file, candidate, profile, run index).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    /// `(candidate, profile, run)`: an index into `candidates`, a profile number and a run index.
    pub items: Vec<(u32, u16, u32)>,
    pub candidates: Vec<Candidate>,
}

/// Runs a batch. Every implementation returns each item's record, in the batch's item order, with the item's
/// candidate number set, or an error; neither may depend on how the work was split (rule 20).
pub trait Executor {
    fn run(
        &mut self,
        runner: &GoalRunner,
        file: &ResolvedFile,
        batch: &Batch,
    ) -> Result<Vec<RunRecord>, GoalsError>;
}

/// Runs a batch on `jobs` threads of this machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalPool {
    pub jobs: u32,
}

impl LocalPool {
    /// `jobs` threads, at least one; by default the machine's available parallelism minus one (rule 17).
    pub fn new(jobs: Option<u32>) -> LocalPool {
        let jobs = jobs.unwrap_or_else(|| {
            let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
            cores.saturating_sub(1) as u32
        });
        LocalPool { jobs: jobs.max(1) }
    }
}

/// One item, run from scratch, its panic caught and its record numbered with the item's candidate.
pub fn run_one(
    runner: &GoalRunner,
    file: &ResolvedFile,
    batch: &Batch,
    item: (u32, u16, u32),
) -> Result<RunRecord, GoalsError> {
    let (candidate, profile, run) = item;
    let Some(values) = batch.candidates.get(candidate as usize) else {
        let reason = format!("item names candidate {candidate}, which the batch lacks");
        return Err(GoalsError::invalid("batch", reason));
    };
    match catch_unwind(AssertUnwindSafe(|| {
        (runner.run_item)(file, values, profile, run)
    })) {
        Ok(record) => record.map(|r| RunRecord { candidate, ..r }),
        Err(payload) => Err(GoalsError::RunPanicked {
            candidate,
            profile,
            run,
            message: panic_message(payload.as_ref()),
        }),
    }
}

impl Executor for LocalPool {
    /// Workers take the next item index from an atomic counter and write each record into the item's own slot.
    /// After a failure no worker takes a new item, but each finishes its current one; since indices are handed out
    /// in order, every item below a failing one has been taken and finished, so the error reported (the failing
    /// item with the lowest index) is the same for any number of jobs.
    fn run(
        &mut self,
        runner: &GoalRunner,
        file: &ResolvedFile,
        batch: &Batch,
    ) -> Result<Vec<RunRecord>, GoalsError> {
        let slots: Vec<Mutex<Option<Result<RunRecord, GoalsError>>>> =
            batch.items.iter().map(|_| Mutex::new(None)).collect();
        let next = AtomicUsize::new(0);
        let failed = AtomicBool::new(false);
        let workers = (self.jobs.max(1) as usize).min(batch.items.len().max(1));
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    while !failed.load(Ordering::SeqCst) {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        let Some(item) = batch.items.get(i) else {
                            break;
                        };
                        let result = run_one(runner, file, batch, *item);
                        if result.is_err() {
                            failed.store(true, Ordering::SeqCst);
                        }
                        *slots[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
                    }
                });
            }
        });
        let mut records = Vec::with_capacity(slots.len());
        for slot in slots {
            match slot.into_inner().unwrap_or_else(|e| e.into_inner()) {
                Some(Ok(record)) => records.push(record),
                Some(Err(e)) => return Err(e),
                // Not taken: a lower item failed, and the loop returns its error before reaching here.
                None => return Err(GoalsError::Other("an item was not run".into())),
            }
        }
        Ok(records)
    }
}

/// A caught panic's message, for `GoalsError::RunPanicked`.
pub(crate) fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    match (
        payload.downcast_ref::<&str>(),
        payload.downcast_ref::<String>(),
    ) {
        (Some(s), _) => (*s).to_string(),
        (None, Some(s)) => s.clone(),
        (None, None) => "a panic without a message".to_string(),
    }
}

/// A thread count from a goals file (`budget.jobs`), at least 1 and at most the machine's parallelism, so a file
/// cannot ask for a thread per run; `--jobs` on the command line is the person's own choice and is not capped.
pub fn cap_jobs(jobs: u32) -> u32 {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    jobs.clamp(1, u32::try_from(cores).unwrap_or(u32::MAX))
}
