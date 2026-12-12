//! Test 25 (shapes and maps contract, fixed rule 8 and SA-10): splitting a convex collider gives two
//! strictly convex, counterclockwise pieces in the parent's frame, each starting at its canonical
//! first vertex, with rounding that makes a vertex repeated, flat or reflex repaired away; the
//! `None` cases and unsupported shapes are refused as the rule says.

use geom::GeomError;
use physics::split::{SplitLine, split_convex};
use physics::*;

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(units(x), units(y))
}

fn raw(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn line(point: Vec2Fx, direction: Vec2Fx) -> SplitLine {
    SplitLine { point, direction }
}

fn polygon(shape: &ConvexShape) -> &[Vec2Fx] {
    match shape {
        ConvexShape::Polygon { vertices } => vertices,
        other => panic!("not a polygon: {other:?}"),
    }
}

fn cross(a: Vec2Fx, b: Vec2Fx, c: Vec2Fx) -> i128 {
    let w = |f: Fx| i128::from(f.raw());
    (w(b.x) - w(a.x)) * (w(c.y) - w(a.y)) - (w(b.y) - w(a.y)) * (w(c.x) - w(a.x))
}

/// Strictly convex and counterclockwise at every vertex, starting at the smallest `(x, y)`.
fn assert_canonical(piece: &[Vec2Fx]) {
    let n = piece.len();
    assert!(n >= 3, "{piece:?}");
    for i in 0..n {
        let turn = cross(piece[(i + n - 1) % n], piece[i], piece[(i + 1) % n]);
        assert!(turn > 0, "vertex {i} of {piece:?} turns {turn}");
    }
    let key = |p: &Vec2Fx| (p.x.raw(), p.y.raw());
    assert_eq!(
        piece.iter().min_by_key(|p| key(p)),
        piece.first(),
        "{piece:?}"
    );
}

fn split(shape: &ConvexShape, at: SplitLine) -> [Vec<Vec2Fx>; 2] {
    let pieces = split_convex(shape, at, 0)
        .unwrap()
        .expect("the line cuts the shape");
    pieces.each_ref().map(|piece| {
        let vertices = polygon(piece).to_vec();
        assert_canonical(&vertices);
        vertices
    })
}

/// A strictly convex 16-gon of radius 4 from `fixed` sines and cosines.
fn sixteen_gon() -> Vec<Vec2Fx> {
    (0..16u32)
        .map(|k| {
            let (sin, cos) = sin_cos(Angle(k << 28));
            Vec2Fx::new(cos.mul(units(4)), sin.mul(units(4)))
        })
        .collect()
}

#[test]
fn split_convex_stays_convex_and_canonical() {
    let unit_box = ConvexShape::Box {
        half_extents: v(1, 1),
    };

    // Straight down the middle: left of an upward direction is -x; each piece starts at its
    // smallest vertex. An AABB splits the same way.
    let halves = split(&unit_box, line(Vec2Fx::ZERO, v(0, 1)));
    assert_eq!(halves[0], [v(-1, -1), v(0, -1), v(0, 1), v(-1, 1)]);
    assert_eq!(halves[1], [v(0, -1), v(1, -1), v(1, 1), v(0, 1)]);
    let aabb = ConvexShape::Aabb {
        half_extents: v(1, 1),
    };
    assert_eq!(split(&aabb, line(Vec2Fx::ZERO, v(0, 1))), halves);
    // Reversing the direction swaps the pieces.
    let swapped = split(&unit_box, line(Vec2Fx::ZERO, v(0, -1)));
    assert_eq!(swapped, [halves[1].clone(), halves[0].clone()]);

    // Through two corners: both pieces keep the corners on the line.
    let triangles = split(&unit_box, line(Vec2Fx::ZERO, v(1, 1)));
    assert_eq!(triangles[0], [v(-1, -1), v(1, 1), v(-1, 1)]);
    assert_eq!(triangles[1], [v(-1, -1), v(1, -1), v(1, 1)]);

    // Rounding: in raw units, a line through (1, 0) along (-6, 1000) crosses the top edge at
    // x = 0.4, which rounds onto the corner (0, 100). The left piece would repeat that corner and
    // is repaired to a triangle; the right piece keeps the corner once.
    let small = ConvexShape::Polygon {
        vertices: vec![raw(0, 0), raw(100, 0), raw(100, 100), raw(0, 100)],
    };
    let rounded = split(&small, line(raw(1, 0), raw(-6, 1000)));
    assert_eq!(rounded[0], [raw(0, 0), raw(1, 0), raw(0, 100)]);
    assert_eq!(
        rounded[1],
        [raw(0, 100), raw(1, 0), raw(100, 0), raw(100, 100)]
    );

    // Repair on its own: repeated, collinear and reflex vertices go, and the ring rotates to its
    // canonical first vertex.
    let repair = geom::raw::repair_convex;
    let square = vec![raw(0, 0), raw(4, 0), raw(4, 4), raw(0, 4)];
    assert_eq!(
        repair(vec![raw(4, 0), raw(4, 4), raw(0, 4), raw(0, 0), raw(0, 0)]),
        Some(square.clone())
    );
    assert_eq!(
        repair(vec![raw(0, 0), raw(2, 0), raw(4, 0), raw(4, 4), raw(0, 4)]),
        Some(square.clone())
    );
    assert_eq!(
        repair(vec![raw(0, 0), raw(4, 0), raw(2, 1), raw(4, 4), raw(0, 4)]),
        Some(square)
    );
    assert_eq!(repair(vec![raw(0, 0), raw(2, 0), raw(4, 0)]), None);

    // A sweep of lines through a 16-gon at many angles and offsets: every piece of every cut is
    // strictly convex and canonical, and every piece vertex lies in the parent's closed bounds.
    let gon = sixteen_gon();
    let shape = ConvexShape::Polygon {
        vertices: gon.clone(),
    };
    let (low, high) = gon.iter().fold((gon[0], gon[0]), |(lo, hi), p| {
        (
            Vec2Fx::new(lo.x.min(p.x), lo.y.min(p.y)),
            Vec2Fx::new(hi.x.max(p.x), hi.y.max(p.y)),
        )
    });
    let mut cuts = 0;
    for turn in 0..37u32 {
        let (sin, cos) = sin_cos(Angle(turn.wrapping_mul(116_080_197)));
        for offset in -3..=3 {
            let point = Vec2Fx::new(Fx(offset * 40_503), Fx(offset * -17_291));
            let Some(pieces) = split_convex(&shape, line(point, Vec2Fx::new(cos, sin)), 0).unwrap()
            else {
                continue;
            };
            for piece in &pieces {
                let vertices = polygon(piece);
                assert_canonical(vertices);
                assert!(vertices.iter().all(|p| {
                    (low.x..=high.x).contains(&p.x) && (low.y..=high.y).contains(&p.y)
                }));
            }
            cuts += 1;
        }
    }
    assert!(cuts > 200, "only {cuts} cuts");

    // None: a line that misses, one that only touches a corner, a piece under the minimum area,
    // and a piece with more vertices than any configuration accepts (64).
    assert_eq!(split_convex(&unit_box, line(v(5, 0), v(0, 1)), 0), Ok(None));
    assert_eq!(
        split_convex(&unit_box, line(v(1, 1), v(1, -1)), 0),
        Ok(None)
    );
    let unit_area = 1i64 << 32; // one square unit in raw units squared
    assert!(
        split_convex(&unit_box, line(v(0, 0), v(0, 1)), 2 * unit_area)
            .unwrap()
            .is_some()
    );
    assert_eq!(
        split_convex(&unit_box, line(v(0, 0), v(0, 1)), 2 * unit_area + 1),
        Ok(None)
    );
    // A 16-gon's 17-vertex piece is fine here; only the hard ceiling refuses (fracture checks
    // the world's own limit).
    let near_vertex = Vec2Fx::new(units(4).sub(Fx::ONE.div(units(4))), Fx::ZERO);
    let sizes = |pieces: Option<[ConvexShape; 2]>| {
        pieces.map(|[left, right]| [polygon(&left).len(), polygon(&right).len()])
    };
    let pieces = split_convex(&shape, line(near_vertex, v(0, 1)), 0).unwrap();
    assert_eq!(sizes(pieces), Some([17, 3]));
    // A 64-gon of radius 16 cut just inside vertex 0: the far piece would have 65 vertices; with
    // one vertex fewer it has exactly 64.
    let big: Vec<Vec2Fx> = (0..64u32)
        .map(|k| {
            let (sin, cos) = sin_cos(Angle(k << 26));
            Vec2Fx::new(cos.mul(units(16)), sin.mul(units(16)))
        })
        .collect();
    let near_big = Vec2Fx::new(units(16).sub(Fx::ONE.div(units(32))), Fx::ZERO);
    let sixty_four = ConvexShape::Polygon {
        vertices: big.clone(),
    };
    assert_eq!(
        split_convex(&sixty_four, line(near_big, v(0, 1)), 0),
        Ok(None)
    );
    let sixty_three = ConvexShape::Polygon {
        vertices: big[..63].to_vec(),
    };
    let pieces = split_convex(&sixty_three, line(near_big, v(0, 1)), 0).unwrap();
    assert_eq!(sizes(pieces), Some([64, 3]));

    // Circles and capsules cannot split, and the kernel refuses bad input.
    let circle = ConvexShape::Circle { radius: units(1) };
    let capsule = ConvexShape::Capsule {
        half_segment: units(1),
        radius: units(1),
    };
    for round in [circle, capsule] {
        assert!(matches!(
            split_convex(&round, line(Vec2Fx::ZERO, v(0, 1)), 0),
            Err(PhysicsError::InvalidValue(_))
        ));
    }
    let core = [v(-1, -1), v(1, -1), v(1, 1), v(-1, 1)];
    assert_eq!(
        geom::split_convex_polygon(&core, Vec2Fx::ZERO, Vec2Fx::ZERO),
        Err(GeomError::Degenerate)
    );
    assert_eq!(
        geom::split_convex_polygon(&core[..2], Vec2Fx::ZERO, v(0, 1)),
        Err(GeomError::TooFewPoints)
    );
    let clockwise = [v(-1, -1), v(-1, 1), v(1, 1), v(1, -1)];
    assert_eq!(
        geom::split_convex_polygon(&clockwise, Vec2Fx::ZERO, v(0, 1)),
        Err(GeomError::NotConvex)
    );
}
