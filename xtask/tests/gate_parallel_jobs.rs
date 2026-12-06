use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use xtask::gate::parallel::run_jobs;

type Job = Box<dyn FnOnce() -> u32 + Send>;

#[test]
fn jobs_run_at_the_same_time_and_results_keep_the_registry_order() {
    let (started_tx, started_rx) = mpsc::channel::<u32>();
    let started_rx = Arc::new(Mutex::new(started_rx));
    let mut jobs: Vec<Job> = Vec::new();
    for i in 0..2 {
        let tx = started_tx.clone();
        let rx = started_rx.clone();
        jobs.push(Box::new(move || {
            tx.send(i).unwrap();
            let other = rx
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .recv_timeout(Duration::from_secs(2));
            assert!(other.is_ok(), "job {i} ran before the other job started");
            i
        }));
    }
    drop(started_tx);
    let results = run_jobs(jobs);
    assert_eq!(
        results.into_iter().map(Result::unwrap).collect::<Vec<_>>(),
        vec![0, 1]
    );
}

#[test]
fn a_panicking_job_is_an_error_for_that_row_only() {
    let jobs: Vec<Job> = vec![
        Box::new(|| 1),
        Box::new(|| panic!("this row failed")),
        Box::new(|| 3),
    ];
    let results = run_jobs(jobs);
    assert_eq!(results.len(), 3);
    assert_eq!(results[0].as_ref().unwrap(), &1);
    assert!(results[1].is_err());
    assert_eq!(results[2].as_ref().unwrap(), &3);
}

#[test]
fn no_jobs_is_an_empty_stage() {
    assert!(run_jobs(Vec::<Job>::new()).is_empty());
}
