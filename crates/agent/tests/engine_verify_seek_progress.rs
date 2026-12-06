//! `verify` and `seek` report progress and stop on a cancel, like `step` and `load`.

use agent::{
    AgentError, Command, Engine, ErrorCode, NoProgress, Progress, Registry, Response, StepInputs,
    entry,
};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

fn engine() -> Engine {
    Engine::new(Registry {
        entries: vec![entry::<pong::Pong>(
            include_str!("../../pong/pong.json"),
            "Pong",
        )],
    })
}

fn run(e: &mut Engine, cmd: Command) -> Result<Response, AgentError> {
    e.execute(cmd, &NoProgress)
}

/// A scratch file that is removed when dropped, even if the test panics.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let file = format!("linterna-verify-{}-{name}.json", std::process::id());
        Scratch(std::env::temp_dir().join(file))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Records every report and says "cancelled" once it has been asked `limit` times.
struct CancelAfter {
    limit: u32,
    checks: AtomicU32,
    reports: Mutex<Vec<(u32, u32)>>,
}

impl Progress for CancelAfter {
    fn report(&self, done: u32, total: u32) {
        self.reports.lock().unwrap().push((done, total));
    }
    fn cancelled(&self) -> bool {
        self.checks.fetch_add(1, Ordering::SeqCst) >= self.limit
    }
}

fn cancel_after(limit: u32) -> CancelAfter {
    CancelAfter {
        limit,
        checks: AtomicU32::new(0),
        reports: Mutex::new(Vec::new()),
    }
}

/// Opens a bots-only Pong session and steps it `ticks` ticks.
fn stepped(e: &mut Engine, ticks: u32) -> String {
    let open = Command::Open {
        game: "pong".into(),
        seed: 1,
        config: None,
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
    };
    let Response::Opened { session, .. } = run(e, open).unwrap() else {
        panic!("expected Opened");
    };
    let step = Command::Step {
        session: session.clone(),
        ticks,
        inputs: StepInputs::default(),
    };
    run(e, step).unwrap();
    session
}

fn saved(ticks: u32, name: &str) -> Scratch {
    let file = Scratch::new(name);
    let mut e = engine();
    let session = stepped(&mut e, ticks);
    let save = Command::Save {
        session,
        path: file.0.clone(),
    };
    run(&mut e, save).unwrap();
    file
}

fn verify(file: &Scratch) -> Command {
    Command::Verify {
        path: file.0.clone(),
    }
}

#[test]
fn verify_reports_progress_like_step() {
    let file = saved(2500, "progress");
    let p = cancel_after(u32::MAX);
    let r = engine().execute(verify(&file), &p).unwrap();
    assert!(matches!(r, Response::Verified { ok: true, .. }), "{r:?}");
    let reports = p.reports.lock().unwrap().clone();
    assert_eq!(reports, [(1000, 2500), (2000, 2500), (2500, 2500)]);
}

#[test]
fn verify_stops_at_the_first_divergence() {
    let file = saved(2500, "diverge");
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file.0).unwrap()).unwrap();
    json["hashes"][1500] = serde_json::json!("0000000000000000");
    std::fs::write(&file.0, json.to_string()).unwrap();
    let p = cancel_after(u32::MAX);
    let r = engine().execute(verify(&file), &p).unwrap();
    let Response::Verified { ok, tick, what } = r else {
        panic!("expected Verified");
    };
    assert_eq!(
        (ok, tick, what.as_deref()),
        (false, Some(1500), Some("hash"))
    );
    let reports = p.reports.lock().unwrap().clone();
    assert_eq!(reports, [(1000, 2500), (1501, 2500)]);
}

#[test]
fn a_cancelled_verify_is_cancelled() {
    let file = saved(300, "cancel");
    let err = engine()
        .execute(verify(&file), &cancel_after(100))
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Cancelled, "{err}");
}

#[test]
fn seek_reports_progress_and_a_cancel_changes_nothing() {
    let mut e = engine();
    let s = stepped(&mut e, 100);
    let seek = |tick| Command::Seek {
        session: s.clone(),
        tick,
    };
    // The nearest snapshot at or before tick 50 is tick 0, so the seek re-runs 50 ticks.
    let p = cancel_after(u32::MAX);
    let Response::Tick { tick, hash } = e.execute(seek(50), &p).unwrap() else {
        panic!("expected Tick");
    };
    assert_eq!(tick, 50);
    assert_eq!(p.reports.lock().unwrap().clone(), [(50, 50)]);
    let err = e.execute(seek(10), &cancel_after(5)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Cancelled, "{err}");
    assert!(err.message.contains("tick 50"), "{err}");
    let now = run(&mut e, Command::Hash { session: s.clone() }).unwrap();
    assert!(
        matches!(&now, Response::Tick { tick: 50, hash: h } if *h == hash),
        "a cancelled seek changes nothing: {now:?}"
    );
}
