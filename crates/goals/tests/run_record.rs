//! DG-1a1: run records round-trip exactly and profiles read as a preset name or fields (contract rules 6, 7, 11).

use fixed::StateHash;
use goals::{Hands, ProfileRef, ProfileSpec, RunRecord};
use serde_json::json;

#[test]
fn run_records_round_trip() {
    let record = RunRecord {
        candidate: 3,
        profile: 1,
        run: 1_000_002,
        game_seed: 99,
        bot_seeds: vec![1, 2],
        stopped_by: 0,
        ticks: 600,
        final_hash: StateHash { a: 5, b: 6 },
        metrics: vec![Some(-4), None],
        positions: vec![(0, [65536, -131072])],
        progress: Some(12),
    };
    let text = serde_json::to_value(&record).unwrap();
    assert_eq!(text["final_hash"], json!("0000000500000006"));
    assert_eq!(
        serde_json::from_value::<RunRecord>(text.clone()).unwrap(),
        record
    );
    let mut extra = text;
    extra["note"] = json!(1);
    assert!(serde_json::from_value::<RunRecord>(extra).is_err());
}

#[test]
fn profiles_read_as_a_name_or_fields() {
    assert_eq!(
        serde_json::from_value::<ProfileRef>(json!("novice")).unwrap(),
        ProfileRef::Preset("novice".into())
    );
    let spec = serde_json::from_value::<ProfileRef>(json!({
        "preset": "average",
        "reaction_ms": [180, 240],
        "hands": { "one": { "buttons": 1, "axis": true, "one_at_a_time": true } }
    }))
    .unwrap();
    assert_eq!(
        spec,
        ProfileRef::Custom(ProfileSpec {
            preset: Some("average".into()),
            reaction_ms: Some([180, 240]),
            hands: Some(Hands::One {
                buttons: 1,
                axis: true,
                one_at_a_time: true
            }),
            ..ProfileSpec::default()
        })
    );
    assert_eq!(
        serde_json::from_value::<Hands>(json!("both")).unwrap(),
        Hands::Both
    );
    let err = serde_json::from_value::<ProfileRef>(json!({ "reaction": [1, 2] })).unwrap_err();
    assert!(err.to_string().contains("reaction"), "{err}");
    assert!(serde_json::from_value::<ProfileRef>(json!(3)).is_err());
}
