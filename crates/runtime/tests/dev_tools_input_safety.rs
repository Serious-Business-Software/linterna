//! Input safety for developer tools: clearing held keyboard keys without clobbering UI text-field
//! capture when the console opens, and resetting `DebugOverlay` held state on window focus loss.

use game::Space;
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{Capture, DeviceEvent as D, HostEvent, KeyCode, RunnerInput, import_legacy};
use runtime::overlay::DebugOverlay;

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10.0, 16.0 / 9.0)
}

#[test]
fn clear_keys_releases_held_game_keys_without_clobbering_capture_mode() {
    let map = import_legacy(&LegacyMap::default()).unwrap();
    let mut input = RunnerInput::new(map, [1280, 720]);

    // Player presses W to move up.
    input.push_device(D::Key(KeyCode::KeyW, true));
    input.begin_frame();
    let moving = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(moving.players[0].axis[1], 1);

    // Console opens and clears held keys; KeyW release is swallowed by the console.
    input.clear_keys();
    let stopped = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(stopped.players[0].axis[1], 0);

    // Next frame with no key-up still reports axis 0 (key is not stuck).
    input.begin_frame();
    let still_stopped = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(still_stopped.players[0].axis[1], 0);

    // Clearing keys does not disrupt Capture::TextField mode.
    input.push(HostEvent::Capture(Capture::TextField));
    input.begin_frame();
    input.clear_keys();
    input.push_device(D::Key(KeyCode::KeyW, true));
    input.begin_frame();
    let ignored_in_text_field = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(ignored_in_text_field.players[0].axis[1], 0);
}

#[test]
fn debug_overlay_reset_held_clears_f3_and_f4_after_focus_loss() {
    let mut overlay = DebugOverlay::new(true, true);

    // Hold F4, lose focus (release happens outside the window), then press F4 again.
    assert!(overlay.takes(&D::Key(KeyCode::F4, true)));
    assert!(overlay.is_profiler());
    overlay.reset_held();

    // Next F4 press toggles back to stats cleanly (not ignored as stuck held).
    assert!(overlay.takes(&D::Key(KeyCode::F4, true)));
    assert!(!overlay.is_profiler());

    // Hide overlay while F4 is held, lose focus, then F4 goes to the game (not stuck consumed).
    assert!(overlay.takes(&D::Key(KeyCode::F3, true)));
    assert!(!overlay.is_shown());
    overlay.reset_held();
    assert!(!overlay.takes(&D::Key(KeyCode::F4, true)));
    assert!(overlay.takes(&D::Key(KeyCode::F3, true)));
    assert!(overlay.is_shown());
}
