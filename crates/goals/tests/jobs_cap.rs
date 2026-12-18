//! Review fix: a thread count taken from a goals file is capped at the machine's parallelism, so a document cannot
//! make the engine start a thread per run.

use goals::exec::cap_jobs;

#[test]
fn a_file_cannot_ask_for_more_threads_than_the_machine_has() {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as u32;
    assert_eq!(cap_jobs(100_000), cores);
    assert_eq!(cap_jobs(1), 1);
    assert_eq!(cap_jobs(0), 1);
}
