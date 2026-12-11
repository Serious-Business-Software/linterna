//! Test 27 (shapes and maps contract, fixed rule 8 and SA-12): subtracting a convex cutter from a
//! simple ring gives the rounded result rings, unrepaired, for square and concave targets and for
//! cutters through vertices, along edges, inside, around and beside the target; the area removed
//! stays within rule 8's bound of the exact intersection.

use fixed::{Fx, Vec2Fx};
use geom::{GeomError, Polygon, ring_area2, subtract_convex};

/// Raw units, so rounding shows.
fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn ring(points: &[(i32, i32)]) -> Vec<Vec2Fx> {
    points.iter().map(|&(x, y)| p(x, y)).collect()
}

fn target(points: &[(i32, i32)]) -> Polygon {
    Polygon {
        outer: ring(points),
        holes: vec![],
    }
}

fn cut(target: &Polygon, cutter: &[(i32, i32)]) -> Vec<Vec<Vec2Fx>> {
    subtract_convex(target, &ring(cutter)).unwrap()
}

#[test]
fn subtract_convex_from_a_simple_ring() {
    let square = target(&[(0, 0), (10, 0), (10, 10), (0, 10)]);
    let unchanged = vec![square.outer.clone()];

    // Beside the target, or touching an edge from outside along it: unchanged.
    assert_eq!(cut(&square, &[(20, 0), (30, 0), (30, 10)]), unchanged);
    assert_eq!(
        cut(&square, &[(10, 0), (20, 0), (20, 10), (10, 10)]),
        unchanged
    );
    // Around the target: nothing left.
    assert!(cut(&square, &[(-1, -1), (11, -1), (11, 11), (-1, 11)]).is_empty());
    // Strictly inside: the target and a clockwise hole, from the cutter's second point.
    assert_eq!(
        cut(&square, &[(2, 2), (4, 2), (4, 4), (2, 4)]),
        [
            square.outer.clone(),
            ring(&[(4, 2), (2, 2), (2, 4), (4, 4)])
        ]
    );

    // Along two edges from inside: the overlap goes with the corner.
    assert_eq!(
        cut(&square, &[(5, 0), (10, 0), (10, 5)]),
        [ring(&[(0, 0), (5, 0), (10, 5), (10, 10), (0, 10)])]
    );
    // A diamond whose inside holds the target's vertex (0, 0).
    assert_eq!(
        cut(&square, &[(-5, 0), (0, -5), (5, 0), (0, 5)]),
        [ring(&[(5, 0), (10, 0), (10, 10), (0, 10), (0, 5)])]
    );
    // An edge through the vertex (0, 0) and a cutter vertex inside the target.
    assert_eq!(
        cut(&square, &[(-5, 5), (5, -5), (5, 5)]),
        [ring(&[(5, 0), (10, 0), (10, 10), (0, 10), (0, 5), (5, 5)])]
    );
    // A cutter vertex exactly on the target's edge, touching from outside: the edge is split
    // there but nothing is removed, and the split point is dropped as collinear.
    assert_eq!(cut(&square, &[(5, 10), (8, 13), (2, 13)]), unchanged);

    // Crossings off the raw grid round once: a corner cut whose exact crossings are
    // (6 + 1/14, 0) and (9, 2 + 11/15).
    let nine = target(&[(0, 0), (9, 0), (9, 9), (0, 9)]);
    let corner = cut(&nine, &[(5, -1), (20, -1), (20, 13)]);
    assert_eq!(corner, [ring(&[(0, 0), (6, 0), (9, 3), (9, 9), (0, 9)])]);
    // Rule 8's bound: |removed - exact| <= (target points + cutter points) * perimeter raw
    // units. Twice the exact intersection area is 1681 / 210.
    let removed2 = ring_area2(&nine.outer) - ring_area2(&corner[0]);
    let bound2 = 2 * (4 + 3) * 36;
    assert!((removed2 * 210 - 1681).abs() <= bound2 * 210, "{removed2}");

    // A concave U cut across both prongs: three pieces, each counterclockwise.
    let u = target(&[
        (0, 0),
        (9, 0),
        (9, 9),
        (6, 9),
        (6, 3),
        (3, 3),
        (3, 9),
        (0, 9),
    ]);
    let pieces = cut(&u, &[(-1, 5), (10, 5), (10, 7), (-1, 7)]);
    assert_eq!(
        pieces,
        [
            ring(&[
                (0, 0),
                (9, 0),
                (9, 5),
                (6, 5),
                (6, 3),
                (3, 3),
                (3, 5),
                (0, 5)
            ]),
            ring(&[(9, 7), (9, 9), (6, 9), (6, 7)]),
            ring(&[(3, 7), (3, 9), (0, 9), (0, 7)]),
        ]
    );
    assert!(pieces.iter().all(|piece| ring_area2(piece) > 0));
    // Removed area for an axis-aligned cut is exact.
    let left: i128 = pieces.iter().map(|piece| ring_area2(piece)).sum();
    assert_eq!(ring_area2(&u.outer) - left, 2 * (2 * 3 + 2 * 3));

    // A large cut in whole units, off-grid crossings everywhere, within the bound.
    let unit = 1 << 16;
    let big = target(&[
        (0, 0),
        (40 * unit, 0),
        (40 * unit, 30 * unit),
        (0, 30 * unit),
    ]);
    let slanted = [
        (7 * unit + 3, -unit),
        (50 * unit, 11 * unit + 5),
        (13 * unit, 41 * unit),
    ];
    let pieces = cut(&big, &slanted);
    // The triangle crosses as a band: the left part and the two right-hand corners stay.
    assert_eq!(pieces.len(), 3);
    assert!(pieces.iter().all(|piece| ring_area2(piece) > 0));

    // Refusals: a clockwise or concave cutter, too few or too many points, a clockwise target.
    let small = ring(&[(1, 1), (3, 1), (3, 3)]);
    assert_eq!(
        subtract_convex(&square, &ring(&[(1, 1), (3, 3), (3, 1)])),
        Err(GeomError::NotConvex)
    );
    assert_eq!(
        subtract_convex(&square, &ring(&[(0, 0), (4, 0), (2, 1), (4, 4), (0, 4)])),
        Err(GeomError::NotConvex)
    );
    assert_eq!(
        subtract_convex(&square, &small[..2]),
        Err(GeomError::TooFewPoints)
    );
    let many: Vec<Vec2Fx> = (0..65).map(|i| p(i, i * i)).collect();
    assert_eq!(
        subtract_convex(&square, &many),
        Err(GeomError::TooManyPoints)
    );
    let clockwise = target(&[(0, 0), (0, 10), (10, 10), (10, 0)]);
    assert_eq!(
        subtract_convex(&clockwise, &small),
        Err(GeomError::NotSimple)
    );
}
