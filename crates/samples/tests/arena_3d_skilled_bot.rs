#![cfg(feature = "d3")]

use linterna::game::session::Session;
use linterna::goals::file::GoalsFile;
use linterna::goals::metrics::record_run;
use linterna::goals::runner;
use samples::arena_3d::{Arena3d, Arena3dPathBot, Config};
use serde_json::{Value, json};

#[test]
fn skilled_bot_completes_arena3d_objectives_on_expert_and_average() {
    let default_cfg = serde_json::to_value(Config::default()).unwrap();
    let v: Value = json!({
        "version": 1,
        "game": "arena_3d",
        "seed": 1,
        "players": [{ "slot": 0, "bot": "arena3d-pathfinder" }],
        "profiles": {
            "average": "average",
            "expert": "expert"
        },
        "run": {
            "stops": [{ "condition": "/objectives_mask == 3" }],
            "max_seconds": 10
        },
        "metrics": {
            "objectives_mask": { "final": "/objectives_mask" }
        },
        "goals": [{
            "name": "complete",
            "profile": "average",
            "metric": "objectives_mask",
            "stat": { "percentile": 50 },
            "target": { "at_least": 3 },
            "unit": "count"
        }],
        "params": [],
        "budget": { "runs_per_eval": 16, "max_runs": 100 }
    });
    let file: GoalsFile = serde_json::from_value(v).unwrap();
    let bot_runner = runner::<Arena3d, Arena3dPathBot>("arena3d-pathfinder", "arena3d pathfinder");
    let resolved = bot_runner.load(&file, &default_cfg).unwrap();

    let avg_idx = resolved
        .file
        .profiles
        .keys()
        .position(|k| k == "average")
        .unwrap() as u16;
    let exp_idx = resolved
        .file
        .profiles
        .keys()
        .position(|k| k == "expert")
        .unwrap() as u16;

    let (exp_a, exp_replay) =
        record_run::<Arena3d, Arena3dPathBot>(&resolved, &default_cfg, 0, exp_idx, 0, true)
            .unwrap();
    let (exp_b, _) =
        record_run::<Arena3d, Arena3dPathBot>(&resolved, &default_cfg, 0, exp_idx, 0, false)
            .unwrap();
    assert_eq!(exp_a.final_hash, exp_b.final_hash);
    assert_eq!(
        exp_a.metrics[0],
        Some(3),
        "expert failed to complete objectives: record = {exp_a:?}"
    );
    let mut exp_session =
        Session::<Arena3d>::from_replay(exp_replay.as_ref().unwrap(), u32::MAX).unwrap();
    for inp in &exp_replay.as_ref().unwrap().inputs {
        exp_session.step(inp);
    }
    assert_eq!(exp_session.state().remaining_objectives(), 0);

    for run in 0..4 {
        let (avg_rec, avg_replay) =
            record_run::<Arena3d, Arena3dPathBot>(&resolved, &default_cfg, 0, avg_idx, run, true)
                .unwrap();
        assert_eq!(
            avg_rec.metrics[0],
            Some(3),
            "average run {run} failed to complete objectives: record = {avg_rec:?}"
        );
        let mut avg_session =
            Session::<Arena3d>::from_replay(avg_replay.as_ref().unwrap(), u32::MAX).unwrap();
        for inp in &avg_replay.as_ref().unwrap().inputs {
            avg_session.step(inp);
        }
        assert_eq!(avg_session.state().remaining_objectives(), 0);
    }
}
