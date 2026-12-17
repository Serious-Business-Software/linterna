//! Regression tests for `DevConsole::handle_text` (numpad/ISO/unidentified keys carrying text),
//! `DevConsole::sync_modifiers` (focus return with held Shift/Ctrl/Alt/Super), and independent
//! Left/Right Super key tracking (`set_super_key`).

use runtime::console::{ConsoleAction, DevConsole};
use runtime::input::KeyCode;

#[test]
fn handle_text_accepts_unmapped_key_text_when_open_and_ignores_when_closed() {
    let mut console = DevConsole::new(true);
    assert!(!console.handle_text("/"));
    assert_eq!(console.input(), "");

    console.open();
    assert!(console.handle_text("/"));
    assert!(console.handle_text("-"));
    assert!(console.handle_text("."));
    assert!(console.handle_text("\\"));
    assert_eq!(console.input(), "/-.\\");

    // Control chars are filtered; non-shift modifiers suppress typing while still consuming.
    assert!(console.handle_text("\n\r\t"));
    assert_eq!(console.input(), "/-.\\");

    console.set_super_key(true, true);
    console.set_super_key(false, true);
    // Releasing left Super keeps right Super active.
    console.set_super_key(true, false);
    assert!(console.handle_text("x"));
    assert_eq!(console.input(), "/-.\\");
    console.set_super_key(false, false);
    assert!(console.handle_text("x"));
    assert_eq!(console.input(), "/-.\\x");
}

#[test]
fn sync_modifiers_restores_held_modifiers_after_focus_loss() {
    let mut console = DevConsole::new(true);
    console.open();
    console.reset_modifiers();

    // Returning focus while Shift is held (via ModifiersChanged) lets Shift+Backquote type '~'.
    console.sync_modifiers(true, false, false, false);
    assert_eq!(
        console.handle_key(KeyCode::Backquote, true, false, Some("~")),
        ConsoleAction::Consumed
    );
    assert!(console.is_open());
    assert_eq!(console.input(), "~");

    // Alt held via ModifiersChanged blocks Backquote toggle; plain Ctrl blocks typing.
    console.sync_modifiers(false, false, true, false);
    assert_eq!(
        console.handle_key(KeyCode::Backquote, true, false, None),
        ConsoleAction::Consumed
    );
    assert!(console.is_open());
    console.sync_modifiers(false, true, false, false);
    console.handle_key(KeyCode::KeyA, true, false, Some("a"));
    assert_eq!(console.input(), "~");

    // Clearing modifiers allows plain Backquote to close the console.
    console.sync_modifiers(false, false, false, false);
    assert_eq!(
        console.handle_key(KeyCode::Backquote, true, false, Some("`")),
        ConsoleAction::Consumed
    );
    assert!(!console.is_open());
}
