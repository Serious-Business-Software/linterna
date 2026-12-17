//! Web regression tests for Round 1 adversarial review fixes:
//! 1. Same-frame key tap queued into `WebInput` before `Backquote` opens the console is cleared
//!    from `LiveState::tapped` and never survives into recorded tick inputs.
//! 2. Mouse clicks and wheel events while the console is open are dropped before `WebInput` so
//!    `inputs.mouse` stays `None` in a keyboard-only session.
//! 3. Hiding and reopening the profiler view invalidates `WebDevTools`'s cached profiler summary.

use game::Space;
use game::profile::{ScopeSample, TickProfile};
use game::session::Session;
use pong::{Pong, PongConfig};
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{DefaultResolver, InputBackend, KeyCode, LiveInput, import_legacy};
use web::dev_tools::WebDevTools;
use web::input::{WebInput, key};
use winit::event::MouseButton as WinitMouse;
use winit::keyboard::KeyCode as WinitKey;

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10.0, 16.0 / 9.0)
}

#[test]
fn web_same_frame_tap_and_console_mouse_clicks_do_not_leak_into_recorded_inputs() {
    let mut session = Session::<Pong>::new(PongConfig::default(), 3, 60).unwrap();
    let mut dev = WebDevTools::for_game::<Pong>();
    let mut host = WebInput::new();
    let map = import_legacy(&LegacyMap::default()).unwrap();
    let mut input = LiveInput::new(map, [1280, 720]);

    // Same-frame key tap (press + release of W) queued into WebInput BEFORE Backquote opens console.
    assert!(!dev.handle_key(key(WinitKey::KeyW), true, false, Some("w"), false, &session));
    assert!(host.key(WinitKey::KeyW, true));
    assert!(!dev.handle_key(key(WinitKey::KeyW), false, false, None, false, &session));
    assert!(host.key(WinitKey::KeyW, false));

    // Console opens in the same frame.
    assert!(dev.handle_key(
        key(WinitKey::Backquote),
        true,
        false,
        Some("`"),
        false,
        &session,
    ));
    assert!(dev.handle_key(
        key(WinitKey::Backquote),
        false,
        false,
        None,
        false,
        &session,
    ));
    assert!(dev.console.is_open());

    // Mouse click and wheel while console is open are suppressed before reaching WebInput.
    if !dev.blocks_pointer() {
        host.mouse_button(WinitMouse::Left, true);
        host.wheel_lines(1.0);
    }

    let mut events = Vec::new();
    host.drain(&mut events);
    input.ingest(&events);
    if dev.take_clear_keys() {
        input.clear_controls();
    }
    let sampled = input.sample(&DefaultResolver, &camera(), Space::World);
    session.step(&sampled);

    let recorded = &session.record().inputs[0];
    assert_eq!(
        recorded.players[0].axis,
        [0, 0],
        "same-frame W tap must not survive console open"
    );
    assert_eq!(
        recorded.mouse, None,
        "mouse click/wheel while console is open must not flip mouse_seen to Some(..)"
    );

    // Profiler cache invalidates when hiding and reopening the profiler view via F3/F4.
    dev.handle_key(Some(KeyCode::Escape), true, false, None, false, &session);
    dev.handle_key(Some(KeyCode::Escape), false, false, None, false, &session);
    dev.profiler.record_tick(
        1,
        100_000,
        TickProfile {
            scopes: vec![ScopeSample {
                name: "tick",
                parent: None,
                depth: 0,
                start_ns: 0,
                duration_ns: 100_000,
            }],
            dropped: 0,
        },
    );
    assert!(dev.handle_key(Some(KeyCode::F3), true, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::F3), false, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::F4), true, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::F4), false, false, None, false, &session));
    assert_eq!(dev.profiler.cached_summary().ticks, 1);

    // Hide overlay (F3), record another tick, reopen overlay (F3): summary refreshes immediately.
    assert!(dev.handle_key(Some(KeyCode::F3), true, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::F3), false, false, None, false, &session));
    dev.profiler.record_tick(
        2,
        200_000,
        TickProfile {
            scopes: vec![ScopeSample {
                name: "tick",
                parent: None,
                depth: 0,
                start_ns: 100_000,
                duration_ns: 200_000,
            }],
            dropped: 0,
        },
    );
    assert!(dev.handle_key(Some(KeyCode::F3), true, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::F3), false, false, None, false, &session));
    assert_eq!(
        dev.profiler.cached_summary().ticks,
        2,
        "reopening profiler view must show fresh tick count immediately"
    );
}
