//! A `tool` command's fields are checked against its action: one that would do nothing is refused, with those there are.

use agent::{Command, ErrorCode, ToolAction, parse_command};
use serde_json::{Value, json};

#[test]
fn a_field_the_action_does_not_take_is_refused_with_the_ones_it_does() {
    let cases = [
        (json!({"action": "list", "name": "run"}), "name"),
        (
            json!({"action": "open", "name": "run", "widow": "w"}),
            "widow",
        ),
        (json!({"action": "prefs", "width": 400}), "width"),
        (
            json!({"action": "result", "name": "run", "tool": {}}),
            "tool",
        ),
    ];
    for (mut ask, field) in cases {
        ask["command"] = json!("tool");
        let error = parse_command(&ask.to_string()).unwrap_err();
        assert_eq!(error.code, ErrorCode::BadInputs);
        assert!(error.message.contains(&format!("{field:?}")), "{error}");
        assert!(error.valid.contains(&"dir".to_string()), "{error}");
        assert!(!error.valid.contains(&field.to_string()), "{error}");
    }
}

#[test]
fn every_field_an_action_takes_is_accepted_and_null_is_no_field() {
    use ToolAction::{Close, Delete, List, Open, Prefs, Result};
    for action in [Open, List, Result, Close, Delete, Prefs] {
        let mut ask = json!({"command": "tool", "action": action});
        for field in ["name", "tool", "game", "window", "prefs", "dir"] {
            ask[field] = match action.fields().contains(&field) {
                true if ["tool", "prefs"].contains(&field) => json!({}),
                true => json!("x"),
                false => Value::Null,
            };
        }
        let command = parse_command(&ask.to_string()).unwrap();
        assert!(matches!(command, Command::Tool { action: a, .. } if a == action));
    }
}
