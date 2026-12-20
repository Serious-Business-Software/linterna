//! MD-9a, conformance test 18: a game's mod API is discoverable as a schema (mods and runtime content contract,
//! rule 30).

use mods::{ModApi, ModLimits, RUNTIME};

fn api() -> ModApi {
    ModApi::new(3)
        .oldest(2)
        .hook("on_tick", &[], false, "Every tick.")
        .hook(
            "score_for",
            &["kind", "base"],
            true,
            "The score for a kill.",
        )
        .fact("player_x", "The player's x in pixels.")
        .table("enemies", &["x", "y", "hp"], 64, "One row per enemy.")
        .command("spawn", &["kind", "x", "y"], "Spawns an enemy.")
}

#[test]
fn the_schema_names_every_import_and_export() {
    let api = api();
    let schema = api.schema();
    let text = schema.to_string();
    for needle in [
        "on_tick () -> ()",
        "score_for (i64, i64) -> i64",
        "fact player_x () -> i64",
        "table enemies.len () -> i32",
        "table enemies.hp (i32) -> i64",
        "command spawn (i64, i64, i64) -> ()",
        "linterna rand (i32, i32) -> i32",
        "linterna log (i32, i32) -> ()",
        "/mods",
        RUNTIME,
    ] {
        assert!(text.contains(needle), "{needle} missing from {text}");
    }
    assert_eq!(schema["api"]["oldest"], 2);
    assert_eq!(
        schema["limits"]["fuel_per_call"],
        ModLimits::DEFAULT.fuel_per_call
    );
    assert_eq!(api.fact_index("player_x"), Some(0));
    assert_eq!(api.table_index("enemies"), Some(0));
    assert_eq!(api.command_index("spawn"), Some(0));
    assert_eq!(api.hook_index("score_for"), Some(1));
    assert_eq!(api.command_index("heal"), None);
}

#[test]
fn an_api_round_trips_as_json() {
    let api = api();
    let back: ModApi = serde_json::from_value(serde_json::to_value(&api).unwrap()).unwrap();
    assert_eq!(back, api);
}
