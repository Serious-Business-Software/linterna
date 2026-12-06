use app::game_cmd::{Common, GameCommand};
use app::registry;
use game::replay::load_game_replay;

fn bots() -> Common {
    Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        seed: 1,
        ..Common::default()
    }
}

fn run(ticks: u32, record: Option<std::path::PathBuf>) -> serde_json::Value {
    let cmd = GameCommand::Run {
        common: bots(),
        ticks,
        record,
    };
    registry::run_command("pong", cmd).unwrap().unwrap()
}

fn temp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{}-{name}", std::process::id()))
}

#[test]
fn record_then_verify_is_ok_and_a_tampered_replay_names_the_tick() {
    let path = temp("replay.json");
    run(600, Some(path.clone()));
    let text = std::fs::read_to_string(&path).unwrap();
    let mut r = load_game_replay(&text).unwrap();
    assert_eq!(
        registry::verify_replay(&r).unwrap(),
        serde_json::json!({"ok": true})
    );
    // Change only the recorded hash at index 100: the first divergence is exactly there.
    r.hashes[100] = "0000000000000000".into();
    let v = registry::verify_replay(&r).unwrap();
    assert_eq!(
        v,
        serde_json::json!({"ok": false, "tick": 100, "what": "hash"})
    );
    assert!(registry::verify_command(&path).is_ok());
    std::fs::write(&path, serde_json::to_string(&r).unwrap()).unwrap();
    assert!(
        registry::verify_command(&path).is_err(),
        "a divergence exits non-zero"
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn an_unknown_game_is_an_error_listing_the_valid_ones() {
    let path = temp("nope.json");
    run(5, Some(path.clone()));
    let mut r = load_game_replay(&std::fs::read_to_string(&path).unwrap()).unwrap();
    r.game = "nope".into();
    let e = registry::verify_replay(&r).unwrap_err().to_string();
    assert!(e.contains("nope") && e.contains("pong"), "{e}");
    let cmd = GameCommand::State {
        common: Common::default(),
        tick: 1,
    };
    let e = registry::run_command("nope", cmd)
        .err()
        .unwrap()
        .to_string();
    assert!(e.contains("pong"), "{e}");
    r.game = "pong".into();
    r.version = 9;
    assert!(registry::verify_replay(&r).is_err());
    let _ = std::fs::remove_file(path);
}
