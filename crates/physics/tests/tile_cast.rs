//! Convex casts against solid tile occupancy, including the contract bullet fixture.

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

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn normal(hit: TileCastHit) -> Vec2Fx {
    hit.hit.normal.expect("surface hit has a normal")
}

#[test]
fn casts_report_the_nearest_tile_and_its_face() {
    let moving = circle(Vec2Fx::new(Fx::from_int(-1), half()), quarter());
    let solid = vec![tile(0, 0), tile(1, 0)];
    let hit = cast_tiles(&moving, &solid, v(3, 0)).expect("near wall");
    assert_eq!(hit.tile, tile(0, 0));
    assert_eq!(hit.hit.toi, Fx(16_384));
    assert_eq!(normal(hit), v(-1, 0));

    let clear = cast_tiles(&moving, &solid, Vec2Fx::new(Fx::from_int(-3), Fx::ZERO));
    assert_eq!(clear, None);

    let view = TileMapCollider::new(
        TileRect {
            min: tile(0, 0),
            size: [2, 1],
        },
        &solid,
    );
    assert_eq!(
        view.cast(&moving, v(3, 0)).map(|hit| hit.tile),
        Some(tile(0, 0))
    );
}

#[test]
fn equal_time_tile_hits_break_by_grid_coordinate() {
    let moving = circle(Vec2Fx::new(Fx::ONE, Fx::ZERO), quarter());
    let solid = vec![tile(-1, 0), tile(-1, -1)];
    let hit =
        cast_tiles(&moving, &solid, Vec2Fx::new(Fx::from_int(-2), Fx::ZERO)).expect("seam wall");
    assert_eq!(hit.tile, tile(-1, -1));
    assert_eq!(normal(hit), v(1, 0));
    assert!(hit.hit.toi > Fx::ZERO && hit.hit.toi < Fx::ONE);
}

#[test]
fn a_start_inside_a_tile_reports_time_zero_without_a_normal() {
    let inside = boxed(Vec2Fx::new(half(), half()), quarter());
    let solid = vec![tile(0, 0)];
    assert_eq!(
        cast_tiles(&inside, &solid, v(1, 0)),
        Some(TileCastHit {
            tile: tile(0, 0),
            hit: CastHit {
                toi: Fx::ZERO,
                normal: None
            }
        })
    );
    let boundary = boxed(Vec2Fx::new(quarter().neg(), half()), quarter());
    let inward = cast_tiles(&boundary, &solid, v(1, 0)).expect("inward boundary");
    assert_eq!(inward.hit.toi, Fx::ZERO);
    assert_eq!(normal(inward), v(-1, 0));
    assert_eq!(
        cast_tiles(&boundary, &solid, Vec2Fx::new(Fx::from_int(-1), Fx::ZERO)),
        None
    );
}

#[test]
fn a_two_unit_bullet_never_tunnels_through_unit_tile_walls() {
    let solid: Vec<TileCoord> = (-3..=3).map(|y| tile(0, y)).collect();
    let radius = quarter();
    let mut bullet = circle(Vec2Fx::new(Fx::from_int(-4), Fx::ZERO), radius);
    let step = v(2, 0);
    for tick in 0..8 {
        match cast_tiles(&bullet, &solid, step) {
            Some(hit) => {
                assert_eq!(hit.tile, tile(0, -1));
                assert_eq!(normal(hit), v(-1, 0));
                bullet = bullet.translate(step.scale(hit.hit.toi));
                break;
            }
            None => bullet = bullet.translate(step),
        }
        if tick == 7 {
            panic!("bullet never reached the wall");
        }
    }
    let center = bullet.center();
    assert!(center.x <= radius.neg(), "{center:?}");
    assert_eq!(
        cast_tiles(&bullet, &solid, Vec2Fx::new(Fx::from_int(-2), Fx::ZERO)),
        None
    );

    let fast = circle(Vec2Fx::new(Fx::from_int(-4), Fx::ZERO), radius);
    let hit = cast_tiles(&fast, &solid, v(8, 0)).expect("one-tick sweep");
    assert_eq!(hit.tile, tile(0, -1));
    assert_eq!(normal(hit), v(-1, 0));
    assert!(hit.hit.toi <= Fx(30_720));
}
