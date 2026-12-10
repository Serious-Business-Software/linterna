//! A press is latched until the next tick reads it: a key, mouse button or pad button pressed and released between
//! two ticks reads as down on exactly one tick, so quick taps are never lost, on desktop and web alike (both sample
//! through the same live state). A key held across ticks reads as before, and losing focus drops a latched tap.

use fixed::WorldPos;
use game::{Space, buttons};
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{DeviceEvent, KeyCode, MouseButton, PadButton, RunnerInput, import_legacy};

fn camera() -> Camera {
    Camera::follow(WorldPos::default(), 10., 16. / 9.)
}

fn input() -> RunnerInput {
    RunnerInput::new(import_legacy(&LegacyMap::default()).unwrap(), [1280, 720])
}

/// One frame of `events`, then one tick's sample: player one's buttons and axis.
fn tick(input: &mut RunnerInput, events: &[DeviceEvent]) -> (u16, [i8; 2]) {
    for event in events {
        input.push_device(event.clone());
    }
    input.begin_frame();
    let inputs = input.take_tick_inputs(&camera(), Space::World);
    (inputs.players[0].buttons, inputs.players[0].axis)
}

#[test]
fn a_key_tapped_between_ticks_is_down_for_one_tick() {
    let mut input = input();
    let tap = [
        DeviceEvent::Key(KeyCode::Space, true),
        DeviceEvent::Key(KeyCode::Space, false),
    ];
    let (buttons_down, _) = tick(&mut input, &tap);
    assert_ne!(buttons_down & buttons::START, 0, "the tap reaches the tick");
    let (after, _) = tick(&mut input, &[]);
    assert_eq!(after & buttons::START, 0, "and only that tick");

    let arrow = [
        DeviceEvent::Key(KeyCode::KeyD, true),
        DeviceEvent::Key(KeyCode::KeyD, false),
    ];
    assert_eq!(
        tick(&mut input, &arrow).1,
        [1, 0],
        "a tapped direction moves once"
    );
    assert_eq!(tick(&mut input, &[]).1, [0, 0]);
}

#[test]
fn held_keys_read_as_before_and_focus_loss_drops_a_tap() {
    let mut input = input();
    let press = [DeviceEvent::Key(KeyCode::KeyJ, true)];
    for n in 0..3 {
        let (down, _) = tick(&mut input, if n == 0 { &press } else { &[] });
        assert_ne!(down & buttons::ACTION, 0, "held on tick {n}");
    }
    let release = [DeviceEvent::Key(KeyCode::KeyJ, false)];
    assert_eq!(tick(&mut input, &release).0 & buttons::ACTION, 0);

    let lost = [
        DeviceEvent::Key(KeyCode::KeyJ, true),
        DeviceEvent::Key(KeyCode::KeyJ, false),
        DeviceEvent::Focus(false),
    ];
    assert_eq!(tick(&mut input, &lost).0, 0, "focus loss clears the latch");
}

#[test]
fn mouse_and_pad_taps_latch_too() {
    let mut input = input();
    let click = [
        DeviceEvent::MouseButton(MouseButton::Left, true),
        DeviceEvent::MouseButton(MouseButton::Left, false),
    ];
    assert_ne!(tick(&mut input, &click).0 & buttons::ACTION, 0);
    assert_eq!(tick(&mut input, &[]).0 & buttons::ACTION, 0);

    tick(&mut input, &[DeviceEvent::PadConnected(7)]);
    let pad = [
        DeviceEvent::PadButton(7, PadButton::South, true),
        DeviceEvent::PadButton(7, PadButton::South, false),
    ];
    assert_ne!(tick(&mut input, &pad).0 & buttons::ACTION, 0);
    assert_eq!(tick(&mut input, &[]).0 & buttons::ACTION, 0);
}
