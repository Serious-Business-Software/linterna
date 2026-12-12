mod toy;

use fixed::StateHash;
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

fn uninterrupted(n: u32) -> (Session<Toy>, Vec<StateHash>) {
    let mut s = Session::<Toy>::new(ToyConfig { start: 1 }, 9, 10).unwrap();
    let hashes = (0..n).map(|t| s.step(&input_at(t))).collect();
    (s, hashes)
}

fn resumed_at(n: u32) -> Session<Toy> {
    let (s, _) = uninterrupted(n);
    let config = serde_json::json!({ "start": 1 });
    Session::<Toy>::resume(config, 9, n, s.state().clone(), 10).unwrap()
}

#[test]
fn a_resumed_session_plays_on_like_the_uninterrupted_run() {
    let (_, full) = uninterrupted(200);
    let mut s = resumed_at(50);
    assert_eq!(s.start_tick(), 50);
    assert_eq!(s.tick_index(), 50);
    assert_eq!(s.hash(), full[49]);
    assert!(s.events().is_empty());
    for t in 50..200 {
        assert_eq!(s.step(&input_at(t)), full[t as usize], "tick {t}");
    }
    assert_eq!(s.tick_index(), 200);
}

#[test]
fn events_after_resuming_match_the_uninterrupted_run() {
    let (mut full, _) = uninterrupted(63);
    full.step(&input_at(63));
    let mut s = resumed_at(63);
    s.step(&input_at(63));
    assert_eq!(s.events(), full.events());
    assert!(!s.events().is_empty());
}

#[test]
fn seeking_works_from_the_start_tick_on_and_not_before() {
    let (_, full) = uninterrupted(150);
    let mut s = resumed_at(50);
    for t in 50..150 {
        s.step(&input_at(t));
    }
    assert_eq!(s.seek(87).unwrap(), full[86]);
    assert_eq!(s.seek(50).unwrap(), full[49]);
    assert_eq!(s.seek(149).unwrap(), full[148]);
    assert!(matches!(
        s.seek(49),
        Err(SessionError::NoSnapshot { tick: 49 })
    ));
    assert!(matches!(
        s.seek(151),
        Err(SessionError::PastEnd {
            tick: 151,
            last: 150
        })
    ));
    assert_eq!(s.tick_index(), 149);
}

#[test]
fn stepping_after_seeking_back_replaces_the_future() {
    let (_, full) = uninterrupted(120);
    let mut s = resumed_at(40);
    for t in 40..100 {
        s.step(&input_at(t));
    }
    s.seek(70).unwrap();
    s.step(&Inputs::default());
    s.seek(70).unwrap();
    for t in 70..120 {
        assert_eq!(s.step(&input_at(t)), full[t as usize], "tick {t}");
    }
    assert!(matches!(s.seek(121), Err(SessionError::PastEnd { .. })));
}

#[test]
fn a_resumed_session_cannot_record_a_replay_from_tick_zero() {
    let mut s = resumed_at(30);
    s.step(&input_at(30));
    assert!(matches!(
        s.try_record(),
        Err(SessionError::Resumed { start: 30 })
    ));
    let (fresh, _) = uninterrupted(5);
    assert_eq!(fresh.start_tick(), 0);
    assert_eq!(fresh.try_record().unwrap(), fresh.record());
}

#[test]
fn a_config_the_game_rejects_is_a_config_error() {
    let (s, _) = uninterrupted(3);
    let bad = serde_json::json!({ "start": -1 });
    let wrong = serde_json::json!({ "nope": true });
    for config in [bad, wrong] {
        assert!(matches!(
            Session::<Toy>::resume(config, 9, 3, s.state().clone(), 10),
            Err(SessionError::Config(_))
        ));
    }
}

#[test]
fn snapshots_thin_after_resuming_far_in() {
    let (_, full) = uninterrupted(1000);
    let mut s = resumed_at(300);
    let mut every = Session::<Toy>::resume(
        serde_json::json!({ "start": 1 }),
        9,
        300,
        resumed_at(300).state().clone(),
        1,
    )
    .unwrap();
    for t in 300..1000 {
        s.step(&input_at(t));
        every.step(&input_at(t));
    }
    assert!(every.snapshot_count() <= 64);
    for tick in [300, 301, 555, 999, 1000] {
        assert_eq!(
            every.seek(tick).unwrap(),
            full[tick as usize - 1],
            "tick {tick}"
        );
        assert_eq!(
            s.seek(tick).unwrap(),
            full[tick as usize - 1],
            "tick {tick}"
        );
    }
}
