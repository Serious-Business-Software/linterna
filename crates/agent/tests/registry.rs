use agent::{ErrorCode, Registry, SNAPSHOT_EVERY, entry};
use game::session::Session;
use game::{Game, Inputs};
use pong::Pong;

fn pong_entry() -> agent::GameEntry {
    entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")
}

#[test]
fn registry_opens_pong_and_matches_session() {
    let e = pong_entry();
    let config: serde_json::Value = serde_json::from_str(e.default_config).unwrap();
    let mut dynamic = (e.open)(config.clone(), 7).unwrap();
    let mut direct = Session::<Pong>::from_json(config, 7, SNAPSHOT_EVERY).unwrap();
    let neutral = Inputs::default();
    for _ in 0..600 {
        assert_eq!(dynamic.step(&neutral), direct.step(&neutral));
    }
    assert_eq!(dynamic.hash(), direct.hash());
    assert_eq!(dynamic.tick(), 600);
    assert_eq!(dynamic.game(), "pong");
    assert_eq!(e.name, "pong");
    assert_eq!(e.tick_rate, Pong::TICK_RATE);
}

#[test]
fn unknown_game_lists_valid() {
    let reg = Registry {
        entries: vec![pong_entry()],
    };
    assert!(reg.get("pong").is_ok());
    let err = reg.get("pnog").err().unwrap();
    assert_eq!(err.code, ErrorCode::UnknownGame);
    assert_eq!(err.valid, vec!["pong".to_string()]);
}

#[test]
fn fork_shares_history() {
    let e = pong_entry();
    let config: serde_json::Value = serde_json::from_str(e.default_config).unwrap();
    let mut s = (e.open)(config, 3).unwrap();
    for _ in 0..90 {
        s.step(&Inputs::default());
    }
    let mut f = s.fork();
    assert_eq!(f.record(), s.record());
    f.step(&Inputs::default());
    assert_eq!(s.tick(), 90);
    assert_eq!(f.tick(), 91);
    assert!(s.seek(10).is_ok());
    assert_eq!(s.seek(500).unwrap_err().code, ErrorCode::Replay);
    assert!(s.state_json().is_ok());
}

#[test]
fn verify_fn_checks_a_recording() {
    let e = pong_entry();
    let config: serde_json::Value = serde_json::from_str(e.default_config).unwrap();
    let mut s = (e.open)(config, 3).unwrap();
    for _ in 0..30 {
        s.step(&Inputs::default());
    }
    assert!((e.verify)(&s.record()).unwrap().is_none());
    let mut bad = s.record();
    bad.game = "other".into();
    assert_eq!((e.verify)(&bad).unwrap_err().code, ErrorCode::Replay);
}
