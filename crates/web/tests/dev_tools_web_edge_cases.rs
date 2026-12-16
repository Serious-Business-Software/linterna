//! Regression tests for `WebDevTools`: resetting overlay held state when the console opens while
//! F3/F4 is held, inserting printable text from unmapped physical keys (`None`), and syncing
//! browser modifiers (`sync_modifiers`, `set_super_key`).

use game::session::Session;
use pong::{Pong, PongConfig};
use runtime::input::KeyCode;
use web::dev_tools::WebDevTools;

#[test]
fn opening_console_resets_overlay_held_and_accepts_unmapped_key_text() {
    let session = Session::<Pong>::new(PongConfig::default(), 1, 60).unwrap();
    let mut dev = WebDevTools::for_game::<Pong>();

    // Show overlay (F3), then press and hold F4 while opening console with Backquote.
    assert!(dev.handle_key(Some(KeyCode::F3), true, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::F3), false, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::F4), true, false, None, false, &session));
    assert!(dev.overlay.is_profiler());

    // Open console while F4 is still down; F4 release is swallowed by the console.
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
    assert!(dev.handle_key(Some(KeyCode::F4), false, false, None, false, &session));

    // Unmapped physical keys carrying text (e.g. NumpadDivide '/') type into the open console.
    assert!(dev.handle_key(None, true, false, Some("/"), false, &session));
    assert!(dev.handle_key(None, true, false, Some("-"), false, &session));
    assert!(dev.handle_key(None, false, false, None, false, &session));
    assert_eq!(dev.console.input(), "/-");

    // Hide overlay from inside the console, then close the console.
    dev.console.push_output("closing");
    dev.overlay.set_shown(false);
    assert!(dev.handle_key(Some(KeyCode::Escape), true, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::Escape), false, false, None, false, &session));

    // F4 must NOT stay stuck consumed while overlay is hidden.
    assert!(!dev.handle_key(Some(KeyCode::F4), true, false, None, false, &session));

    // Modifiers synced via sync_modifiers and dual Super keys stay accurate.
    dev.sync_modifiers(true, false, false, false);
    assert!(!dev.handle_key(
        Some(KeyCode::Backquote),
        true,
        false,
        Some("~"),
        false,
        &session
    ));
    dev.sync_modifiers(false, false, false, false);
    dev.set_super_key(true, true);
    dev.set_super_key(false, true);
    dev.set_super_key(true, false);
    assert!(!dev.handle_key(Some(KeyCode::Backquote), true, false, None, false, &session));
    dev.set_super_key(false, false);
}
