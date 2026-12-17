//! Development rewind and branch (ML-6): rewinding to a tick and playing on is exactly a fresh run with the same
//! inputs, the old future plays on as a ghost, and the keys move a cursor bounded by the scrub window.

use game::session::Session;
use game::{Game, Inputs, PlayerInput, buttons};
use runtime::input::KeyCode;
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::rewind::{AVAILABLE, REWIND_KEY, Rewind, WINDOW_SECONDS};

type Live = LiveSession<pong::Pong, MemoryProfile, ScriptedClock>;

fn config() -> serde_json::Value {
    serde_json::from_str(include_str!("../../pong/pong.json")).unwrap()
}

fn live() -> Live {
    LiveSession::live(config(), 3, None, 60).unwrap()
}

fn old(t: u32) -> Inputs {
    let mut i = Inputs::default();
    i.players[0] = PlayerInput {
        axis: [0, [1, 0, -1][(t / 17 % 3) as usize]],
        buttons: if t.is_multiple_of(50) {
            buttons::START
        } else {
            0
        },
    };
    i.players[1].axis = [0, [-1, 1][(t / 23 % 2) as usize]];
    i
}

fn new(t: u32) -> Inputs {
    let mut i = Inputs::default();
    i.players[0].axis = [0, [-1, -1, 1][(t / 11 % 3) as usize]];
    i
}

fn fresh(split: u32, ticks: u32) -> (Session<pong::Pong>, Vec<fixed::StateHash>) {
    let mut s = Session::<pong::Pong>::from_json(config(), 3, 60).unwrap();
    let hashes = (0..ticks)
        .map(|t| s.step(&if t < split { old(t) } else { new(t) }))
        .collect();
    (s, hashes)
}

#[test]
fn rewinding_then_playing_matches_a_fresh_run() {
    let mut l = live();
    for t in 0..300 {
        l.step(&old(t));
    }
    let mut r = Rewind::<pong::Pong>::new();
    r.open(&l);
    assert!(r.is_scrubbing());
    r.seek(&mut l, 120).unwrap();
    assert_eq!(l.session().tick_index(), 120);
    assert_eq!(l.session().hash(), fresh(120, 120).0.hash());
    r.resume();
    assert!(!r.is_scrubbing());
    let (expected, hashes) = fresh(120, 400);
    for t in 120..400 {
        assert_eq!(l.step(&new(t)), hashes[t as usize], "tick {t}");
        r.after_step();
    }
    assert_eq!(l.session().record(), expected.record());
}

#[test]
fn the_old_future_plays_on_as_a_ghost() {
    let mut l = live();
    for t in 0..300 {
        l.step(&old(t));
    }
    let end = l.session().hash();
    let mut r = Rewind::<pong::Pong>::new();
    r.open(&l);
    r.seek(&mut l, 200).unwrap();
    r.resume();
    assert_eq!(r.ghost().map(Session::tick_index), Some(200));
    for t in 200..300 {
        l.step(&new(t));
        r.after_step();
        if t < 299 {
            assert_eq!(r.ghost().map(Session::tick_index), Some(t + 1));
        }
    }
    assert_eq!(r.ghost().map(Session::hash), Some(end));
    l.step(&new(300));
    r.after_step();
    assert!(r.ghost().is_none(), "the ghost ends with the old run");
    assert_ne!(l.session().hash(), end);
}

#[test]
fn resuming_at_the_end_changes_nothing() {
    let mut l = live();
    for t in 0..90 {
        l.step(&old(t));
    }
    let before = l.session().record();
    let mut r = Rewind::<pong::Pong>::new();
    r.open(&l);
    r.resume();
    assert!(r.ghost().is_none());
    assert_eq!(l.session().record(), before);
    assert_eq!(l.session().tick_index(), 90);
}

#[test]
fn keys_move_a_cursor_within_the_window() {
    let window = WINDOW_SECONDS * pong::Pong::TICK_RATE;
    let mut l = live();
    for t in 0..window + 500 {
        l.step(&old(t));
    }
    let end = window + 500;
    let mut r = Rewind::<pong::Pong>::new();
    assert!(
        !r.handle_key(&mut l, KeyCode::ArrowLeft, true),
        "closed: arrows are the game's"
    );
    assert!(r.handle_key(&mut l, REWIND_KEY, true));
    assert!(
        r.handle_key(&mut l, REWIND_KEY, true),
        "a repeat does not toggle"
    );
    assert!(r.is_scrubbing());
    assert!(r.handle_key(&mut l, REWIND_KEY, false));
    assert_eq!(r.bar(), Some([end - window, end, end]));
    for _ in 0..3 {
        assert!(r.handle_key(&mut l, KeyCode::ArrowLeft, true));
        assert!(r.handle_key(&mut l, KeyCode::ArrowLeft, false));
    }
    assert_eq!(l.session().tick_index(), end - 3);
    assert!(r.handle_key(&mut l, KeyCode::ShiftLeft, true));
    r.handle_key(&mut l, KeyCode::ArrowLeft, true);
    r.handle_key(&mut l, KeyCode::ShiftLeft, false);
    assert_eq!(l.session().tick_index(), end - 3 - pong::Pong::TICK_RATE);
    r.handle_key(&mut l, KeyCode::ArrowRight, true);
    assert_eq!(
        r.bar(),
        Some([end - window, end - 2 - pong::Pong::TICK_RATE, end])
    );
    r.seek(&mut l, 0).unwrap();
    assert_eq!(
        l.session().tick_index(),
        end - window,
        "clamped to the window"
    );
    r.seek(&mut l, u32::MAX).unwrap();
    assert_eq!(l.session().tick_index(), end, "clamped to the end");
    assert!(
        !r.handle_key(&mut l, KeyCode::KeyW, true),
        "other keys pass"
    );
    assert!(r.handle_key(&mut l, KeyCode::Enter, true));
    assert!(!r.is_scrubbing());
    assert_eq!(r.bar(), None);
}

#[test]
fn rewind_is_available_in_development_builds() {
    let expected = cfg!(debug_assertions) || cfg!(feature = "rewind");
    assert_eq!(
        std::hint::black_box(AVAILABLE),
        expected,
        "on in debug builds or with the rewind feature, off otherwise"
    );
}
