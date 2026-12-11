//! Test 10, part b (shapes and maps contract, fixed rule 2): `Shape::from_world` builds the
//! canonical stored form and `validate` enforces every ring, polyline and flag rule.

use fixed::{Fx, Vec2Fx, WorldPos};
use std::sync::Arc;
use world::shapes::*;

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn ring(points: &[(i32, i32)]) -> Vec<WorldPos> {
    points.iter().map(|&(x, y)| w(x, y)).collect()
}

fn moved(points: &[(i32, i32)], dx: i32, dy: i32) -> Vec<(i32, i32)> {
    points.iter().map(|&(x, y)| (x + dx, y + dy)).collect()
}

fn filled(outer: &[(i32, i32)], holes: &[&[(i32, i32)]]) -> Result<Shape, ShapeError> {
    filled_flags(outer, holes, ShapeFlags::SOLID)
}

fn filled_flags(
    outer: &[(i32, i32)],
    holes: &[&[(i32, i32)]],
    flags: ShapeFlags,
) -> Result<Shape, ShapeError> {
    let holes = holes.iter().map(|hole| ring(hole)).collect();
    Shape::from_world(
        ShapeClass(3),
        flags,
        7,
        WorldGeometry::Filled {
            outer: ring(outer),
            holes,
        },
    )
}

fn line(
    points: &[(i32, i32)],
    closed: bool,
    ghost: [Option<(i32, i32)>; 2],
    flags: ShapeFlags,
) -> Result<Shape, ShapeError> {
    let ghost = ghost.map(|g| g.map(|(x, y)| w(x, y)));
    Shape::from_world(
        ShapeClass(1),
        flags,
        0,
        WorldGeometry::Polyline {
            points: ring(points),
            closed,
            ghost,
        },
    )
}

fn rotations(points: &[(i32, i32)]) -> Vec<Vec<(i32, i32)>> {
    (0..points.len())
        .map(|k| points[k..].iter().chain(&points[..k]).copied().collect())
        .collect()
}

const SQUARE: [(i32, i32); 4] = [(10, 10), (20, 10), (20, 20), (10, 20)];
const HOLE: [(i32, i32); 4] = [(12, 12), (12, 14), (14, 14), (14, 12)];
const HOLE2: [(i32, i32); 3] = [(16, 16), (18, 16), (16, 18)];

#[test]
fn shape_types_validate_and_canonicalize() {
    // Canonical form: anchored at the minimum corner, outer CCW from its smallest vertex, holes CW
    // from theirs and sorted.
    let shape = filled(&SQUARE, &[&HOLE2, &HOLE]).unwrap();
    assert_eq!(shape.anchor, w(10, 10));
    assert_eq!(
        (shape.class, shape.flags, shape.data),
        (ShapeClass(3), ShapeFlags::SOLID, 7)
    );
    let ShapeGeometry::Filled { outer, holes } = &shape.geometry else {
        panic!("filled")
    };
    assert_eq!(**outer, [v(0, 0), v(10, 0), v(10, 10), v(0, 10)]);
    assert_eq!(*holes[0], [v(2, 2), v(2, 4), v(4, 4), v(4, 2)]);
    assert_eq!(*holes[1], [v(6, 6), v(6, 8), v(8, 6)]);
    assert_eq!(shape.rings(), 3);
    assert_eq!(shape.bounds().min(), w(10, 10));
    assert_eq!(shape.bounds().max(), w(20, 20));
    assert_eq!(shape.validate(), Ok(()));

    // Rotated, reversed and re-ordered inputs give the identical shape; moved ones only move the anchor.
    for outer in rotations(&SQUARE) {
        for reversed in [false, true] {
            let mut outer = outer.clone();
            let mut hole = HOLE.to_vec();
            if reversed {
                outer.reverse();
                hole.reverse();
            }
            for hole in rotations(&hole) {
                assert_eq!(filled(&outer, &[&hole, &HOLE2]).unwrap(), shape);
            }
        }
    }
    let far = filled(
        &moved(&SQUARE, -3000, 2500),
        &[&moved(&HOLE, -3000, 2500), &moved(&HOLE2, -3000, 2500)],
    )
    .unwrap();
    assert_eq!(far.geometry, shape.geometry);
    assert_eq!(far.anchor, w(-2990, 2510));
    assert_eq!(
        format!("{:?}", far.geometry),
        format!("{:?}", shape.geometry)
    );

    // A 1,000-unit straight edge stays one stored segment; collinear vertices are refused.
    let long = filled(&[(0, 0), (1000, 0), (1000, 5), (0, 5)], &[]).unwrap();
    let ShapeGeometry::Filled { outer, .. } = &long.geometry else {
        panic!("filled")
    };
    assert_eq!(outer.len(), 4);
    assert_eq!(
        filled(&[(0, 0), (500, 0), (1000, 0), (1000, 5), (0, 5)], &[]),
        Err(ShapeError::Collinear)
    );
    assert_eq!(
        line(
            &[(0, 0), (5, 0), (9, 0)],
            false,
            [None; 2],
            ShapeFlags::default()
        ),
        Err(ShapeError::Collinear)
    );
    assert_eq!(
        line(
            &[(0, 0), (5, 0), (2, 0)],
            false,
            [None; 2],
            ShapeFlags::default()
        ),
        Err(ShapeError::Collinear)
    );

    // Ring rules.
    assert_eq!(
        filled(&[(0, 0), (4, 0)], &[]),
        Err(ShapeError::TooFewPoints)
    );
    assert_eq!(
        filled(&[(0, 0), (4, 0), (4, 0), (0, 4)], &[]),
        Err(ShapeError::ZeroLengthSegment)
    );
    assert_eq!(
        filled(&[(0, 0), (4, 4), (4, 0), (0, 4)], &[]),
        Err(ShapeError::NotSimple)
    );
    assert_eq!(
        filled(&[(0, 0), (4097, 0), (0, 4)], &[]),
        Err(ShapeError::ExtentTooLarge)
    );
    assert!(filled(&[(0, 0), (4096, 0), (0, 4096)], &[]).is_ok());
    let many: Vec<(i32, i32)> = (0..4097).map(|i| (i / 2, i * i % 3001)).collect();
    assert_eq!(filled(&many, &[]), Err(ShapeError::TooManyPoints));
    let tiny: Vec<[(i32, i32); 3]> = (0..257)
        .map(|i| [(1 + 3 * i, 1), (2 + 3 * i, 1), (1 + 3 * i, 2)])
        .collect();
    let tiny: Vec<&[(i32, i32)]> = tiny.iter().map(|h| &h[..]).collect();
    assert_eq!(
        filled(&[(0, 0), (1000, 0), (1000, 9), (0, 9)], &tiny),
        Err(ShapeError::TooManyHoles)
    );
    assert!(filled(&[(0, 0), (1000, 0), (1000, 9), (0, 9)], &tiny[..256]).is_ok());

    // Hole rules: strictly inside, outside each other, touching nothing.
    assert_eq!(
        filled(&SQUARE, &[&[(15, 15), (25, 15), (15, 25)]]),
        Err(ShapeError::HolesTouch)
    );
    assert_eq!(
        filled(&SQUARE, &[&[(10, 12), (12, 12), (12, 14)]]),
        Err(ShapeError::HolesTouch)
    );
    assert_eq!(
        filled(&SQUARE, &[&[(30, 30), (32, 30), (30, 32)]]),
        Err(ShapeError::HoleOutside)
    );
    assert_eq!(
        filled(&SQUARE, &[&HOLE, &[(14, 13), (16, 13), (15, 15)]]),
        Err(ShapeError::HolesTouch)
    );
    assert_eq!(
        filled(&SQUARE, &[&[(11, 11), (19, 11), (19, 19), (11, 19)], &HOLE]),
        Err(ShapeError::HoleOutside)
    );

    // Polylines: open keep direction and first point, closed rotate to the smallest point and keep direction.
    let open = line(
        &[(9, 0), (5, 3), (0, 0)],
        false,
        [None; 2],
        ShapeFlags::default(),
    )
    .unwrap();
    let ShapeGeometry::Polyline {
        points,
        closed,
        ghost,
    } = &open.geometry
    else {
        panic!("polyline")
    };
    assert_eq!(
        (**points == [v(9, 0), v(5, 3), v(0, 0)], *closed, *ghost),
        (true, false, [None; 2])
    );
    let tri = [(9, 0), (5, 3), (0, 0)];
    let closed_shape = line(&tri, true, [None; 2], ShapeFlags::default()).unwrap();
    for start in rotations(&tri) {
        assert_eq!(
            line(&start, true, [None; 2], ShapeFlags::default()).unwrap(),
            closed_shape
        );
    }
    let ShapeGeometry::Polyline { points, .. } = &closed_shape.geometry else {
        panic!("polyline")
    };
    assert_eq!(**points, [v(0, 0), v(9, 0), v(5, 3)]);
    let mut back = tri;
    back.reverse();
    assert_ne!(
        line(&back, true, [None; 2], ShapeFlags::default()).unwrap(),
        closed_shape
    );
    assert_eq!(
        line(&[(0, 0)], false, [None; 2], ShapeFlags::default()),
        Err(ShapeError::TooFewPoints)
    );
    assert_eq!(
        line(&[(0, 0), (4, 0)], true, [None; 2], ShapeFlags::default()),
        Err(ShapeError::TooFewPoints)
    );
    assert_eq!(
        line(&[(0, 0), (0, 0)], false, [None; 2], ShapeFlags::default()),
        Err(ShapeError::ZeroLengthSegment)
    );

    // Ghosts: only on open polylines flagged ONE_SIDED, and inside the bounds and anchor.
    let ghosted = line(
        &[(0, 0), (4, 0)],
        false,
        [Some((-3, -1)), None],
        ShapeFlags::ONE_SIDED,
    )
    .unwrap();
    assert_eq!(ghosted.anchor, w(-3, -1));
    let ShapeGeometry::Polyline { points, ghost, .. } = &ghosted.geometry else {
        panic!("polyline")
    };
    assert_eq!(
        (**points == [v(3, 1), v(7, 1)], *ghost),
        (true, [Some(v(0, 0)), None])
    );
    assert_eq!(
        line(
            &[(0, 0), (4, 0)],
            false,
            [Some((-3, 0)), None],
            ShapeFlags::default()
        ),
        Err(ShapeError::GhostNotAllowed)
    );
    assert_eq!(
        line(&tri, true, [None, Some((1, 9))], ShapeFlags::ONE_SIDED),
        Err(ShapeError::GhostNotAllowed)
    );
    assert_eq!(
        line(
            &[(0, 0), (4, 0)],
            false,
            [None, Some((4, 0))],
            ShapeFlags::ONE_SIDED
        ),
        Err(ShapeError::ZeroLengthSegment)
    );
    assert_eq!(
        line(
            &[(0, 0), (4, 0)],
            false,
            [Some((-4097, 0)), None],
            ShapeFlags::ONE_SIDED
        ),
        Err(ShapeError::ExtentTooLarge)
    );

    // Flags: navigation flags need a filled shape.
    for flag in [ShapeFlags::NAV_AREA, ShapeFlags::NAV_BLOCK] {
        assert_eq!(
            line(&[(0, 0), (4, 0)], false, [None; 2], flag),
            Err(ShapeError::FlagsNeedFilled)
        );
        assert!(filled_flags(&SQUARE, &[], flag.union(ShapeFlags(1 << 9))).is_ok());
    }

    // `validate` refuses stored geometry that is not canonical.
    let mut wrong = shape.clone();
    wrong.geometry = ShapeGeometry::Filled {
        outer: Arc::from([v(10, 0), v(10, 10), v(0, 10), v(0, 0)]),
        holes: vec![],
    };
    assert_eq!(wrong.validate(), Err(ShapeError::NotCanonical));
    wrong.geometry = ShapeGeometry::Filled {
        outer: Arc::from([v(0, 0), v(0, 10), v(10, 10), v(10, 0)]),
        holes: vec![],
    };
    assert_eq!(wrong.validate(), Err(ShapeError::NotCanonical));
    let ShapeGeometry::Filled { outer, holes } = shape.geometry.clone() else {
        panic!("filled")
    };
    wrong.geometry = ShapeGeometry::Filled {
        outer: outer.clone(),
        holes: holes.into_iter().rev().collect(),
    };
    assert_eq!(wrong.validate(), Err(ShapeError::NotCanonical));
    wrong.geometry = ShapeGeometry::Filled {
        outer: Arc::from([v(1, 1), v(10, 1), v(10, 10)]),
        holes: vec![],
    };
    assert_eq!(wrong.validate(), Err(ShapeError::OutOfRange));
    wrong.geometry = ShapeGeometry::Filled {
        outer,
        holes: vec![],
    };
    wrong.anchor = WorldPos {
        chunk: [0, 0],
        local: [Fx(-1), Fx::ZERO],
    };
    assert_eq!(wrong.validate(), Err(ShapeError::OutOfRange));
}
