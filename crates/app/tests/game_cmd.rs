use app::game_cmd::{Common, GameCommand};
use app::registry;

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

#[test]
fn a_bot_match_has_the_same_hash_every_time() {
    let a = run(600, None);
    let b = run(600, None);
    assert_eq!(a, b);
    assert_eq!(a["game"], "pong");
    assert_eq!(a["tick"], 600);
    assert_eq!(a["hash"].as_str().unwrap().len(), 16);
    assert_ne!(a["hash"], run(601, None)["hash"]);
}

#[test]
fn game_state_contains_the_scores() {
    let cmd = GameCommand::State {
        common: bots(),
        tick: 300,
    };
    let state = registry::run_command("pong", cmd).unwrap().unwrap();
    assert!(state["scores"].is_array(), "{state}");
}

#[test]
fn an_unknown_game_is_an_error_listing_the_valid_ones() {
    let cmd = GameCommand::State {
        common: Common::default(),
        tick: 1,
    };
    let e = registry::run_command("nope", cmd)
        .err()
        .unwrap()
        .to_string();
    assert!(e.contains("nope") && e.contains("pong"), "{e}");
}
