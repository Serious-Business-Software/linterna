//! DG-8b: difficulty curves (contract rule 18; test 22's curve cases).

use fixed::StateHash;
use goals::conformance::{Corridor, CorridorBot};
use goals::curve::{Curve, MAX_POINTS, csv, curves, stops_csv};
use goals::record::RunRecord;
use goals::runner::{GoalRunner, runner};
use goals::svg::line_chart;
use goals::{GoalsFile, ResolvedFile};
use serde_json::json;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn file() -> ResolvedFile {
    let goal = |p: &str| {
        json!({ "name": format!("deaths {p}"), "profile": p, "metric": "death", "stat": { "rate": "reached" },
                "target": { "at_most": 500 }, "unit": "per_mille" })
    };
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": 30, "length": 400, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "a": "novice", "b <&>": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 30 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } }, "reach": { "progress": "/x" } },
        "goals": [goal("a"), goal("b <&>")]
    }))
    .unwrap();
    RUNNER.load(&f, &json!({})).unwrap()
}

fn record(profile: u16, run: u32, progress: Option<i64>, stopped_by: u16) -> RunRecord {
    RunRecord {
        candidate: 0,
        profile,
        run,
        game_seed: 0,
        bot_seeds: vec![0],
        stopped_by,
        ticks: 1,
        final_hash: StateHash { a: 0, b: 0 },
        metrics: vec![None, progress],
        positions: vec![],
        progress,
    }
}

fn scripted() -> Vec<RunRecord> {
    vec![
        record(0, 0, Some(0), 0),
        record(0, 1, Some(1), 0),
        record(0, 2, Some(1), 1),
        record(0, 3, Some(2), 0),
        record(0, 4, Some(5), 2),
        record(0, 5, None, 0),
        record(1, 0, Some(3), 1),
        record(1, 1, Some(3), 1),
    ]
}

#[test]
fn a_curve_gives_the_share_of_runs_reaching_each_value() {
    let all = curves(&file(), &scripted());
    assert_eq!(all.len(), 2);
    let a = &all[0];
    assert_eq!(
        (a.profile.as_str(), a.metric.as_str(), a.runs),
        ("a", "reach", 6)
    );
    assert_eq!(
        a.points,
        vec![(0, 833), (1, 667), (2, 333), (3, 167), (4, 167), (5, 167)]
    );
    let label = |s: &str, n: u32| (s.to_string(), n);
    assert_eq!(
        a.stops,
        vec![
            (0, vec![label("stops[0]", 1)]),
            (1, vec![label("stops[0]", 1), label("stops[1]", 1)]),
            (2, vec![label("stops[0]", 1)]),
            (5, vec![label("tick limit", 1)]),
        ]
    );
    let b = &all[1];
    assert_eq!(
        (b.profile.as_str(), b.points.clone(), b.stops.clone()),
        (
            "b <&>",
            vec![(3, 1000)],
            vec![(3, vec![label("stops[1]", 2)])]
        )
    );
    // Without a progress metric there are no curves.
    let mut plain = file();
    plain.file.metrics.remove("reach");
    assert!(curves(&plain, &scripted()).is_empty());
}

#[test]
fn long_curves_are_sampled_with_their_ends() {
    let records: Vec<RunRecord> = (0..=1000)
        .map(|i| record(0, i as u32, Some(i * 3 - 7), 0))
        .collect();
    let c = Curve::build("a", "reach", &records, 1);
    assert_eq!(c.points.len(), MAX_POINTS);
    assert_eq!(c.points[0], (-7, 1000));
    assert_eq!(c.points[MAX_POINTS - 1], (2993, 1));
    assert_eq!(c.points[1].0, -7 + 3000 / 255);
    assert!(
        c.points
            .windows(2)
            .all(|w| w[0].0 < w[1].0 && w[0].1 >= w[1].1)
    );
    // Exactly 256 values are all kept.
    let records: Vec<RunRecord> = (0..256).map(|i| record(0, i as u32, Some(i), 0)).collect();
    let c = Curve::build("a", "reach", &records, 1);
    assert_eq!(
        c.points.iter().map(|p| p.0).collect::<Vec<_>>(),
        (0..256).collect::<Vec<_>>()
    );
    // A profile with no progress values has an empty curve.
    let c = Curve::build("a", "reach", &[record(0, 0, None, 0)], 1);
    assert!(c.points.is_empty() && c.stops.is_empty());
}

#[test]
fn curves_are_written_as_csv_and_svg() {
    let all = curves(&file(), &scripted());
    assert_eq!(
        csv(&all),
        "profile,progress,per_mille\na,0,833\na,1,667\na,2,333\na,3,167\na,4,167\na,5,167\nb <&>,3,1000\n"
    );
    assert_eq!(
        stops_csv(&all),
        "profile,progress,stop,runs\na,0,stops[0],1\na,1,stops[0],1\na,1,stops[1],1\na,2,stops[0],1\na,5,tick limit,1\nb <&>,3,stops[1],2\n"
    );
    let series: Vec<(String, Vec<(i64, u32)>)> = all
        .iter()
        .map(|c| (c.profile.clone(), c.points.clone()))
        .collect();
    let svg = line_chart("Reach", "reach", "runs reaching it, per mille", &series);
    assert!(
        svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"640\" height=\"400\""),
        "{svg}"
    );
    assert!(svg.trim_end().ends_with("</svg>"));
    assert_eq!(svg.matches("<polyline").count(), 2);
    assert!(
        svg.contains("points=\"56,85 169,138 283,245 396,298 510,298 624,298\""),
        "{svg}"
    );
    assert!(
        svg.contains("points=\"396,32\""),
        "a one-point series: {svg}"
    );
    assert!(
        svg.contains("b &lt;&amp;&gt;") && !svg.contains("b <&>"),
        "text is escaped"
    );
    assert!(
        svg.contains(">1000<") && svg.contains(">0<") && svg.contains(">5<"),
        "the axes are labelled"
    );
    assert_eq!(
        line_chart("Reach", "reach", "runs reaching it, per mille", &series),
        svg
    );
    // A quote or comma in a profile name is quoted in the CSV.
    let odd = vec![Curve {
        profile: "x,\"y\"".into(),
        metric: "reach".into(),
        runs: 1,
        points: vec![(1, 1000)],
        stops: vec![],
    }];
    assert_eq!(
        csv(&odd),
        "profile,progress,per_mille\n\"x,\"\"y\"\"\",1,1000\n"
    );
}
