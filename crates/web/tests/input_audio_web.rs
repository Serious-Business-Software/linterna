//! Web bindings JSON helper and Pong determinism check.

use app::bindings::{Action, InputSource};
use winit::keyboard::KeyCode;

#[test]
fn web_bindings_json_parses_and_rejects_invalid() {
    let ok = r#"{"players":[{"move_up":["key:KeyI"]}]}"#;
    let map = web::parse_bindings_json(ok).unwrap();
    assert_eq!(
        map.sources(0, Action::MoveUp),
        &[InputSource::Key(KeyCode::KeyI)]
    );

    let err = web::parse_bindings_json(r#"{"players":[{"move_up":["key:Bogus"]}]}"#).unwrap_err();
    assert!(err.contains("Bogus"), "{err}");
}

#[test]
fn web_pong_hash_is_unchanged() {
    assert_eq!(web::pong_bot_hash(3600), "125a5681757a3348");
}
