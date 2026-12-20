//! Replay-queries contract test 14: a query reports progress every 1,000 ticks and at the end, and a cancel ends it
//! with `cancelled` and no answer.

use agent::{Command, Engine, ErrorCode, Progress, Registry, Response, entry};
use game::Inputs;
use game::session::Session;
use pong::Pong;
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

/// Each call gets its own directory: tests in this file run in parallel in one process.
fn next_dir() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

const PONG: &str = include_str!("../../pong/pong.json");

fn replay_file() -> PathBuf {
    let config: serde_json::Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 600).unwrap();
    for _ in 0..2_500 {
        s.step(&Inputs::default());
    }
    let dir = std::env::temp_dir().join(format!(
        "linterna-rq-progress-{}-{}",
        std::process::id(),
        next_dir()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.json");
    std::fs::write(&path, serde_json::to_string(&s.record()).unwrap()).unwrap();
    path
}

struct Watcher {
    reports: RefCell<Vec<(u32, u32)>>,
    checks: Cell<u32>,
    cancel_after: u32,
}

impl Progress for Watcher {
    fn report(&self, done: u32, total: u32) {
        self.reports.borrow_mut().push((done, total));
    }
    fn cancelled(&self) -> bool {
        self.checks.set(self.checks.get() + 1);
        self.checks.get() > self.cancel_after
    }
}

fn run(path: &Path, cancel_after: u32) -> (Result<Response, agent::AgentError>, Vec<(u32, u32)>) {
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    let watcher = Watcher {
        reports: RefCell::new(Vec::new()),
        checks: Cell::new(0),
        cancel_after,
    };
    let cmd = Command::Query {
        path: path.to_path_buf(),
        questions: vec![json!({"changed": "/scores"})],
        from: None,
        to: None,
    };
    let answer = engine.execute(cmd, &watcher);
    (answer, watcher.reports.into_inner())
}

#[test]
fn progress_comes_every_thousand_ticks_and_at_the_end() {
    let path = replay_file();
    let (answer, reports) = run(&path, u32::MAX);
    assert!(matches!(answer, Ok(Response::Queried { .. })));
    assert_eq!(
        reports,
        vec![(1_000, 2_500), (2_000, 2_500), (2_500, 2_500)]
    );
}

#[test]
fn a_cancel_answers_cancelled() {
    let path = replay_file();
    let (answer, _) = run(&path, 1_500);
    let err = answer.unwrap_err();
    assert_eq!(err.code, ErrorCode::Cancelled, "{}", err.message);
}
