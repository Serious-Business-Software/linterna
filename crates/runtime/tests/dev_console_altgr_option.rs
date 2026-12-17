//! Typing AltGr (Ctrl+Alt on Windows) and Option (Alt on macOS) characters such as `~`, `\`, and
//! `@` into the developer console via both `handle_key` and `handle_text`, while plain Ctrl and
//! Super shortcuts remain blocked.

use runtime::console::{ConsoleAction, DevConsole};
use runtime::input::KeyCode;

#[test]
fn altgr_and_option_text_are_accepted_while_plain_ctrl_and_super_stay_blocked() {
    let mut console = DevConsole::new(true);
    console.open();

    // Windows AltGr (Ctrl+Alt) via key events and via unmapped handle_text.
    console.handle_key(KeyCode::ControlLeft, true, false, None);
    console.handle_key(KeyCode::AltRight, true, false, None);
    assert_eq!(
        console.handle_key(KeyCode::BracketRight, true, false, Some("~")),
        ConsoleAction::Consumed
    );
    assert_eq!(
        console.handle_key(KeyCode::Minus, true, false, Some("\\")),
        ConsoleAction::Consumed
    );
    assert_eq!(
        console.handle_key(KeyCode::KeyQ, true, false, Some("@")),
        ConsoleAction::Consumed
    );
    // Unmapped key text (e.g. ISO key with AltGr) is also accepted.
    assert!(console.handle_text("\\"));
    // Control characters under AltGr are still stripped.
    assert_eq!(
        console.handle_key(KeyCode::KeyA, true, false, Some("\x1b\n")),
        ConsoleAction::Consumed
    );
    // Without OS-composed text (`None`), AltGr does not synthesize a US-QWERTY fallback character.
    assert_eq!(
        console.handle_key(KeyCode::KeyA, true, false, None),
        ConsoleAction::Consumed
    );
    assert_eq!(console.input(), "~\\@\\");
    console.handle_key(KeyCode::AltRight, false, false, None);
    console.handle_key(KeyCode::ControlLeft, false, false, None);

    // macOS Option (Alt without Ctrl), including Option+Shift.
    console.handle_key(KeyCode::AltLeft, true, false, None);
    assert_eq!(
        console.handle_key(KeyCode::KeyN, true, false, Some("~")),
        ConsoleAction::Consumed
    );
    assert_eq!(
        console.handle_key(KeyCode::KeyL, true, false, Some("@")),
        ConsoleAction::Consumed
    );
    console.handle_key(KeyCode::ShiftLeft, true, false, None);
    assert_eq!(
        console.handle_key(KeyCode::Digit7, true, false, Some("\\")),
        ConsoleAction::Consumed
    );
    assert!(console.handle_text("~"));
    // Alt+Backquote still does not toggle/close the console.
    assert_eq!(
        console.handle_key(KeyCode::Backquote, true, false, None),
        ConsoleAction::Consumed
    );
    assert!(console.is_open());
    assert_eq!(console.input(), "~\\@\\~@\\~");
    console.handle_key(KeyCode::ShiftLeft, false, false, None);
    console.handle_key(KeyCode::AltLeft, false, false, None);

    // Plain Ctrl (without Alt) blocks both handle_key text and handle_text.
    console.handle_key(KeyCode::ControlLeft, true, false, None);
    assert_eq!(
        console.handle_key(KeyCode::KeyC, true, false, Some("c")),
        ConsoleAction::Consumed
    );
    assert!(console.handle_text("c"));
    assert_eq!(console.input(), "~\\@\\~@\\~");
    console.handle_key(KeyCode::ControlLeft, false, false, None);

    // Super/Cmd (even combined with Alt or Ctrl+Alt) blocks both handle_key text and handle_text.
    console.set_super_key(true, true);
    console.handle_key(KeyCode::AltLeft, true, false, None);
    assert_eq!(
        console.handle_key(KeyCode::KeyV, true, false, Some("v")),
        ConsoleAction::Consumed
    );
    assert!(console.handle_text("v"));
    assert_eq!(console.input(), "~\\@\\~@\\~");
    console.handle_key(KeyCode::AltLeft, false, false, None);
    console.set_super_key(true, false);
}
