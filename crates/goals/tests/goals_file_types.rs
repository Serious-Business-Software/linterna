//! DG-1a2: the goals file's types parse the format example and refuse unknown fields (contract rule 1).

use goals::{
    EventMatch, GoalsFile, Hands, MetricSpec, ParamKind, Predicate, ProfileRef, Stat, StopSpec,
    Target, Unit,
};
use serde_json::json;

fn example() -> GoalsFile {
    serde_json::from_str(include_str!("data/corridor.goals.json")).unwrap()
}

#[test]
fn the_format_example_parses() {
    let file = example();
    assert_eq!(file.version, 1);
    assert_eq!(file.game, "corridor");
    assert_eq!(file.seed, 7);
    assert_eq!(file.players[0].bot, "corridor-runner");
    assert_eq!(file.players[0].profile.as_deref(), Some("novice"));
    assert_eq!(file.profiles["novice"], ProfileRef::Preset("novice".into()));
    match &file.profiles["steady"] {
        ProfileRef::Custom(spec) => {
            assert_eq!(spec.preset.as_deref(), Some("average"));
            assert_eq!(spec.reaction_ms, Some([180, 240]));
            assert_eq!(spec.hesitation_ms, None);
        }
        other => panic!("{other:?}"),
    }
    match &file.profiles["custom"] {
        ProfileRef::Custom(spec) => assert_eq!(
            spec.hands,
            Some(Hands::One {
                buttons: 1,
                axis: true,
                one_at_a_time: true
            })
        ),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        file.run.stops,
        vec![
            StopSpec::Event(EventMatch {
                kind: "died".into(),
                id: None,
                value: None
            }),
            StopSpec::Event(EventMatch {
                kind: "cleared".into(),
                id: None,
                value: None
            }),
            StopSpec::RunEnd,
        ]
    );
    assert_eq!(file.run.max_seconds, 120);
    assert_eq!(file.run.check_every, 6);
    assert_eq!(file.metrics["ended_by"], MetricSpec::StoppedBy);
    assert_eq!(file.metrics["distance"], MetricSpec::Final("/x".into()));
    assert!(matches!(file.metrics["cause"], MetricSpec::Category { .. }));
    assert_eq!(file.goals[0].stat, Stat::Percentile(50));
    assert_eq!(file.goals[0].target, Target::Between(20, 40));
    assert_eq!(file.goals[0].unit, Unit::Seconds);
    assert_eq!(file.goals[0].weight, 1);
    assert_eq!(file.goals[1].weight, 2);
    assert_eq!(
        file.goals[1].stat,
        Stat::Rate(Predicate::Is("spike".into()))
    );
    assert_eq!(file.goals[2].stat, Stat::Rate(Predicate::Reached));
    assert_eq!(file.params[1].kind, ParamKind::Fx);
    assert_eq!(file.budget.runs_per_eval, 64);
    assert_eq!(file.budget.max_runs, Some(20000));
    assert_eq!(file.budget.jobs, None);
    assert_eq!(file.report.heat_maps[0].cell, "25");
    assert!(!file.report.heat_maps[0].over_capture);
}

#[test]
fn unknown_fields_are_refused() {
    let mut text: serde_json::Value =
        serde_json::from_str(include_str!("data/corridor.goals.json")).unwrap();
    text["colour"] = json!("blue");
    let err = serde_json::from_value::<GoalsFile>(text).unwrap_err();
    assert!(err.to_string().contains("colour"), "{err}");

    let mut text: serde_json::Value =
        serde_json::from_str(include_str!("data/corridor.goals.json")).unwrap();
    text["run"]["stops"][0]["event"]["kinds"] = json!("x");
    assert!(serde_json::from_value::<GoalsFile>(text).is_err());

    let mut text: serde_json::Value =
        serde_json::from_str(include_str!("data/corridor.goals.json")).unwrap();
    text["profiles"]["steady"]["reaction"] = json!([1, 2]);
    let err = serde_json::from_value::<GoalsFile>(text).unwrap_err();
    assert!(err.to_string().contains("reaction"), "{err}");

    let mut text: serde_json::Value =
        serde_json::from_str(include_str!("data/corridor.goals.json")).unwrap();
    text["params"][0]["min"] = json!(4);
    assert!(serde_json::from_value::<GoalsFile>(text).is_err());
}
