//! DG-12: heat maps drawn over a capture of the base config (contract rule 18's `over_capture`).

use app::cli::EvaluateArgs;
use app::goals_cmd::evaluate;
use app::goals_overlay::overlay;
use app::registry::Catalog;
use goals::conformance::{Corridor, CorridorBot};
use goals::heat::{HeatMap, ramp};
use goals::{GoalsFile, runner};
use serde_json::json;
use std::path::PathBuf;

fn catalog() -> Catalog {
    Catalog::new()
        .game::<Corridor>(
            r#"{ "window": 4, "length": 140, "panic_seeds": [] }"#,
            "a corridor",
        )
        .bot(runner::<Corridor, CorridorBot>(
            "corridor-runner",
            "runs right",
        ))
        .unwrap()
}

#[test]
fn the_hottest_cell_shows_the_ramps_top_over_the_capture() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("goals_overlay");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let doc = json!({
        "version": 1, "game": "corridor", "seed": 4,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 10 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "novices die", "profile": "novice", "metric": "death", "stat": { "rate": "reached" },
                    "target": { "at_least": 1 }, "unit": "per_mille" }],
        "report": { "heat_maps": [{ "name": "deaths", "event": { "kind": "died" }, "cell": "8", "over_capture": true }] },
        "budget": { "runs_per_eval": 32 }
    });
    let file = root.join("corridor.goals.json");
    std::fs::write(&file, doc.to_string()).unwrap();
    let out = root.join("out");
    let args = EvaluateArgs {
        file,
        out: Some(out.clone()),
        jobs: Some(2),
        runs: None,
        set: vec![],
    };
    let (mut stdout, mut err) = (Vec::new(), Vec::new());
    evaluate(&catalog(), &args, &root, &mut stdout, &mut err).unwrap();
    assert!(
        out.join("heat-deaths.png").exists(),
        "the plain map is still written"
    );
    assert!(
        out.join("heat-deaths-capture.png").exists(),
        "{}",
        String::from_utf8_lossy(&err)
    );

    // Composite in memory and look at the hottest cell's centre. Corridor's view at tick 0 centres on (0, 0) with a
    // half height of 100 units; at 640 by 360 (16:9) a unit is 1.8 pixels and y grows up.
    let heat: HeatMap =
        serde_json::from_str(&std::fs::read_to_string(out.join("heat-deaths.json")).unwrap())
            .unwrap();
    assert!(heat.max > 0);
    let hottest = heat.counts.iter().position(|&c| c == heat.max).unwrap() as u32;
    let (column, row) = (hottest % heat.columns, hottest / heat.columns);
    let cell: i64 = heat.cell.parse().unwrap();
    let origin: Vec<i64> = heat.origin.iter().map(|o| o.parse().unwrap()).collect();
    let world_x = origin[0] * 10 + (i64::from(column) * cell) * 10 + cell * 5; // tenths of a unit
    let world_y = origin[1] * 10 + i64::from(heat.rows - 1 - row) * cell * 10 + cell * 5;
    let (px, py) = ((32_000 + world_x * 18) / 100, (18_000 - world_y * 18) / 100);
    let parsed: GoalsFile = serde_json::from_value(doc).unwrap();
    let catalog = catalog();
    let runner = catalog.goal_runner("corridor", "corridor-runner").unwrap();
    let resolved = runner
        .load(
            &parsed,
            &json!({ "window": 4, "length": 140, "panic_seeds": [] }),
        )
        .unwrap();
    let image = overlay(&catalog, &resolved, &heat, [640, 360]).unwrap();
    assert_eq!((image.width, image.height), (640, 360));
    let at = ((py as u32 * image.width + px as u32) * 4) as usize;
    assert_eq!(
        image.pixels[at..at + 4],
        ramp(heat.max, heat.max),
        "pixel ({px}, {py})"
    );
    // A pixel far from any death shows the capture, not the ramp.
    let corner = ((10 * image.width + 10) * 4) as usize;
    assert_ne!(image.pixels[corner..corner + 4], ramp(heat.max, heat.max));
}
