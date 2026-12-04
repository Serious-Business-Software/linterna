//! Large-map tile queries match a brute-force scan over every solid tile.

use physics::*;

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn quarter() -> Fx {
    Fx::ONE.div(Fx::from_int(4))
}

fn circle(center: Vec2Fx, radius: Fx) -> Convex {
    place_shape(
        &ConvexShape::Circle { radius },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn boxed(center: Vec2Fx, half_extent: Fx) -> Convex {
    place_shape(
        &ConvexShape::Box {
            half_extents: Vec2Fx::new(half_extent, half_extent),
        },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn solid_map() -> Vec<TileCoord> {
    let mut solid = Vec::new();
    for x in 0..256 {
        for y in 0..256 {
            let mixed = x * 37 + y * 17 + (x ^ y) * 3;
            if mixed % 11 < 4 {
                solid.push(tile(x, y));
            }
        }
    }
    solid
}

fn brute_contacts(shape: &Convex, solid: &[TileCoord]) -> Vec<TileContact> {
    let mut contacts = Vec::new();
    for &at in solid {
        if let Some(contact) = contact(shape, &tile_shape(at)) {
            contacts.push(TileContact { tile: at, contact });
        }
    }
    contacts.sort_unstable_by_key(|entry| (entry.tile.x, entry.tile.y));
    contacts
}

fn brute_cast(moving: &Convex, solid: &[TileCoord], delta: Vec2Fx) -> Option<TileCastHit> {
    let mut best: Option<TileCastHit> = None;
    for &at in solid {
        let Some(hit) = cast(moving, &tile_shape(at), delta) else {
            continue;
        };
        let candidate = TileCastHit { tile: at, hit };
        let key = |value: &TileCastHit| (value.hit.toi, value.tile.x, value.tile.y);
        if best.is_none_or(|known| key(&candidate) < key(&known)) {
            best = Some(candidate);
        }
    }
    best
}

fn compare(shape: &Convex, solid: &[TileCoord]) {
    assert_eq!(tile_contacts(shape, solid), brute_contacts(shape, solid));
    let deltas = [v(3, 1), v(-2, 4), Vec2Fx::new(Fx::ZERO, Fx::ZERO)];
    for delta in deltas {
        assert_eq!(
            cast_tiles(shape, solid, delta),
            brute_cast(shape, solid, delta),
            "shape at {:?} moving {:?}",
            shape.center(),
            delta
        );
    }
}

#[test]
fn many_queries_on_a_large_map_match_a_brute_force_scan() {
    let solid = solid_map();
    assert!(solid.len() > 20_000);
    for i in 0..6 {
        let x = -8 + (i * 101 % 272);
        let y = -8 + (i * 67 % 272);
        let offset = if i % 3 == 0 { quarter() } else { half() };
        let center = v(x, y).add(Vec2Fx::new(offset, Fx::ZERO));
        compare(&circle(center, quarter()), &solid);
        compare(
            &boxed(center.add(Vec2Fx::new(Fx::ZERO, offset)), half()),
            &solid,
        );
        let radius = Fx::from_int(1).add(quarter());
        compare(&circle(center, radius), &solid);
    }
}
