//! On-screen touch controls (F-141): a floating stick on the left half of the screen, an Action button filling
//! the rest of the right half and a Start button at the top middle. They press player one's default keys
//! (WASD, J and Space), so every game's bindings, replays and recordings see ordinary key presses.

use game::{DrawList, Space};
use runtime::input::{DeviceEvent, KeyCode, TouchPad, TouchPhase};

fn drained(pad: &mut TouchPad) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    pad.drain(&mut out);
    out
}

fn key(code: KeyCode, down: bool) -> DeviceEvent {
    DeviceEvent::Key(code, down)
}

#[test]
fn the_stick_runs_right_and_lets_go() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [200., 500.]);
    assert_eq!(drained(&mut pad), vec![], "a touch alone presses nothing");
    pad.contact(1, TouchPhase::Move, [300., 500.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyD, true)]);
    pad.contact(1, TouchPhase::Move, [310., 505.]);
    assert_eq!(drained(&mut pad), vec![], "a held key is not pressed again");
    pad.contact(1, TouchPhase::End, [310., 505.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyD, false)]);
}

#[test]
fn small_stick_moves_press_nothing() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [200., 500.]);
    pad.contact(1, TouchPhase::Move, [190., 490.]);
    assert_eq!(drained(&mut pad), vec![]);
}

#[test]
fn the_stick_points_left_up_and_down() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [300., 400.]);
    pad.contact(1, TouchPhase::Move, [200., 400.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyA, true)]);
    pad.contact(1, TouchPhase::Move, [300., 300.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyA, false), key(KeyCode::KeyW, true)]
    );
    pad.contact(1, TouchPhase::Move, [300., 500.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyW, false), key(KeyCode::KeyS, true)]
    );
}

#[test]
fn the_right_half_is_action_and_the_top_middle_is_start() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(2, TouchPhase::Start, [1100., 600.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, true)]);
    pad.contact(2, TouchPhase::End, [1100., 600.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, false)]);
    pad.contact(3, TouchPhase::Start, [600., 30.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::Space, true)]);
    pad.contact(3, TouchPhase::End, [600., 30.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::Space, false)]);
    pad.contact(4, TouchPhase::Start, [1250., 30.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyJ, true)],
        "the top right corner is Action, clear of a score"
    );
}

#[test]
fn run_and_jump_at_once() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [200., 500.]);
    pad.contact(1, TouchPhase::Move, [300., 500.]);
    pad.contact(2, TouchPhase::Start, [1100., 600.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyD, true), key(KeyCode::KeyJ, true)]
    );
    pad.contact(2, TouchPhase::End, [1100., 600.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, false)]);
}

#[test]
fn a_stick_finger_stays_the_stick_across_the_middle() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [600., 500.]);
    pad.contact(1, TouchPhase::Move, [760., 500.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyD, true)]);
}

#[test]
fn a_wide_phone_counts_the_side_bars() {
    // An iPhone 17 Pro in landscape is 2622 by 1206 pixels; the 16:9 screen is 2144 wide with 239 pixel bars.
    let mut pad = TouchPad::new([2622, 1206]);
    pad.contact(1, TouchPhase::Start, [100., 900.]);
    pad.contact(1, TouchPhase::Move, [300., 900.]);
    pad.contact(2, TouchPhase::Start, [2600., 1100.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyD, true), key(KeyCode::KeyJ, true)]
    );
}

#[test]
fn cancel_lets_every_key_go() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [200., 500.]);
    pad.contact(1, TouchPhase::Move, [300., 500.]);
    pad.contact(2, TouchPhase::Start, [1100., 600.]);
    drained(&mut pad);
    pad.contact(1, TouchPhase::Cancel, [300., 500.]);
    pad.contact(2, TouchPhase::Cancel, [1100., 600.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyD, false), key(KeyCode::KeyJ, false)]
    );
    pad.contact(5, TouchPhase::Start, [1100., 600.]);
    pad.release_all();
    assert_eq!(
        drained(&mut pad),
        vec![],
        "released before it was ever drained"
    );
}

#[test]
fn the_controls_draw_on_the_screen_only_while_shown() {
    let mut pad = TouchPad::new([1280, 720]);
    let mut list = DrawList::default();
    pad.draw(&mut list);
    assert_eq!(list.items().len(), 0, "hidden until a touch or `show`");
    pad.contact(1, TouchPhase::Start, [200., 500.]);
    pad.draw(&mut list);
    assert!(list.items().len() >= 3, "a stick, its knob and two buttons");
    assert!((0..list.items().len()).all(|i| list.space(i) == Space::Screen));
    pad.hide();
    let mut hidden = DrawList::default();
    pad.draw(&mut hidden);
    assert_eq!(hidden.items().len(), 0);
    pad.show();
    assert!(pad.is_shown());
}
