//! Input source tokens parsed and formatted through the runtime crate.

use runtime::bindings::{BindingsError, InputSource, MouseButton, PadButton};
use winit::keyboard::KeyCode;

#[test]
fn key_mouse_and_pad_tokens_round_trip() {
    for src in [
        InputSource::Key(KeyCode::ShiftLeft),
        InputSource::Mouse(MouseButton::Right),
        InputSource::Pad(PadButton::LeftTrigger),
    ] {
        assert_eq!(InputSource::parse(&src.format()).unwrap(), src);
    }
    assert_eq!(InputSource::Key(KeyCode::KeyW).format(), "key:KeyW");
}

#[test]
fn unknown_or_unprefixed_tokens_are_parse_errors() {
    assert!(matches!(
        InputSource::parse("key:NoSuchKey"),
        Err(BindingsError::Parse(_))
    ));
    assert!(matches!(
        InputSource::parse("KeyW"),
        Err(BindingsError::Parse(_))
    ));
}
