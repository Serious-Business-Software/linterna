use fixed::{CHUNK_SHIFT, Fx, WorldPos};
use world::{Chunk, ChunkCoord, QueryError, Tile, TileCoord, TileMap, WorldAabb, overlaps_solid};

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

#[test]
fn box_overlap_includes_touching_at_far_coordinates() {
    let x = ((1_i64 << 30) + 15) * UNIT + UNIT / 2;
    let min = raw(x, -UNIT / 2);
    let max = raw(x + UNIT, UNIT / 2);
    let bounds = WorldAabb::new(min, max).unwrap();
    let touching = WorldAabb::new(max, raw(x + 2 * UNIT, 3 * UNIT / 2)).unwrap();
    let separated = WorldAabb::new(raw(x + UNIT + 1, UNIT / 2), touching.max()).unwrap();
    assert!(bounds.overlaps(&touching));
    assert!(!bounds.overlaps(&separated));

    let noncanonical = WorldPos {
        chunk: [min.chunk[0] + 1, min.chunk[1] + 1],
        local: min.local.map(|v| Fx(v.raw() - POS_CHUNK as i32)),
    };
    let normalized = WorldAabb::new(noncanonical, max).unwrap();
    assert_eq!(normalized, bounds);
    assert_eq!((normalized.min(), normalized.max()), (min, max));
}

#[test]
fn tile_overlap_requires_area_and_solidity() {
    let mut map = TileMap::new(7, 1, generate);
    map.set(TileCoord { x: 2, y: 0 }, WALL);
    map.set(
        TileCoord { x: 0, y: 0 },
        Tile {
            solid: false,
            ..WALL
        },
    );
    for (left, right, expected) in [
        (UNIT, 2 * UNIT, false),
        (UNIT, 2 * UNIT + 1, true),
        (0, UNIT, false),
    ] {
        let bounds = WorldAabb::new(raw(left, 0), raw(right, UNIT)).unwrap();
        assert_eq!(overlaps_solid(&map, bounds), Ok(expected));
    }

    map.set(TileCoord { x: i32::MAX, y: 0 }, WALL);
    let edge = (i64::from(i32::MAX) + 1) * UNIT;
    let last = WorldAabb::new(raw(edge - UNIT, 0), raw(edge, UNIT)).unwrap();
    assert_eq!(overlaps_solid(&map, last), Ok(true));
    assert_eq!(
        WorldAabb::new(raw(0, 0), raw(0, UNIT)),
        Err(QueryError::InvalidBounds)
    );
    assert_eq!(
        WorldAabb::new(raw(edge - UNIT, 0), raw(edge + 1, UNIT)),
        Err(QueryError::OutOfRange)
    );
    let oversized = WorldAabb::new(raw(0, 0), raw(17 * UNIT, UNIT)).unwrap();
    assert_eq!(overlaps_solid(&map, oversized), Err(QueryError::BoxLimit));
}
