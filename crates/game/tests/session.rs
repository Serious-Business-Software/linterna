mod toy;

use fixed::StateHash;
use game::replay::{GAME_REPLAY_VERSION, load_game_replay, verify};
use game::session::{Session, SessionError};
use game::{Inputs, PlayerInput, buttons};
use toy::{Toy, ToyConfig};

fn input_at(t: u32) -> Inputs {
    let mut i = Inputs::default();
    i.players[0] = PlayerInput {
        axis: [(t % 3) as i8 - 1, (t % 5) as i8 - 2],
        buttons: if t.is_multiple_of(7) {
            buttons::ACTION
        } else {
            0
        },
    };
    i
}

fn run(n: u32, every: u32) -> (Session<Toy>, Vec<StateHash>) {
    let mut s = Session::<Toy>::new(ToyConfig { start: 1 }, 9, every).unwrap();
    let hashes = (0..n).map(|t| s.step(&input_at(t))).collect();
    (s, hashes)
}

#[test]
fn equal_inputs_give_equal_hashes_every_tick() {
    let (_, a) = run(200, 50);
    let (_, b) = run(200, 13);
    assert_eq!(a, b);
    assert!(
        a.iter()
            .map(|h| h.to_hex())
            .collect::<std::collections::HashSet<_>>()
            .len()
            > 100
    );
}

#[test]
fn seek_reproduces_recorded_hashes() {
    let (mut s, hashes) = run(200, 50);
    assert_eq!(s.tick_index(), 200);
    // The hash after t ticks is the return value of step number t - 1.
    assert_eq!(s.seek(57).unwrap(), hashes[56]);
    assert_eq!(s.tick_index(), 57);
    assert_eq!(s.hash(), hashes[56]);
    assert_eq!(s.seek(3).unwrap(), hashes[2]);
    assert_eq!(s.seek(200).unwrap(), hashes[199]);
    assert_eq!(
        s.seek(0).unwrap(),
        Session::<Toy>::new(ToyConfig { start: 1 }, 9, 50)
            .unwrap()
            .hash()
    );
}

#[test]
fn seeking_past_the_end_is_an_error() {
    let (mut s, _) = run(200, 50);
    match s.seek(500) {
        Err(SessionError::PastEnd {
            tick: 500,
            last: 200,
        }) => {}
        other => panic!("{other:?}"),
    }
    assert_eq!(s.tick_index(), 200);
}

#[test]
fn stepping_after_a_seek_replaces_the_future() {
    let (mut s, hashes) = run(100, 10);
    s.seek(40).unwrap();
    assert_eq!(s.step(&input_at(40)), hashes[40]);
    s.step(&Inputs::default());
    let r = s.record();
    assert_eq!(r.inputs.len(), 42);
    assert_eq!(r.hashes.len(), 42);
    assert_eq!(verify::<Toy>(&r).unwrap(), None);
}

#[test]
fn a_recorded_replay_verifies_and_survives_json() {
    let (s, _) = run(120, 50);
    let r = s.record();
    assert_eq!(r.version, GAME_REPLAY_VERSION);
    assert_eq!(r.game, "toy");
    assert_eq!(verify::<Toy>(&r).unwrap(), None);
    let back = load_game_replay(&serde_json::to_string(&r).unwrap()).unwrap();
    assert_eq!(verify::<Toy>(&back).unwrap(), None);
    assert!(
        r.events
            .iter()
            .any(|e| e.len() == 1 && e[0].kind == "press" && e[0].id == 1)
    );
    let text = serde_json::to_string(&r).unwrap();
    assert!(text.contains(r#""kind":"press""#) && text.contains(r#""value""#));
}

#[test]
fn a_changed_input_diverges_at_that_tick() {
    let (s, _) = run(120, 50);
    let mut r = s.record();
    r.inputs[30].players[0].axis[0] += 1;
    let d = verify::<Toy>(&r).unwrap().unwrap();
    assert_eq!((d.tick, d.what), (30, "hash"));
}

#[test]
fn a_changed_event_log_diverges_as_events() {
    let (s, _) = run(120, 50);
    let mut r = s.record();
    r.events[7][0].value += 1;
    let d = verify::<Toy>(&r).unwrap().unwrap();
    assert_eq!((d.tick, d.what), (7, "events"));
}

#[test]
fn bad_replays_give_structured_errors() {
    let (s, _) = run(10, 50);
    let mut r = s.record();
    r.game = "other".into();
    match verify::<Toy>(&r) {
        Err(SessionError::WrongGame { expected, found }) => {
            assert_eq!((expected.as_str(), found.as_str()), ("toy", "other"));
        }
        other => panic!("{other:?}"),
    }
    let mut r = s.record();
    r.version = 2;
    assert!(matches!(verify::<Toy>(&r), Err(SessionError::Version(2))));
    let mut r = s.record();
    r.config = serde_json::json!({"start": "x"});
    assert!(matches!(verify::<Toy>(&r), Err(SessionError::Config(_))));
    r.config = serde_json::json!({"start": -4});
    match verify::<Toy>(&r) {
        Err(SessionError::Config(m)) => assert!(m.contains("start"), "{m}"),
        other => panic!("{other:?}"),
    }
    let mut r = s.record();
    r.hashes.pop();
    assert!(matches!(verify::<Toy>(&r), Err(SessionError::Parse(_))));
    let mut r = s.record();
    r.hashes[0] = "zz".into();
    assert!(matches!(verify::<Toy>(&r), Err(SessionError::Parse(_))));
    assert!(matches!(
        load_game_replay("not json"),
        Err(SessionError::Parse(_))
    ));
}

#[test]
fn state_json_holds_the_counter_and_events_are_the_last_ticks() {
    let (mut s, _) = run(8, 50);
    assert_eq!(s.state().counter % 1000, 2);
    assert_eq!(s.state_json().unwrap()["counter"], s.state().counter);
    // Tick index 7 pressed ACTION, so the last tick emitted "press".
    assert_eq!(s.events().len(), 1);
    assert_eq!(s.events()[0].kind, "press");
    s.step(&input_at(8));
    assert!(s.events().is_empty());
    s.seek(8).unwrap();
    assert_eq!(s.events().len(), 1);
}

#[test]
fn a_bad_config_fails_new() {
    assert!(Session::<Toy>::new(ToyConfig { start: -1 }, 1, 10).is_err());
}

#[test]
fn snapshots_are_capped_and_seek_stays_exact() {
    let (mut s, hashes) = run(10_000, 1);
    assert!(s.snapshot_count() <= 64, "{}", s.snapshot_count());
    for t in [1u32, 2, 777, 4999, 5000, 9999, 10_000] {
        assert_eq!(s.seek(t).unwrap(), hashes[t as usize - 1], "tick {t}");
    }
    assert!(s.snapshot_count() <= 64);
}

#[test]
fn step_clamps_axes_and_records_the_clamped_inputs() {
    let mut s = Session::<Toy>::new(ToyConfig { start: 1 }, 9, 10).unwrap();
    let mut wild = Inputs::default();
    wild.players[0].axis = [100, -100];
    let mut tame = Inputs::default();
    tame.players[0].axis = [1, -1];
    let mut t = Session::<Toy>::new(ToyConfig { start: 1 }, 9, 10).unwrap();
    assert_eq!(s.step(&wild), t.step(&tame));
    assert_eq!(s.record().inputs[0], tame);
}
