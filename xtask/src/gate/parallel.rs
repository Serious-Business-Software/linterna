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
