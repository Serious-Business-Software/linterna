//! Physics opt-in must preserve the replay v1 records and bot traces of the legacy games.

use app::game_cmd::{Common, GameCommand};
use app::registry;
use game::replay::load_game_replay;
use sim::{CpuSim, Simulator, Threads, load_scenario, run};

#[test]
fn legacy_games_keep_their_recorded_hashes() {
    let frozen = [
        include_str!("data/physics-baseline-pong.json"),
        include_str!("data/physics-baseline-lantern.json"),
    ];
    for recorded in frozen {
        let replay = load_game_replay(recorded).unwrap();
        assert!(!replay.inputs.is_empty());
        assert_eq!(
            registry::verify_replay(&replay).unwrap(),
            serde_json::json!({"ok": true})
        );
    }
    for (name, ticks, sets, hash) in [
        (
            "pong",
            3600,
            vec!["/p1=\"bot\"", "/p2=\"bot\""],
            "125a5681757a3348",
        ),
        ("lantern", 600, vec!["/bot=true"], "e8aecd14507a9b7f"),
    ] {
        let command = GameCommand::Run {
            common: Common {
                sets: sets.into_iter().map(str::to_owned).collect(),
                ..Common::default()
            },
            ticks,
            record: None,
        };
        let result = registry::run_command(name, command).unwrap().unwrap();
        assert_eq!(result["hash"], hash);
    }

    let scenario = load_scenario(include_str!("data/minimal.json")).unwrap();
    let mut horde = CpuSim::new(&scenario.validate().unwrap(), Threads::Single);
    assert_eq!(run(&mut horde, &scenario, 10).len(), 10);
    let checkpoint = horde.snapshot();
    let continuation = run(&mut horde, &scenario, 10);
    horde.restore(&checkpoint);
    assert_eq!(run(&mut horde, &scenario, 10), continuation);
    assert_eq!(horde.tick_index(), 20);
}
