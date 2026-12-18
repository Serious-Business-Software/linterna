//! Review fix: a difficulty curve over progress values at the ends of `i64` is built without overflow (rule 18).

use goals::RunRecord;
use goals::curve::{Curve, MAX_POINTS};

fn record(run: u32, progress: i64) -> RunRecord {
    serde_json::from_value(serde_json::json!({
        "candidate": 0, "profile": 0, "run": run, "game_seed": 1, "bot_seeds": [2], "stopped_by": 0, "ticks": 10,
        "final_hash": "0000000000000000", "metrics": [], "positions": [], "progress": progress
    }))
    .unwrap()
}

#[test]
fn the_whole_i64_range_gives_an_even_curve_from_end_to_end() {
    let records = [record(0, i64::MIN), record(1, 0), record(2, i64::MAX)];
    let curve = Curve::build("novice", "reach", &records, 1);
    assert_eq!(curve.points.len(), MAX_POINTS);
    assert_eq!(curve.points.first(), Some(&(i64::MIN, 1000)));
    assert_eq!(curve.points.last(), Some(&(i64::MAX, 333)));
    assert!(
        curve
            .points
            .windows(2)
            .all(|w| w[0].0 < w[1].0 && w[0].1 >= w[1].1)
    );
}
