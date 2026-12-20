use agent::{
    AgentError, Engine, ErrorCode, MAX_SESSIONS, NoProgress, Registry, Response, entry,
    parse_command,
};

fn engine() -> Engine {
    let registry = Registry {
        entries: vec![entry::<pong::Pong>(
            include_str!("../../pong/pong.json"),
            "Pong",
        )],
    };
    Engine::new(registry)
}

fn run(e: &mut Engine, line: &str) -> Result<Response, AgentError> {
    e.execute(parse_command(line)?, &NoProgress)
}

const OPEN: &str = r#"{"command": "open", "game": "pong", "seed": 1}"#;

#[test]
fn the_session_limit_is_sixteen() {
    assert_eq!(MAX_SESSIONS, 16);
}

#[test]
fn open_past_the_session_limit_is_refused_with_the_limit_named() {
    let mut e = engine();
    for _ in 0..MAX_SESSIONS {
        run(&mut e, OPEN).unwrap();
    }
    let err = run(&mut e, OPEN).unwrap_err();
    assert_eq!(err.code, ErrorCode::Limit);
    assert!(err.message.contains("16"), "{}", err.message);
}

#[test]
fn fork_past_the_session_limit_is_refused_and_close_makes_room() {
    let mut e = engine();
    for _ in 0..MAX_SESSIONS {
        run(&mut e, OPEN).unwrap();
    }
    let err = run(&mut e, r#"{"command": "fork", "session": "s1"}"#).unwrap_err();
    assert_eq!(err.code, ErrorCode::Limit);
    run(&mut e, r#"{"command": "close", "session": "s2"}"#).unwrap();
    run(&mut e, r#"{"command": "fork", "session": "s1"}"#).unwrap();
}
