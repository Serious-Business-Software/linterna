//! Test 32 (shapes and maps contract, SA-17b): `geom::triangulate` and `geom::triangulate_simple`
//! give the same triangles and the same errors as their `nav` wrappers on the existing nav
//! fixtures, and `nav::Triangulation` is `geom::Triangulation`.

use fixed::{Fx, Vec2Fx};
use geom::GeomError;
use nav::NavError;

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn ring(points: &[(i32, i32)]) -> Vec<Vec2Fx> {
    points.iter().map(|&(x, y)| p(x, y)).collect()
}

/// The error the nav wrapper reports for each geom error triangulation can return.
fn nav_error(error: GeomError) -> NavError {
    match error {
        GeomError::TooFewPoints => NavError::TooFewVertices,
        GeomError::SelfIntersecting => NavError::SelfIntersecting,
        GeomError::HoleOutside => NavError::HoleOutside,
        GeomError::OutOfRange => NavError::OutOfRange,
        _ => NavError::Degenerate,
    }
}

#[test]
fn geom_triangulation_matches_nav() {
    // The same type: a nav triangulation is a geom one, field for field.
    let same: geom::Triangulation = nav::Triangulation {
        vertices: vec![p(0, 0)],
        triangles: vec![[0, 0, 0]],
    };
    let _: nav::triangulate::Triangulation = same;

    let simple = [
        ring(&[(0, 0), (8, 0), (8, 8), (0, 8)]),
        ring(&[(0, 0), (8, 0), (8, 3), (3, 3), (3, 8), (0, 8)]),
        ring(&[(0, 0), (0, 8), (8, 8), (8, 0)]),
        ring(&[(0, 0), (8, 8), (8, 0), (0, 8)]),
        ring(&[(0, 0), (4, 0), (8, 0)]),
        ring(&[(0, 0), (4, 0)]),
    ];
    let mut failures = 0;
    for outer in &simple {
        let ours = geom::triangulate_simple(outer);
        assert_eq!(
            ours.clone().map_err(nav_error),
            nav::triangulate_simple(outer)
        );
        failures += usize::from(ours.is_err());
    }
    assert_eq!(failures, 3);
    assert_eq!(
        geom::triangulate_simple(&simple[3]),
        Err(GeomError::SelfIntersecting)
    );
    assert_eq!(
        geom::triangulate_simple(&simple[4]),
        Err(GeomError::Degenerate)
    );
    assert_eq!(
        geom::triangulate_simple(&simple[5]),
        Err(GeomError::TooFewPoints)
    );

    let square = ring(&[(0, 0), (10, 0), (10, 10), (0, 10)]);
    let big = ring(&[(0, 0), (12, 0), (12, 12), (0, 12)]);
    let holed = [
        (
            square.clone(),
            vec![ring(&[(3, 3), (7, 3), (7, 7), (3, 7)])],
        ),
        (
            ring(&[(0, 0), (12, 0), (12, 10), (0, 10)]),
            vec![
                ring(&[(2, 2), (4, 2), (4, 4), (2, 4)]),
                ring(&[(7, 5), (10, 5), (10, 8), (7, 8)]),
            ],
        ),
        (
            ring(&[(0, 0), (12, 0), (12, 4), (6, 4), (6, 12), (0, 12)]),
            vec![ring(&[(2, 2), (4, 2), (4, 8), (2, 8)])],
        ),
        (
            square.clone(),
            vec![ring(&[(3, 3), (3, 7), (7, 7), (7, 3)])],
        ),
        (
            big.clone(),
            vec![
                ring(&[(2, 2), (7, 2), (7, 7), (2, 7)]),
                ring(&[(5, 5), (9, 5), (9, 9), (5, 9)]),
            ],
        ),
        (
            square.clone(),
            vec![ring(&[(8, 8), (14, 8), (14, 14), (8, 14)])],
        ),
        (square, vec![]),
    ];
    for (outer, holes) in &holed {
        let ours = geom::triangulate(outer, holes);
        assert_eq!(
            ours.clone().map_err(nav_error),
            nav::triangulate(outer, holes)
        );
        assert_eq!(
            ours.clone().map_err(nav_error),
            nav::triangulate::triangulate(outer, holes)
        );
    }
    assert_eq!(
        geom::triangulate(&holed[4].0, &holed[4].1),
        Err(GeomError::SelfIntersecting)
    );
    assert!(geom::triangulate(&holed[5].0, &holed[5].1).is_err());
    assert_eq!(
        geom::triangulate(&holed[0].0, &holed[0].1)
            .unwrap()
            .triangles
            .len(),
        8
    );
}
