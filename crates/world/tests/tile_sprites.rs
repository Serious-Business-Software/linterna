//! Tile maps drawn from a sprite sheet: fixed frames, sixteen edge variants picked from the four neighbours and
//! the 47 blob variants from all eight, each sprite filling its cell with the cell's reserved draw id.

use fixed::{Fx, Vec2Fx};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SpriteId};
use world::{
    Chunk, ChunkCoord, DrawError, Tile, TileArt, TileCoord, TileDrawIds, TileMap, TileSheet,
    blob_index, draw_cell_sprites, draw_tile_sprites, tile_frame,
};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 0, 0, 16, 16)],
    sprites: &[AtlasSprite::new("ground", 0, 1)],
};
const GROUND: SpriteId = SpriteId::new(&ATLAS, 0);

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn sheet(layer: i8) -> TileSheet {
    TileSheet {
        sprite: GROUND,
        layer,
        ids: TileDrawIds::new(at(0, 0), [4, 3], 500).unwrap(),
    }
}

const SOIL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};
const LEDGE: Tile = Tile {
    id: 2,
    solid: false,
    opaque: false,
};

/// Rows from the top down, `y` pointing up: `#` soil, `=` a ledge.
fn map(rows: &[&str]) -> TileMap {
    let mut map = TileMap::new(0, 0, empty);
    for (row, line) in rows.iter().enumerate() {
        for (x, ch) in line.chars().enumerate() {
            let tile = match ch {
                '#' => SOIL,
                '=' => LEDGE,
                _ => continue,
            };
            map.set(at(x as i32, (rows.len() - 1 - row) as i32), tile);
        }
    }
    map
}

fn frames(list: &DrawList) -> Vec<(u32, u16)> {
    list.items()
        .iter()
        .map(|(id, _, item)| match item {
            DrawItem::Sprite { frame, .. } => (*id, *frame),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn edge_frames_follow_the_four_neighbours_as_seen_on_screen() {
    let solid = |c: TileCoord| c == at(0, 1) || c == at(1, 0);
    // Bits: 1 above, 2 right, 4 below, 8 left.
    assert_eq!(tile_frame(TileArt::Edge(20), at(0, 0), solid), 20 + 1 + 2);
    assert_eq!(tile_frame(TileArt::Edge(0), at(5, 5), |_| true), 15);
    assert_eq!(tile_frame(TileArt::Edge(0), at(5, 5), |_| false), 0);
    assert_eq!(tile_frame(TileArt::Frame(9), at(0, 0), |_| true), 9);
    let below_left = |c: TileCoord| c == at(0, -1) || c == at(-1, 0);
    assert_eq!(tile_frame(TileArt::Edge(0), at(0, 0), below_left), 4 + 8);
}

#[test]
fn blob_frames_count_diagonals_only_between_two_sides() {
    let all = tile_frame(TileArt::Blob(100), at(0, 0), |_| true);
    assert_eq!(all, 100 + u16::from(blob_index(255)));
    let corner_only = |c: TileCoord| c == at(1, 1);
    assert_eq!(
        tile_frame(TileArt::Blob(0), at(0, 0), corner_only),
        u16::from(blob_index(0))
    );
    let up_right = |c: TileCoord| [at(0, 1), at(1, 1), at(1, 0)].contains(&c);
    assert_eq!(
        tile_frame(TileArt::Blob(0), at(0, 0), up_right),
        u16::from(blob_index(1 | 2 | 4))
    );
}

#[test]
fn a_map_draws_autotiled_sprites_that_fill_their_cells() {
    let m = map(&["#...", "##=.", "####"]);
    let mut out = DrawList::default();
    let art = |t: Tile| match t.id {
        1 => Some(TileArt::Edge(0)),
        2 => Some(TileArt::Frame(16)),
        _ => None,
    };
    let joins = |a: Tile, b: Tile| a.id == 1 && b.id == 1;
    draw_tile_sprites(&m, at(0, 0), at(3, 2), &sheet(-2), art, joins, &mut out).unwrap();
    assert_eq!(
        frames(&out),
        [
            (500, 1 | 2),
            (501, 1 | 2 | 8),
            (502, 2 | 8),
            (503, 8),
            (504, 1 | 2 | 4),
            (505, 4 | 8),
            (506, 16),
            (508, 4),
        ]
    );
    let (_, snap, item) = &out.items()[1];
    assert!(*snap);
    let DrawItem::Sprite {
        center,
        half,
        sprite,
        tint,
        layer,
        flip_x,
        ..
    } = item
    else {
        unreachable!()
    };
    assert_eq!(*center, at(1, 0).center());
    assert_eq!(
        *half,
        Vec2Fx::new(Fx::ONE / Fx::from_int(2), Fx::ONE / Fx::from_int(2))
    );
    assert_eq!(
        (*sprite, *tint, *layer, *flip_x),
        (GROUND, Color::White, -2, false)
    );
}

#[test]
fn any_grid_can_draw_and_bounds_are_checked() {
    let cells = [[true, false], [true, true]];
    let solid = |c: TileCoord| {
        (0..2).contains(&c.x) && (0..2).contains(&c.y) && cells[c.y as usize][c.x as usize]
    };
    let mut out = DrawList::default();
    let art = |c: TileCoord| solid(c).then_some(TileArt::Edge(0));
    draw_cell_sprites(
        at(0, 0),
        at(1, 1),
        &sheet(0),
        art,
        |_, n| solid(n),
        &mut out,
    )
    .unwrap();
    assert_eq!(frames(&out), [(500, 1), (504, 2 | 4), (505, 8)]);
    let none = |_: TileCoord| Some(TileArt::Frame(0));
    let mut out = DrawList::default();
    assert_eq!(
        draw_cell_sprites(at(1, 1), at(0, 0), &sheet(0), none, |_, _| false, &mut out),
        Err(DrawError::InvalidBounds)
    );
    assert_eq!(
        draw_cell_sprites(at(0, 0), at(4, 0), &sheet(0), none, |_, _| false, &mut out),
        Err(DrawError::UnreservedTiles)
    );
    assert!(out.items().is_empty());
}
