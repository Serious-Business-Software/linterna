//! A misspelt input field is an error that names it, never silently ignored as an idle input.

use agent::{ErrorCode, parse_command};

#[test]
fn a_misspelt_player_field_is_bad_inputs_naming_it() {
    let e = parse_command(
        r#"{"command":"step","session":"s1","ticks":1,"inputs":{"players":[{"axs":[0,1]}]}}"#,
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::BadInputs);
    assert!(e.message.contains("axs"), "{e}");
    let e = parse_command(
        r#"{"command":"step","session":"s1","ticks":1,"inputs":[{"players":[{}],"player":[]}]}"#,
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::BadInputs);
    assert!(
        e.message.contains("inputs[0]") && e.message.contains("player"),
        "{e}"
    );
}

#[test]
fn known_fields_still_parse() {
    let ok = r#"{"command":"step","session":"s1","ticks":1,"inputs":{"players":[{"axis":[0,1],"buttons":1}]}}"#;
    assert!(parse_command(ok).is_ok());
}
