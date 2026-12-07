//! Tests drawing only the reserved tiles that overlap a view rectangle.

use fixed::{Fx, WorldPos};
use game::{Color, DrawList};
use world::{
    Chunk, ChunkCoord, DrawError, Tile, TileCoord, TileDrawIds, TileMap, draw_tiles,
    draw_tiles_in_view,
};

const ROCK: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn rock(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(ROCK)
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn pos(x: Fx, y: Fx) -> WorldPos {
    WorldPos::from_units(x, y)
}

fn units(x: i32, y: i32) -> WorldPos {
    pos(Fx::from_int(x), Fx::from_int(y))
}

fn paint(tile: Tile) -> Option<Color> {
    tile.solid.then_some(Color::Dim)
}

fn ids_of(list: &DrawList) -> Vec<u32> {
    list.items().iter().map(|&(id, _, _)| id).collect()
}

#[test]
fn only_tiles_overlapping_the_view_are_drawn() {
    let map = TileMap::new(0, 0, rock);
    let ids = TileDrawIds::new(at(0, 0), [10, 10], 1000).unwrap();
    let half = Fx::ONE / Fx::from_int(2);
    let view = [pos(Fx::from_int(2) + half, Fx::from_int(3)), units(4, 5)];
    let mut list = DrawList::default();
    draw_tiles_in_view(&map, view, &ids, paint, &mut list).unwrap();

    let mut expected = DrawList::default();
    draw_tiles(&map, at(2, 3), at(3, 4), &ids, paint, &mut expected).unwrap();
    assert_eq!(list.items(), expected.items());
    assert_eq!(ids_of(&list), [1032, 1033, 1042, 1043]);
}

#[test]
fn the_view_is_clipped_to_the_reserved_tiles() {
    let map = TileMap::new(0, 0, rock);
    let ids = TileDrawIds::new(at(0, 0), [4, 3], 0).unwrap();
    let mut list = DrawList::default();
    draw_tiles_in_view(
        &map,
        [units(-50, -50), units(2, 50)],
        &ids,
        paint,
        &mut list,
    )
    .unwrap();
    assert_eq!(ids_of(&list), [0, 1, 4, 5, 8, 9]);

    let mut none = DrawList::default();
    draw_tiles_in_view(&map, [units(20, 20), units(30, 30)], &ids, paint, &mut none).unwrap();
    assert!(
        none.items().is_empty(),
        "a view off the reservation draws nothing"
    );
}

#[test]
fn an_inverted_view_is_refused() {
    let map = TileMap::new(0, 0, rock);
    let ids = TileDrawIds::new(at(0, 0), [4, 3], 0).unwrap();
    let mut list = DrawList::default();
    assert_eq!(
        draw_tiles_in_view(&map, [units(3, 0), units(1, 2)], &ids, paint, &mut list),
        Err(DrawError::InvalidBounds)
    );
}
