//! Regression tests for `WebDevTools`: clearing held keys on console open (including open+close in
//! one frame), F3/F4 auto-repeat consumption, focus-loss reset of overlay held flags, Super/Cmd
//! modifier suppression, and passive release sync while a UI text field is being edited.

use game::session::Session;
use pong::{Pong, PongConfig};
use runtime::input::KeyCode;
use web::dev_tools::WebDevTools;

#[test]
fn web_dev_tools_clears_keys_consumes_repeats_and_syncs_passive_releases() {
    let session = Session::<Pong>::new(PongConfig::default(), 1, 60).unwrap();
    let mut dev = WebDevTools::for_game::<Pong>();

    assert!(!dev.take_clear_keys());

    // Opening and closing within the same frame still triggers one key-clear pass.
    assert!(dev.handle_key(
        Some(KeyCode::Backquote),
        true,
        false,
        Some("`"),
        false,
        &session
    ));
    assert!(dev.handle_key(
        Some(KeyCode::Backquote),
        false,
        false,
        None,
        false,
        &session
    ));
    assert!(dev.handle_key(Some(KeyCode::Escape), true, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::Escape), false, false, None, false, &session));
    assert!(!dev.console.is_open());
    assert!(dev.take_clear_keys());
    assert!(!dev.take_clear_keys());

    // F3 and F4 auto-repeats return true (consumed) while toggling only once.
    assert!(dev.handle_key(Some(KeyCode::F3), true, false, None, false, &session));
    assert!(dev.overlay.is_shown());
    assert!(dev.handle_key(Some(KeyCode::F3), true, true, None, false, &session));
    assert!(dev.overlay.is_shown());
    assert!(dev.handle_key(Some(KeyCode::F4), true, false, None, false, &session));
    assert!(dev.overlay.is_profiler());
    assert!(dev.handle_key(Some(KeyCode::F4), true, true, None, false, &session));
    assert!(dev.overlay.is_profiler());

    // Focus loss resets both overlay held flags and console modifiers.
    dev.reset_modifiers();
    assert!(dev.handle_key(Some(KeyCode::F4), true, false, None, false, &session));
    assert!(!dev.overlay.is_profiler());

    // Super/Cmd held suppresses typing into the open console.
    assert!(dev.handle_key(
        Some(KeyCode::Backquote),
        true,
        false,
        Some("`"),
        false,
        &session
    ));
    assert!(dev.handle_key(
        Some(KeyCode::Backquote),
        false,
        false,
        None,
        false,
        &session
    ));
    dev.set_super_held(true);
    assert!(dev.handle_key(Some(KeyCode::KeyA), true, false, Some("a"), false, &session));
    assert_eq!(dev.console.input(), "");
    dev.set_super_held(false);

    // Closing with Escape while UI editing starts on the next frame still consumes Escape release.
    assert!(dev.handle_key(Some(KeyCode::Escape), true, false, None, false, &session));
    assert!(!dev.console.is_open());
    assert!(dev.handle_key(Some(KeyCode::Escape), false, false, None, true, &session));
    assert!(!dev.handle_key(Some(KeyCode::Escape), true, false, None, true, &session));
}
