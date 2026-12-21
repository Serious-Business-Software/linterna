use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SpriteId};
use world::import::{ObjectShape, TiledMap, TiledOrientation, TiledUnits};
use world::{
    Chunk, ChunkCoord, DrawError, IsoArt, IsoGrid, StaggerAxis, StaggerIndex, StaggeredIsoGrid,
    Tile, TileCoord, TileDrawIds, TileMap, TileSheet, draw_staggered_iso_tiles,
    staggered_iso_tile_sprite,
};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 0, 0, 64, 32)],
    sprites: &[AtlasSprite::new("staggered", 0, 1)],
};
const SPRITE: SpriteId = SpriteId::new(&ATLAS, 0);

fn read(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn id(n: u16) -> Tile {
    Tile {
        id: n,
        ..Tile::EMPTY
    }
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn all_grids() -> [StaggeredIsoGrid; 4] {
    let w = Fx::from_int(64);
    let h = Fx::from_int(32);
    [
        StaggeredIsoGrid::new(StaggerAxis::Y, StaggerIndex::Odd, w, h),
        StaggeredIsoGrid::new(StaggerAxis::Y, StaggerIndex::Even, w, h),
        StaggeredIsoGrid::new(StaggerAxis::X, StaggerIndex::Odd, w, h),
        StaggeredIsoGrid::new(StaggerAxis::X, StaggerIndex::Even, w, h),
    ]
}

fn toward(from: WorldPos, to: WorldPos, num: i64, den: i64) -> WorldPos {
    let d = from.delta_to(to);
    let part = |v: Fx| Fx((i64::from(v.raw()) * num / den) as i32);
    from.offset(Vec2Fx::new(part(d.x), part(d.y)))
}

#[test]
fn staggered_iso_bijection_and_centres_match_all_four_layouts() {
    let [y_odd, y_even, x_odd, x_even] = all_grids();

    for grid in [y_odd, y_even, x_odd, x_even] {
        for y in -6..=6 {
            for x in -6..=6 {
                let c = at(x, y);
                let iso = grid.to_iso(c);
                assert_eq!(grid.from_iso(iso), c, "{grid:?} {c:?}");
                assert_eq!(
                    grid.tile_center(c),
                    grid.iso().tile_center(iso),
                    "{grid:?} {c:?}"
                );
                assert_eq!(grid.corners(c), grid.iso().corners(iso), "{grid:?} {c:?}");
            }
        }
    }

    // Y-axis Odd: odd rows shift right by +half_w (+32); each row drops by half_h (-16).
    assert_eq!(y_odd.tile_center(at(0, 0)), pos(0, -16));
    assert_eq!(y_odd.tile_center(at(1, 0)), pos(64, -16));
    assert_eq!(y_odd.tile_center(at(0, 1)), pos(32, -32));
    assert_eq!(y_odd.tile_center(at(-1, 1)), pos(-32, -32));
    assert_eq!(y_odd.tile_center(at(0, 2)), pos(0, -48));
    assert_eq!(y_odd.tile_center(at(0, -1)), pos(32, 0));

    // Y-axis Even: even rows sit +half_w right of odd rows (tile (0,0) anchored at (0,-16)).
    assert_eq!(y_even.tile_center(at(0, 0)), pos(0, -16));
    assert_eq!(y_even.tile_center(at(0, 1)), pos(-32, -32));
    assert_eq!(y_even.tile_center(at(1, 1)), pos(32, -32));
    assert_eq!(y_even.tile_center(at(0, -1)), pos(-32, 0));

    // X-axis Odd: columns step by +half_w (+32); odd columns drop by half_h (-16).
    assert_eq!(x_odd.tile_center(at(0, 0)), pos(0, -16));
    assert_eq!(x_odd.tile_center(at(1, 0)), pos(32, -32));
    assert_eq!(x_odd.tile_center(at(2, 0)), pos(64, -16));
    assert_eq!(x_odd.tile_center(at(0, 1)), pos(0, -48));
    assert_eq!(x_odd.tile_center(at(-1, 0)), pos(-32, -32));

    // X-axis Even: even columns sit half_h lower than odd columns.
    assert_eq!(x_even.tile_center(at(0, 0)), pos(0, -16));
    assert_eq!(x_even.tile_center(at(1, 0)), pos(32, 0));
    assert_eq!(x_even.tile_center(at(1, 1)), pos(32, -32));
    assert_eq!(x_even.tile_center(at(-1, 0)), pos(-32, 0));

    // Elevation shifts draw y upward by z * level.
    let tall = y_odd.with_level(Fx::from_int(20));
    assert_eq!(tall.level(), Fx::from_int(20));
    assert_eq!(tall.tile_center_at(at(0, 1), Fx::from_int(2)), pos(32, 8));
    assert_eq!(
        tall.tile_at_level(pos(32, 8), Fx::from_int(2)),
        Some(at(0, 1))
    );
}

#[test]
fn picking_and_neighbors_match_shared_diamond_edges() {
    for grid in all_grids() {
        for y in -3..=3 {
            for x in -3..=3 {
                let cell = at(x, y);
                let center = grid.tile_center(cell);
                assert_eq!(grid.tile_at(center), Some(cell), "{grid:?} {cell:?}");
                let corners = grid.corners(cell);
                let neighbors = grid.neighbors(cell);
                // Corners are [top, right, bottom, left]; edges 0..4 border [NE, SE, SW, NW].
                for edge in 0..4 {
                    let mid = toward(corners[edge], corners[(edge + 1) % 4], 1, 2);
                    let inside = toward(center, mid, 19, 20);
                    let outside = toward(center, mid, 21, 20);
                    assert_eq!(
                        grid.tile_at(inside),
                        Some(cell),
                        "{grid:?} {cell:?} edge {edge} inside"
                    );
                    assert_eq!(
                        grid.tile_at(outside),
                        Some(neighbors[edge]),
                        "{grid:?} {cell:?} edge {edge} outside"
                    );
                }
            }
        }
        let far = at(100_000, -50_000);
        assert_eq!(grid.tile_at(grid.tile_center(far)), Some(far), "{grid:?}");
    }
}

#[test]
fn draw_staggered_iso_tiles_sorts_back_to_front_for_both_axes() {
    // 2x2 map with a rising wall at (0, 1) and empty at (1, 0).
    let map = TileMap::from_grid(0, 0, empty, 2, &[id(1), id(0), id(2), id(1)]);
    let sheet = TileSheet {
        sprite: SPRITE,
        layer: 3,
        ids: TileDrawIds::new(at(0, 0), [2, 2], 50).unwrap(),
    };
    let art = |t: Tile| match t.id {
        1 => Some(IsoArt::flat(0)),
        2 => Some(IsoArt {
            frame: 2,
            rise: Fx::from_int(16),
        }),
        _ => None,
    };

    // Y-axis Odd: (0,0) y=-16, (0,1) x=32 y=-32, (1,1) x=96 y=-32.
    let y_grid = StaggeredIsoGrid::new(
        StaggerAxis::Y,
        StaggerIndex::Odd,
        Fx::from_int(64),
        Fx::from_int(32),
    );
    let mut out = DrawList::default();
    draw_staggered_iso_tiles(&map, y_grid, at(0, 0), at(1, 1), &sheet, art, &mut out).unwrap();
    let ids: Vec<u32> = out.items().iter().map(|i| i.0).collect();
    assert_eq!(ids, vec![50, 52, 53]);
    assert_eq!(
        out.items()[1].2,
        DrawItem::Sprite {
            center: pos(32, -24),
            half: Vec2Fx::new(Fx::from_int(32), Fx::from_int(24)),
            sprite: SPRITE,
            frame: 2,
            flip_x: false,
            tint: Color::White,
            layer: 3,
        }
    );
    assert_eq!(
        staggered_iso_tile_sprite(y_grid, at(0, 0), IsoArt::flat(0), SPRITE, 3),
        out.items()[0].2
    );

    // X-axis Even: col 1 sits higher than col 0!
    // (0,0) y=-16, (1,1) x=32 y=-32, (0,1) x=0 y=-48 => order: (0,0)=50, (1,1)=53, (0,1)=52.
    let x_even = StaggeredIsoGrid::new(
        StaggerAxis::X,
        StaggerIndex::Even,
        Fx::from_int(64),
        Fx::from_int(32),
    );
    let mut out_x = DrawList::default();
    draw_staggered_iso_tiles(&map, x_even, at(0, 0), at(1, 1), &sheet, art, &mut out_x).unwrap();
    let ids_x: Vec<u32> = out_x.items().iter().map(|i| i.0).collect();
    assert_eq!(ids_x, vec![50, 53, 52]);

    // Invalid bounds and unreserved tiles error without emitting items.
    let mut bad = DrawList::default();
    assert_eq!(
        draw_staggered_iso_tiles(&map, y_grid, at(2, 0), at(1, 1), &sheet, art, &mut bad),
        Err(DrawError::InvalidBounds)
    );
    assert_eq!(
        draw_staggered_iso_tiles(&map, y_grid, at(0, 0), at(2, 1), &sheet, art, &mut bad),
        Err(DrawError::UnreservedTiles)
    );
    assert!(bad.items().is_empty());
}

#[test]
fn tiled_imports_staggered_isometric_maps_and_grids() {
    let json = read("tiled_staggered.tmj.json");
    let map = TiledMap::from_json(&json).unwrap();
    assert_eq!(
        map.orientation,
        TiledOrientation::Staggered {
            axis: StaggerAxis::Y,
            index: StaggerIndex::Odd,
        }
    );
    let grid = map.staggered_iso_grid().unwrap();
    assert_eq!(
        grid,
        StaggeredIsoGrid::new(
            StaggerAxis::Y,
            StaggerIndex::Odd,
            Fx::from_int(64),
            Fx::from_int(32),
        )
    );
    assert_eq!(grid.iso(), IsoGrid::new(Fx::from_int(64), Fx::from_int(32)));
    assert_eq!(map.iso_grid(), None);
    assert_eq!(map.hex_grid(), None);

    let ground = &map.layers[0].tiles;
    assert_eq!(ground.get(at(1, 0)), id(2));
    assert_eq!(ground.get(at(0, 1)), id(3));
    assert_eq!(ground.get(at(1, 2)), id(4));
    assert_eq!(ground.get(at(2, 3)), id(2));

    // Staggered objects use screen-pixel units (divided by tilewidth/tileheight in Tiles mode).
    let spawn = &map.objects[0];
    assert_eq!(spawn.shape, ObjectShape::Point);
    assert_eq!((spawn.x, spawn.y), (Fx::ratio(3, 2), Fx::ratio(3, 2)));
    let zone = &map.objects[1];
    assert_eq!((zone.x, zone.y), (Fx::ONE, Fx::ONE));
    assert_eq!(
        (zone.width, zone.height),
        (Fx::from_int(2), Fx::from_int(2))
    );

    let world = TiledMap::from_json_with(&json, TiledUnits::World).unwrap();
    assert_eq!(
        (world.objects[0].x, world.objects[0].y),
        (Fx::from_int(96), Fx::from_int(48))
    );

    // Every staggeraxis / staggerindex combination parses cleanly.
    for (axis_str, axis) in [("x", StaggerAxis::X), ("y", StaggerAxis::Y)] {
        for (idx_str, index) in [("odd", StaggerIndex::Odd), ("even", StaggerIndex::Even)] {
            let tmj = format!(
                r#"{{"orientation":"staggered","staggeraxis":"{axis_str}","staggerindex":"{idx_str}",
                "tilewidth":64,"tileheight":32,"width":1,"height":1,"layers":[],"tilesets":[]}}"#
            );
            let parsed = TiledMap::from_json(&tmj).unwrap();
            assert_eq!(
                parsed.orientation,
                TiledOrientation::Staggered { axis, index }
            );
            let g = parsed.staggered_iso_grid().unwrap();
            assert_eq!((g.axis(), g.index()), (axis, index));
        }
    }

    // Infinite chunked staggered map preserves chunk offsets.
    let infinite = r#"{
        "orientation":"staggered","staggeraxis":"x","staggerindex":"even",
        "tilewidth":64,"tileheight":32,"width":0,"height":0,"infinite":true,
        "tilesets":[{"firstgid":1,"name":"iso","tilewidth":64,"tileheight":32,"tilecount":4,"columns":4}],
        "layers":[{"type":"tilelayer","name":"Ground","x":0,"y":0,"chunks":[
            {"x":-2,"y":-1,"width":2,"height":2,"data":[1,2,3,4]}
        ]}]
    }"#;
    let inf_map = TiledMap::from_json(infinite).unwrap();
    assert_eq!(inf_map.layers[0].tiles.get(at(-2, -1)), id(1));
    assert_eq!(inf_map.layers[0].tiles.get(at(-1, 0)), id(4));

    // Other orientations return None from staggered_iso_grid().
    for other in ["tiled_iso.tmj.json", "tiled_hex.tmj.json"] {
        assert_eq!(
            TiledMap::from_json(&read(other))
                .unwrap()
                .staggered_iso_grid(),
            None
        );
    }

    // Missing or invalid staggeraxis/staggerindex gives a clear named error.
    let no_axis = r#"{"orientation":"staggered","staggerindex":"odd","tilewidth":64,"tileheight":32,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    let err = TiledMap::from_json(no_axis).unwrap_err().to_string();
    assert!(
        err.contains("staggered") && err.contains("orientation") && err.contains("staggeraxis"),
        "{err}"
    );

    let bad_axis = r#"{"orientation":"staggered","staggeraxis":"z","staggerindex":"odd","tilewidth":64,"tileheight":32,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    let err = TiledMap::from_json(bad_axis).unwrap_err().to_string();
    assert!(err.contains("staggeraxis"), "{err}");

    let no_idx = r#"{"orientation":"staggered","staggeraxis":"y","tilewidth":64,"tileheight":32,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    let err = TiledMap::from_json(no_idx).unwrap_err().to_string();
    assert!(
        err.contains("staggered") && err.contains("orientation") && err.contains("staggerindex"),
        "{err}"
    );

    let bad_idx = r#"{"orientation":"staggered","staggeraxis":"y","staggerindex":"first","tilewidth":64,"tileheight":32,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    let err = TiledMap::from_json(bad_idx).unwrap_err().to_string();
    assert!(err.contains("staggerindex"), "{err}");

    // Orthogonal maps and oversized tile dimensions return None from staggered_iso_grid().
    let ortho = r#"{"orientation":"orthogonal","tilewidth":32,"tileheight":32,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    assert_eq!(
        TiledMap::from_json(ortho).unwrap().staggered_iso_grid(),
        None
    );
    let huge_w = r#"{"orientation":"staggered","staggeraxis":"y","staggerindex":"odd","tilewidth":40000,"tileheight":32,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    assert_eq!(
        TiledMap::from_json(huge_w).unwrap().staggered_iso_grid(),
        None
    );
    let huge_h = r#"{"orientation":"staggered","staggeraxis":"y","staggerindex":"odd","tilewidth":64,"tileheight":40000,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    assert_eq!(
        TiledMap::from_json(huge_h).unwrap().staggered_iso_grid(),
        None
    );
}

#[test]
fn shared_edges_corners_elevation_and_extreme_bounds_are_exact() {
    for grid in all_grids() {
        assert_eq!(
            (grid.half_w(), grid.half_h()),
            (Fx::from_int(32), Fx::from_int(16))
        );
        let iso_grid = grid.iso();
        for cell in [at(0, 0), at(-2, 3), at(3, -2)] {
            let corners = grid.corners(cell);
            for (edge, &corner) in corners.iter().enumerate() {
                // Exact corner and exact edge midpoint agree with IsoGrid::tile_at_level.
                let mid = toward(corner, corners[(edge + 1) % 4], 1, 2);
                for probe in [
                    corner,
                    mid,
                    mid.offset(Vec2Fx::new(Fx(1), Fx::ZERO)),
                    mid.offset(Vec2Fx::new(Fx(-1), Fx::ZERO)),
                    mid.offset(Vec2Fx::new(Fx::ZERO, Fx(1))),
                    mid.offset(Vec2Fx::new(Fx::ZERO, Fx(-1))),
                ] {
                    let expected = iso_grid.tile_at(probe).map(|u| grid.from_iso(u));
                    assert_eq!(grid.tile_at(probe), expected, "{grid:?} {probe:?}");
                }
            }
            // Negative and fractional elevation round-trip cleanly.
            for z in [Fx::ratio(-3, 2), Fx::ratio(5, 4)] {
                let lifted = grid.tile_center_at(cell, z);
                assert_eq!(grid.tile_at_level(lifted, z), Some(cell), "{grid:?} {z:?}");
            }
        }
        // Out-of-i32-range draw coordinates return None from tile_at / tile_at_level.
        let extreme = WorldPos {
            chunk: [i32::MAX, 0],
            local: [Fx::ZERO, Fx::ZERO],
        };
        let tiny = StaggeredIsoGrid::new(grid.axis(), grid.index(), Fx(2), Fx(2));
        assert_eq!(tiny.tile_at(extreme), None, "{grid:?}");
        assert_eq!(tiny.tile_at_level(extreme, Fx::ONE), None, "{grid:?}");

        // Saturation at i32::MAX / i32::MIN never panics.
        let _ = grid.to_iso(at(i32::MAX, i32::MAX));
        let _ = grid.to_iso(at(i32::MIN, i32::MIN));
        let _ = grid.from_iso(at(i32::MAX, i32::MAX));
        let _ = grid.from_iso(at(i32::MIN, i32::MIN));
        let _ = grid.neighbors(at(i32::MAX, i32::MAX));
        let _ = grid.neighbors(at(i32::MIN, i32::MIN));
    }

    // Large coordinates clamp to WorldPos bounds instead of wrapping WorldPos::chunk sign.
    let wide = StaggeredIsoGrid::new(
        StaggerAxis::Y,
        StaggerIndex::Odd,
        Fx::from_int(2048),
        Fx::from_int(2048),
    );
    let clamped = wide.tile_center(at(1_073_741_824, 0));
    assert_eq!(clamped.chunk[0], i32::MAX);
    assert!(clamped.chunk[1] <= 0);

    // Draw sorting near WorldPos::chunk wrap threshold still orders back to front.
    let tall_x = StaggeredIsoGrid::new(
        StaggerAxis::X,
        StaggerIndex::Odd,
        Fx::from_int(2048),
        Fx::from_int(2048),
    );
    let mut big_map = TileMap::new(0, 0, empty);
    let back = at(0, 1_073_741_823);
    let front = at(0, 1_073_741_824);
    big_map.set(back, id(1));
    big_map.set(front, id(1));
    let big_sheet = TileSheet {
        sprite: SPRITE,
        layer: 0,
        ids: TileDrawIds::new(back, [1, 2], 1).unwrap(),
    };
    let mut big_out = DrawList::default();
    draw_staggered_iso_tiles(
        &big_map,
        tall_x,
        back,
        front,
        &big_sheet,
        |t| (t.id == 1).then_some(IsoArt::flat(0)),
        &mut big_out,
    )
    .unwrap();
    let big_ids: Vec<u32> = big_out.items().iter().map(|i| i.0).collect();
    assert_eq!(big_ids, vec![1, 2]);

    // Degenerate tile sizes (<= 1 raw unit) panic.
    assert!(
        std::panic::catch_unwind(|| {
            StaggeredIsoGrid::new(StaggerAxis::Y, StaggerIndex::Odd, Fx(1), Fx::from_int(32))
        })
        .is_err()
    );
    assert!(
        std::panic::catch_unwind(|| {
            StaggeredIsoGrid::new(
                StaggerAxis::Y,
                StaggerIndex::Odd,
                Fx::from_int(64),
                Fx::ZERO,
            )
        })
        .is_err()
    );

    // StaggerAxis and StaggerIndex serde round-trip.
    for axis in [StaggerAxis::X, StaggerAxis::Y] {
        let s = serde_json::to_string(&axis).unwrap();
        assert_eq!(serde_json::from_str::<StaggerAxis>(&s).unwrap(), axis);
    }
    for index in [StaggerIndex::Odd, StaggerIndex::Even] {
        let s = serde_json::to_string(&index).unwrap();
        assert_eq!(serde_json::from_str::<StaggerIndex>(&s).unwrap(), index);
    }
}

#[test]
fn draw_orders_all_four_layouts_negative_bounds_and_clamps_negative_rise() {
    // 3x2 map covering row-0 lift, X left-to-right ties, and negative bounds.
    let mut map = TileMap::new(0, 0, empty);
    for y in -1..=0 {
        for x in -1..=1 {
            map.set(at(x, y), id(1));
        }
    }
    let sheet = TileSheet {
        sprite: SPRITE,
        layer: 1,
        ids: TileDrawIds::new(at(-1, -1), [3, 2], 10).unwrap(),
    };
    let art = |t: Tile| (t.id == 1).then_some(IsoArt::flat(0));
    // Expected order of coordinates for each layout over x in -1..=1, y in -1..=0:
    // ids: (-1,-1)=10, (0,-1)=11, (1,-1)=12, (-1,0)=13, (0,0)=14, (1,0)=15
    let cases = [
        // Y/Odd: row -1 has y=0, row 0 has y=-16 -> 10,11,12,13,14,15
        (
            StaggerAxis::Y,
            StaggerIndex::Odd,
            vec![10, 11, 12, 13, 14, 15],
        ),
        // Y/Even: row -1 has y=0, row 0 has y=-16 -> 10,11,12,13,14,15
        (
            StaggerAxis::Y,
            StaggerIndex::Even,
            vec![10, 11, 12, 13, 14, 15],
        ),
        // X/Odd: (0,-1) y=+16; (-1,-1),(1,-1) y=0; (0,0) y=-16; (-1,0),(1,0) y=-32
        (
            StaggerAxis::X,
            StaggerIndex::Odd,
            vec![11, 10, 12, 14, 13, 15],
        ),
        // X/Even: (-1,-1),(1,-1) y=+32; (0,-1) y=+16; (-1,0),(1,0) y=0; (0,0) y=-16
        (
            StaggerAxis::X,
            StaggerIndex::Even,
            vec![10, 12, 11, 13, 15, 14],
        ),
    ];
    for (axis, index, expected) in cases {
        let grid = StaggeredIsoGrid::new(axis, index, Fx::from_int(64), Fx::from_int(32));
        let mut out = DrawList::default();
        draw_staggered_iso_tiles(&map, grid, at(-1, -1), at(1, 0), &sheet, art, &mut out).unwrap();
        let ids: Vec<u32> = out.items().iter().map(|i| i.0).collect();
        assert_eq!(ids, expected, "{axis:?} {index:?}");
    }

    // Negative art.rise clamps to 0 (matches IsoArt::flat).
    let g = StaggeredIsoGrid::new(
        StaggerAxis::Y,
        StaggerIndex::Odd,
        Fx::from_int(64),
        Fx::from_int(32),
    );
    let neg = staggered_iso_tile_sprite(
        g,
        at(0, 0),
        IsoArt {
            frame: 1,
            rise: Fx::from_int(-10),
        },
        SPRITE,
        1,
    );
    let flat = staggered_iso_tile_sprite(g, at(0, 0), IsoArt::flat(1), SPRITE, 1);
    assert_eq!(neg, flat);
}

/// The table in the guide: an object in the middle of a tile's box in Tiled lands on that tile.
#[test]
fn guide_conversion_puts_tiled_objects_on_their_tiles() {
    for grid in all_grids() {
        let even = grid.index() == StaggerIndex::Even;
        for y in 0..5 {
            for x in 0..5 {
                // Tiled's layout: the staggered columns or rows start half a tile further on.
                let shifted = |n: i32| i32::from((n % 2 == 1) != even);
                let (px, py) = match grid.axis() {
                    StaggerAxis::Y => (x * 64 + shifted(y) * 32 + 32, y * 16 + 16),
                    StaggerAxis::X => (x * 32 + 32, y * 32 + shifted(x) * 16 + 16),
                };
                let draw = match (grid.axis(), even) {
                    (_, false) => pos(px - 32, -py),
                    (StaggerAxis::Y, true) => pos(px - 64, -py),
                    (StaggerAxis::X, true) => pos(px - 32, 16 - py),
                };
                assert_eq!(draw, grid.tile_center(at(x, y)), "{grid:?} {x},{y}");
                assert_eq!(grid.tile_at(draw), Some(at(x, y)), "{grid:?} {x},{y}");
            }
        }
    }
}
