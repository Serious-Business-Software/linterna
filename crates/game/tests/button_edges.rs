//! "Pressed this tick": `PlayerInput::pressed_since` gives the buttons that went down since an earlier input, and a
//! `ButtonEdges` kept in a game's state remembers last tick's buttons so a game can ask what went down, came up or is
//! held, per player, deterministically (it saves and hashes like other state).

use game::input::ButtonEdges;
use game::{Inputs, PlayerInput, StateHasher, buttons};

fn inputs(p0: u16, p1: u16) -> Inputs {
    let mut i = Inputs::default();
    i.players[0].buttons = p0;
    i.players[1].buttons = p1;
    i
}

#[test]
fn pressed_since_is_down_now_and_up_before() {
    let before = PlayerInput {
        axis: [0, 0],
        buttons: buttons::ACTION | buttons::BACK,
    };
    let now = PlayerInput {
        axis: [1, 0],
        buttons: buttons::ACTION | buttons::START,
    };
    assert_eq!(now.pressed_since(before), buttons::START);
    assert_eq!(before.pressed_since(now), buttons::BACK);
}

#[test]
fn a_press_counts_on_its_first_tick_only() {
    let mut edges = ButtonEdges::default();
    edges.update(&inputs(buttons::ACTION, 0));
    assert!(edges.pressed(0, buttons::ACTION));
    assert!(edges.held(0, buttons::ACTION));
    assert!(!edges.released(0, buttons::ACTION));
    edges.update(&inputs(buttons::ACTION, 0));
    assert!(!edges.pressed(0, buttons::ACTION));
    assert!(edges.held(0, buttons::ACTION));
    edges.update(&inputs(0, 0));
    assert!(!edges.pressed(0, buttons::ACTION));
    assert!(!edges.held(0, buttons::ACTION));
    assert!(edges.released(0, buttons::ACTION));
    edges.update(&inputs(buttons::ACTION, 0));
    assert!(edges.pressed(0, buttons::ACTION));
}

#[test]
fn players_and_buttons_are_separate() {
    let mut edges = ButtonEdges::default();
    edges.update(&inputs(buttons::ACTION, buttons::START));
    assert!(edges.pressed(1, buttons::START));
    assert!(!edges.pressed(1, buttons::ACTION));
    assert!(!edges.pressed(0, buttons::START));
    assert!(
        edges.pressed(0, buttons::ACTION | buttons::START),
        "any of the bits"
    );
    assert_eq!(edges.pressed_bits(1), buttons::START);
    assert!(!edges.pressed(4, buttons::ACTION), "no fifth player");
}

#[test]
fn edges_save_and_hash_like_state() {
    let mut a = ButtonEdges::default();
    a.update(&inputs(buttons::ACTION, 0));
    let json = serde_json::to_string(&a).unwrap();
    let b: ButtonEdges = serde_json::from_str(&json).unwrap();
    assert_eq!(a, b);
    let hash = |e: &ButtonEdges| {
        let mut h = StateHasher::new();
        e.hash_into(&mut h);
        h.finish()
    };
    assert_eq!(hash(&a), hash(&b));
    assert_ne!(hash(&a), hash(&ButtonEdges::default()));
}
