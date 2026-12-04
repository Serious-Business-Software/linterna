//! Running independent gate checks at once while keeping the report in registry order.

/// Runs every job on its own thread and returns one result per job, in the order the jobs were given. A panicking job
/// is an error for its own row only; the other checks still finish. Joining in input order is what lets the caller
/// absorb rows in registry order even when the jobs complete in another order.
pub fn run_jobs<T: Send + 'static>(
    jobs: Vec<Box<dyn FnOnce() -> T + Send>>,
) -> Vec<Result<T, String>> {
    let handles: Vec<_> = jobs.into_iter().map(std::thread::spawn).collect();
    handles
        .into_iter()
        .map(|handle| handle.join().map_err(|_| "the check panicked".to_string()))
        .collect()
}

/// The checks the cached stage can run at the same time, in this order.
pub const STAGE: [&str; 3] = ["static", "red_green", "tests"];

/// Whether the gate should run the parallel stage: only with a validated dependency cache, so every job starts from
/// a seeded target instead of compiling third-party crates behind the others, and only when all three checks are
/// active. Without the cache the gate keeps its sequential order and single shared target.
pub fn stage(cache: bool, checks: &[(String, bool)]) -> bool {
    cache
        && STAGE
            .iter()
            .all(|id| checks.iter().any(|(name, on)| name == id && *on))
}

/// A check's target directory under one worktree.
pub fn target(root: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    root.join("target").join(suffix)
}
