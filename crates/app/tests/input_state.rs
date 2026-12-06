//! Unified InputState combining keyboard, mouse, and gamepads into game::Inputs.

use app::bindings::{Action, ActionMap, InputSource, MouseButton, PadButton};
use app::input_state::InputState;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::{buttons, mouse_buttons};
use render::present::Camera;
use winit::keyboard::KeyCode;

fn test_camera() -> Camera {
    Camera {
        center: WorldPos::from_units(Fx::from_int(0), Fx::from_int(0)),
        half_extent_units: [16.0, 9.0],
    }
}

#[test]
fn keyboard_and_rebound_keys_drive_players() {
    let mut input = InputState::new(ActionMap::default());
    let cam = test_camera();

    input.set_key(KeyCode::KeyW, true);
    input.set_key(KeyCode::ArrowDown, true);
    let out = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(out.players[0].axis, [0, 1]);
    assert_eq!(out.players[1].axis, [0, -1]);

    input.set_key(KeyCode::KeyS, true);
    let cancelled = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(cancelled.players[0].axis, [0, 0]);

    input.set_key(KeyCode::KeyS, false);
    let mut map = ActionMap::default();
    map.rebind(0, Action::MoveUp, vec![InputSource::Key(KeyCode::KeyI)])
        .unwrap();
    input.set_map(map);

    let old_key = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(old_key.players[0].axis, [0, 0]);

    input.set_key(KeyCode::KeyI, true);
    let new_key = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(new_key.players[0].axis, [0, 1]);
}

#[test]
fn mouse_world_pos_buttons_and_single_tick_wheel() {
    let mut input = InputState::new(ActionMap::default());
    let cam = test_camera();

    let before = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(before.mouse, None);

    input.set_cursor_px([1280.0, 0.0]);
    input.set_mouse_button(MouseButton::Left, true);
    input.add_wheel_lines(2.0);

    let first = input.take_tick_inputs(&cam, [1280, 720]);
    let m1 = first.mouse.expect("mouse input present");
    assert_eq!(
        m1.pos,
        cam.center
            .offset(Vec2Fx::new(Fx::from_int(16), Fx::from_int(9)))
    );
    assert_eq!(m1.buttons, mouse_buttons::LEFT);
    assert_eq!(m1.wheel, 2);
    assert_ne!(first.players[0].buttons & buttons::ACTION, 0);

    let second = input.take_tick_inputs(&cam, [1280, 720]);
    let m2 = second.mouse.expect("mouse input still present");
    assert_eq!(m2.pos, m1.pos);
    assert_eq!(m2.buttons, mouse_buttons::LEFT);
    assert_eq!(m2.wheel, 0);
}

#[test]
fn pixel_wheel_accumulates_fractions_across_events() {
    let mut input = InputState::new(ActionMap::default());
    let cam = test_camera();

    input.add_wheel_pixels(10.0);
    let t1 = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(t1.mouse.unwrap().wheel, 0);

    input.add_wheel_pixels(10.0);
    let t2 = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(t2.mouse.unwrap().wheel, 1);

    input.add_wheel_pixels(12.0);
    let t3 = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(t3.mouse.unwrap().wheel, 1);
}

#[test]
fn gamepad_stick_deadzone_and_button_mapping() {
    let mut input = InputState::new(ActionMap::default());
    let cam = test_camera();

    input.set_pad_stick(0, [0.1, -0.2]);
    let under = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(under.players[0].axis, [0, 0]);

    input.set_pad_stick(0, [-0.8, 0.9]);
    input.set_pad_button(0, PadButton::South, true);
    let over = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(over.players[0].axis, [-1, 1]);
    assert_ne!(over.players[0].buttons & buttons::ACTION, 0);
    assert_eq!(over.players[1].buttons & buttons::ACTION, 0);

    input.clear_pad(0);
    let cleared = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(cleared.players[0].axis, [0, 0]);
    assert_eq!(cleared.players[0].buttons, 0);
}

#[test]
fn clear_focus_releases_keys_and_mouse_buttons_not_pads() {
    let mut input = InputState::new(ActionMap::default());
    let cam = test_camera();

    input.set_key(KeyCode::KeyW, true);
    input.set_mouse_button(MouseButton::Left, true);
    input.add_wheel_pixels(10.0);
    input.set_pad_button(0, PadButton::South, true);

    input.clear_focus();
    input.add_wheel_pixels(10.0);
    let out = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(out.players[0].axis, [0, 0]);
    assert_eq!(out.mouse.unwrap().buttons, 0);
    assert_eq!(out.mouse.unwrap().wheel, 0);
    assert_ne!(out.players[0].buttons & buttons::ACTION, 0);
}
