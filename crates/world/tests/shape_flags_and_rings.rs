//! Test 10, part a (shapes and maps contract): the shape flags, class ranges and limits, and the
//! exact `geom` ring predicates that shape validation is built on. Part b, `shape_types.rs`,
//! covers `Shape::from_world` and `validate`.

use fixed::{Fx, Vec2Fx};
use geom::raw::{on_segment, orient, segments_meet};
use geom::*;
use world::shapes::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

#[test]
fn shape_flags_classes_and_ring_predicates() {
    // Flags: engine bits 0..5, the game's from bit 8.
    let all = [
        ShapeFlags::SOLID,
        ShapeFlags::OPAQUE,
        ShapeFlags::ONE_SIDED,
        ShapeFlags::NAV_BLOCK,
        ShapeFlags::NAV_AREA,
    ];
    for (bit, flag) in all.iter().enumerate() {
        assert_eq!(flag.0, 1 << bit);
    }
    assert_eq!(ShapeFlags::GAME_SHIFT, 8);
    let wall = ShapeFlags::SOLID
        .union(ShapeFlags::OPAQUE)
        .union(ShapeFlags(3 << ShapeFlags::GAME_SHIFT));
    assert!(wall.contains(ShapeFlags::SOLID) && wall.contains(ShapeFlags(1 << 9)));
    assert!(!wall.contains(ShapeFlags::SOLID.union(ShapeFlags::NAV_AREA)));
    assert!(wall.contains(ShapeFlags::default()));

    // Class ranges are inclusive.
    let roads = ClassRange { min: 4, max: 6 };
    assert!(roads.contains(ShapeClass(4)) && roads.contains(ShapeClass(6)));
    assert!(!roads.contains(ShapeClass(3)) && !roads.contains(ShapeClass(7)));
    assert!(
        ClassRange::ALL.contains(ShapeClass(0)) && ClassRange::ALL.contains(ShapeClass(u16::MAX))
    );

    // Limits.
    assert_eq!(MAX_SHAPE_EXTENT, Fx::from_int(4096));
    assert_eq!(MAX_SEGMENT, Fx::from_int(128));
    assert_eq!((MAX_RING_POINTS, MAX_HOLES), (4096, 256));
    assert_ne!(
        ShapeError::DuplicateId(ShapeId(1)),
        ShapeError::UnknownShape(ShapeId(1))
    );
    assert_eq!(ShapeError::Collinear.to_string(), "Collinear");

    // Signed area, counterclockwise positive, exact at full range.
    let square = [v(0, 0), v(10, 0), v(10, 10), v(0, 10)];
    assert_eq!(ring_area2(&square), 200);
    let mut clockwise = square;
    clockwise.reverse();
    assert_eq!(ring_area2(&clockwise), -200);
    let huge = [
        v(i32::MIN, i32::MIN),
        v(i32::MAX, i32::MIN),
        v(i32::MAX, i32::MAX),
        v(i32::MIN, i32::MAX),
    ];
    assert_eq!(ring_area2(&huge), 2 * (i128::from(u32::MAX)).pow(2));
    assert!(orient(v(0, 0), v(1, 0), v(0, 1)) > 0 && orient(v(0, 0), v(1, 0), v(5, 0)) == 0);

    // Simplicity: crossings, touching vertices, doubling back and degenerate rings.
    assert!(ring_is_simple(&square) && ring_is_simple(&clockwise));
    assert!(!ring_is_simple(&[v(0, 0), v(10, 10), v(10, 0), v(0, 10)]));
    assert!(!ring_is_simple(&[
        v(0, 0),
        v(4, 0),
        v(2, 2),
        v(4, 4),
        v(0, 4),
        v(2, 2)
    ]));
    assert!(!ring_is_simple(&[v(0, 0), v(4, 0), v(2, 0), v(2, 3)]));
    assert!(!ring_is_simple(&[v(0, 0), v(4, 0), v(4, 0)]));
    assert!(!ring_is_simple(&[v(0, 0), v(4, 0)]));
    assert!(ring_is_simple(&[v(0, 0), v(4, 0), v(8, 0), v(4, 3)]));

    // Point location: inside, outside, on edges and vertices, and along horizontal edges.
    let notch = [v(0, 0), v(10, 0), v(10, 10), v(5, 5), v(0, 10)];
    for (point, side) in [
        (v(2, 2), RingSide::Inside),
        (v(5, 8), RingSide::Outside),
        (v(5, 0), RingSide::Boundary),
        (v(10, 10), RingSide::Boundary),
        (v(5, 5), RingSide::Boundary),
        (v(-1, 0), RingSide::Outside),
        (v(11, 0), RingSide::Outside),
        (v(-1, 5), RingSide::Outside),
        (v(9, 5), RingSide::Inside),
    ] {
        assert_eq!(point_in_ring(&notch, point), side, "{point:?}");
        let mut reversed = notch;
        reversed.reverse();
        assert_eq!(point_in_ring(&reversed, point), side, "{point:?} reversed");
    }

    // Closed segments meet at shared points, including collinear overlaps.
    assert!(segments_meet(v(0, 0), v(4, 4), v(0, 4), v(4, 0)));
    assert!(segments_meet(v(0, 0), v(4, 0), v(4, 0), v(9, 3)));
    assert!(segments_meet(v(0, 0), v(4, 0), v(2, 0), v(9, 0)));
    assert!(!segments_meet(v(0, 0), v(4, 0), v(5, 0), v(9, 0)));
    assert!(!segments_meet(v(0, 0), v(4, 0), v(0, 1), v(4, 1)));
    assert!(on_segment(v(0, 0), v(4, 4), v(2, 2)) && !on_segment(v(0, 0), v(4, 4), v(5, 5)));
}
