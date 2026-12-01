//! Lantern through the registry: `game-run`, `game-state` and `game-verify`, with golden hashes for seed 1.

use app::game_cmd::{Common, GameCommand};
use app::registry;
use game::replay::load_game_replay;

/// `linterna game-run lantern --ticks 600` (seed 1, nobody at the keys).
const GOLDEN_600: &str = "3f9848717c6abfd4";
/// `linterna game-run lantern --ticks 600 --set /bot=true` (seed 1).
const GOLDEN_BOT_600: &str = "e8aecd14507a9b7f";

fn common(bot: bool) -> Common {
    Common {
        sets: if bot {
            vec!["/bot=true".into()]
        } else {
            Vec::new()
        },
        ..Common::default()
    }
}

fn run(bot: bool, ticks: u32, record: Option<std::path::PathBuf>) -> serde_json::Value {
    let cmd = GameCommand::Run {
        common: common(bot),
        ticks,
        record,
    };
    registry::run_command("lantern", cmd).unwrap().unwrap()
}

#[test]
fn lantern_is_registered() {
    assert!(registry::games().contains(&"lantern"));
}

#[test]
fn the_golden_hashes_hold_for_seed_1() {
    let a = run(false, 600, None);
    assert_eq!(a["game"], "lantern");
    assert_eq!(a["tick"], 600);
    assert_eq!(a["hash"], GOLDEN_600);
    assert_eq!(run(true, 600, None)["hash"], GOLDEN_BOT_600);
    assert_ne!(run(true, 1, None)["hash"], run(true, 2, None)["hash"]);
}

#[test]
fn the_bot_escapes_seed_1_and_the_state_says_so() {
    let cmd = GameCommand::State {
        common: common(true),
        tick: 600,
    };
    let state = registry::run_command("lantern", cmd).unwrap().unwrap();
    assert_eq!(state["phase"], "Escaped", "{}", state["phase"]);
    assert_eq!(state["ticks"], 240);
}

#[test]
fn a_recorded_bot_run_verifies() {
    let path = std::env::temp_dir().join(format!("{}-lantern.json", std::process::id()));
    run(true, 400, Some(path.clone()));
    let text = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let r = load_game_replay(&text).unwrap();
    assert_eq!(r.game, "lantern");
    let ok = registry::verify_replay(&r).unwrap();
    assert_eq!(ok, serde_json::json!({"ok": true}));
}
