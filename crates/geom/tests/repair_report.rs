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

#[test]
fn indexed_holes_keep_smallest_owner_input_ties_and_dropped_area() {
    for swap in [false, true] {
        let square = |x: i32, y: i32, n: i32| {
            let (x, y) = if swap { (y, x) } else { (x, y) };
            ring(&[(x, y), (x + n, y), (x + n, y + n), (x, y + n)])
        };
        let hole = |x, y| {
            let mut h = square(x, y, 2);
            h[1..].reverse();
            h
        };
        let mut rings = vec![
            square(2, 2, 20),
            square(0, 0, 20),
            square(-1, -1, 30),
            hole(6, 6),
            hole(1, 1),
            hole(-50, -50),
        ];
        for i in 1..20 {
            rings.push(square(i * 40, 0, 10));
            rings.push(hole(i * 40 + 2, 2));
        }
        let (out, report) = repair_with_report(rings, 0).unwrap();
        assert_eq!(
            report,
            RepairReport {
                dropped_rings: 1,
                dropped_area2: 8
            }
        );
        let owner = |outer| &out.iter().find(|p| p.outer == outer).unwrap().holes;
        assert_eq!(owner(square(2, 2, 20)), &[hole(6, 6)]);
        assert_eq!(owner(square(0, 0, 20)), &[hole(1, 1)]);
        assert!(owner(square(-1, -1, 30)).is_empty());
        assert_eq!(out.iter().map(|p| p.holes.len()).sum::<usize>(), 21);
    }
}
