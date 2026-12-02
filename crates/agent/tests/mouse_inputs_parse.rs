//! Agent step commands accept optional mouse inputs and reject unknown fields inside mouse.

use agent::{Command, ErrorCode, StepInputs, parse_command};

#[test]
fn agent_step_accepts_mouse_and_rejects_unknown_mouse_field() {
    let ok = r#"{"command":"step","session":"s1","ticks":1,"inputs":{"players":[{}],"mouse":{"pos":{"chunk":[0,0],"local":[65536,-65536]},"buttons":1,"wheel":2}}}"#;
    let cmd = parse_command(ok).unwrap();
    match cmd {
        Command::Step {
            inputs: StepInputs::Hold(inputs),
            ..
        } => {
            let mouse = inputs.mouse.expect("mouse input present");
            assert_eq!(mouse.pos.chunk, [0, -1]);
            assert_eq!(mouse.buttons, 1);
            assert_eq!(mouse.wheel, 2);
        }
        other => panic!("unexpected command: {other:?}"),
    }

    let bad = r#"{"command":"step","session":"s1","ticks":1,"inputs":{"players":[{}],"mouse":{"wheeel":1}}}"#;
    let err = parse_command(bad).unwrap_err();
    assert_eq!(err.code, ErrorCode::BadInputs);
    assert!(err.message.contains("wheeel"), "{err}");
}
