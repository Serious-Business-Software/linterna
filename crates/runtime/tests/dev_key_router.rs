//! Direct tests for the shared developer-tools key router (`route_dev_key` / `DevKeyEvent`),
//! covering console/overlay/UI/game precedence, held-key clearing flag, overlay reset on open,
//! command submission, and Shift+Backquote while a UI text field is editing then closing.

use game::session::Session;
use pong::{Pong, PongConfig};
use runtime::console::{ConsoleTarget, DevConsole, DevKeyEvent, route_dev_key};
use runtime::input::KeyCode;
use runtime::overlay::DebugOverlay;
use runtime::profiler::Profiler;

#[test]
fn route_dev_key_enforces_precedence_clears_held_and_handles_ui_shift_backquote() {
    let session = Session::<Pong>::new(PongConfig::default(), 1, 60).unwrap();
    let profiler = Profiler::new();
    let mut console = DevConsole::for_game::<Pong>();
    let mut overlay = DebugOverlay::for_game::<Pong>(false);
    let mut console_opened = false;

    let ev = |key, down, repeat, text, ui_editing| DevKeyEvent {
        key,
        down,
        repeat,
        text,
        ui_editing,
    };

    // Normal game keys pass through when console and overlay are closed.
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::KeyW), true, false, Some("w"), false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!console_opened);

    // Overlay keys (F3/F4) are consumed when console is closed, including repeats.
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::F3), true, false, None, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(overlay.is_shown());
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::F3), true, true, None, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(overlay.is_shown());
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::F3), false, false, None, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    // Press and hold F4 to enter profiler view, leaving F4 held across console open.
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::F4), true, false, None, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(overlay.is_profiler());

    // Shift+Backquote while a UI text field is editing passes to UI and keeps console closed.
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::ShiftLeft), true, false, None, true),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), true, false, Some("~"), true),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!console.is_open());
    assert!(!console_opened);
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), false, false, None, true),
        ConsoleTarget::Desktop,
        &session,
    ));

    // Even after UI editing ends, Shift was passively tracked so Shift+Backquote still does not open.
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), true, false, Some("~"), false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!console.is_open());
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), false, false, None, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::ShiftLeft), false, false, None, false),
        ConsoleTarget::Desktop,
        &session,
    ));

    // Plain Backquote opens console, sets console_opened, and resets overlay held flags.
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), true, false, Some("`"), false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(console.is_open());
    assert!(console_opened);
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), false, false, None, false),
        ConsoleTarget::Desktop,
        &session,
    ));

    // While open, console takes precedence over overlay (F3/F4 do not toggle overlay) and captures
    // both mapped keys and unmapped key text.
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::F4), false, false, None, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::F3), true, false, None, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(overlay.is_shown());
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(None, true, false, Some("overlay off"), false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Enter), true, false, None, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!overlay.is_shown());

    // Shift+Backquote while open types '~' rather than closing; Escape closes and its release is
    // still consumed even when a UI text field starts editing immediately.
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::ShiftLeft), true, false, None, true),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), true, false, Some("~"), true),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(console.is_open());
    assert_eq!(console.input(), "~");
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::ShiftLeft), false, false, None, true),
        ConsoleTarget::Desktop,
        &session,
    ));

    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Escape), true, false, None, true),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!console.is_open());
    // Deferred Escape release is consumed while UI editing is active; subsequent keys reach UI.
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Escape), false, false, None, true),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::KeyA), true, false, Some("a"), true),
        ConsoleTarget::Desktop,
        &session,
    ));
    // F4 is no longer stuck held since overlay.reset_held() ran on console open and overlay is off.
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::F4), true, false, None, false),
        ConsoleTarget::Desktop,
        &session,
    ));
}
