//! Test 30 (shapes and maps contract, fixed rule 8 and SA-15): `clip_polyline` keeps the parts of
//! a polyline outside a convex cutter, for polylines through, along, touching and inside it, with
//! new ends rounded once by rule 1. Only the cutter's open interior removes anything.

use fixed::{Fx, Vec2Fx};
use geom::{GeomError, clip_polyline};

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn line(points: &[(i32, i32)]) -> Vec<Vec2Fx> {
    points.iter().map(|&(x, y)| p(x, y)).collect()
}

#[test]
fn clip_polyline_keeps_outside_parts() {
    let cutter = line(&[(0, 0), (10, 0), (10, 10), (0, 10)]);
    let clip = |points: &[(i32, i32)]| clip_polyline(&line(points), &cutter).unwrap();

    // Straight through: two parts, ending and starting on the cutter's sides.
    assert_eq!(
        clip(&[(-5, 5), (15, 5)]),
        [line(&[(-5, 5), (0, 5)]), line(&[(10, 5), (15, 5)])]
    );
    // Entirely inside: nothing left. Starting inside: only the way out.
    assert!(clip(&[(2, 2), (8, 8)]).is_empty());
    assert_eq!(clip(&[(5, 5), (15, 5)]), [line(&[(10, 5), (15, 5)])]);
    // Along a side, or touching a corner: the boundary removes nothing.
    assert_eq!(clip(&[(-5, 0), (15, 0)]), [line(&[(-5, 0), (15, 0)])]);
    assert_eq!(clip(&[(-5, 5), (5, -5)]), [line(&[(-5, 5), (5, -5)])]);
    // Beside the cutter: unchanged.
    assert_eq!(
        clip(&[(20, 0), (30, 5), (40, 0)]),
        [line(&[(20, 0), (30, 5), (40, 0)])]
    );

    // In and out across several segments: the inside corner (5, 2) goes.
    assert_eq!(
        clip(&[(-5, 2), (5, 2), (5, 15), (5, 20)]),
        [line(&[(-5, 2), (0, 2)]), line(&[(5, 10), (5, 15), (5, 20)])]
    );
    // In and out three times along a zigzag.
    assert_eq!(
        clip(&[(-2, 2), (12, 2), (12, 4), (-2, 4), (-2, 6), (12, 6)]),
        [
            line(&[(-2, 2), (0, 2)]),
            line(&[(10, 2), (12, 2), (12, 4), (10, 4)]),
            line(&[(0, 4), (-2, 4), (-2, 6), (0, 6)]),
            line(&[(10, 6), (12, 6)]),
        ]
    );

    // Off-grid crossings round once: y = 1 + (x + 2) / 5 crosses x = 0 at 1.4 and x = 10 at 3.4.
    assert_eq!(
        clip(&[(-2, 1), (13, 4)]),
        [line(&[(-2, 1), (0, 1)]), line(&[(10, 3), (13, 4)])]
    );
    // A closed loop around the cutter, passed with its first point repeated, is unchanged.
    let around = [(-1, -1), (11, -1), (11, 11), (-1, 11), (-1, -1)];
    assert_eq!(clip(&around), [line(&around)]);
    // A crossing that rounds onto the start drops the one-point part.
    assert_eq!(clip(&[(0, 5), (20, 5)]), [line(&[(10, 5), (20, 5)])]);

    // Refusals: one point, and a cutter that is not convex and counterclockwise.
    assert_eq!(
        clip_polyline(&line(&[(0, 0)]), &cutter),
        Err(GeomError::TooFewPoints)
    );
    let clockwise = line(&[(0, 0), (0, 10), (10, 10), (10, 0)]);
    assert_eq!(
        clip_polyline(&line(&[(-5, 5), (15, 5)]), &clockwise),
        Err(GeomError::NotConvex)
    );
}
