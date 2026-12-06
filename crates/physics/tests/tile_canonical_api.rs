//! Canonical tile collision names and their plain result wrappers.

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
fn canonical_tile_operations_expose_plain_tile_and_convex_fields() {
    let solid = vec![tile(0, 0), tile(1, 0)];
    let area = bounds(tile(0, 0), [2, 1]);
    let moving = circle(Vec2Fx::new(quarter(), half()), quarter());

    let contacts = tile_contacts(&moving, &solid);
    assert_eq!(
        contacts.iter().map(|entry| entry.tile).collect::<Vec<_>>(),
        vec![tile(0, 0)]
    );
    assert_eq!(contacts[0].contact.normal, v(-1, 0));
    assert_eq!(tile_map_contacts(&moving, area, &solid), contacts);
    assert!(tile_overlaps_solid(&moving, &solid));
    assert!(tile_map_overlaps(&moving, area, &solid));

    let clear = circle(Vec2Fx::new(half().neg(), half()), quarter());
    let hit = cast_tiles(&clear, &solid, v(2, 0)).expect("wall");
    assert_eq!(hit.tile, tile(0, 0));
    assert_eq!(hit.hit.toi, Fx(8_192));
    assert_eq!(hit.hit.normal, Some(v(-1, 0)));
    assert_eq!(cast_tile_map(&clear, area, &solid, v(2, 0)), Some(hit));

    let view = TileMapCollider::new(area, &solid);
    assert_eq!(view.contacts(&moving), contacts);
    assert_eq!(view.cast(&clear, v(2, 0)), Some(hit));
    assert_eq!(view.contact(&moving), contacts.first().copied());
    assert!(view.overlaps(&moving));
    assert!(view.contains(tile(1, 0)));
    assert!(!view.contains(tile(2, 0)));
}
