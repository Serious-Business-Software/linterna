//! Chunks streamed by `Residency` into a `TileBase` draw exactly what live generation draws, across chunk edges on
//! both sides of the origin, far from it, and again after eviction.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawList};
use std::collections::BTreeMap;
use std::sync::Arc;
use world::stream::{Focus, FocusId, Residency, StreamConfig};
use world::{
    CHUNK_SIZE, Chunk, ChunkCoord, Tile, TileBase, TileCoord, TileDrawIds, TileMap,
    draw_tiles_in_view,
};

const FAR: i32 = 1_000_000;

/// Every tile's id depends on its global position, so a missing, stale or misplaced chunk changes the drawing.
fn pattern(_: u32, chunk: ChunkCoord) -> Chunk {
    let size = CHUNK_SIZE as i32;
    let mut out = Chunk::filled(Tile::EMPTY);
    for x in 0..CHUNK_SIZE as u8 {
        for y in 0..CHUNK_SIZE as u8 {
            let at = [chunk.x * size + i32::from(x), chunk.y * size + i32::from(y)];
            let id = (at[0] * 7 + at[1] * 3).rem_euclid(5) as u16;
            out.set(
                [x, y],
                Tile {
                    id,
                    solid: false,
                    opaque: false,
                },
            );
        }
    }
    out
}

/// Marks a chunk the stream should have supplied but did not.
fn missing(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile {
        id: 99,
        solid: false,
        opaque: false,
    })
}

fn paint(tile: Tile) -> Option<Color> {
    match tile.id {
        0 => None,
        1 => Some(Color::Red),
        2 => Some(Color::Blue),
        3 => Some(Color::Cyan),
        4 => Some(Color::Yellow),
        _ => Some(Color::Pink),
    }
}

fn drawn(map: &TileMap, at: WorldPos) -> DrawList {
    let ids = TileDrawIds::new(
        TileCoord {
            x: -FAR - 100,
            y: -40,
        },
        [2 * FAR as u32 + 200, 80],
        1,
    )
    .unwrap();
    let half = Vec2Fx::new(Fx::from_int(15), Fx::from_int(9));
    let min = at.offset(Vec2Fx::new(-half.x, -half.y));
    let mut out = DrawList::default();
    draw_tiles_in_view(map, [min, at.offset(half)], &ids, paint, &mut out).unwrap();
    out
}

#[test]
fn streamed_chunks_draw_the_same_tiles_as_live_generation() {
    let live = TileMap::new(0, 1, pattern);
    let mut residency = Residency::new(StreamConfig {
        max_focuses: 1,
        max_resident: 9,
        min_load: 1,
        bounds: None,
    })
    .unwrap();
    let mut chunks: BTreeMap<ChunkCoord, Chunk> = BTreeMap::new();
    let mut evicted = 0;
    let route = [0, 15, 16, 17, 0, -1, -16, -17, FAR, FAR + 16, -FAR, 0];
    for x in route {
        let at = TileCoord { x, y: 0 }.center();
        let focus = Focus {
            at,
            load: 1,
            keep: 1,
        };
        let plan = residency
            .plan(&BTreeMap::from([(FocusId(0), focus)]))
            .unwrap();
        evicted += plan.unloaded.len();
        for chunk in &plan.unloaded {
            assert!(chunks.remove(chunk).is_some(), "{chunk:?} was not loaded");
        }
        for &chunk in &plan.loaded {
            chunks.insert(chunk, pattern(0, chunk));
        }
        residency.commit(plan).unwrap();
        assert_eq!(chunks.len(), 9, "the stream stays bounded at x = {x}");

        let base = Arc::new(TileBase::new(chunks.clone()).unwrap());
        let streamed = TileMap::new(0, 1, missing).with_base(base).unwrap();
        let expected = drawn(&live, at);
        assert!(!expected.items().is_empty());
        assert_eq!(drawn(&streamed, at).items(), expected.items(), "at x = {x}");
    }
    assert!(evicted > 9, "the route must evict and reload chunks");
}
