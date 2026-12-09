use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SpriteId};
use world::{
    Chunk, ChunkCoord, DrawError, Hex, HexArt, HexGrid, HexOffset, HexOrientation, Tile, TileCoord,
    TileDrawIds, TileMap, TileSheet, draw_hex_tiles, hex_tile_sprite,
};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 0, 0, 28, 32)],
    sprites: &[AtlasSprite::new("hex", 0, 1)],
};
const HEX: SpriteId = SpriteId::new(&ATLAS, 0);

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

/// Three columns and two rows of grass (1), with a tree (2) at column 1, row 1.
fn map() -> TileMap {
    let ids: [u16; 6] = [1, 1, 1, 1, 2, 1];
    TileMap::from_grid(0, 0, empty, 3, &ids.map(|id| Tile { id, ..Tile::EMPTY }))
}

fn sheet() -> TileSheet {
    TileSheet {
        sprite: HEX,
        layer: 1,
        ids: TileDrawIds::new(at(0, 0), [3, 2], 100).unwrap(),
    }
}

fn art(tile: Tile) -> Option<HexArt> {
    match tile.id {
        1 => Some(HexArt::flat(0)),
        2 => Some(HexArt {
            frame: 3,
            rise: Fx::from_int(16),
        }),
        _ => None,
    }
}

fn sprite(center: WorldPos, half: [i32; 2], frame: u16) -> DrawItem {
    DrawItem::Sprite {
        center,
        half: Vec2Fx::new(Fx::from_int(half[0]), Fx::from_int(half[1])),
        sprite: HEX,
        frame,
        flip_x: false,
        tint: Color::White,
        layer: 1,
    }
}

fn ids(out: &DrawList) -> Vec<u32> {
    out.items().iter().map(|item| item.0).collect()
}

#[test]
fn pointy_rows_draw_top_down_and_left_to_right() {
    let grid = HexGrid::new(
        HexOrientation::PointyTop,
        HexOffset::Odd,
        Fx::from_int(28),
        Fx::from_int(32),
    );
    let mut out = DrawList::default();
    draw_hex_tiles(&map(), grid, at(0, 0), at(2, 1), &sheet(), art, &mut out).unwrap();
    assert_eq!(ids(&out), vec![100, 101, 102, 103, 104, 105]);
    assert_eq!(out.items()[0].2, sprite(pos(0, 0), [14, 16], 0));
    // Row 1 is odd, so pushed half a cell right; the tree rises 16 above its cell.
    assert_eq!(out.items()[4].2, sprite(pos(42, -16), [14, 24], 3));
    assert_eq!(
        hex_tile_sprite(grid, Hex::new(1, 1), HexArt::flat(5), HEX, 1),
        sprite(pos(42, -24), [14, 16], 5)
    );
}

#[test]
fn flat_columns_that_sit_higher_draw_first() {
    let grid = HexGrid::new(
        HexOrientation::FlatTop,
        HexOffset::Even,
        Fx::from_int(32),
        Fx::from_int(28),
    );
    let mut out = DrawList::default();
    draw_hex_tiles(&map(), grid, at(0, 0), at(2, 1), &sheet(), art, &mut out).unwrap();
    // Even columns are pushed down, so odd column 1 sits half a cell higher in each row.
    assert_eq!(ids(&out), vec![101, 100, 102, 104, 103, 105]);
    assert_eq!(out.items()[0].2, sprite(pos(24, 14), [16, 14], 0));
}

#[test]
fn bad_rectangles_draw_nothing() {
    let grid = HexGrid::new(
        HexOrientation::PointyTop,
        HexOffset::Even,
        Fx::from_int(28),
        Fx::from_int(32),
    );
    let mut out = DrawList::default();
    let mut draw = |min, max| draw_hex_tiles(&map(), grid, min, max, &sheet(), art, &mut out);
    assert_eq!(draw(at(1, 1), at(0, 1)), Err(DrawError::InvalidBounds));
    assert_eq!(draw(at(0, 0), at(2, 2)), Err(DrawError::UnreservedTiles));
    assert!(out.items().is_empty());
}
