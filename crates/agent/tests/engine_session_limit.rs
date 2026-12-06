//! A session's tick never passes `MAX_SEEK_TICK`, so whatever a session reaches, `seek` can reach again.

use agent::{
    Command, Engine, ErrorCode, MAX_SEEK_TICK, NoProgress, Registry, Response, StepInputs, entry,
    within_session_limit,
};
use pong::Pong;

#[test]
fn the_session_limit_is_the_seek_limit() {
    assert!(within_session_limit(0, 0).is_ok());
    assert!(within_session_limit(MAX_SEEK_TICK - 10, 10).is_ok());
    assert!(within_session_limit(MAX_SEEK_TICK, 0).is_ok());
    let err = within_session_limit(MAX_SEEK_TICK - 10, 11).unwrap_err();
    assert_eq!(err.code, ErrorCode::Limit);
    assert!(err.message.contains("10000000"), "{err}");
    assert!(err.message.contains("9999990"), "{err}");
    let err = within_session_limit(u32::MAX, u32::MAX).unwrap_err();
    assert_eq!(err.code, ErrorCode::Limit, "no overflow");
}

#[test]
fn a_step_within_the_limit_still_runs() {
    let mut e = Engine::new(Registry {
        entries: vec![entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")],
    });
    let open = Command::Open {
        game: "pong".into(),
        seed: 1,
        config: None,
        sets: Vec::new(),
    };
    let Ok(Response::Opened { session, .. }) = e.execute(open, &NoProgress) else {
        panic!("expected Opened");
    };
    let step = Command::Step {
        session,
        ticks: 5,
        inputs: StepInputs::default(),
    };
    let Ok(Response::Stepped { tick, .. }) = e.execute(step, &NoProgress) else {
        panic!("expected Stepped");
    };
    assert_eq!(tick, 5);
}
