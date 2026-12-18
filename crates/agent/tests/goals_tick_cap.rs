//! Review R4f: the agent caps the ticks a `goals` command may simulate (runs times the file's tick limit), not only
//! its runs: 20,000 runs of two hours each are as far past what one command should do as 2,000,000 runs.

use agent::{AGENT_MAX_TICKS, Engine, ErrorCode, NoProgress, Registry, entry, parse_command};
use goals::conformance::{Corridor, CorridorBot};
use goals::runner;
use serde_json::{Value, json};
use std::path::PathBuf;

fn engine() -> Engine {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("agent_goals_tick_cap");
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
    Engine::with_root(
        Registry {
            entries: vec![corridor],
        },
        &root,
    )
    .unwrap()
}

fn doc(runs: u32, max_runs: Option<u64>, max_seconds: u32) -> Value {
    let mut d = json!({
        "version": 1, "game": "corridor", "seed": 9,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": max_seconds },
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

fn refused(engine: &mut Engine, action: &str, goals: Value) -> agent::AgentError {
    let command = json!({ "command": "goals", "action": action, "goals": goals });
    engine
        .execute(parse_command(&command.to_string()).unwrap(), &NoProgress)
        .unwrap_err()
}

#[test]
fn work_past_the_tick_cap_is_refused_before_it_runs() {
    assert_eq!(AGENT_MAX_TICKS, 72_000_000);
    let mut engine = engine();
    // A tune within the run cap whose budget of two-hour runs is 20,000 * 432,000 ticks.
    let e = refused(&mut engine, "tune", doc(32, Some(20_000), 7200));
    assert_eq!(e.code, ErrorCode::Limit, "{e}");
    assert!(
        e.message.contains("72000000") && e.message.contains("ticks"),
        "{e}"
    );
    // An evaluation of 1,000 runs of 7,200 seconds (432,000,000 ticks).
    let mut eval = doc(1000, None, 7200);
    eval.as_object_mut().unwrap().remove("params");
    let e = refused(&mut engine, "evaluate", eval);
    assert_eq!(e.code, ErrorCode::Limit, "{e}");
    assert!(e.message.contains("ticks"), "{e}");
}
