//! DG-1b1: a goals file resolves with defaults and unit conversion, and validation names every bad field (contract
//! rules 1 and 2, tests 1 and 2 for players, profiles, runs and metrics; DG-1b2 adds goals and parameters).

use goals::{GoalsError, GoalsFile, ResolvedFile, resolve};
use serde_json::{Value, json};

fn example() -> Value {
    serde_json::from_str(include_str!("data/example.goals.json")).unwrap()
}

fn default_config() -> Value {
    json!({ "window": 12, "length": 1000 })
}

fn no_game_check(_: &GoalsFile) -> Result<(), Vec<GoalsError>> {
    Ok(())
}

fn resolve_at(value: Value, rate: u32) -> Result<ResolvedFile, Vec<GoalsError>> {
    let file: GoalsFile = serde_json::from_value(value).unwrap();
    resolve(file, rate, default_config(), &no_game_check)
}

fn fields(errors: &[GoalsError]) -> Vec<String> {
    errors
        .iter()
        .map(|e| match e {
            GoalsError::Invalid { field, .. } => field.clone(),
            other => panic!("not an Invalid error: {other:?}"),
        })
        .collect()
}

#[test]
fn goals_file_parses_and_resolves() {
    let at60 = resolve_at(example(), 60).unwrap();
    assert_eq!(at60.file.config, Some(default_config()));
    assert_eq!(at60.tick_rate, 60);
    assert_eq!(at60.max_ticks, 3600);
    assert_eq!(at60.file.run.check_every, 6);
    assert_eq!(at60.metric_names, vec!["cause", "clear_time", "reach"]);
    assert_eq!(at60.profiles.len(), 2);
    assert_eq!(at60.profiles[0].name, "novice");
    assert_eq!(at60.profiles[1].name, "steady");
    assert_eq!(at60.profiles[1].reaction_ms, [180, 240]);
    assert_eq!(
        at60.profiles[1].hesitation_ms,
        goals::SkillProfile::preset("average")
            .unwrap()
            .hesitation_ms
    );
    let at50 = resolve_at(example(), 50).unwrap();
    assert_eq!(at50.max_ticks, 3000);
    // Milliseconds convert as ceil(ms * rate / 1000).
    let steady = at50.profiles[1].ticks(50);
    assert_eq!(steady.reaction, [9, 12]);
    let novice = at60.profiles[0].ticks(60);
    assert_eq!(novice.reaction, [15, 24]);

    // A file's own config is kept; the resolved file round-trips as JSON.
    let mut own = example();
    own["config"] = json!({ "window": 20, "length": 500 });
    let resolved = resolve_at(own, 60).unwrap();
    assert_eq!(
        resolved.file.config,
        Some(json!({ "window": 20, "length": 500 }))
    );
    let text = serde_json::to_string(&resolved).unwrap();
    assert_eq!(
        serde_json::from_str::<ResolvedFile>(&text).unwrap(),
        resolved
    );
}

fn refused(edit: impl Fn(&mut Value), field: &str) {
    let mut v = example();
    edit(&mut v);
    let errors = resolve_at(v, 60).expect_err(field);
    assert!(
        fields(&errors).iter().any(|f| f == field),
        "expected {field}, got {errors:?}"
    );
}

#[test]
fn goals_file_refuses_each_bad_field() {
    refused(|v| v["version"] = json!(2), "version");
    refused(|v| v["players"] = json!([]), "players");
    refused(
        |v| v["players"] = json!([{ "slot": 4, "bot": "corridor-runner" }]),
        "players[0].slot",
    );
    refused(
        |v| {
            v["players"] = json!([
                { "slot": 0, "bot": "corridor-runner" },
                { "slot": 0, "bot": "corridor-runner" }
            ])
        },
        "players[1].slot",
    );
    refused(
        |v| {
            v["players"] = json!([
                { "slot": 0, "bot": "corridor-runner" },
                { "slot": 1, "bot": "other-bot" }
            ])
        },
        "players[1].bot",
    );
    refused(
        |v| v["players"][0]["profile"] = json!("nobody"),
        "players[0].profile",
    );
    refused(
        |v| v["profiles"]["novice"] = json!("novice-2"),
        "profiles.novice",
    );
    refused(
        |v| v["profiles"]["steady"] = json!({ "reaction_ms": [100, 200] }),
        "profiles.steady",
    );
    refused(
        |v| v["profiles"]["steady"]["reaction_ms"] = json!([100, 2001]),
        "profiles.steady.reaction_ms",
    );
    refused(
        |v| v["profiles"]["steady"]["reaction_ms"] = json!([300, 200]),
        "profiles.steady.reaction_ms",
    );
    refused(
        |v| v["profiles"]["steady"]["hesitation_ms"] = json!(5001),
        "profiles.steady.hesitation_ms",
    );
    refused(
        |v| v["profiles"]["steady"]["min_hold_ms"] = json!(5001),
        "profiles.steady.min_hold_ms",
    );
    refused(
        |v| v["profiles"]["steady"]["aim_error_deg"] = json!(91),
        "profiles.steady.aim_error_deg",
    );
    refused(|v| v["run"]["max_seconds"] = json!(0), "run.max_seconds");
    refused(|v| v["run"]["max_seconds"] = json!(7201), "run.max_seconds");
    refused(|v| v["run"]["check_every"] = json!(0), "run.check_every");
    refused(
        |v| v["run"]["stops"][1] = json!({ "condition": "/x >= 1.5" }),
        "run.stops[1]",
    );
    refused(
        |v| v["run"]["stops"][1] = json!({ "condition": "x >= 1" }),
        "run.stops[1]",
    );
    refused(
        |v| v["metrics"]["more"] = json!({ "progress": "/y" }),
        "metrics",
    );
    refused(
        |v| v["metrics"]["reach"] = json!({ "final": "x" }),
        "metrics.reach",
    );
}

#[test]
fn every_problem_is_listed_with_the_games_own() {
    let mut v = example();
    v["version"] = json!(3);
    v["run"]["max_seconds"] = json!(9000);
    v["metrics"]["reach"] = json!({ "final": "x" });
    let errors = resolve_at(v, 60).unwrap_err();
    assert_eq!(
        fields(&errors),
        vec!["version", "run.max_seconds", "metrics.reach"]
    );

    let game = |file: &GoalsFile| {
        let window = file.config.as_ref().unwrap()["window"].as_i64().unwrap();
        match window < 30 {
            true => Ok(()),
            false => Err(vec![GoalsError::invalid(
                "config.window",
                "must be 1 to 29",
            )]),
        }
    };
    let mut v = example();
    v["config"] = json!({ "window": 40, "length": 1000 });
    v["version"] = json!(3);
    let file: GoalsFile = serde_json::from_value(v).unwrap();
    let errors = resolve(file, 60, default_config(), &game).unwrap_err();
    assert_eq!(fields(&errors), vec!["version", "config.window"]);
}
