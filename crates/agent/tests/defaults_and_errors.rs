use agent::{AgentError, Command, ErrorCode, StepInputs};
use game::Inputs;

#[test]
fn step_without_inputs_holds_default() {
    let c: Command =
        serde_json::from_str(r#"{"command":"step","session":"s1","ticks":5}"#).unwrap();
    match c {
        Command::Step { inputs, ticks, .. } => {
            assert_eq!(ticks, 5);
            assert_eq!(inputs, StepInputs::Hold(Inputs::default()));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn open_without_sets_parses() {
    let c: Command =
        serde_json::from_str(r#"{"command":"open","game":"pong","seed":1,"config":null}"#).unwrap();
    match c {
        Command::Open { sets, .. } => assert!(sets.is_empty()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn error_message_format_is_kept() {
    let mut e = AgentError {
        code: ErrorCode::UnknownGame,
        message: "unknown game \"x\"".into(),
        valid: vec![],
    };
    assert_eq!(e.to_string(), "unknown game \"x\"");
    e.valid = vec!["a".into(), "b".into()];
    assert_eq!(e.to_string(), "unknown game \"x\" (valid: a, b)");
}
