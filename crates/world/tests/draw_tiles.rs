use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList};
use world::{Chunk, ChunkCoord, DrawError, Tile, TileCoord, TileDrawIds, TileMap, draw_tiles};

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn generate(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn palette(tile: Tile) -> Option<Color> {
    match tile.id {
        1 => Some(Color::Blue),
        2 => Some(Color::Yellow),
        _ => None,
    }
}

#[test]
fn pan_and_repaint_keep_tile_ids() {
    let ids = TileDrawIds::new(at(-2, -1), [5, 3], 100).unwrap();
    assert_eq!(ids.id(at(0, 0)), Some(107));
    let mut map = TileMap::new(7, 1, generate);
    for cell in [at(-1, -1), at(0, -1), at(0, 0)] {
        map.set(
            cell,
            Tile {
                id: 1,
                ..Tile::EMPTY
            },
        );
    }
    let mut list = DrawList::default();
    draw_tiles(&map, at(-1, -1), at(0, 0), &ids, palette, &mut list).unwrap();
    assert_eq!(
        list.items()
            .iter()
            .map(|&(id, snap, _)| (id, snap))
            .collect::<Vec<_>>(),
        [(101, true), (102, true), (107, true)]
    );
    let half = Fx(32768);
    let mut expected = DrawItem::Rect {
        center: WorldPos::from_units(half, half),
        half: Vec2Fx::new(half, half),
        color: Color::Blue,
    };
    assert_eq!(list.items()[2].2, expected);

    map.set(
        at(0, 0),
        Tile {
            id: 2,
            ..Tile::EMPTY
        },
    );
    list.clear();
    draw_tiles(&map, at(0, 0), at(1, 0), &ids, palette, &mut list).unwrap();
    if let DrawItem::Rect { color, .. } = &mut expected {
        *color = Color::Yellow;
    }
    assert_eq!(list.items(), &[(107, true, expected)]);
}

#[test]
fn invalid_reservations_and_rectangles_are_rejected() {
    assert!(TileDrawIds::new(at(0, 0), [1, 0], 0).is_none());
    assert!(TileDrawIds::new(at(i32::MAX, 0), [2, 1], 0).is_none());
    assert!(TileDrawIds::new(at(0, 0), [2, 1], u32::MAX).is_none());

    let ids = TileDrawIds::new(at(0, 0), [2, 1], 100).unwrap();
    assert_eq!(ids.id(at(2, 0)), None);
    let mut list = DrawList::default();
    let sentinel = DrawItem::Circle {
        center: WorldPos::default(),
        radius: Fx::ONE,
        color: Color::White,
    };
    list.push(7, false, sentinel.clone());
    let map = TileMap::new(7, 1, generate);
    let color = |_| Some(Color::Blue);
    assert_eq!(
        draw_tiles(&map, at(1, 0), at(0, 0), &ids, color, &mut list),
        Err(DrawError::InvalidBounds)
    );
    assert_eq!(
        draw_tiles(&map, at(0, 0), at(2, 0), &ids, color, &mut list),
        Err(DrawError::UnreservedTiles)
    );
    assert_eq!(list.items(), &[(7, false, sentinel)]);

    let corner = at(i32::MAX, i32::MAX);
    let ids = TileDrawIds::new(corner, [1, 1], u32::MAX).unwrap();
    list.clear();
    draw_tiles(&map, corner, corner, &ids, color, &mut list).unwrap();
    assert_eq!(list.items().len(), 1);
    assert_eq!(list.items()[0].0, u32::MAX);
}
