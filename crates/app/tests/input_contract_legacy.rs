//! Read bytes recorded before the input seam existed.

use game::replay::{load_game_replay, verify};
use game::{Game, SaveSlot, Shell, ShellPhase};
use lantern::Lantern;
use pong::Pong;

fn frozen(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/input-contract")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn verify_legacy<G: Game>(replay_hash: &str, save_hash: &str) {
    let name = G::NAME;
    let bytes = frozen(&format!("{name}-replay.json"));
    let replay = load_game_replay(&bytes).unwrap();
    assert_eq!(replay.version, 1);
    assert_eq!(verify::<G>(&replay).unwrap(), None);
    assert_eq!(replay.hashes.last().unwrap(), replay_hash);
    assert_eq!(serde_json::to_string(&replay).unwrap(), bytes.trim_end());
    assert!(replay.inputs.iter().any(|input| input.mouse.is_none()));
    assert!(replay.inputs.iter().any(|input| input.mouse.is_some()));
    assert!(replay.inputs.iter().all(|input| input.aim == [None; 4]));

    let short = load_game_replay(&frozen(&format!("{name}-short-replay.json"))).unwrap();
    assert_eq!(short, replay);
    assert_eq!(verify::<G>(&short).unwrap(), None);

    let bytes = frozen(&format!("{name}-shell.json"));
    let slot: SaveSlot = serde_json::from_str(&bytes).unwrap();
    assert_eq!(slot.hash, save_hash);
    assert_eq!(serde_json::to_string(&slot).unwrap(), bytes.trim_end());
    let mut session = Shell::<G>::load_session(slot, 2).unwrap();
    assert_eq!(session.hash().to_hex(), save_hash);
    assert_eq!(session.tick_index(), 7);
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    assert_eq!(
        serde_json::to_string(&session.state().save()).unwrap(),
        bytes.trim_end()
    );
    session.seek(4).unwrap();
    assert_eq!(session.state().phase(), ShellPhase::Paused);
    assert_eq!(session.seek(7).unwrap().to_hex(), save_hash);
}

#[test]
fn legacy_replay_and_shell_save_verify() {
    verify_legacy::<Pong>("36c22fa30c3a0518", "c87991358d0e0472");
    verify_legacy::<Lantern>("1c9293ff0315e9d4", "5703cf48951190ec");

    let agent = concat!(
        r#"{"command":"step","session":"s1","ticks":1,"inputs":{"players":["#,
        r#"{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0},"#,
        r#"{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0}]}}"#,
    );
    assert_eq!(
        serde_json::to_string(&agent::parse_command(agent).unwrap()).unwrap(),
        agent
    );
}
