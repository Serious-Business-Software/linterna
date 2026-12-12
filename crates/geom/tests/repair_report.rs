//! `repair_with_report` (shapes and maps contract, rule 8, added in SA-15 for SB-14's import
//! report): the polygons match `repair`, and every dropped ring is counted with its doubled area.

use fixed::{Fx, Vec2Fx};
use geom::{RepairReport, repair, repair_with_report};

fn ring(points: &[(i32, i32)]) -> Vec<Vec2Fx> {
    points
        .iter()
        .map(|&(x, y)| Vec2Fx::new(Fx(x), Fx(y)))
        .collect()
}

#[test]
fn repair_reports_what_it_drops() {
    // A bowtie's clockwise lobe (doubled area 50), a sliver (doubled area 20) and a ring that
    // cleans away to a line (no area) are each dropped and counted.
    let rings = vec![
        ring(&[(0, 0), (10, 10), (10, 0), (0, 10)]),
        ring(&[(20, 0), (30, 0), (30, 1), (20, 1)]),
        ring(&[(40, 0), (45, 0), (50, 0)]),
    ];
    let (polygons, report) = repair_with_report(rings.clone(), 21).unwrap();
    assert_eq!(polygons, repair(rings, 21).unwrap());
    assert_eq!(polygons.len(), 1);
    assert_eq!(
        report,
        RepairReport {
            dropped_rings: 3,
            dropped_area2: 50 + 20,
        }
    );

    // Nothing dropped from a clean square.
    let square = vec![ring(&[(0, 0), (4, 0), (4, 4), (0, 4)])];
    assert_eq!(
        repair_with_report(square, 0).unwrap().1,
        RepairReport::default()
    );
}
