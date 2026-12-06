use fixed::{CHUNK_SHIFT, Fx, WorldPos};
use world::{
    Chunk, ChunkCoord, QueryError, RayHit, Tile, TileCoord, TileMap, line_of_sight, raycast,
};

const UNIT: i64 = 1 << 16;
const POS_CHUNK: i64 = 1 << CHUNK_SHIFT;
const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn raw(x: i64, y: i64) -> WorldPos {
    let values = [x, y];
    WorldPos {
        chunk: values.map(|v| v.div_euclid(POS_CHUNK) as i32),
        local: values.map(|v| Fx(v.rem_euclid(POS_CHUNK) as i32)),
    }
}

fn generate(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn hit(x: i32, y: i32, distance: i32) -> Option<RayHit> {
    Some(RayHit {
        tile: TileCoord { x, y },
        distance: Fx(distance),
    })
}

fn assert_sight(map: &TileMap, start: WorldPos, end: WorldPos, visible: bool) {
    assert_eq!(line_of_sight(map, start, end), Ok(visible));
    assert_eq!(line_of_sight(map, end, start), Ok(visible));
}

#[test]
fn ray_and_sight_use_different_flags() {
    let mut map = TileMap::new(7, 1, generate);
    let opaque = TileCoord { x: 1, y: 0 };
    map.set(
        opaque,
        Tile {
            solid: false,
            ..WALL
        },
    );
    map.set(
        TileCoord { x: 3, y: 0 },
        Tile {
            opaque: false,
            ..WALL
        },
    );
    let start = raw(UNIT / 2, UNIT / 2);
    let end = raw(9 * UNIT / 2, UNIT / 2);
    assert_eq!(raycast(&map, start, end), Ok(hit(3, 0, 163840)));
    assert_sight(&map, start, end, false);

    map.set(opaque, Tile::EMPTY);
    assert_sight(&map, start, end, true);

    map.set(TileCoord { x: -17, y: 0 }, WALL);
    let start = raw(-29 * UNIT / 2, UNIT / 2);
    let end = raw(-37 * UNIT / 2, UNIT / 2);
    assert_eq!(raycast(&map, start, end), Ok(hit(-17, 0, 98304)));
}

#[test]
fn boundary_events_include_all_touched_cells() {
    let mut map = TileMap::new(7, 1, generate);
    map.set(TileCoord { x: 0, y: 1 }, WALL);
    map.set(TileCoord { x: 1, y: 0 }, WALL);
    let start = raw(UNIT / 2, UNIT / 2);
    let end = raw(5 * UNIT / 2, 5 * UNIT / 2);
    assert_eq!(raycast(&map, start, end), Ok(hit(0, 1, 46340)));
    assert_sight(&map, start, end, false);

    map.set(TileCoord { x: 1, y: 0 }, Tile::EMPTY);
    let start = raw(UNIT, UNIT / 2);
    let end = raw(UNIT, UNIT);
    assert_eq!(raycast(&map, start, end), Ok(hit(0, 1, 32768)));
    assert_sight(&map, start, end, false);

    let inside = raw(UNIT / 2, 3 * UNIT / 2);
    assert_eq!(raycast(&map, inside, inside), Ok(hit(0, 1, 0)));
    assert_sight(&map, inside, inside, false);
    assert_eq!(raycast(&map, start, start), Ok(None));
    assert_sight(&map, start, start, true);
}

#[test]
fn ray_limits_and_outer_edges_are_explicit() {
    let mut map = TileMap::new(7, 1, generate);
    let start = raw(UNIT / 2, UNIT / 2);
    let limit = 1024 * UNIT + UNIT / 2;
    assert_eq!(raycast(&map, start, raw(limit, UNIT / 2)), Ok(None));
    assert_eq!(
        raycast(&map, start, raw(limit + 1, UNIT / 2)),
        Err(QueryError::RayLimit)
    );

    map.set(TileCoord { x: i32::MAX, y: 0 }, WALL);
    let edge = (i64::from(i32::MAX) + 1) * UNIT;
    let on_edge = raw(edge, UNIT / 2);
    assert_eq!(raycast(&map, on_edge, on_edge), Ok(hit(i32::MAX, 0, 0)));
    assert_eq!(
        raycast(&map, on_edge, raw(edge + 1, UNIT / 2)),
        Err(QueryError::OutOfRange)
    );
}
