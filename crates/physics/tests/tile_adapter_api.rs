//! Named tile-map adapter helpers and transparent contact access.

use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn quarter() -> Fx {
    Fx::ONE.div(Fx::from_int(4))
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn bounds(min: TileCoord, size: [u32; 2]) -> TileRect {
    TileRect { min, size }
}

fn circle(center: Vec2Fx, radius: Fx) -> Convex {
    place_shape(
        &ConvexShape::Circle { radius },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

#[test]
fn named_tile_map_helpers_match_the_borrowed_view() {
    let solid = vec![tile(0, 0), tile(1, 0)];
    let area = bounds(tile(0, 0), [2, 1]);
    let moving = circle(Vec2Fx::new(quarter(), half()), quarter());
    assert_eq!(
        tile_map_contacts(&moving, area, &solid),
        tile_contacts(&moving, &solid)
    );
    assert!(tile_map_overlaps(&moving, area, &solid));
    assert_eq!(
        tile_map_cast(&moving, area, &solid, v(2, 0)),
        cast_tile_map(&moving, area, &solid, v(2, 0))
    );

    let view: TileMapView<'_> = TileCollider::new(area, &solid);
    assert_eq!(view.contacts(&moving), tile_contacts(&moving, &solid));
    assert_eq!(
        view.cast(&moving, v(2, 0)),
        tile_map_cast(&moving, area, &solid, v(2, 0))
    );
}

#[test]
fn tile_contacts_and_cast_hits_read_through_to_their_convex_result() {
    let solid = vec![tile(0, 0)];
    let inside = circle(Vec2Fx::new(quarter(), half()), quarter());
    let entry = tile_contacts(&inside, &solid)[0];
    assert_eq!(entry.tile, tile(0, 0));
    assert_eq!(entry.normal, v(-1, 0));
    assert_eq!(entry.depth, half());

    let clear = circle(Vec2Fx::new(half().neg(), half()), quarter());
    let hit = cast_tiles(&clear, &solid, v(2, 0)).expect("wall");
    assert_eq!(hit.tile, tile(0, 0));
    assert_eq!(hit.toi, Fx(8_192));
    assert_eq!(hit.normal, Some(v(-1, 0)));
}
