use world::import::{LdtkLayerKind, LdtkProject};
use world::{TerrainId, Tile, TileCoord};

fn project() -> LdtkProject {
    LdtkProject::from_json(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/ldtk_project.ldtk.json"
        ))
        .unwrap(),
    )
    .unwrap()
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

#[test]
fn levels_keep_world_positions_and_neighbours() {
    let project = project();
    assert_eq!(project.identifier, "Demo");
    assert_eq!(project.default_grid_size, 16);
    assert_eq!(project.levels.len(), 2);
    let a = &project.levels[0];
    let b = &project.levels[1];
    assert_eq!(a.identifier, "Level_A");
    assert_eq!((a.world_x, a.world_y), (0, 0));
    assert_eq!(b.identifier, "Level_B");
    assert_eq!((b.world_x, b.world_y), (64, 32));
    assert_eq!(a.neighbours.len(), 1);
    assert_eq!(a.neighbours[0].identifier, "Level_B");
    assert_eq!(a.neighbours[0].level_iid, "level-b-iid");
    assert_eq!(a.neighbours[0].direction, "e");
    assert_eq!(b.neighbours[0].identifier, "Level_A");
    assert_eq!(b.neighbours[0].direction, "w");
}

#[test]
fn int_grid_layers_provide_solid_tiles_and_terrain_values() {
    let project = project();
    let layer = &project.levels[0].layers[0];
    assert_eq!(layer.identifier, "IntGrid");
    assert_eq!(layer.kind, LdtkLayerKind::IntGrid);
    assert_eq!((layer.width, layer.height), (2, 2));
    let grid = layer.int_grid.as_ref().unwrap();
    assert_eq!(grid.values.get(&at(0, 0)), Some(&1));
    assert_eq!(grid.values.get(&at(1, 0)), Some(&2));
    assert_eq!(grid.values.get(&at(0, 1)), None);
    assert_eq!(grid.values.get(&at(1, 1)), Some(&1));
    let terrain = grid.terrain_values();
    assert_eq!(terrain.get(&at(0, 0)), Some(&TerrainId::from(1u8)));
    assert_eq!(terrain.get(&at(1, 0)), Some(&TerrainId::from(2u8)));
    assert_eq!(terrain.len(), 3);
    let solids = grid.solid_tiles(&[1]);
    assert_eq!(
        solids.get(at(0, 0)),
        Tile {
            id: 1,
            solid: true,
            opaque: true,
        }
    );
    assert_eq!(solids.get(at(1, 0)), Tile::EMPTY);
    assert!(solids.get(at(1, 1)).solid);
    assert!(grid.solid_tiles(&[2]).get(at(1, 0)).solid);
}

#[test]
fn malformed_projects_are_named_errors() {
    let error = LdtkProject::from_json("{").unwrap_err();
    assert!(error.to_string().contains("project"), "{error}");
}
