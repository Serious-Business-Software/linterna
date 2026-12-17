//! DG-1b2: goals resolve to internal units, and validation names every bad goal, parameter, budget and heat-map
//! field (contract rules 1, 2 and 22a; tests 1 and 2).

use goals::{GoalsError, GoalsFile, Predicate, ResolvedFile, Stat, Target, resolve};
use serde_json::{Value, json};

fn example() -> Value {
    serde_json::from_str(include_str!("data/example.goals.json")).unwrap()
}

fn resolve_at(value: Value, rate: u32) -> Result<ResolvedFile, Vec<GoalsError>> {
    let file: GoalsFile = serde_json::from_value(value).unwrap();
    resolve(file, rate, json!({ "window": 12, "length": 1000 }), &|_| {
        Ok(())
    })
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
fn goals_resolve_to_internal_units() {
    let at60 = resolve_at(example(), 60).unwrap();
    assert_eq!(at60.run_profiles, vec![0, 1]);
    let g = &at60.goals;
    assert_eq!((g[0].profile, g[0].metric), (0, 1));
    assert_eq!(g[0].target, Target::Between(1200, 2400));
    assert_eq!(g[1].target, Target::AtMost(50));
    assert_eq!(g[1].stat, Stat::Rate(Predicate::Is("spike".into())));
    assert_eq!(g[2].stat, Stat::Rate(Predicate::AtMost(1800)));
    assert_eq!(g[2].target, Target::AtLeast(800));
    assert_eq!(g[2].weight, 1);
    let at50 = resolve_at(example(), 50).unwrap();
    assert_eq!(at50.goals[0].target, Target::Between(1000, 2000));
    assert_eq!(at50.goals[2].stat, Stat::Rate(Predicate::AtMost(1500)));

    // Only profiles a goal names are run.
    let mut one = example();
    one["goals"] = json!([one["goals"][2]]);
    assert_eq!(resolve_at(one, 60).unwrap().run_profiles, vec![1]);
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
fn goals_file_refuses_each_bad_goal() {
    refused(|v| v["goals"] = json!([]), "goals");
    refused(
        |v| v["goals"][0]["profile"] = json!("expert"),
        "goals[0].profile",
    );
    refused(
        |v| v["goals"][0]["metric"] = json!("speed"),
        "goals[0].metric",
    );
    refused(
        |v| v["goals"][0]["stat"] = json!({ "percentile": 100 }),
        "goals[0].stat",
    );
    refused(
        |v| v["goals"][0]["stat"] = json!({ "percentile": 0 }),
        "goals[0].stat",
    );
    refused(|v| v["goals"][0]["stat"] = json!("mean"), "goals[0].stat");
    refused(|v| v["goals"][1]["stat"] = json!("mean"), "goals[1].stat");
    refused(
        |v| v["goals"][1]["stat"] = json!({ "rate": "reached" }),
        "goals[1].stat",
    );
    refused(
        |v| v["goals"][1]["stat"] = json!({ "rate": { "is": "lava" } }),
        "goals[1].stat",
    );
    refused(
        |v| v["goals"][1]["stat"] = json!({ "rate": { "at_least": 1 } }),
        "goals[1].stat",
    );
    refused(
        |v| v["goals"][2]["stat"] = json!({ "rate": { "is": "pit" } }),
        "goals[2].stat",
    );
    refused(
        |v| v["goals"][0]["target"] = json!({ "between": [40, 20] }),
        "goals[0].target",
    );
    refused(|v| v["goals"][0]["unit"] = json!("count"), "goals[0].unit");
    refused(
        |v| v["goals"][1]["unit"] = json!("seconds"),
        "goals[1].unit",
    );
    refused(|v| v["goals"][2]["unit"] = json!("ticks"), "goals[2].unit");
    refused(
        |v| v["players"][0]["profile"] = json!("novice"),
        "goals[2].profile",
    );
}

#[test]
fn goals_file_refuses_each_bad_parameter_and_budget() {
    let param = |p: Value| move |v: &mut Value| v["params"] = json!([p.clone()]);
    refused(
        param(json!({ "pointer": "/speed", "kind": "int", "min": "1", "max": "2", "step": "1" })),
        "params[0].pointer",
    );
    refused(
        |v| {
            let p = v["params"][0].clone();
            v["params"] = json!([p.clone(), p]);
        },
        "params[1].pointer",
    );
    refused(
        param(json!({ "pointer": "/window", "kind": "int", "min": "9", "max": "4", "step": "1" })),
        "params[0].grid",
    );
    refused(
        param(json!({ "pointer": "/window", "kind": "int", "min": "4", "max": "9", "step": "2" })),
        "params[0].grid",
    );
    refused(
        param(
            json!({ "pointer": "/window", "kind": "int", "min": "0", "max": "4096", "step": "1" }),
        ),
        "params[0].grid",
    );
    refused(
        param(json!({ "pointer": "/window", "kind": "fx", "min": "1", "max": "2", "step": "1" })),
        "params[0].encoding",
    );
    refused(
        param(
            json!({ "pointer": "/window", "kind": "int", "encoding": "raw", "min": "1", "max": "2", "step": "1" }),
        ),
        "params[0].encoding",
    );
    refused(
        |v| {
            let p = v["params"][0].clone();
            v["params"] = json!(vec![p; 17]);
        },
        "params",
    );
    refused(
        |v| v["budget"]["runs_per_eval"] = json!(15),
        "budget.runs_per_eval",
    );
    refused(
        |v| v["budget"]["runs_per_eval"] = json!(1_000_001),
        "budget.runs_per_eval",
    );
    refused(|v| v["budget"]["jobs"] = json!(0), "budget.jobs");
    refused(
        |v| {
            v["budget"] = json!({ "runs_per_eval": 64 });
        },
        "budget.max_runs",
    );
    // Base plus the held-out reserve: 64 * 2 profiles + 4 * 64 * 2 = 640.
    refused(|v| v["budget"]["max_runs"] = json!(639), "budget.max_runs");
    let mut ok = example();
    ok["budget"]["max_runs"] = json!(640);
    assert!(resolve_at(ok, 60).is_ok());
    // An evaluate-only file needs no run budget.
    let mut evaluate = example();
    evaluate["params"] = json!([]);
    evaluate["budget"] = json!({ "runs_per_eval": 16 });
    assert!(resolve_at(evaluate, 60).is_ok());

    refused(
        |v| v["report"]["heat_maps"][0]["cell"] = json!("0"),
        "report.heat_maps[0]",
    );
    refused(
        |v| v["report"]["heat_maps"][0]["cell"] = json!("ten"),
        "report.heat_maps[0]",
    );
    refused(
        |v| v["report"]["heat_maps"][0]["bounds"] = json!([["5", "0"], ["1", "10"]]),
        "report.heat_maps[0]",
    );
    refused(
        |v| v["report"]["heat_maps"][0]["pointer"] = json!("pos"),
        "report.heat_maps[0]",
    );
}

#[test]
fn three_problems_are_all_listed() {
    let mut v = example();
    v["run"]["max_seconds"] = json!(0);
    v["goals"][0]["metric"] = json!("speed");
    v["budget"]["runs_per_eval"] = json!(3);
    let errors = resolve_at(v, 60).unwrap_err();
    assert_eq!(
        fields(&errors),
        vec!["run.max_seconds", "goals[0].metric", "budget.runs_per_eval"]
    );
}
