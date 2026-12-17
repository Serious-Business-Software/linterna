//! Closing the developer console and pressing/holding W in the same frame must not drop W on the
//! next tick (the `console_opened` flag must be consumed while open, not short-circuited until
//! after closing).

use game::Space;
use game::session::Session;
use pong::{Pong, PongConfig};
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::console::{ConsoleTarget, DevConsole, DevKeyEvent, route_dev_key, take_clear_held};
use runtime::input::{DeviceEvent as D, KeyCode, RunnerInput, import_legacy};
use runtime::overlay::DebugOverlay;
use runtime::profiler::Profiler;

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10.0, 16.0 / 9.0)
}

#[test]
fn closing_console_and_holding_w_same_frame_preserves_w_in_next_tick() {
    let session = Session::<Pong>::new(PongConfig::default(), 1, 60).unwrap();
    let profiler = Profiler::new();
    let mut console = DevConsole::for_game::<Pong>();
    let mut overlay = DebugOverlay::for_game::<Pong>(false);
    let mut console_opened = false;

    let map = import_legacy(&LegacyMap::default()).unwrap();
    let mut input = RunnerInput::new(map, [1280, 720]);

    let ev = |key, down, text| DevKeyEvent {
        key,
        down,
        repeat: false,
        text,
        ui_editing: false,
    };

    // Frame 1: hold W, then open console; frame consumes open flag and clears W.
    input.push_device(D::Key(KeyCode::KeyW, true));
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), true, Some("`")),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), false, None),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(console.is_open());

    input.begin_frame();
    if take_clear_held(&console, &mut console_opened) {
        input.clear_keys();
    }
    let while_open = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(while_open.players[0].axis[1], 0);

    // Frame 2: close console with Escape, then press and hold W in the same frame.
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Escape), true, None),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Escape), false, None),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!console.is_open());

    // W is not consumed by the closed console, so it reaches RunnerInput in the same frame.
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::KeyW), true, Some("w")),
        ConsoleTarget::Desktop,
        &session,
    ));
    input.push_device(D::Key(KeyCode::KeyW, true));

    input.begin_frame();
    if take_clear_held(&console, &mut console_opened) {
        input.clear_keys();
    }
    let after_close = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(
        after_close.players[0].axis[1], 1,
        "W pressed right after closing console must reach the next tick"
    );
}
