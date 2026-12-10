use agent::{
    AgentError, Command, Engine, ErrorCode, NoProgress, Progress, Registry, Response, StepInputs,
    entry,
};
use game::Inputs;
use pong::Pong;
use serde_json::json;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

fn engine() -> Engine {
    Engine::new(Registry {
        entries: vec![entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")],
    })
}

fn run(e: &mut Engine, cmd: Command) -> Result<Response, AgentError> {
    e.execute(cmd, &NoProgress)
}

fn open(e: &mut Engine, sets: &[&str]) -> String {
    let cmd = Command::Open {
        game: "pong".into(),
        seed: 1,
        config: None,
        sets: sets.iter().map(|s| s.to_string()).collect(),
    };
    match run(e, cmd).unwrap() {
        Response::Opened { session, tick, .. } => {
            assert_eq!(tick, 0);
            session
        }
        other => panic!("expected Opened, got {other:?}"),
    }
}

fn step(session: &str, ticks: u32) -> Command {
    Command::Step {
        session: session.into(),
        ticks,
        inputs: StepInputs::default(),
    }
}

fn tick_hash(r: Response) -> (u32, String) {
    match r {
        Response::Stepped { tick, hash, .. } | Response::Tick { tick, hash } => (tick, hash),
        other => panic!("expected a tick and hash, got {other:?}"),
    }
}

#[test]
fn open_step_matches_cli_hash() {
    let mut e = engine();
    let s = open(&mut e, &["/p1=\"bot\"", "/p2=\"bot\""]);
    let r = run(&mut e, step(&s, 3600)).unwrap();
    let Response::Stepped {
        tick, hash, events, ..
    } = r
    else {
        panic!("expected Stepped");
    };
    assert_eq!((tick, hash.as_str()), (3600, "125a5681757a3348"));
    let recorded: Vec<_> = e.session(&s).unwrap().record().events.concat();
    assert_eq!(events, recorded, "events gathers every event of the call");
    let (tick, hash) = tick_hash(run(&mut e, Command::Hash { session: s }).unwrap());
    assert_eq!((tick, hash.as_str()), (3600, "125a5681757a3348"));
}

#[test]
fn state_pointer_reads_a_field() {
    let mut e = engine();
    let s = open(&mut e, &[]);
    let state = |p: &str| Command::State {
        session: s.clone(),
        pointer: Some(p.into()),
    };
    let Response::State { tick, value } = run(&mut e, state("/ball")).unwrap() else {
        panic!("expected State");
    };
    assert_eq!(tick, 0);
    // Pong's ball is its position, `[x, y]` (the brief expected an object; `/params` is the object field).
    assert_eq!(value.as_array().map(Vec::len), Some(2), "{value}");
    let Response::State { value, .. } = run(&mut e, state("/params")).unwrap() else {
        panic!("expected State");
    };
    assert!(value.is_object(), "{value}");
    let err = run(&mut e, state("/nope")).unwrap_err();
    assert_eq!(err.code, ErrorCode::BadPointer);
    assert!(err.valid.contains(&"ball".to_string()), "{err}");
    let whole = Command::State {
        session: s.clone(),
        pointer: None,
    };
    let Response::State { value, .. } = run(&mut e, whole).unwrap() else {
        panic!("expected State");
    };
    let keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    assert_eq!(err.valid, keys, "valid is every top-level key");
}

#[test]
fn seek_back_and_forward_within_history() {
    let mut e = engine();
    let s = open(&mut e, &[]);
    let at_100 = tick_hash(run(&mut e, step(&s, 100)).unwrap());
    let at_500 = tick_hash(run(&mut e, step(&s, 400)).unwrap());
    let at_600 = tick_hash(run(&mut e, step(&s, 100)).unwrap());
    assert_eq!((at_100.0, at_500.0, at_600.0), (100, 500, 600));
    let seek = |tick| Command::Seek {
        session: s.clone(),
        tick,
    };
    assert_eq!(tick_hash(run(&mut e, seek(100)).unwrap()), at_100);
    assert_eq!(tick_hash(run(&mut e, seek(500)).unwrap()), at_500);
    let err = run(&mut e, seek(601)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    assert!(err.message.contains("600"), "{err}");
    let err = run(&mut e, seek(10_000_001)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Limit);
    let now = tick_hash(run(&mut e, Command::Hash { session: s }).unwrap());
    assert_eq!(now, at_500, "a failed seek changes nothing");
}

#[test]
fn limits_are_enforced() {
    let mut e = engine();
    let s = open(&mut e, &[]);
    let err = run(&mut e, step(&s, 1_000_001)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Limit);
    assert!(err.message.contains("1000000"), "{err}");
    let wrong = Command::Step {
        session: s.clone(),
        ticks: 3,
        inputs: StepInputs::PerTick(vec![Inputs::default(); 2]),
    };
    let err = run(&mut e, wrong).unwrap_err();
    assert_eq!(err.code, ErrorCode::BadInputs);
    assert!(
        err.message.contains('2') && err.message.contains('3'),
        "{err}"
    );
    let (tick, _) = tick_hash(run(&mut e, Command::Hash { session: s }).unwrap());
    assert_eq!(tick, 0, "a refused step runs no ticks");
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

#[test]
fn cancel_mid_step_leaves_a_verifiable_session() {
    let mut e = engine();
    let s = open(&mut e, &["/p1=\"bot\""]);
    let p = cancel_after(250);
    let err = e.execute(step(&s, 5000), &p).unwrap_err();
    assert_eq!(err.code, ErrorCode::Cancelled);
    assert!(err.message.contains("250"), "{err}");
    let (tick, _) = tick_hash(run(&mut e, Command::Hash { session: s.clone() }).unwrap());
    assert_eq!(tick, 250);
    let record = e.session(&s).unwrap().record();
    assert_eq!(record.inputs.len(), 250);
    assert_eq!(game::replay::verify::<Pong>(&record).unwrap(), None);
}

#[test]
fn progress_is_reported_every_thousand_ticks_and_at_the_end() {
    let mut e = engine();
    let s = open(&mut e, &[]);
    let p = cancel_after(u32::MAX);
    e.execute(step(&s, 2500), &p).unwrap();
    let reports = p.reports.lock().unwrap().clone();
    assert_eq!(reports, vec![(1000, 2500), (2000, 2500), (2500, 2500)]);
    let p = cancel_after(u32::MAX);
    e.execute(step(&s, 2000), &p).unwrap();
    let reports = p.reports.lock().unwrap().clone();
    assert_eq!(reports, vec![(1000, 2000), (2000, 2000)]);
}

#[test]
fn errors_name_the_problem_and_the_choices() {
    let mut e = engine();
    let s1 = open(&mut e, &[]);
    let s2 = open(&mut e, &[]);
    assert_eq!((s1.as_str(), s2.as_str()), ("s1", "s2"));
    let err = run(
        &mut e,
        Command::Hash {
            session: "s9".into(),
        },
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownSession);
    assert!(err.message.contains("s9"), "{err}");
    assert_eq!(err.valid, vec!["s1".to_string(), "s2".to_string()]);
    let closed = run(
        &mut e,
        Command::Close {
            session: s1.clone(),
        },
    )
    .unwrap();
    assert!(matches!(closed, Response::Closed));
    let err = run(
        &mut e,
        Command::Hash {
            session: s1.clone(),
        },
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownSession);
    assert_eq!(err.valid, vec!["s2".to_string()]);
    let err = run(&mut e, Command::Close { session: s1 }).unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownSession);
    assert_eq!(open(&mut e, &[]), "s3", "ids are never reused");
    let unknown = Command::Open {
        game: "pnog".into(),
        seed: 1,
        config: None,
        sets: Vec::new(),
    };
    let err = run(&mut e, unknown).unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownGame);
    assert!(err.message.contains("pnog"), "{err}");
    assert_eq!(err.valid, vec!["pong".to_string()]);
    for (set, named) in [
        ("/win_score=\"x\"", "/win_score"),
        ("/p2=\"robot\"", "/p2"),
        ("/nope=1", "/nope"),
        ("/p2=bot", "/p2"),
    ] {
        let bad = Command::Open {
            game: "pong".into(),
            seed: 1,
            config: None,
            sets: vec![set.into()],
        };
        let err = run(&mut e, bad).unwrap_err();
        assert_eq!(err.code, ErrorCode::BadConfig, "{set}: {err}");
        assert!(err.message.contains(named), "{set}: {err}");
    }
    let err = run(&mut e, Command::Schema { game: "x".into() }).unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownGame);
    let err = run(
        &mut e,
        Command::Fork {
            session: "s99".into(),
        },
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownSession);
    assert_eq!(err.valid, vec![s2, "s3".to_string()]);
}

#[test]
fn a_malformed_config_is_bad_config_with_the_original_message() {
    let mut e = engine();
    let mut config: serde_json::Value =
        serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    config["win_score"] = json!("x");
    let cmd = Command::Open {
        game: "pong".into(),
        seed: 1,
        config: Some(config),
        sets: Vec::new(),
    };
    let err = run(&mut e, cmd).unwrap_err();
    assert_eq!(err.code, ErrorCode::BadConfig);
    assert!(
        err.message.contains("expected u32"),
        "serde's message is kept: {err}"
    );
    let err = run(
        &mut e,
        Command::Hash {
            session: "s1".into(),
        },
    )
    .unwrap_err();
    assert!(
        err.valid.is_empty(),
        "a failed open makes no session: {err}"
    );
}

#[test]
fn games_and_schema_describe_the_registry() {
    let mut e = engine();
    let Response::Games { games } = run(&mut e, Command::Games).unwrap() else {
        panic!("expected Games");
    };
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].name, "pong");
    assert_eq!(games[0].description, "Pong");
    let r = run(
        &mut e,
        Command::Schema {
            game: "pong".into(),
        },
    )
    .unwrap();
    let Response::Schema {
        schema,
        default_config,
    } = r
    else {
        panic!("expected Schema");
    };
    assert!(schema.is_object());
    assert_eq!(default_config["win_score"], 7);
}
