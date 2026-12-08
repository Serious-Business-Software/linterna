//! A review capture of an isometric map (floor, a wall, a pillar and units sorted among them)
//! and of pointy and flat hex maps, drawn with the world crate's helpers and written as PNGs
//! under `CARGO_TARGET_TMPDIR/iso-hex-review`. Spot pixels check that each part landed where
//! the grids say, so the picture matches the picking math.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, DrawItem, DrawList, FillShape, Rgba, SpriteId, View};
use render::capture::Capturer;
use render::readback::RgbaImage;
use world::{
    Chunk, ChunkCoord, HexArt, HexGrid, HexOffset, HexOrientation, IsoArt, IsoBox, IsoDraw,
    IsoGrid, Tile, TileCoord, TileDrawIds, TileMap, TileSheet, draw_hex_tiles, draw_iso_tiles,
    iso_tile_sprite, push_iso_sorted,
};

/// Grass diamond, stone block, pointy grass, water and tree (16 taller), then flat sand, water and
/// tree (16 taller).
static ATLAS: Atlas = Atlas {
    pages: &[include_bytes!("data/iso-hex-atlas.png")],
    rects: &[
        AtlasRect::new(0, 0, 0, 32, 16),
        AtlasRect::new(0, 32, 0, 32, 32),
        AtlasRect::new(0, 64, 0, 28, 32),
        AtlasRect::new(0, 92, 0, 28, 32),
        AtlasRect::new(0, 120, 0, 28, 48),
        AtlasRect::new(0, 148, 0, 32, 28),
        AtlasRect::new(0, 180, 0, 32, 28),
        AtlasRect::new(0, 212, 0, 32, 44),
    ],
    sprites: &[AtlasSprite::new("tiles", 0, 8)],
};
const TILES: SpriteId = SpriteId::new(&ATLAS, 0);

/// 640 by 360 pixels showing 180 units of height: two pixels per unit.
const SIZE: [u32; 2] = [640, 360];
const HALF_HEIGHT: i32 = 90;

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn sheet(ids: TileDrawIds, layer: i8) -> TileSheet {
    TileSheet {
        sprite: TILES,
        layer,
        ids,
    }
}

fn capture(list: &DrawList, center: WorldPos, name: &str) -> RgbaImage {
    let view = View {
        center,
        half_height: Fx::from_int(HALF_HEIGHT),
    };
    let image = Capturer::new()
        .expect("gpu")
        .capture(list, &view, SIZE)
        .unwrap();
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("iso-hex-review");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    image.write_png(&path).unwrap();
    println!("wrote {}", path.display());
    image
}

/// The pixel that shows the draw point `p`, for a capture centred on `center`.
fn pixel(image: &RgbaImage, center: WorldPos, p: WorldPos) -> [u8; 4] {
    let d = center.delta_to(p);
    let scale = i64::from(SIZE[1]) / (2 * i64::from(HALF_HEIGHT));
    let x = i64::from(SIZE[0] / 2) + i64::from(d.x.raw()) * scale / i64::from(Fx::ONE.raw());
    let y = i64::from(SIZE[1] / 2) - i64::from(d.y.raw()) * scale / i64::from(Fx::ONE.raw());
    image.pixel(x as u32, y as u32)
}

fn rgb(p: [u8; 4]) -> [i32; 3] {
    [p[0], p[1], p[2]].map(i32::from)
}

fn greenish(p: [u8; 4]) -> bool {
    let [r, g, b] = rgb(p);
    g > r + 30 && g > b + 30
}

fn bluish(p: [u8; 4]) -> bool {
    let [r, g, b] = rgb(p);
    b > r + 60 && b > g + 30
}

fn reddish(p: [u8; 4]) -> bool {
    let [r, g, b] = rgb(p);
    r > 150 && g < 100 && b < 100
}

fn stone(p: [u8; 4]) -> bool {
    let [r, g, b] = rgb(p);
    r > 120 && (r - g).abs() < 20 && (g - b).abs() < 20
}

#[test]
fn an_iso_map_draws_floor_walls_and_units_in_depth_order() {
    let grid = IsoGrid::new(Fx::from_int(32), Fx::from_int(16));
    let walls: Vec<TileCoord> = (1..=5).map(|x| at(x, 2)).chain([at(5, 5)]).collect();
    let mut tiles = vec![
        Tile {
            id: 1,
            ..Tile::EMPTY
        };
        64
    ];
    for w in &walls {
        tiles[(w.y * 8 + w.x) as usize].id = 2;
    }
    let map = TileMap::from_grid(0, 0, empty, 8, &tiles);
    let mut list = DrawList::default();
    let floor = sheet(TileDrawIds::new(at(0, 0), [8, 8], 1000).unwrap(), 0);
    draw_iso_tiles(
        &map,
        grid,
        at(0, 0),
        at(7, 7),
        &floor,
        |_| Some(IsoArt::flat(0)),
        &mut list,
    )
    .unwrap();

    let block = IsoArt {
        frame: 1,
        rise: Fx::from_int(16),
    };
    let mut things: Vec<IsoDraw> = walls
        .iter()
        .enumerate()
        .map(|(i, &w)| IsoDraw {
            space: IsoBox::tile(w, Fx::ZERO, Fx::ONE),
            id: 2000 + i as u32,
            snap: true,
            item: iso_tile_sprite(grid, w, block, TILES, 1),
        })
        .collect();
    // Behind the wall, in front of it, and behind the pillar.
    let units = [(7, 3), (5, 7), (11, 9)];
    for (i, (x2, y2)) in units.into_iter().enumerate() {
        let feet = WorldPos::from_units(Fx::ratio(x2, 2), Fx::ratio(y2, 2));
        things.push(IsoDraw {
            space: IsoBox::point(feet, Fx::ZERO, Fx::ratio(3, 2)),
            id: 3000 + i as u32,
            snap: false,
            item: DrawItem::Fill {
                center: grid.standing_center(feet, Fx::ZERO, Fx::from_int(12)),
                half: Vec2Fx::new(Fx::from_int(6), Fx::from_int(12)),
                shape: FillShape::Ellipse,
                color: Rgba::rgb(220, 50, 50),
                layer: 1,
            },
        });
    }
    push_iso_sorted(grid, things, &mut list);
    assert!(list.duplicate_ids().is_empty());

    let center = pos(0, -64);
    let image = capture(&list, center, "iso.png");
    assert!(greenish(pixel(&image, center, grid.tile_center(at(6, 0)))));
    let top = grid
        .tile_center(at(3, 2))
        .offset(Vec2Fx::new(Fx::ZERO, Fx::from_int(16)));
    assert!(
        stone(pixel(&image, center, top)),
        "{:?}",
        pixel(&image, center, top)
    );
    let front = grid.standing_center(
        WorldPos::from_units(Fx::ratio(5, 2), Fx::ratio(7, 2)),
        Fx::ZERO,
        Fx::from_int(12),
    );
    assert!(reddish(pixel(&image, center, front)));
    // The unit behind the wall is hidden where the wall's face covers its feet.
    let hidden = grid.to_draw(WorldPos::from_units(Fx::ratio(7, 2), Fx::ratio(3, 2)));
    let hidden = hidden.offset(Vec2Fx::new(Fx::ZERO, Fx::from_int(2)));
    assert!(!reddish(pixel(&image, center, hidden)));
}

fn hex_map(grid: HexGrid, frames: [u16; 3], name: &str, center: WorldPos) -> RgbaImage {
    // Eight columns and six rows of ground, a lake and a few trees.
    let rows = [
        "..~~....", ".~~~..T.", "..~...T.", "....T...", ".T......", "........",
    ];
    let mut tiles = Vec::new();
    for row in rows {
        for c in row.chars() {
            let id = match c {
                '~' => 2,
                'T' => 3,
                _ => 1,
            };
            tiles.push(Tile { id, ..Tile::EMPTY });
        }
    }
    let map = TileMap::from_grid(0, 0, empty, 8, &tiles);
    let art = |tile: Tile| match tile.id {
        2 => Some(HexArt::flat(frames[1])),
        3 => Some(HexArt {
            frame: frames[2],
            rise: Fx::from_int(16),
        }),
        _ => Some(HexArt::flat(frames[0])),
    };
    let ids = TileDrawIds::new(at(0, 0), [8, 6], 1000).unwrap();
    let mut list = DrawList::default();
    draw_hex_tiles(
        &map,
        grid,
        at(0, 0),
        at(7, 5),
        &sheet(ids, 0),
        art,
        &mut list,
    )
    .unwrap();
    let image = capture(&list, center, name);
    let water = grid.tile_center(at(2, 1));
    assert!(
        bluish(pixel(&image, center, water)),
        "{:?}",
        pixel(&image, center, water)
    );
    assert_eq!(grid.tile_at(water), at(2, 1));
    let ground = grid.tile_center(at(6, 5));
    assert!(!bluish(pixel(&image, center, ground)));
    image
}

#[test]
fn a_pointy_hex_map_draws_ground_water_and_trees() {
    let grid = HexGrid::new(
        HexOrientation::PointyTop,
        HexOffset::Odd,
        Fx::from_int(28),
        Fx::from_int(32),
    );
    let center = pos(105, -52);
    let image = hex_map(grid, [2, 3, 4], "hex-pointy.png", center);
    let canopy = grid
        .tile_center(at(6, 1))
        .offset(Vec2Fx::new(Fx::ZERO, Fx::from_int(16)));
    assert!(greenish(pixel(&image, center, canopy)));
}

#[test]
fn a_flat_hex_map_draws_in_its_staggered_columns() {
    let grid = HexGrid::new(
        HexOrientation::FlatTop,
        HexOffset::Even,
        Fx::from_int(32),
        Fx::from_int(28),
    );
    let center = pos(84, -60);
    let image = hex_map(grid, [5, 6, 7], "hex-flat.png", center);
    let sand = grid.tile_center(at(0, 5));
    assert!(!greenish(pixel(&image, center, sand)) && !bluish(pixel(&image, center, sand)));
}
