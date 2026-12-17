//! Web regression test: `WebDevTools::take_clear_keys` must consume `opened_since_frame` while
//! the console is open so closing the console and pressing W in the same frame does not wipe W.

use game::Space;
use game::session::Session;
use pong::{Pong, PongConfig};
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{DefaultResolver, InputBackend, KeyCode, LiveInput, import_legacy};
use web::dev_tools::WebDevTools;
use web::input::WebInput;
use winit::keyboard::KeyCode as WinitKey;

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10.0, 16.0 / 9.0)
}

#[test]
fn web_closing_console_and_pressing_w_same_frame_keeps_w() {
    let session = Session::<Pong>::new(PongConfig::default(), 1, 60).unwrap();
    let mut dev = WebDevTools::for_game::<Pong>();
    let map = import_legacy(&LegacyMap::default()).unwrap();
    let mut host = WebInput::new();
    let mut input = LiveInput::new(map, [1280, 720]);

    // Frame 1: open console, drain frame and clear held keys while open.
    assert!(dev.handle_key(
        Some(KeyCode::Backquote),
        true,
        false,
        Some("`"),
        false,
        &session,
    ));
    assert!(dev.handle_key(
        Some(KeyCode::Backquote),
        false,
        false,
        None,
        false,
        &session,
    ));
    assert!(dev.take_clear_keys());

    // Frame 2: close console, then press and hold W in the same frame.
    assert!(dev.handle_key(Some(KeyCode::Escape), true, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::Escape), false, false, None, false, &session));
    assert!(!dev.console.is_open());

    assert!(!dev.handle_key(Some(KeyCode::KeyW), true, false, Some("w"), false, &session,));
    assert!(host.key(WinitKey::KeyW, true));

    let mut events = Vec::new();
    host.drain(&mut events);
    input.ingest(&events);
    if dev.take_clear_keys() {
        input.clear_keys();
    }
    let sampled = input.sample(&DefaultResolver, &camera(), Space::World);
    assert_eq!(
        sampled.players[0].axis[1], 1,
        "W pressed right after closing web console must survive into the next tick"
    );
}
