//! What can go wrong loading a goals file or running its evaluations.

/// A goals error. Loading lists every problem it finds (one `Invalid` per field); a run error stops the evaluation.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum GoalsError {
    /// The file could not be read or is not the goals format's JSON.
    #[error("{path}: {reason}")]
    File { path: String, reason: String },
    /// A field breaks a rule of the format (rule 2).
    #[error("{field}: {reason}")]
    Invalid { field: String, reason: String },
    /// A run panicked; the game or its bot has a bug (rule 17).
    #[error("run {run} of candidate {candidate}, profile {profile} panicked: {message}")]
    RunPanicked {
        candidate: u32,
        profile: u16,
        run: u32,
        message: String,
    },
    /// Re-running a run gave a different record (rules 5 and 19).
    #[error(
        "run {run} gave a different record when run again: the game or its bot is not deterministic"
    )]
    Nondeterministic { run: u32 },
    /// A remote host's record differs from the local re-run (rule 21).
    #[error("host {host} returned a record for item {item} that differs from a local re-run")]
    RemoteDivergence { host: String, item: u32 },
    /// A condition could not be evaluated on a run's state (rule 8).
    #[error("run {run}, tick {tick}: {error}")]
    Condition { run: u32, tick: u32, error: String },
    /// Anything else that stops the work, such as a failed write.
    #[error("{0}")]
    Other(String),
}

impl GoalsError {
    /// An `Invalid` error naming `field`.
    pub fn invalid(field: impl Into<String>, reason: impl Into<String>) -> GoalsError {
        GoalsError::Invalid {
            field: field.into(),
            reason: reason.into(),
        }
    }
}
