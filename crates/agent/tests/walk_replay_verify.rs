//! Replay-queries contract test 17: the shared walker re-runs a replay and checks every tick's hash, then its events,
//! and `verify` answers as it did before moving onto it.

use agent::{
    AgentError, Command, Divergence, Engine, ErrorCode, NoProgress, Progress, Registry, Response,
    entry, walk_replay,
};
use game::replay::GameReplay;
use game::session::Session;
use game::{Inputs, PlayerInput};
use pong::Pong;
use std::cell::Cell;

const PONG: &str = include_str!("../../pong/pong.json");

/// Pong for 600 ticks with the left paddle held up: three scores, so events to check.
fn recorded() -> GameReplay {
    let config: serde_json::Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    let mut up = Inputs::default();
    up.players[0] = PlayerInput {
        axis: [0, 1],
        ..PlayerInput::default()
    };
    for _ in 0..600 {
        s.step(&up);
    }
    s.record()
}

/// The walk's result and every session tick it was shown, with that tick's hash.
type Walked = (Result<Option<Divergence>, AgentError>, Vec<(u32, String)>);

fn walk_all(r: &GameReplay) -> Walked {
    let mut seen = Vec::new();
    let found = walk_replay(&entry::<Pong>(PONG, "Pong"), r, &NoProgress, |s| {
        seen.push((s.tick(), s.hash().to_hex()));
        Ok(true)
    });
    (found, seen)
}

fn verify(r: &GameReplay, name: &str) -> Response {
    let dir = std::env::temp_dir().join(format!("linterna-walk-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_string(r).unwrap()).unwrap();
    let mut e = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    let answer = e.execute(Command::Verify { path: path.clone() }, &NoProgress);
    let _ = std::fs::remove_file(&path);
    answer.unwrap()
}

#[test]
fn a_matching_replay_is_walked_tick_by_tick_and_verifies() {
    let r = recorded();
    assert!(r.events.iter().any(|e| !e.is_empty()), "the run has events");
    let (found, seen) = walk_all(&r);
    assert_eq!(found.unwrap(), None);
    let ticks: Vec<u32> = seen.iter().map(|(t, _)| *t).collect();
    assert_eq!(
        ticks,
        (0..=600).collect::<Vec<u32>>(),
        "on_tick sees tick 0, then every tick"
    );
    for (t, hash) in &seen[1..] {
        assert_eq!(hash, &r.hashes[*t as usize - 1], "the hash at tick {t}");
    }
    assert!(matches!(
        verify(&r, "ok.json"),
        Response::Verified {
            ok: true,
            tick: None,
            what: None
        }
    ));
}

#[test]
fn a_changed_hash_stops_the_walk_there_and_verify_names_it() {
    let mut r = recorded();
    r.hashes[250] = "0000000000000000".into();
    let (found, seen) = walk_all(&r);
    let d = Divergence {
        index: 250,
        what: "hash",
    };
    assert_eq!(found.unwrap(), Some(d));
    assert_eq!(
        seen.last().map(|(t, _)| *t),
        Some(250),
        "ticks 0 to 250 are passed on, not 251, the state input 250 led to"
    );
    match verify(&r, "hash.json") {
        Response::Verified { ok, tick, what } => {
            assert_eq!(
                (ok, tick, what.as_deref()),
                (false, Some(250), Some("hash"))
            );
        }
        other => panic!("expected Verified, got {other:?}"),
    }
}

#[test]
fn a_changed_event_is_found_after_its_hash_matches() {
    let mut r = recorded();
    let t = r.events.iter().position(|e| !e.is_empty()).unwrap();
    r.events[t][0].value += 1;
    let (found, _) = walk_all(&r);
    let d = Divergence {
        index: t as u32,
        what: "events",
    };
    assert_eq!(found.unwrap(), Some(d));
    match verify(&r, "events.json") {
        Response::Verified { ok, tick, what } => {
            assert_eq!(
                (ok, tick, what.as_deref()),
                (false, Some(t as u32), Some("events"))
            );
        }
        other => panic!("expected Verified, got {other:?}"),
    }
}

#[test]
fn on_tick_can_stop_early_or_fail() {
    let r = recorded();
    let e = entry::<Pong>(PONG, "Pong");
    let mut calls = 0;
    let found = walk_replay(&e, &r, &NoProgress, |s| {
        calls += 1;
        Ok(s.tick() < 9)
    });
    assert_eq!((found.unwrap(), calls), (None, 10));
    let failed = walk_replay(&e, &r, &NoProgress, |s| {
        if s.tick() == 3 {
            return Err(AgentError {
                code: ErrorCode::BadInputs,
                message: "stop at 3".into(),
                valid: Vec::new(),
            });
        }
        Ok(true)
    });
    let err = failed.unwrap_err();
    assert_eq!(
        (err.code, err.message.as_str()),
        (ErrorCode::BadInputs, "stop at 3")
    );
}

struct CancelAfter {
    checks: Cell<u32>,
    reports: Cell<u32>,
}

impl Progress for CancelAfter {
    fn report(&self, _done: u32, _total: u32) {
        self.reports.set(self.reports.get() + 1);
    }
    fn cancelled(&self) -> bool {
        self.checks.set(self.checks.get() + 1);
        self.checks.get() > 5
    }
}

#[test]
fn a_cancel_ends_the_walk_as_cancelled_and_bad_replays_are_refused() {
    let r = recorded();
    let e = entry::<Pong>(PONG, "Pong");
    let progress = CancelAfter {
        checks: Cell::new(0),
        reports: Cell::new(0),
    };
    let err = walk_replay(&e, &r, &progress, |_| Ok(true)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Cancelled);
    let mut short = r.clone();
    short.hashes.pop();
    let err = walk_replay(&e, &short, &NoProgress, |_| Ok(true)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    let mut bad = r;
    bad.hashes[7] = "xyz".into();
    let err = walk_replay(&e, &bad, &NoProgress, |_| Ok(true)).unwrap_err();
    assert_eq!(
        (err.code, err.message.as_str()),
        (ErrorCode::Replay, "hashes[7] is not 16 hex digits")
    );
}

#[test]
fn a_session_that_stops_recording_steps_the_same_and_cannot_seek() {
    let r = recorded();
    let e = entry::<Pong>(PONG, "Pong");
    let config: serde_json::Value = serde_json::from_str(PONG).unwrap();
    let mut s = (e.open)(config, 1).unwrap();
    s.step(&r.inputs[0]);
    s.stop_recording();
    for (i, input) in r.inputs.iter().enumerate().skip(1) {
        assert_eq!(s.step(input).to_hex(), r.hashes[i], "hash at input {i}");
        let events: Vec<_> = s.last_events();
        assert_eq!(events, r.events[i], "events at input {i}");
    }
    let err = s.seek(10).unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    assert!(err.message.contains("unrecorded"), "{}", err.message);
}
