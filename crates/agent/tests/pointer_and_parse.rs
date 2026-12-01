use agent::pointer::lookup;
use agent::{Command, ErrorCode, StepInputs, parse_command};
use serde_json::json;

#[test]
fn lookup_finds_nested_values_and_escapes() {
    let v = json!({"ball": {"pos": [3, 4]}, "a/b": 1, "m~n": 2});
    assert_eq!(lookup(&v, "").unwrap(), &v);
    assert_eq!(lookup(&v, "/ball/pos/1").unwrap(), &json!(4));
    assert_eq!(lookup(&v, "/a~1b").unwrap(), &json!(1));
    assert_eq!(lookup(&v, "/m~0n").unwrap(), &json!(2));
}

#[test]
fn a_miss_names_the_deepest_valid_prefix_and_its_keys() {
    let v = json!({"ball": {"pos": [3, 4], "vel": 0}, "score": 1});
    let e = lookup(&v, "/ball/nope/x").unwrap_err();
    assert_eq!(e.code, ErrorCode::BadPointer);
    assert!(
        e.message.contains("/ball") && e.message.contains("nope"),
        "{e}"
    );
    assert_eq!(e.valid, vec!["pos".to_string(), "vel".to_string()]);
    let e = lookup(&v, "/ball/pos/7").unwrap_err();
    assert!(e.message.contains("/ball/pos"), "{e}");
    assert_eq!(e.valid, vec!["0..2".to_string()]);
    let e = lookup(&v, "/score/deeper").unwrap_err();
    assert!(e.message.contains("/score"), "{e}");
    assert!(e.valid.is_empty());
    let e = lookup(&v, "ball").unwrap_err();
    assert_eq!(e.code, ErrorCode::BadPointer);
    assert_eq!(e.valid, vec!["ball".to_string(), "score".to_string()]);
}

#[test]
fn parse_command_accepts_both_input_shapes() {
    let c = parse_command(r#"{"command":"step","session":"s1","ticks":2,"inputs":[{"players":[{"axis":[0,1],"buttons":0},{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0}]},{"players":[{"axis":[0,0],"buttons":1},{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0}]}]}"#).unwrap();
    assert!(matches!(c, Command::Step { inputs: StepInputs::PerTick(ref v), .. } if v.len() == 2));
    let c = parse_command(r#"{"command":"hash","session":"s1"}"#).unwrap();
    assert!(matches!(c, Command::Hash { .. }));
}

#[test]
fn malformed_inputs_give_bad_inputs_with_a_clear_message() {
    let e = parse_command(r#"{"command":"step","session":"s1","ticks":1,"inputs":{"players":7}}"#)
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::BadInputs);
    assert!(e.message.contains("inputs"), "{e}");
    assert!(!e.message.contains("untagged"), "{e}");
    assert!(
        e.message.contains("invalid type"),
        "serde's detail is kept: {e}"
    );
    let e = parse_command(
        r#"{"command":"step","session":"s1","ticks":2,"inputs":[{"players":[]},{"players":7}]}"#,
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::BadInputs);
    assert!(e.message.contains("inputs[0]"), "{e}");
    let e = parse_command(r#"{"command":"step","session":"s1","ticks":1,"inputs":5}"#).unwrap_err();
    assert_eq!(e.code, ErrorCode::BadInputs);
    assert!(
        e.message.contains("object") && e.message.contains("array"),
        "{e}"
    );
}

#[test]
fn malformed_commands_are_errors_not_panics() {
    let e = parse_command("not json").unwrap_err();
    assert_eq!(e.code, ErrorCode::BadInputs);
    let e = parse_command(r#"{"command":"jump"}"#).unwrap_err();
    assert_eq!(e.code, ErrorCode::BadInputs);
    assert!(e.message.contains("jump"), "{e}");
    assert!(e.valid.contains(&"step".to_string()), "{e}");
    let e = parse_command(r#"{"command":"step","ticks":1}"#).unwrap_err();
    assert!(e.message.contains("session"), "{e}");
}

#[test]
fn every_listed_command_name_is_a_real_command() {
    let schema = serde_json::to_value(schemars::schema_for!(Command)).unwrap();
    let text = schema.to_string();
    assert_eq!(agent::parse::COMMAND_NAMES.len(), 13);
    for name in agent::parse::COMMAND_NAMES {
        assert!(
            text.contains(&format!("\"{name}\"")),
            "{name} is not in the schema"
        );
        if let Err(e) = parse_command(&format!(r#"{{"command":"{name}"}}"#)) {
            assert!(!e.message.contains("unknown command"), "{e}");
        }
    }
}
