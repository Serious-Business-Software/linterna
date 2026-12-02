//! Verifies unfocused pad clearing, mouse button clearing on cursor leave, and per-add wheel clamping.

use app::bindings::{ActionMap, MouseButton, PadButton};
use app::gamepad::GamepadPoller;
use app::input_state::InputState;
use fixed::{Fx, WorldPos};
use game::{buttons, mouse_buttons};
use render::present::Camera;

fn cam() -> Camera {
    Camera {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_extent_units: [16.0, 9.0],
    }
}

#[test]
fn wheel_frac_clamps_to_i16_range_after_each_add() {
    let mut input = InputState::new(ActionMap::default());
    input.add_wheel_lines(40_000.0);
    input.add_wheel_lines(-10.0);
    let out = input.take_tick_inputs(&cam(), [1280, 720]);
    assert_eq!(out.mouse.unwrap().wheel, i16::MAX - 10);

    input.add_wheel_lines(-40_000.0);
    input.add_wheel_lines(5.0);
    let neg = input.take_tick_inputs(&cam(), [1280, 720]);
    assert_eq!(neg.mouse.unwrap().wheel, i16::MIN + 5);

    // Repeated huge pixel deltas must clamp rather than overflow to infinity and NaN.
    input.add_wheel_pixels(f32::MAX);
    input.add_wheel_pixels(f32::MAX);
    let huge = input.take_tick_inputs(&cam(), [1280, 720]);
    assert_eq!(huge.mouse.unwrap().wheel, i16::MAX);

    input.add_wheel_lines(2.0);
    let after = input.take_tick_inputs(&cam(), [1280, 720]);
    assert_eq!(after.mouse.unwrap().wheel, 2);
}

#[test]
fn clear_mouse_buttons_releases_buttons_without_forgetting_cursor() {
    let mut input = InputState::new(ActionMap::default());
    input.set_cursor_px([640.0, 360.0]);
    input.set_mouse_button(MouseButton::Left, true);
    input.set_mouse_button(MouseButton::Right, true);

    let before = input.take_tick_inputs(&cam(), [1280, 720]);
    assert_eq!(
        before.mouse.unwrap().buttons,
        mouse_buttons::LEFT | mouse_buttons::RIGHT
    );

    input.clear_mouse_buttons();
    let after = input.take_tick_inputs(&cam(), [1280, 720]);
    let m = after.mouse.expect("mouse remains present after CursorLeft");
    assert_eq!(m.buttons, 0);
    assert_eq!(after.players[0].buttons & buttons::ACTION, 0);
}

#[test]
fn poll_if_focused_skips_polling_and_clears_all_pads_when_unfocused() {
    let mut input = InputState::new(ActionMap::default());
    for slot in 0..4 {
        input.set_pad_button(slot, PadButton::South, true);
        input.set_pad_stick(slot, [0.9, -0.9]);
    }

    let mut poller = GamepadPoller::from_open_result::<&str>(Err("no device"));
    poller.poll_if_focused(true, &mut input);
    let focused_out = input.take_tick_inputs(&cam(), [1280, 720]);
    for p in &focused_out.players {
        assert_ne!(p.buttons & buttons::ACTION, 0);
        assert_eq!(p.axis, [1, -1]);
    }

    poller.poll_if_focused(false, &mut input);
    let unfocused_out = input.take_tick_inputs(&cam(), [1280, 720]);
    for p in &unfocused_out.players {
        assert_eq!(p.buttons, 0);
        assert_eq!(p.axis, [0, 0]);
    }
}
