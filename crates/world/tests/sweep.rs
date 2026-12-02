use fixed::{CHUNK_SHIFT, Fx, Vec2Fx, WorldPos};
use world::{Chunk, ChunkCoord, QueryError, Tile, TileCoord, TileMap, WorldAabb, sweep_aabb};

const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn delta(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn unit_box(x: i32, y: i32) -> WorldAabb {
    WorldAabb::new(pos(x, y), pos(x + 1, y + 1)).unwrap()
}

fn generate(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn walls(cells: &[(i32, i32)]) -> TileMap {
    let mut map = TileMap::new(7, 1, generate);
    for &(x, y) in cells {
        map.set(TileCoord { x, y }, WALL);
    }
    map
}

#[test]
fn full_speed_does_not_tunnel() {
    for (start, speed, wall, stop) in [(-32, 64, 20, 19), (32, -64, -20, -19)] {
        let map = walls(&[(wall, 0)]);
        let hit = sweep_aabb(&map, unit_box(start, 0), delta(speed, 0)).unwrap();
        assert_eq!(hit.bounds, unit_box(stop, 0));
        assert_eq!(hit.blocked, [true, false]);
    }

    let map = walls(&[(2, 0)]);
    let contact = sweep_aabb(&map, unit_box(0, 0), delta(1, 0)).unwrap();
    assert_eq!(contact.bounds, unit_box(1, 0));
    assert_eq!(contact.blocked, [true, false]);
    let graze = sweep_aabb(&map, unit_box(0, 0), delta(1, 1)).unwrap();
    assert_eq!(graze.bounds, unit_box(1, 1));
    assert_eq!(graze.blocked, [false, false]);
}

#[test]
fn touches_corners_and_second_walls() {
    let map = walls(&[(2, 1)]);
    for (x, y, stop_x, stop_y, blocked) in [
        (-1, 0, 0, 1, [false, false]),
        (0, 1, 1, 2, [false, false]),
        (1, 0, 1, 1, [true, false]),
    ] {
        let hit = sweep_aabb(&map, unit_box(1, 1), delta(x, y)).unwrap();
        assert_eq!(hit.bounds, unit_box(stop_x, stop_y));
        assert_eq!(hit.blocked, blocked);
    }

    let corner = sweep_aabb(&walls(&[(2, 1), (1, 2)]), unit_box(0, 0), delta(2, 2)).unwrap();
    assert_eq!(corner.bounds, unit_box(1, 1));
    assert_eq!(corner.blocked, [true, true]);
    let second = sweep_aabb(&walls(&[(2, 0), (1, 3)]), unit_box(0, 0), delta(4, 3)).unwrap();
    assert_eq!(second.bounds, unit_box(1, 2));
    assert_eq!(second.blocked, [true, true]);
}

#[test]
fn invalid_sweeps_return_errors() {
    let inside = sweep_aabb(&walls(&[(0, 0)]), unit_box(0, 0), Vec2Fx::ZERO);
    assert_eq!(inside.err(), Some(QueryError::InitialOverlap));

    let map = walls(&[]);
    for sign in [-1, 1] {
        let too_far = Fx(sign * (Fx::from_int(64).raw() + 1));
        assert_eq!(
            sweep_aabb(&map, unit_box(0, 0), Vec2Fx::new(too_far, Fx::ZERO)).err(),
            Some(QueryError::SweepLimit)
        );
    }
    let oversized = WorldAabb::new(pos(0, 0), pos(17, 1)).unwrap();
    assert_eq!(
        sweep_aabb(&map, oversized, Vec2Fx::ZERO).err(),
        Some(QueryError::BoxLimit)
    );

    let edge = (i64::from(i32::MAX) + 1) * i64::from(Fx::ONE.raw());
    let raw_pos = |x: i64, y: Fx| WorldPos {
        chunk: [(x >> CHUNK_SHIFT) as i32, 0],
        local: [Fx((x & ((1 << CHUNK_SHIFT) - 1)) as i32), y],
    };
    let at_edge = WorldAabb::new(raw_pos(edge - 65536, Fx::ZERO), raw_pos(edge, Fx::ONE)).unwrap();
    assert_eq!(
        sweep_aabb(&map, at_edge, delta(1, 0)).err(),
        Some(QueryError::OutOfRange)
    );
}
