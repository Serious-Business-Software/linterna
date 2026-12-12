//! `geom::merge_shared_edges` (shapes and maps contract, rules 15 and 16): exactly reversed edge
//! pairs cancel and the rest rejoin into rings with straight vertices removed, starting at their
//! smallest vertex and sorted by it. Edges are first split at other rings' vertices lying on
//! them, so partial abutments (a T-junction) cancel too. Rings meeting only at a point or with a
//! repeated edge are `NotSimple`; this is edge cancellation, not a union, so rings that merely
//! overlap come back unchanged.

use fixed::{Fx, Vec2Fx};
use geom::{GeomError, merge_shared_edges};

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

/// A counterclockwise axis-aligned square of side `s` at `(x, y)`, from its smallest corner.
fn square(x: i32, y: i32, s: i32) -> Vec<Vec2Fx> {
    vec![p(x, y), p(x + s, y), p(x + s, y + s), p(x, y + s)]
}

#[test]
fn shared_edges_cancel_and_the_rest_rejoin() {
    // One canonical ring comes back unchanged.
    assert_eq!(
        merge_shared_edges(&[square(0, 0, 2)]),
        Ok(vec![square(0, 0, 2)])
    );

    // Two squares side by side: the shared edge cancels and the seam's ends straighten away.
    let pair = merge_shared_edges(&[square(2, 0, 2), square(0, 0, 2)]);
    assert_eq!(pair, Ok(vec![vec![p(0, 0), p(4, 0), p(4, 2), p(0, 2)]]));

    // Three squares in an L: one six-cornered ring.
    let l = merge_shared_edges(&[square(0, 0, 1), square(1, 0, 1), square(0, 1, 1)]);
    let expected = vec![p(0, 0), p(2, 0), p(2, 1), p(1, 1), p(1, 2), p(0, 2)];
    assert_eq!(l, Ok(vec![expected]));

    // A small square against the middle of a big square's side: the big side is split at the small
    // square's corners, the abutting part cancels, and one outline remains.
    let t = merge_shared_edges(&[square(0, 0, 4), square(4, 1, 1)]);
    let outline = vec![
        p(0, 0),
        p(4, 0),
        p(4, 1),
        p(5, 1),
        p(5, 2),
        p(4, 2),
        p(4, 4),
        p(0, 4),
    ];
    assert_eq!(t, Ok(vec![outline]));
    // Partly overlapping sides split at each other's corners and cancel where they meet.
    let offset = merge_shared_edges(&[square(0, 0, 4), square(4, 3, 2)]);
    let outline = vec![
        p(0, 0),
        p(4, 0),
        p(4, 3),
        p(6, 3),
        p(6, 5),
        p(4, 5),
        p(4, 4),
        p(0, 4),
    ];
    assert_eq!(offset, Ok(vec![outline]));

    // Eight squares around an open middle: the outline, then the courtyard wound clockwise.
    let ring: Vec<Vec<Vec2Fx>> = (0..9)
        .filter(|&i| i != 4)
        .map(|i| square(i % 3, i / 3, 1))
        .collect();
    let courtyard = vec![p(1, 1), p(1, 2), p(2, 2), p(2, 1)];
    assert_eq!(
        merge_shared_edges(&ring),
        Ok(vec![square(0, 0, 3), courtyard])
    );

    // Rings that do not touch stay apart, sorted by their first vertex.
    let apart = merge_shared_edges(&[square(5, 0, 1), square(0, 3, 1)]);
    assert_eq!(apart, Ok(vec![square(0, 3, 1), square(5, 0, 1)]));

    // Squares meeting at one corner: not simple.
    let corner = merge_shared_edges(&[square(0, 0, 1), square(1, 1, 1)]);
    assert_eq!(corner, Err(GeomError::NotSimple));
    // Overlapping squares share no edge, so nothing cancels and each comes back as it was: rings
    // are not checked against each other, which is the caller's job (`NavSource::from_shapes`).
    let overlapping = merge_shared_edges(&[square(0, 0, 2), square(1, 1, 2)]);
    assert_eq!(overlapping, Ok(vec![square(0, 0, 2), square(1, 1, 2)]));
    // The same ring twice repeats every edge in the same direction.
    let twice = merge_shared_edges(&[square(0, 0, 1), square(0, 0, 1)]);
    assert_eq!(twice, Err(GeomError::NotSimple));

    // A ring of two points is too few.
    let short = merge_shared_edges(&[vec![p(0, 0), p(1, 0)]]);
    assert_eq!(short, Err(GeomError::TooFewPoints));
}
