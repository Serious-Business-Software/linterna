use fixed::Fx;
use world::import::{ObjectShape, TiledMap, TiledOrientation, TiledUnits};
use world::{Hex, HexGrid, HexOffset, HexOrientation, IsoGrid, Tile, TileCoord};

fn read(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn id(n: u16) -> Tile {
    Tile {
        id: n,
        ..Tile::EMPTY
    }
}

#[test]
fn an_isometric_map_keeps_columns_and_rows_and_gives_its_grid() {
    let map = TiledMap::from_json(&read("tiled_iso.tmj.json")).unwrap();
    assert_eq!(map.orientation, TiledOrientation::Isometric);
    assert_eq!(
        map.iso_grid(),
        Some(IsoGrid::new(Fx::from_int(64), Fx::from_int(32)))
    );
    assert_eq!(map.hex_grid(), None);
    let ground = &map.layers[0].tiles;
    assert_eq!(ground.get(at(2, 0)), id(2));
    assert_eq!(ground.get(at(1, 1)), id(3));
    assert_eq!(ground.get(at(0, 2)), id(4));
}

#[test]
fn isometric_objects_are_placed_on_the_tile_grid() {
    let map = TiledMap::from_json(&read("tiled_iso.tmj.json")).unwrap();
    let knight = &map.objects[0];
    assert_eq!(knight.shape, ObjectShape::Point);
    // Tiled measures both axes of an isometric object in tile heights.
    assert_eq!((knight.x, knight.y), (Fx::ratio(3, 2), Fx::ratio(1, 2)));
    let rug = &map.objects[1];
    assert_eq!((rug.x, rug.y), (Fx::ONE, Fx::from_int(2)));
    assert_eq!((rug.width, rug.height), (Fx::ONE, Fx::ratio(1, 2)));
    let pixels = TiledMap::from_json_with(&read("tiled_iso.tmj.json"), TiledUnits::World).unwrap();
    assert_eq!(
        (pixels.objects[0].x, pixels.objects[0].y),
        (Fx::from_int(48), Fx::from_int(16))
    );
}

#[test]
fn a_hexagonal_map_stores_offset_cells_and_gives_its_grid() {
    let map = TiledMap::from_json(&read("tiled_hex.tmj.json")).unwrap();
    assert_eq!(
        map.orientation,
        TiledOrientation::Hexagonal {
            orientation: HexOrientation::PointyTop,
            offset: HexOffset::Odd,
            side_length: 16,
        }
    );
    let grid = map.hex_grid().unwrap();
    assert_eq!(
        grid,
        HexGrid::new(
            HexOrientation::PointyTop,
            HexOffset::Odd,
            Fx::from_int(28),
            Fx::from_int(32)
        )
        .with_side(Fx::from_int(16))
    );
    assert_eq!(map.iso_grid(), None);
    let terrain = &map.layers[0].tiles;
    assert_eq!(terrain.get(at(1, 0)), id(2));
    assert_eq!(terrain.get(at(0, 1)), id(3));
    // Row 1 is odd, so its first cell is the axial cell (0, 1) and sits half a cell right.
    assert_eq!(grid.from_offset(at(0, 1)), Hex::new(0, 1));
    assert_eq!(terrain.get(grid.to_offset(Hex::new(0, 1))), id(3));
}

#[test]
fn flat_hexagonal_maps_read_their_stagger() {
    let json = r#"{"orientation":"hexagonal","staggeraxis":"x","staggerindex":"even","hexsidelength":8,
        "tilewidth":32,"tileheight":28,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    let map = TiledMap::from_json(json).unwrap();
    let grid = map.hex_grid().unwrap();
    assert_eq!(grid.orientation(), HexOrientation::FlatTop);
    assert_eq!(grid.offset(), HexOffset::Even);
    assert_eq!(grid.side(), Fx::from_int(8));
    let regular = json.replace(r#""hexsidelength":8,"#, "");
    let map = TiledMap::from_json(&regular).unwrap();
    assert_eq!(map.hex_grid().unwrap().side(), Fx::from_int(16));
}

#[test]
fn staggered_and_incomplete_hexagonal_maps_are_named_errors() {
    let json = r#"{"orientation":"staggered","tilewidth":64,"tileheight":32,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    let error = TiledMap::from_json(json).unwrap_err().to_string();
    assert!(
        error.contains("staggered") && error.contains("orientation"),
        "{error}"
    );
    let json = r#"{"orientation":"hexagonal","staggerindex":"odd","tilewidth":28,"tileheight":32,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    let error = TiledMap::from_json(json).unwrap_err().to_string();
    assert!(error.contains("staggeraxis"), "{error}");
    let json = r#"{"orientation":"hexagonal","staggeraxis":"y","tilewidth":28,"tileheight":32,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    let error = TiledMap::from_json(json).unwrap_err().to_string();
    assert!(error.contains("staggerindex"), "{error}");
}

#[test]
fn orthogonal_maps_have_no_iso_or_hex_grid() {
    let json = r#"{"orientation":"orthogonal","tilewidth":16,"tileheight":16,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    let map = TiledMap::from_json(json).unwrap();
    assert_eq!(map.orientation, TiledOrientation::Orthogonal);
    assert_eq!((map.iso_grid(), map.hex_grid()), (None, None));
}
