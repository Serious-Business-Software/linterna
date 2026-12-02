use fixed::{CHUNK_SHIFT, Fx, Vec2Fx, WorldPos};
use game::StateHasher;
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, WorldAabb, sweep_aabb};

const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn generate(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn assert_frame(map: &TileMap, bounds: WorldAabb, min: [i64; 2], max: [i64; 2], hash: &str) {
    let to_raw = |pos: WorldPos| {
        std::array::from_fn::<_, 2, _>(|axis| {
            (i64::from(pos.chunk[axis]) << CHUNK_SHIFT) + i64::from(pos.local[axis].raw())
        })
    };
    assert_eq!(to_raw(bounds.min()), min);
    assert_eq!(to_raw(bounds.max()), max);
    let mut hasher = StateHasher::new();
    map.hash(&mut hasher);
    hasher.write_pos(bounds.min());
    hasher.write_pos(bounds.max());
    assert_eq!(hasher.finish().to_hex(), hash);
}

#[test]
fn box_slides_past_the_wall() {
    for (order, warm) in [([0, 1, 2], false), ([2, 1, 0], true)] {
        let mut map = TileMap::new(7, 1, generate);
        if warm {
            for x in -34..=34 {
                map.chunk(ChunkCoord { x, y: 0 }).unwrap();
            }
        }
        for y in order {
            map.set(TileCoord { x: 2, y }, WALL);
        }

        let mut hasher = StateHasher::new();
        map.hash(&mut hasher);
        assert_eq!(hasher.finish().to_hex(), "d3ef91ae4b5faaf5");
        let mut bounds = WorldAabb::new(
            WorldPos::from_units(Fx(16384), Fx(16384)),
            WorldPos::from_units(Fx(49152), Fx(49152)),
        )
        .unwrap();
        assert_frame(
            &map,
            bounds,
            [16384, 16384],
            [49152, 49152],
            "a790e414deea4d26",
        );
        for ((dx, dy), min, max, blocked, hash) in [
            (
                (3, 1),
                [98304, 81920],
                [131072, 114688],
                [true, false],
                "fe738fd20bec11b4",
            ),
            (
                (1, 1),
                [98304, 147456],
                [131072, 180224],
                [true, false],
                "9edb04d9a7408aeb",
            ),
            (
                (0, 1),
                [98304, 212992],
                [131072, 245760],
                [false, false],
                "5a05cb9a75b1e041",
            ),
            (
                (1, 0),
                [163840, 212992],
                [196608, 245760],
                [false, false],
                "6e0a9d5dab161b11",
            ),
        ] {
            let result = sweep_aabb(
                &map,
                bounds,
                Vec2Fx::new(Fx::from_int(dx), Fx::from_int(dy)),
            )
            .unwrap();
            bounds = result.bounds;
            assert_eq!(result.blocked, blocked);
            assert_frame(&map, bounds, min, max, hash);
        }
    }
}
