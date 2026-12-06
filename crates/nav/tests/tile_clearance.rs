use fixed::{Fx, Vec2Fx};
use nav::{NavError, NavLimits, tile_mesh, tile_mesh_with_radius};
use world::{Tile, TileCoord, TileMap};

fn empty(_seed: u32, _chunk: world::ChunkCoord) -> world::Chunk {
    world::Chunk::filled(Tile::EMPTY)
}

fn solid(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn block_map() -> TileMap {
    let mut map = TileMap::new(1, 1, empty);
    for y in 8..11 {
        for x in 8..11 {
            map.set(
                solid(x, y),
                Tile {
                    id: 1,
                    solid: true,
                    opaque: true,
                },
            );
        }
    }
    map
}

fn distance_to_block(point: Vec2Fx) -> i64 {
    let min = Vec2Fx::new(Fx::from_int(8), Fx::from_int(8));
    let max = Vec2Fx::new(Fx::from_int(11), Fx::from_int(11));
    let dx = if point.x.raw() < min.x.raw() {
        i64::from(min.x.raw()) - i64::from(point.x.raw())
    } else if point.x.raw() > max.x.raw() {
        i64::from(point.x.raw()) - i64::from(max.x.raw())
    } else {
        0
    };
    let dy = if point.y.raw() < min.y.raw() {
        i64::from(min.y.raw()) - i64::from(point.y.raw())
    } else if point.y.raw() > max.y.raw() {
        i64::from(point.y.raw()) - i64::from(max.y.raw())
    } else {
        0
    };
    (dx * dx + dy * dy).isqrt()
}

#[test]
fn a_tile_path_keeps_the_agent_radius_from_a_solid_block() {
    let map = block_map();
    let radius = Fx::from_int(2);
    let mesh = tile_mesh_with_radius(
        &map,
        TileCoord { x: 0, y: 0 },
        TileCoord { x: 19, y: 19 },
        radius,
    )
    .unwrap();
    let start = Vec2Fx::new(Fx::from_int(2), Fx::from_int(2));
    let goal = Vec2Fx::new(Fx::from_int(17), Fx::from_int(17));
    let path = mesh
        .find_path(start, goal, NavLimits { max_nodes: 200 })
        .unwrap();
    assert!(path.complete);
    for pair in path.points.windows(2) {
        for step in 0..=20 {
            let t = Fx(step * 65536 / 20);
            let x = pair[0].x.add(pair[1].x.sub(pair[0].x).mul(t));
            let y = pair[0].y.add(pair[1].y.sub(pair[0].y).mul(t));
            let sample = Vec2Fx::new(x, y);
            assert!(
                distance_to_block(sample) >= i64::from(radius.raw()),
                "sample {sample:?} is too close to the block"
            );
        }
    }
}

#[test]
fn a_zero_radius_tile_mesh_matches_the_plain_builder() {
    let map = block_map();
    let min = TileCoord { x: 0, y: 0 };
    let max = TileCoord { x: 19, y: 19 };
    assert_eq!(
        tile_mesh(&map, min, max).unwrap(),
        tile_mesh_with_radius(&map, min, max, Fx::ZERO).unwrap()
    );
}

#[test]
fn a_radius_that_closes_a_corridor_is_rejected() {
    let mut map = TileMap::new(1, 1, empty);
    for y in 0..5 {
        map.set(
            solid(2, y),
            Tile {
                id: 1,
                solid: true,
                opaque: true,
            },
        );
        map.set(
            solid(4, y),
            Tile {
                id: 1,
                solid: true,
                opaque: true,
            },
        );
    }
    assert_eq!(
        tile_mesh_with_radius(
            &map,
            TileCoord { x: 0, y: 0 },
            TileCoord { x: 6, y: 4 },
            Fx::from_int(2)
        ),
        Err(NavError::RadiusTooLarge)
    );
}

#[test]
fn a_fully_solid_tile_region_has_no_boundary() {
    let mut map = TileMap::new(1, 1, empty);
    for y in 0..3 {
        for x in 0..3 {
            map.set(
                solid(x, y),
                Tile {
                    id: 1,
                    solid: true,
                    opaque: true,
                },
            );
        }
    }
    assert_eq!(
        tile_mesh_with_radius(
            &map,
            TileCoord { x: 0, y: 0 },
            TileCoord { x: 2, y: 2 },
            Fx::ONE
        ),
        Err(NavError::Empty)
    );
}
