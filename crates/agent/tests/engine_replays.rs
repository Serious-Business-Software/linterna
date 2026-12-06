use agent::{
    AgentError, Command, Engine, ErrorCode, NoProgress, Registry, Response, StepInputs, entry,
};
use game::{Inputs, PlayerInput};
use pong::Pong;
use std::path::{Path, PathBuf};

fn engine() -> Engine {
    Engine::new(Registry {
        entries: vec![entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")],
    })
}

fn run(e: &mut Engine, cmd: Command) -> Result<Response, AgentError> {
    e.execute(cmd, &NoProgress)
}

fn open(e: &mut Engine) -> String {
    let cmd = Command::Open {
        game: "pong".into(),
        seed: 1,
        config: None,
        sets: Vec::new(),
    };
    match run(e, cmd).unwrap() {
        Response::Opened { session, .. } => session,
        other => panic!("expected Opened, got {other:?}"),
    }
}

fn step(e: &mut Engine, session: &str, ticks: u32, inputs: StepInputs) -> (u32, String) {
    let cmd = Command::Step {
        session: session.into(),
        ticks,
        inputs,
    };
    match run(e, cmd).unwrap() {
        Response::Stepped { tick, hash, .. } => (tick, hash),
        other => panic!("expected Stepped, got {other:?}"),
    }
}

fn hash(e: &mut Engine, session: &str) -> (u32, String) {
    match run(
        e,
        Command::Hash {
            session: session.into(),
        },
    )
    .unwrap()
    {
        Response::Tick { tick, hash } => (tick, hash),
        other => panic!("expected Tick, got {other:?}"),
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("linterna-agent-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn save(e: &mut Engine, session: &str, path: &Path) -> u32 {
    let cmd = Command::Save {
        session: session.into(),
        path: path.to_path_buf(),
    };
    match run(e, cmd).unwrap() {
        Response::Saved { ticks, .. } => ticks,
        other => panic!("expected Saved, got {other:?}"),
    }
}

fn verify(e: &mut Engine, path: &Path) -> (bool, Option<u32>) {
    match run(
        e,
        Command::Verify {
            path: path.to_path_buf(),
        },
    )
    .unwrap()
    {
        Response::Verified { ok, tick, .. } => (ok, tick),
        other => panic!("expected Verified, got {other:?}"),
    }
}

fn up() -> StepInputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [0, -1],
        buttons: 0,
    };
    StepInputs::Hold(inputs)
}

#[test]
fn fork_is_independent_of_later_seek_and_step() {
    let mut e = engine();
    let s = open(&mut e);
    let at_300 = step(&mut e, &s, 300, StepInputs::default());
    let Response::Opened {
        session: f,
        tick,
        hash: fh,
    } = run(&mut e, Command::Fork { session: s.clone() }).unwrap()
    else {
        panic!("expected Opened");
    };
    assert_ne!(f, s);
    assert_eq!((tick, fh.as_str()), (300, at_300.1.as_str()));
    run(
        &mut e,
        Command::Seek {
            session: s.clone(),
            tick: 100,
        },
    )
    .unwrap();
    step(&mut e, &s, 50, up());
    assert_eq!(hash(&mut e, &f), at_300, "the fork did not move");
    let (a, b) = (scratch("fork-a.json"), scratch("fork-b.json"));
    assert_eq!(save(&mut e, &s, &a), 150);
    assert_eq!(save(&mut e, &f, &b), 300);
    assert_eq!(verify(&mut e, &a), (true, None));
    assert_eq!(verify(&mut e, &b), (true, None));
}

#[test]
fn load_reaches_the_saved_tick() {
    let mut e = engine();
    let s = open(&mut e);
    step(&mut e, &s, 250, up());
    let at_250 = hash(&mut e, &s);
    step(&mut e, &s, 350, StepInputs::default());
    let path = scratch("load.json");
    assert_eq!(save(&mut e, &s, &path), 600);
    let load = |tick| Command::Load {
        path: path.clone(),
        tick,
    };
    let Response::Opened {
        session,
        tick,
        hash: h,
    } = run(&mut e, load(Some(250))).unwrap()
    else {
        panic!("expected Opened");
    };
    assert_eq!((tick, h), at_250);
    assert_eq!(hash(&mut e, &session), at_250);
    let Response::Opened { tick, .. } = run(&mut e, load(None)).unwrap() else {
        panic!("expected Opened");
    };
    assert_eq!(tick, 600);
    let err = run(&mut e, load(Some(601))).unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
}

#[test]
fn load_rejects_a_wrong_game_or_version() {
    let mut e = engine();
    let s = open(&mut e);
    step(&mut e, &s, 10, StepInputs::default());
    let path = scratch("wrong.json");
    save(&mut e, &s, &path);
    let text = std::fs::read_to_string(&path).unwrap();
    for (field, needle, replacement) in [
        ("game", "\"game\": \"pong\"", "\"game\": \"chess\""),
        ("version", "\"version\": 1", "\"version\": 99"),
    ] {
        let bad = scratch(&format!("wrong-{field}.json"));
        assert!(text.contains(needle), "{needle}");
        std::fs::write(&bad, text.replacen(needle, replacement, 1)).unwrap();
        let err = run(
            &mut e,
            Command::Load {
                path: bad.clone(),
                tick: None,
            },
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Replay, "{field}: {err}");
        let err = run(&mut e, Command::Verify { path: bad }).unwrap_err();
        assert_eq!(err.code, ErrorCode::Replay, "{field}: {err}");
    }
    let missing = Command::Load {
        path: scratch("missing.json"),
        tick: None,
    };
    assert_eq!(run(&mut e, missing).unwrap_err().code, ErrorCode::Io);
}

#[test]
fn verify_reports_a_tampered_tick() {
    let mut e = engine();
    let s = open(&mut e);
    step(&mut e, &s, 300, up());
    let path = scratch("tamper.json");
    save(&mut e, &s, &path);
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    json["inputs"][200]["players"][0]["axis"] = serde_json::json!([0, 1]);
    std::fs::write(&path, serde_json::to_string_pretty(&json).unwrap()).unwrap();
    assert_eq!(verify(&mut e, &path), (false, Some(200)));
    let Response::Verified { what, .. } = run(&mut e, Command::Verify { path }).unwrap() else {
        panic!("expected Verified");
    };
    assert_eq!(what.as_deref(), Some("hash"));
}
