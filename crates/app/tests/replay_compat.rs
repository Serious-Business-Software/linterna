//! A Pong replay recorded by `game-run --record` still loads, writes back byte for byte and verifies, and reads the
//! same with only the players it uses.

use app::game_cmd::{Common, GameCommand};
use app::registry;
use game::replay::load_game_replay;

#[test]
fn a_recorded_pong_replay_round_trips_and_verifies() {
    let path = std::env::temp_dir().join(format!("{}-compat.json", std::process::id()));
    let common = Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        seed: 1,
        ..Common::default()
    };
    let cmd = GameCommand::Run {
        common,
        ticks: 600,
        record: Some(path.clone()),
    };
    registry::run_command("pong", cmd).unwrap().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let replay = load_game_replay(&text).unwrap();
    assert_eq!(replay.inputs.len(), 600);
    let again = serde_json::to_string_pretty(&replay).unwrap();
    assert_eq!(
        again.trim_end(),
        text.trim_end(),
        "written back byte for byte"
    );
    assert_eq!(
        registry::verify_replay(&replay).unwrap(),
        serde_json::json!({"ok": true})
    );
    // The same replay with only the two players Pong uses still verifies: the idle ones are filled in.
    let mut short: serde_json::Value = serde_json::from_str(&text).unwrap();
    for input in short["inputs"].as_array_mut().unwrap() {
        input["players"].as_array_mut().unwrap().truncate(2);
    }
    let short = load_game_replay(&short.to_string()).unwrap();
    assert_eq!(short, replay);
    let mut engine = agent::Engine::new(app::registry::agent_registry());
    let file = std::env::temp_dir().join(format!("{}-compat-agent.json", std::process::id()));
    std::fs::write(&file, &text).unwrap();
    let verified = engine.execute(
        agent::Command::Verify { path: file.clone() },
        &agent::NoProgress,
    );
    let _ = std::fs::remove_file(&file);
    assert!(
        matches!(verified, Ok(agent::Response::Verified { ok: true, .. })),
        "{verified:?}"
    );
}
