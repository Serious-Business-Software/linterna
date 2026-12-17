//! The run budget of a tune (rule 22a): every evaluation's cost in runs, with the held-out reserve kept aside.

use crate::error::GoalsError;
use crate::resolve::ResolvedFile;

/// The first run index of the held-out confirmation (rule 24).
pub const HELD_OUT_START: u32 = 1_000_000;

/// What a tune may still spend. An evaluation of `m` new run indices costs `m * P` runs, `P` being the number of
/// profiles the goals name; the held-out confirmation's `2 * (2n * P)` is reserved from the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunBudget {
    pub max_runs: u64,
    pub spent: u64,
    pub reserve: u64,
    pub profiles: u64,
}

impl RunBudget {
    /// The budget of a tune of `file`; refused without `max_runs` or below the base plus the reserve.
    pub fn new(file: &ResolvedFile) -> Result<RunBudget, GoalsError> {
        let profiles = file.run_profiles.len() as u64;
        let n = u64::from(file.file.budget.runs_per_eval);
        let max_runs = file
            .file
            .budget
            .max_runs
            .ok_or_else(|| GoalsError::invalid("budget.max_runs", "a tune needs max_runs"))?;
        let reserve = 4 * n * profiles;
        if max_runs < n * profiles + reserve {
            let reason = format!("must be at least {}", n * profiles + reserve);
            return Err(GoalsError::invalid("budget.max_runs", reason));
        }
        Ok(RunBudget {
            max_runs,
            spent: 0,
            reserve,
            profiles,
        })
    }

    /// The cost of running `runs` new run indices of every profile.
    pub fn cost(&self, runs: u32) -> u64 {
        u64::from(runs) * self.profiles
    }

    /// Whether `cost` more runs fit beside what was spent and the reserve.
    pub fn fits(&self, cost: u64) -> bool {
        self.spent + cost + self.reserve <= self.max_runs
    }

    pub fn charge(&mut self, cost: u64) {
        self.spent += cost;
    }

    /// Frees the reserve for the held-out confirmation.
    pub fn release(&mut self) {
        self.reserve = 0;
    }
}
