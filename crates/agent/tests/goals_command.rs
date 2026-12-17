//! DG-11b: the agent's `goals` command (contract rule 27; test 25).

use agent::{Engine, ErrorCode, NoProgress, Registry, Response, entry, parse_command};
use goals::conformance::{Corridor, CorridorBot};
use goals::runner;
use serde_json::{Value, json};
use std::path::PathBuf;

fn engine(name: &str) -> (Engine, PathBuf) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut corridor = entry::<Corridor>(
        r#"{ "window": 26, "length": 200, "panic_seeds": [] }"#,
        "a corridor",
    );
    corridor.bots.push(runner::<Corridor, CorridorBot>(
        "corridor-runner",
        "runs right",
    ));
    let registry = Registry {
        entries: vec![corridor],
    };
    (Engine::with_root(registry, &root).unwrap(), root)
}

fn doc(runs: u32, max_runs: Option<u64>) -> Value {
    let mut d = json!({
        "version": 1, "game": "corridor", "seed": 9,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 30 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "deaths", "profile": "novice", "metric": "death", "stat": { "rate": "reached" },
                    "target": { "between": [100, 200] }, "unit": "per_mille" }],
        "params": [{ "pointer": "/window", "kind": "int", "min": "20", "max": "52", "step": "4" }],
        "budget": { "runs_per_eval": runs }
    });
    if let Some(m) = max_runs {
        d["budget"]["max_runs"] = json!(m);
    }
    d
}

fn run(engine: &mut Engine, command: Value) -> Result<Response, agent::AgentError> {
    let command = parse_command(&command.to_string())?;
    engine.execute(command, &NoProgress)
}

#[test]
fn evaluate_by_path_and_inline_answers_the_same_and_its_replays_load() {
    let (mut engine, root) = engine("agent_goals_evaluate");
    std::fs::write(
        root.join("corridor.goals.json"),
        doc(32, Some(2000)).to_string(),
    )
    .unwrap();
    let by_path =
        json!({ "command": "goals", "action": "evaluate", "path": "corridor.goals.json" });
    let first = run(&mut engine, by_path.clone()).unwrap();
    let again = run(&mut engine, by_path).unwrap();
    assert_eq!(
        serde_json::to_value(&first).unwrap(),
        serde_json::to_value(&again).unwrap(),
        "the same call answers the same"
    );
    let inline = json!({ "command": "goals", "action": "evaluate", "goals": doc(32, Some(2000)) });
    let inline = run(&mut engine, inline).unwrap();
    // The same answer, in its own folder (rule 26's `inline-<game>` stem rather than the file's).
    let inline = serde_json::to_string(&inline).unwrap();
    assert!(inline.contains("/inline-corridor-"), "{inline}");
    assert_eq!(
        serde_json::to_value(&first).unwrap(),
        serde_json::from_str::<serde_json::Value>(
            &inline.replace("/inline-corridor-", "/corridor-")
        )
        .unwrap()
    );
    let Response::Goals {
        report,
        goals,
        kept,
        stop,
        ..
    } = first
    else {
        panic!("{first:?}")
    };
    assert!(
        report.starts_with(root.canonicalize().unwrap().join(".linterna/goals")),
        "{}",
        report.display()
    );
    assert!(report.ends_with("report.json") && report.exists());
    assert_eq!(goals.as_array().unwrap().len(), 1);
    assert_eq!(goals[0]["name"], "deaths");
    assert!(stop.is_none());
    let text = serde_json::to_string(&Response::Goals {
        report: report.clone(),
        goals,
        kept: kept.clone(),
        stop,
        warnings: vec![],
    })
    .unwrap();
    assert!(
        !text.contains("timing") && !text.contains("runs_per_second"),
        "no timing in the response"
    );
    // `load` opens a kept replay at its moment.
    let k = kept.first().expect("kept replays");
    let Response::Opened { tick, .. } = run(
        &mut engine,
        json!({ "command": "load", "path": k.path, "tick": k.tick }),
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(tick, k.tick);
}

#[test]
fn budgets_past_the_agent_cap_are_refused() {
    let (mut engine, _root) = engine("agent_goals_cap");
    // `max_runs` above 20,000.
    let e = run(
        &mut engine,
        json!({ "command": "goals", "action": "tune", "goals": doc(32, Some(20_001)) }),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Limit, "{e}");
    assert!(e.message.contains("20000"), "{e}");
    // A tune whose base and held-out reserve alone pass 20,000 (5 * 4096 runs).
    let e = run(
        &mut engine,
        json!({ "command": "goals", "action": "tune", "goals": doc(4096, Some(20_000)) }),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Limit, "{e}");
    // An evaluation of more than 20,000 runs.
    let mut big = doc(4096, None);
    big.as_object_mut().unwrap().remove("params");
    big["profiles"] =
        json!({ "a": "novice", "b": "expert", "c": "average", "d": "slow", "e": "perfect" });
    big["goals"] = json!(
        ["a", "b", "c", "d", "e"].map(|p| json!({ "name": p, "profile": p, "metric": "death",
        "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }))
    );
    let e = run(
        &mut engine,
        json!({ "command": "goals", "action": "evaluate", "goals": big }),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Limit, "{e}");
    // Neither or both of `path` and `goals`, and an unknown bot.
    assert_eq!(
        run(
            &mut engine,
            json!({ "command": "goals", "action": "evaluate" })
        )
        .unwrap_err()
        .code,
        ErrorCode::BadInputs
    );
    let mut nobody = doc(32, Some(2000));
    nobody["players"][0]["bot"] = json!("nobody");
    let e = run(
        &mut engine,
        json!({ "command": "goals", "action": "evaluate", "goals": nobody }),
    )
    .unwrap_err();
    assert!(e.valid.contains(&"corridor-runner".to_string()), "{e}");
}

#[test]
fn a_tune_answers_with_its_stop_reason() {
    let (mut engine, _root) = engine("agent_goals_tune");
    let r = run(
        &mut engine,
        json!({ "command": "goals", "action": "tune", "goals": doc(32, Some(2000)) }),
    )
    .unwrap();
    let Response::Goals { stop, goals, .. } = r else {
        panic!("{r:?}")
    };
    assert!(stop.is_some());
    assert!(
        goals[0].get("before").is_some(),
        "a tune's table has the base's results"
    );
}
