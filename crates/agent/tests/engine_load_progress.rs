use agent::{
    AgentError, Command, Engine, ErrorCode, MAX_STEP_TICKS, NoProgress, Progress, Registry,
    Response, StepInputs, entry,
};
use std::path::{Path, PathBuf};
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
        let file = format!("linterna-load-{}-{name}", std::process::id());
        Scratch(std::env::temp_dir().join(file))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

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

/// Saves a bots-only Pong session of `ticks` ticks to `path`.
fn saved_replay(path: &Path, ticks: u32) {
    let mut e = engine();
    let open = Command::Open {
        game: "pong".into(),
        seed: 1,
        config: None,
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
    };
    let Response::Opened { session, .. } = run(&mut e, open).unwrap() else {
        panic!("expected Opened");
    };
    let step = Command::Step {
        session: session.clone(),
        ticks,
        inputs: StepInputs::default(),
    };
    run(&mut e, step).unwrap();
    let save = Command::Save {
        session,
        path: path.to_path_buf(),
    };
    run(&mut e, save).unwrap();
}

fn load(path: &Path, tick: Option<u32>) -> Command {
    Command::Load {
        path: path.to_path_buf(),
        tick,
    }
}

#[test]
fn load_past_the_step_limit_is_refused() {
    let file = Scratch::new("limit.json");
    saved_replay(&file.0, 10);
    let mut e = engine();
    let err = run(&mut e, load(&file.0, Some(MAX_STEP_TICKS + 1))).unwrap_err();
    assert_eq!(err.code, ErrorCode::Limit, "{err}");
    assert!(err.message.contains(&MAX_STEP_TICKS.to_string()), "{err}");
}

#[test]
fn load_reports_progress_like_step() {
    let file = Scratch::new("progress.json");
    saved_replay(&file.0, 2500);
    let mut e = engine();
    let p = cancel_after(u32::MAX);
    e.execute(load(&file.0, None), &p).unwrap();
    let reports = p.reports.lock().unwrap().clone();
    assert_eq!(reports, vec![(1000, 2500), (2000, 2500), (2500, 2500)]);
}

#[test]
fn cancelled_load_leaves_a_verifiable_session_at_a_whole_tick() {
    let file = Scratch::new("cancel.json");
    saved_replay(&file.0, 2500);
    let mut e = engine();
    let p = cancel_after(700);
    let err = e.execute(load(&file.0, None), &p).unwrap_err();
    assert_eq!(err.code, ErrorCode::Cancelled, "{err}");
    assert!(err.message.contains("700"), "{err}");
    assert!(err.message.contains("s1"), "{err}");
    let session = e.session("s1").unwrap();
    assert_eq!(session.tick(), 700);
    let resaved = Scratch::new("cancel-resaved.json");
    let save = Command::Save {
        session: "s1".into(),
        path: resaved.0.clone(),
    };
    let Response::Saved { ticks, .. } = run(&mut e, save).unwrap() else {
        panic!("expected Saved");
    };
    assert_eq!(ticks, 700);
    let verify = Command::Verify {
        path: resaved.0.clone(),
    };
    let Response::Verified { ok, .. } = run(&mut e, verify).unwrap() else {
        panic!("expected Verified");
    };
    assert!(ok);
}
