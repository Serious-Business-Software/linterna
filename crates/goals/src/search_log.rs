//! The search log (rule 22): every evaluation a tune asked for, cached ones marked, then the held-out steps.

use crate::error::GoalsError;
use crate::tune::{TuneResult, TuneStep};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchLog {
    pub steps: Vec<TuneStep>,
}

impl SearchLog {
    /// Adds a search step (the `log` callback of `tune`).
    pub fn push(&mut self, step: &TuneStep) {
        self.steps.push(step.clone());
    }

    /// Adds the result's held-out steps, which follow the search.
    pub fn finish(&mut self, result: &TuneResult) {
        self.steps.extend(result.held_out_steps.iter().cloned());
    }

    /// The runs the logged steps cost.
    pub fn spent(&self) -> u64 {
        self.steps.iter().map(|s| s.cost).sum()
    }

    /// One JSON line per step, for a log written as it grows (and kept when a tune fails).
    pub fn lines(&self) -> Result<String, GoalsError> {
        let mut out = String::new();
        for step in &self.steps {
            out += &serde_json::to_string(step).map_err(|e| GoalsError::Other(e.to_string()))?;
            out.push('\n');
        }
        Ok(out)
    }
}
