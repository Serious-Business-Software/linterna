use agent::{AgentError, Command, ErrorCode, Response, StepInputs};
use game::Inputs;
use serde_json::json;
use std::path::PathBuf;

fn every_command() -> Vec<Command> {
    vec![
        Command::Games,
        Command::Schema {
            game: "pong".into(),
        },
        Command::Open {
            game: "pong".into(),
            seed: 7,
            config: Some(json!({"width": 3})),
            sets: vec!["/p1=\"bot\"".into()],
        },
        Command::Step {
            session: "s1".into(),
            ticks: 10,
            inputs: StepInputs::Hold(Inputs::default()),
        },
        Command::Step {
            session: "s1".into(),
            ticks: 2,
            inputs: StepInputs::PerTick(vec![Inputs::default(), Inputs::default()]),
        },
        Command::Seek {
            session: "s1".into(),
            tick: 4,
        },
        Command::State {
            session: "s1".into(),
            pointer: Some("/ball".into()),
        },
        Command::Capture {
            session: "s1".into(),
            dir: Some(PathBuf::from("out")),
            size: [64, 48],
        },
        Command::Hash {
            session: "s1".into(),
        },
        Command::Fork {
            session: "s1".into(),
        },
        Command::Save {
            session: "s1".into(),
            path: PathBuf::from("a.json"),
        },
        Command::Load {
            path: PathBuf::from("a.json"),
            tick: Some(3),
        },
        Command::Verify {
            path: PathBuf::from("a.json"),
        },
        Command::Close {
            session: "s1".into(),
        },
    ]
}

#[test]
fn command_json_round_trips() {
    for command in every_command() {
        let text = serde_json::to_string(&command).unwrap();
        let back: Command = serde_json::from_str(&text).unwrap();
        assert_eq!(
            serde_json::to_value(&back).unwrap(),
            serde_json::to_value(&command).unwrap()
        );
    }
    let parsed: Command = serde_json::from_str(
        r#"{"command":"step","session":"s1","ticks":10,"inputs":{"players":[{"axis":[0,1],"buttons":0},{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0}]}}"#,
    )
    .unwrap();
    let Command::Step {
        inputs: StepInputs::Hold(held),
        ticks: 10,
        ..
    } = parsed
    else {
        panic!("expected a held step");
    };
    assert_eq!(held.players[0].axis, [0, 1]);
}

#[test]
fn step_inputs_accepts_hold_and_per_tick() {
    let one = serde_json::to_value(Inputs::default()).unwrap();
    let hold: StepInputs = serde_json::from_value(one.clone()).unwrap();
    assert!(matches!(hold, StepInputs::Hold(_)));
    let per: StepInputs = serde_json::from_value(json!([one.clone(), one])).unwrap();
    assert!(matches!(per, StepInputs::PerTick(ref v) if v.len() == 2));
    assert!(matches!(StepInputs::default(), StepInputs::Hold(_)));
}

fn variants(schema: &schemars::Schema) -> usize {
    let value = schema.as_value();
    ["oneOf", "anyOf"]
        .iter()
        .find_map(|k| value.get(k).and_then(|v| v.as_array()))
        .map_or(0, |a| a.len())
}

#[test]
fn schemas_generate() {
    assert_eq!(variants(&schemars::schema_for!(Command)), 13);
    assert_eq!(variants(&schemars::schema_for!(Response)), 10);
    assert_eq!(
        (agent::MAX_STEP_TICKS, agent::MAX_SEEK_TICK),
        (1_000_000, 10_000_000)
    );
}

#[test]
fn response_round_trips() {
    let r = Response::Verified {
        ok: false,
        tick: Some(3),
        what: Some("hash".into()),
    };
    let value = serde_json::to_value(&r).unwrap();
    assert_eq!(value["response"], "verified");
    let back: Response = serde_json::from_value(value).unwrap();
    assert!(matches!(
        back,
        Response::Verified {
            ok: false,
            tick: Some(3),
            ..
        }
    ));
}

#[test]
fn error_display_lists_valid_choices() {
    let e = AgentError {
        code: ErrorCode::UnknownGame,
        message: "unknown game \"pnog\"".into(),
        valid: vec!["pong".into()],
    };
    let text = e.to_string();
    assert!(text.contains("pnog") && text.contains("pong"), "{text}");
    assert_eq!(serde_json::to_value(&e).unwrap()["code"], "unknown_game");
}
