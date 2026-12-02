//! Bindings, input state and graphics helpers reached through the runtime crate.

use fixed::{Fx, WorldPos};
use render::present::Camera;
use runtime::bindings::{Action, ActionMap, InputSource};
use runtime::gfx::{LostStreak, canvas_formats, idle_control_flow, pick_present_mode};
use runtime::input_state::InputState;
use wgpu::TextureFormat as F;
use winit::keyboard::KeyCode;

#[test]
fn the_default_map_binds_left_shift_to_player_ones_action() {
    let map = ActionMap::default();
    assert!(
        map.sources(0, Action::Action)
            .contains(&InputSource::Key(KeyCode::ShiftLeft))
    );
}

#[test]
fn no_keys_held_gives_no_axis() {
    let mut input = InputState::new(ActionMap::default());
    let cam = Camera {
        center: WorldPos::from_units(Fx::from_int(0), Fx::from_int(0)),
        half_extent_units: [16.0, 9.0],
    };
    let out = input.take_tick_inputs(&cam, [1280, 720]);
    assert_eq!(out.players[0].axis, [0, 0]);
    assert_eq!(out.players[1].axis, [0, 0]);
}

#[test]
fn a_linear_canvas_is_drawn_through_an_srgb_view() {
    assert_eq!(
        canvas_formats(&[F::Bgra8Unorm, F::Bgra8UnormSrgb], F::Bgra8Unorm),
        (F::Bgra8UnormSrgb, None)
    );
    assert_eq!(
        canvas_formats(&[F::Bgra8Unorm, F::Rgba8Unorm], F::Bgra8Unorm),
        (F::Bgra8Unorm, Some(F::Bgra8UnormSrgb))
    );
}

#[test]
fn present_mode_and_lost_streak_are_reachable() {
    let mode = pick_present_mode(&[wgpu::PresentMode::Fifo], false);
    assert_eq!(mode, wgpu::PresentMode::Fifo);
    let mut lost = LostStreak::default();
    assert!(!lost.hit());
    let now = web_time::Instant::now();
    assert_eq!(
        idle_control_flow(false, now, std::time::Duration::from_millis(16)),
        winit::event_loop::ControlFlow::Poll
    );
}
