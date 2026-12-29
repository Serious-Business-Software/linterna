//! Test 29 (shapes and maps contract, fixed rule 8 and SA-14): `repair` turns rounded rings with
//! repeated, collinear, touching and crossing segments into valid canonical polygons, drops
//! slivers, assigns each hole to the smallest outer containing it, and fails with `Degenerate`
//! past 64 splits.

use fixed::{Fx, Vec2Fx};
use geom::{GeomError, Polygon, repair};

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn ring(points: &[(i32, i32)]) -> Vec<Vec2Fx> {
    points.iter().map(|&(x, y)| p(x, y)).collect()
}

fn square(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Vec2Fx> {
    ring(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

/// The same square, clockwise, starting at its smallest vertex.
fn hole(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Vec2Fx> {
    ring(&[(x0, y0), (x0, y1), (x1, y1), (x1, y0)])
}

fn solid(outer: Vec<Vec2Fx>) -> Polygon {
    Polygon {
        outer,
        holes: vec![],
    }
}

#[test]
fn repair_resolves_snapping_or_fails_cleanly() {
    // A valid ring only rotates to its canonical first vertex.
    let rotated = ring(&[(10, 10), (0, 10), (0, 0), (10, 0)]);
    assert_eq!(
        repair(vec![rotated], 0),
        Ok(vec![solid(square(0, 0, 10, 10))])
    );

    // Repeated and collinear vertices, and a spike that reverses onto itself, go.
    let messy = ring(&[
        (0, 0),
        (5, 0),
        (10, 0),
        (10, 0),
        (10, 10),
        (10, 14),
        (10, 10),
        (0, 10),
    ]);
    assert_eq!(
        repair(vec![messy], 0),
        Ok(vec![solid(square(0, 0, 10, 10))])
    );

    // A figure eight touching itself at (4, 4) splits into two squares.
    let eight = ring(&[
        (0, 0),
        (4, 0),
        (4, 4),
        (8, 4),
        (8, 8),
        (4, 8),
        (4, 4),
        (0, 4),
    ]);
    assert_eq!(
        repair(vec![eight], 0),
        Ok(vec![solid(square(0, 0, 4, 4)), solid(square(4, 4, 8, 8))])
    );

    // A bowtie crossing at (5, 5): the counterclockwise lobe is an outer; the clockwise lobe is
    // a hole that no outer strictly contains, so it is dropped.
    let bowtie = ring(&[(0, 0), (10, 10), (10, 0), (0, 10)]);
    assert_eq!(
        repair(vec![bowtie], 0),
        Ok(vec![solid(ring(&[(0, 0), (5, 5), (0, 10)]))])
    );
    // A crossing off the raw grid rounds once: segments (0, 0)-(3, 2) and (3, 0)-(0, 2) cross
    // at (1.5, 1), which rounds to (1, 1) (halves go down).
    let narrow = ring(&[(0, 0), (3, 2), (3, 0), (0, 2)]);
    assert_eq!(
        repair(vec![narrow], 0),
        Ok(vec![solid(ring(&[(0, 0), (1, 1), (0, 2)]))])
    );

    // Slivers under `min_area2` are dropped, rings at it stay.
    let thin = square(20, 0, 30, 1);
    assert_eq!(
        repair(vec![square(0, 0, 10, 10), thin.clone()], 21),
        Ok(vec![solid(square(0, 0, 10, 10))])
    );
    assert_eq!(repair(vec![thin.clone()], 20), Ok(vec![solid(thin)]));

    // Holes go to the smallest outer that strictly contains them: an island in a moat with a
    // pond, given in scrambled order, and an orphan hole outside everything.
    let rings = vec![
        hole(8, 8, 12, 12),
        square(5, 5, 15, 15),
        hole(40, 40, 42, 42),
        square(0, 0, 20, 20),
        hole(2, 2, 18, 18),
    ];
    assert_eq!(
        repair(rings, 0),
        Ok(vec![
            Polygon {
                outer: square(0, 0, 20, 20),
                holes: vec![hole(2, 2, 18, 18)],
            },
            Polygon {
                outer: square(5, 5, 15, 15),
                holes: vec![hole(8, 8, 12, 12)],
            },
        ])
    );

    // A hole touching its outer (its first vertex inside, its right side on the outer), or two
    // touching holes, cannot be made valid.
    let touching = vec![square(0, 0, 10, 10), hole(2, 2, 10, 4)];
    assert_eq!(repair(touching, 0), Err(GeomError::Degenerate));
    let twins = vec![square(0, 0, 10, 10), hole(2, 2, 4, 4), hole(4, 2, 6, 4)];
    assert_eq!(repair(twins, 0), Err(GeomError::Degenerate));

    // A zigzag crossed by its own long return segment needs far more than 64 splits.
    let mut zigzag: Vec<Vec2Fx> = (0..=160)
        .map(|k| p(2 * k, if k % 2 == 0 { 1 } else { -1 }))
        .collect();
    zigzag.extend([p(322, 0), p(-2, 0)]);
    assert_eq!(repair(vec![zigzag], 0), Err(GeomError::Degenerate));

    // Rings that clean away entirely leave nothing.
    assert_eq!(
        repair(vec![ring(&[(0, 0), (5, 0), (10, 0)])], 0),
        Ok(vec![])
    );
}

#[test]
fn split_parts_precede_pending_rings_even_when_sort_keys_tie() {
    // All three triangles start at the same vertex, so the final stable
    // sort makes the order of processing visible in the public result.
    let touching = ring(&[(0, 0), (6, 0), (6, 2), (0, 0), (2, 6), (0, 6)]);
    let later = ring(&[(0, 0), (4, 3), (3, 4)]);
    assert_eq!(
        repair(vec![touching, later.clone()], 0).unwrap(),
        vec![
            solid(ring(&[(0, 0), (6, 0), (6, 2)])),
            solid(ring(&[(0, 0), (2, 6), (0, 6)])),
            solid(later),
        ]
    );
}
