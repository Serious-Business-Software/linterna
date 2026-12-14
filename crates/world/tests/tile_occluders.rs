//! Merging solid tile runs into minimal occluder edges (`world::draw_tile_occluders`).

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{DrawItem, DrawList, OccluderShape};
use world::{
    Chunk, ChunkCoord, DrawError, Tile, TileCoord, TileMap, draw_tile_occluders,
    draw_tile_occluders_where, tile_occluder_segments,
};

fn empty_map() -> TileMap {
    fn generate(_: u32, _: ChunkCoord) -> Chunk {
        Chunk::filled(Tile::EMPTY)
    }
    TileMap::new(1, 1, generate)
}

fn solid() -> Tile {
    Tile {
        id: 1,
        solid: true,
        opaque: true,
    }
}

fn glass_wall() -> Tile {
    Tile {
        id: 2,
        solid: true,
        opaque: false,
    }
}

fn vec2(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn twenty_tile_wall_merges_into_four_edges_not_eighty() {
    let mut map = empty_map();
    for x in 0..20 {
        map.set(TileCoord { x, y: 0 }, solid());
    }
    let min = TileCoord { x: -1, y: -1 };
    let max = TileCoord { x: 20, y: 1 };
    let (origin, segments) = tile_occluder_segments(&map, min, max).unwrap();
    assert_eq!(
        origin,
        WorldPos::from_units(Fx::from_int(-1), Fx::from_int(-1))
    );
    assert_eq!(
        segments.len(),
        4,
        "20 solid tiles in a row should merge to 4 outer edges, got {segments:?}"
    );
    // Wall spans [0..20] x [0..1] in world coords, which is [1..21] x [1..2] relative to (-1, -1).
    assert!(segments.contains(&[vec2(1, 1), vec2(21, 1)]));
    assert!(segments.contains(&[vec2(1, 2), vec2(21, 2)]));
    assert!(segments.contains(&[vec2(1, 1), vec2(1, 2)]));
    assert!(segments.contains(&[vec2(21, 1), vec2(21, 2)]));
}

#[test]
fn solid_block_omits_interior_seams_and_hollow_room_has_eight_edges() {
    let mut block = empty_map();
    for y in 0..3 {
        for x in 0..4 {
            block.set(TileCoord { x, y }, solid());
        }
    }
    let (_, block_edges) =
        tile_occluder_segments(&block, TileCoord { x: 0, y: 0 }, TileCoord { x: 3, y: 2 }).unwrap();
    assert_eq!(block_edges.len(), 4, "solid 4x3 block has 4 merged edges");

    // A 5x5 hollow room (border solid, 3x3 interior empty) has 4 outer + 4 inner = 8 edges.
    let mut room = empty_map();
    for y in 0..5 {
        for x in 0..5 {
            if x == 0 || x == 4 || y == 0 || y == 4 {
                room.set(TileCoord { x, y }, solid());
            }
        }
    }
    let (_, room_edges) =
        tile_occluder_segments(&room, TileCoord { x: 0, y: 0 }, TileCoord { x: 4, y: 4 }).unwrap();
    assert_eq!(
        room_edges.len(),
        8,
        "hollow 5x5 room has 8 merged edges: {room_edges:?}"
    );
}

#[test]
fn draw_tile_occluders_pushes_one_item_or_none_when_empty_and_respects_predicate() {
    let mut map = empty_map();
    let min = TileCoord { x: -3, y: -2 };
    let max = TileCoord { x: 3, y: 2 };

    let mut empty = DrawList::default();
    draw_tile_occluders(&map, min, max, 50, &mut empty).unwrap();
    assert!(empty.items().is_empty(), "empty map emits no occluder item");

    map.set(TileCoord { x: 0, y: 0 }, solid());
    map.set(TileCoord { x: 1, y: 0 }, glass_wall());

    let mut solid_list = DrawList::default();
    draw_tile_occluders(&map, min, max, 50, &mut solid_list).unwrap();
    assert_eq!(solid_list.items().len(), 1);
    let (id, snap, item) = &solid_list.items()[0];
    assert_eq!((*id, *snap), (50, true));
    let DrawItem::Occluder {
        shape: OccluderShape::Segments(segs),
        ..
    } = item
    else {
        panic!("expected DrawItem::Occluder with Segments, got {item:?}");
    };
    assert_eq!(segs.len(), 4, "two adjacent solid tiles merge to 4 edges");

    let mut opaque_list = DrawList::default();
    draw_tile_occluders_where(&map, min, max, 51, |t| t.opaque, &mut opaque_list).unwrap();
    let DrawItem::Occluder {
        shape: OccluderShape::Segments(opaque_segs),
        ..
    } = &opaque_list.items()[0].2
    else {
        panic!("expected Segments");
    };
    // Only tile (0, 0) is opaque: [3..4] x [2..3] relative to (-3, -2).
    assert_eq!(opaque_segs.len(), 4);
    assert!(opaque_segs.contains(&[vec2(3, 2), vec2(4, 2)]));
}

#[test]
fn invalid_and_oversized_bounds_return_error() {
    let map = empty_map();
    let err = tile_occluder_segments(&map, TileCoord { x: 5, y: 0 }, TileCoord { x: 4, y: 0 });
    assert_eq!(err, Err(DrawError::InvalidBounds));

    let too_wide = tile_occluder_segments(
        &map,
        TileCoord { x: 0, y: 0 },
        TileCoord { x: 40_000, y: 0 },
    );
    assert_eq!(too_wide, Err(DrawError::InvalidBounds));
}
