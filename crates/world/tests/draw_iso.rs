use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SpriteId};
use world::{
    Chunk, ChunkCoord, DrawError, IsoArt, IsoBox, IsoDraw, IsoGrid, Tile, TileCoord, TileDrawIds,
    TileMap, TileSheet, draw_iso_tiles, iso_tile_sprite, push_iso_sorted,
};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 0, 0, 32, 16)],
    sprites: &[AtlasSprite::new("iso", 0, 1)],
};
const ISO: SpriteId = SpriteId::new(&ATLAS, 0);

fn grid() -> IsoGrid {
    IsoGrid::new(Fx::from_int(2), Fx::ONE)
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

/// A position from eighths of a unit.
fn pos(x8: i32, y8: i32) -> WorldPos {
    WorldPos::from_units(Fx::ratio(x8, 8), Fx::ratio(y8, 8))
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn tile(id: u16) -> Tile {
    Tile { id, ..Tile::EMPTY }
}

/// Floor everywhere, a wall at (1, 1) and nothing at (2, 0).
fn map() -> TileMap {
    let ids = [1, 1, 0, 1, 2, 1, 1, 1, 1];
    TileMap::from_grid(0, 0, empty, 3, &ids.map(tile))
}

fn sheet() -> TileSheet {
    TileSheet {
        sprite: ISO,
        layer: 2,
        ids: TileDrawIds::new(at(0, 0), [3, 3], 100).unwrap(),
    }
}

fn art(tile: Tile) -> Option<IsoArt> {
    match tile.id {
        1 => Some(IsoArt::flat(0)),
        2 => Some(IsoArt {
            frame: 4,
            rise: Fx::ONE,
        }),
        _ => None,
    }
}

fn sprite(center: WorldPos, half8: [i32; 2], frame: u16) -> DrawItem {
    DrawItem::Sprite {
        center,
        half: Vec2Fx::new(Fx::ratio(half8[0], 8), Fx::ratio(half8[1], 8)),
        sprite: ISO,
        frame,
        flip_x: false,
        tint: Color::White,
        layer: 2,
    }
}

#[test]
fn tiles_draw_back_to_front_as_diamond_sprites() {
    let mut out = DrawList::default();
    draw_iso_tiles(&map(), grid(), at(0, 0), at(2, 2), &sheet(), art, &mut out).unwrap();
    let ids: Vec<u32> = out.items().iter().map(|item| item.0).collect();
    assert_eq!(ids, vec![100, 103, 101, 106, 104, 107, 105, 108]);
    assert!(out.items().iter().all(|item| item.1));
    assert_eq!(out.items()[0].2, sprite(pos(0, -4), [8, 4], 0));
    // The wall's sprite is one unit taller, its bottom still on the diamond's bottom corner.
    assert_eq!(out.items()[4].2, sprite(pos(0, -8), [8, 8], 4));
    assert_eq!(
        iso_tile_sprite(grid(), at(1, 1), IsoArt::flat(4), ISO, 2),
        sprite(pos(0, -12), [8, 4], 4)
    );
}

#[test]
fn bad_rectangles_draw_nothing() {
    let mut out = DrawList::default();
    let draw =
        |min, max, out: &mut DrawList| draw_iso_tiles(&map(), grid(), min, max, &sheet(), art, out);
    assert_eq!(
        draw(at(2, 0), at(1, 2), &mut out),
        Err(DrawError::InvalidBounds)
    );
    assert_eq!(
        draw(at(0, 0), at(3, 2), &mut out),
        Err(DrawError::UnreservedTiles)
    );
    assert!(out.items().is_empty());
}

#[test]
fn a_sprite_stands_on_its_feet() {
    let grid = grid();
    assert_eq!(
        grid.standing_center(pos(4, 4), Fx::ZERO, Fx::ratio(3, 4)),
        pos(0, 2)
    );
    assert_eq!(
        grid.standing_center(pos(4, 4), Fx::ONE, Fx::ratio(3, 4)),
        pos(0, 10)
    );
}

#[test]
fn units_and_blocks_push_in_depth_order() {
    let grid = grid();
    let block = |x, y, id| IsoDraw {
        space: IsoBox::tile(at(x, y), Fx::ZERO, Fx::ONE),
        id,
        snap: true,
        item: iso_tile_sprite(
            grid,
            at(x, y),
            IsoArt {
                frame: 4,
                rise: Fx::ONE,
            },
            ISO,
            2,
        ),
    };
    let feet = pos(12, 4);
    let unit = IsoDraw {
        space: IsoBox::point(feet, Fx::ZERO, Fx::ratio(3, 2)),
        id: 7,
        snap: false,
        item: DrawItem::Circle {
            center: grid.standing_center(feet, Fx::ZERO, Fx::ratio(1, 2)),
            radius: Fx::ratio(1, 2),
            color: Color::Red,
        },
    };
    let mut out = DrawList::default();
    push_iso_sorted(
        grid,
        vec![block(2, 0, 8), unit.clone(), block(0, 0, 9)],
        &mut out,
    );
    let pushed: Vec<(u32, bool)> = out.items().iter().map(|item| (item.0, item.1)).collect();
    assert_eq!(pushed, vec![(9, true), (7, false), (8, true)]);
    assert_eq!(out.items()[1].2, unit.item);
}
