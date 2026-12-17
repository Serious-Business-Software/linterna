//! DG-1a3: parameter grids enumerate exactly in scaled-decimal integers, and candidates write their values
//! (contract rules 2 and 3).

use goals::{Candidate, GoalsFile};
use serde_json::json;

fn example() -> GoalsFile {
    serde_json::from_str(include_str!("data/corridor.goals.json")).unwrap()
}

#[test]
fn grids_enumerate_exactly() {
    let file = example();
    let window = file.params[0].grid().unwrap();
    assert_eq!(window.len(), 33);
    assert_eq!(window.value(0), json!(4));
    assert_eq!(window.value(32), json!(36));

    let speed = file.params[1].grid().unwrap();
    assert_eq!(speed.len(), 7);
    let values: Vec<_> = (0..7).map(|i| speed.value(i)).collect();
    assert_eq!(
        values,
        vec![
            json!("0.50"),
            json!("0.75"),
            json!("1.00"),
            json!("1.25"),
            json!("1.50"),
            json!("1.75"),
            json!("2.00")
        ]
    );

    let mut raw = file.params[1].clone();
    raw.encoding = Some(goals::Encoding::Raw);
    raw.min = "-0.1".into();
    raw.max = "0.1".into();
    raw.step = "0.05".into();
    let grid = raw.grid().unwrap();
    // 0.05 * 65536 = 3276.8 -> 3277; 0.1 * 65536 = 6553.6 -> 6554 (nearest raw value).
    let values: Vec<_> = (0..grid.len()).map(|i| grid.value(i)).collect();
    assert_eq!(
        values,
        vec![
            json!(-6554),
            json!(-3277),
            json!(0),
            json!(3277),
            json!(6554)
        ]
    );
    let mut tie = raw.clone();
    tie.min = "0.0000152587890625".into(); // more than 9 decimal places is refused
    assert!(tie.grid().is_err());
    tie.min = "0.5".into();
    tie.max = "0.5".into();
    assert_eq!(tie.grid().unwrap().value(0), json!(32768));

    let mut bad = file.params[0].clone();
    bad.max = "37".into();
    bad.step = "2".into();
    assert!(bad.grid().unwrap_err().contains("whole number of steps"));
    bad.step = "0".into();
    assert!(bad.grid().is_err());
    bad.min = "40".into();
    bad.step = "1".into();
    assert!(bad.grid().is_err());
    bad.min = "4.5".into();
    assert!(bad.grid().unwrap_err().contains("integer"));
    let mut huge = file.params[1].clone();
    huge.max = "32768".into();
    assert!(huge.grid().unwrap_err().contains("32767"));
    let mut wide = file.params[0].clone();
    wide.max = "5000".into();
    assert!(wide.grid().unwrap_err().contains("4096"));

    let candidate = Candidate {
        positions: vec![Some(2), None],
    };
    assert_eq!(
        candidate.overrides(&file.params).unwrap(),
        vec![("/window".to_string(), json!(6))]
    );
}
