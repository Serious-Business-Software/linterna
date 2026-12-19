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

/// Whether this gate runs on a gogate server: the worker sets `GOGATE_JOB` for every job it runs.
pub fn on_gate_server() -> bool {
    std::env::var_os("GOGATE_JOB").is_some()
}

/// Whether the gate runs the parallel stage, given whether a dependency cache was configured, whether it seeded
/// every target, and whether the gate runs on a gogate server. With a cache the stage needs it seeded (as
/// `stage`). Without one it runs only on a gate server: the boxes have the cores for three jobs at once and only a
/// few dozen third-party crates to build per target, while a developer's machine keeps the sequential order. A
/// configured cache that failed to seed (a changed lock, a copy error) still falls back to the sequential order.
pub fn staged(cache: bool, seeded: bool, server: bool, checks: &[(String, bool)]) -> bool {
    let all = stage(true, checks);
    match cache {
        true => all && seeded,
        false => all && server,
    }
}

/// A check's target directory under one worktree.
pub fn target(root: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    root.join("target").join(suffix)
}
