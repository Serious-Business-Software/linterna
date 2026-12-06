use agent::{Command, Engine, ErrorCode, NoProgress, Registry, entry};
use pong::Pong;

#[test]
fn seek_checks_the_session_before_the_limit() {
    let mut e = Engine::new(Registry {
        entries: vec![entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")],
    });
    let seek = Command::Seek {
        session: "nope".into(),
        tick: 99_999_999,
    };
    let err = e.execute(seek, &NoProgress).unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownSession);
}
