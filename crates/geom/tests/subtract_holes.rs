//! Test 28 (shapes and maps contract, fixed rule 8 and SA-13): subtracting a convex cutter from a
//! target with holes gives every piece as a ring with its orientation (outer pieces
//! counterclockwise, holes clockwise), for cutters beside, through, across and inside a hole and
//! along its sides. Assigning holes to outers belongs to `repair` (test 29).

use fixed::{Fx, Vec2Fx};
use geom::{GeomError, Polygon, ring_area2, subtract_convex};

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn ring(points: &[(i32, i32)]) -> Vec<Vec2Fx> {
    points.iter().map(|&(x, y)| p(x, y)).collect()
}

fn cut(target: &Polygon, cutter: &[(i32, i32)]) -> Vec<Vec<Vec2Fx>> {
    subtract_convex(target, &ring(cutter)).unwrap()
}

#[test]
fn subtract_convex_with_holes_and_pieces() {
    // A 10 by 10 square with a clockwise 2 by 2 hole in the middle.
    let outer = ring(&[(0, 0), (10, 0), (10, 10), (0, 10)]);
    let hole = ring(&[(4, 4), (4, 6), (6, 6), (6, 4)]);
    let holed = Polygon {
        outer: outer.clone(),
        holes: vec![hole.clone()],
    };

    // Inside the hole: unchanged.
    assert_eq!(
        cut(&holed, &[(4, 4), (6, 4), (5, 6)]),
        [outer.clone(), hole.clone()]
    );

    // Beside the hole: a notched outer and the hole, each with its orientation.
    let notched = cut(&holed, &[(-1, -1), (2, -1), (2, 2), (-1, 2)]);
    assert_eq!(
        notched,
        [
            ring(&[(2, 0), (10, 0), (10, 10), (0, 10), (0, 2), (2, 2)]),
            hole.clone()
        ]
    );
    assert!(ring_area2(&notched[0]) > 0 && ring_area2(&notched[1]) < 0);

    // A band through the whole hole: two pieces, the hole gone.
    assert_eq!(
        cut(&holed, &[(-1, 3), (11, 3), (11, 7), (-1, 7)]),
        [
            ring(&[(0, 0), (10, 0), (10, 3), (0, 3)]),
            ring(&[(10, 7), (10, 10), (0, 10), (0, 7)]),
        ]
    );

    // Across a corner of the hole: the hole grows by the cutter, still clockwise.
    let grown = cut(&holed, &[(5, 5), (8, 5), (8, 8), (5, 8)]);
    assert_eq!(
        grown,
        [
            outer.clone(),
            ring(&[
                (4, 4),
                (4, 6),
                (5, 6),
                (5, 8),
                (8, 8),
                (8, 5),
                (6, 5),
                (6, 4)
            ]),
        ]
    );
    assert!(ring_area2(&grown[1]) < 0);
    assert_eq!(ring_area2(&grown[1]), ring_area2(&hole) - 2 * (9 - 1));

    // A band whose sides run along the hole's sides: two pieces whose inner sides keep the hole's
    // edges (opposite in direction to the cutter's), with the unrepaired collinear vertices where
    // the parent edge changes.
    assert_eq!(
        cut(&holed, &[(4, -1), (6, -1), (6, 11), (4, 11)]),
        [
            ring(&[(0, 0), (4, 0), (4, 4), (4, 6), (4, 10), (0, 10)]),
            ring(&[(6, 0), (10, 0), (10, 10), (6, 10), (6, 6), (6, 4)]),
        ]
    );

    // Two holes, a cutter joining them: one hole remains, shaped like a dumbbell.
    let two = Polygon {
        outer: outer.clone(),
        holes: vec![
            ring(&[(2, 4), (2, 6), (3, 6), (3, 4)]),
            ring(&[(7, 4), (7, 6), (8, 6), (8, 4)]),
        ],
    };
    let joined = cut(&two, &[(2, 4), (8, 4), (8, 5), (2, 5)]);
    assert_eq!(joined.len(), 2);
    assert_eq!(joined[0], outer);
    assert!(ring_area2(&joined[1]) < 0);
    assert_eq!(ring_area2(&joined[1]), -2 * (2 + 2 + 6 - 2));

    // Bad holes: counterclockwise, or too short.
    let backwards = Polygon {
        outer: outer.clone(),
        holes: vec![ring(&[(4, 4), (6, 4), (6, 6), (4, 6)])],
    };
    let small = ring(&[(1, 1), (3, 1), (3, 3)]);
    assert_eq!(
        subtract_convex(&backwards, &small),
        Err(GeomError::NotSimple)
    );
    let short = Polygon {
        outer,
        holes: vec![ring(&[(4, 4), (4, 6)])],
    };
    assert_eq!(
        subtract_convex(&short, &small),
        Err(GeomError::TooFewPoints)
    );
}
