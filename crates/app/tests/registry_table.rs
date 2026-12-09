//! Every game is registered once, in one table: the table lists them in catalog order and drives the agent catalog,
//! `run_command` and `verify_replay` alike.

use app::registry;

const ALL: [&str; 11] = [
    "pong",
    "lantern",
    "survival",
    "particles",
    "physics-fixture",
    "dodge",
    "platformer",
    "popfall",
    "warren",
    "wickwood",
    "garland",
];

#[test]
fn the_table_lists_every_game_in_catalog_order() {
    assert_eq!(registry::registered_games(), ALL.to_vec());
}

#[test]
fn the_agent_catalogs_follow_the_table() {
    let names = |r: agent::Registry| -> Vec<&str> { r.entries.iter().map(|e| e.name).collect() };
    assert_eq!(names(registry::agent_registry()), vec!["pong", "lantern"]);
    assert_eq!(
        names(registry::agent_registry_with_previews()),
        ALL.to_vec()
    );
}

#[test]
fn every_registered_game_has_a_config_that_parses() {
    for name in registry::registered_games() {
        let config = registry::default_config(name).unwrap();
        serde_json::from_str::<serde_json::Value>(config).unwrap();
    }
    assert!(registry::default_config("nope").is_none());
}
