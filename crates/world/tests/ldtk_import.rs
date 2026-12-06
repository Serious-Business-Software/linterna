use fixed::Fx;
use world::import::{
    LdtkEntityRef, LdtkFieldValue, LdtkLayerKind, LdtkPoint, LdtkProject, TileTransform,
};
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
    assert_eq!(layer.width, 2);
    assert_eq!(layer.height, 2);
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
fn tiles_and_auto_layers_combine_with_flip_flags() {
    let project = project();
    let tiles = &project.levels[0].layers[1];
    assert_eq!(tiles.kind, LdtkLayerKind::Tiles);
    assert_eq!(tiles.tiles.get(at(0, 0)).id, 1);
    assert_eq!(tiles.tiles.get(at(1, 1)).id, 2);
    assert_eq!(tiles.transforms.get(&at(0, 0)), Some(&TileTransform::NONE));
    assert_eq!(
        tiles.transforms.get(&at(1, 1)),
        Some(&TileTransform {
            flip_x: true,
            flip_y: true,
            diagonal: false,
        })
    );
    let auto = &project.levels[0].layers[2];
    assert_eq!(auto.kind, LdtkLayerKind::AutoLayer);
    assert_eq!(auto.tiles.get(at(0, 1)).id, 3);
    assert_eq!(
        auto.transforms.get(&at(0, 1)),
        Some(&TileTransform {
            diagonal: true,
            ..TileTransform::NONE
        })
    );
}

#[test]
fn entities_carry_every_field_type_and_a_reference() {
    let project = project();
    assert_eq!(project.levels[0].entities.len(), 1);
    let entity = &project.levels[0].entities[0];
    assert_eq!(entity.identifier, "Player");
    assert_eq!(entity.iid, "player-iid");
    assert_eq!(entity.layer, "Entities");
    assert_eq!((entity.world_x, entity.world_y), (8, 24));
    assert_eq!((entity.width, entity.height), (16, 16));
    assert_eq!(entity.fields.get("hp"), Some(&LdtkFieldValue::Int(10)));
    assert_eq!(
        entity.fields.get("speed"),
        Some(&LdtkFieldValue::Float(Fx::parse("1.5").unwrap()))
    );
    assert_eq!(
        entity.fields.get("name"),
        Some(&LdtkFieldValue::String("Ada".into()))
    );
    assert_eq!(
        entity.fields.get("alive"),
        Some(&LdtkFieldValue::Bool(true))
    );
    assert_eq!(
        entity.fields.get("kind"),
        Some(&LdtkFieldValue::Enum("red".into()))
    );
    assert_eq!(
        entity.fields.get("spot"),
        Some(&LdtkFieldValue::Point(LdtkPoint { x: 2, y: 3 }))
    );
    assert_eq!(
        entity.fields.get("friend"),
        Some(&LdtkFieldValue::EntityRef(LdtkEntityRef {
            entity_iid: "friend-iid".into(),
            layer_iid: "entities-layer-iid".into(),
            level_iid: "level-b-iid".into(),
            world_iid: "world-iid".into(),
        }))
    );
}

#[test]
fn malformed_fields_name_the_entity_and_field() {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/ldtk_project.ldtk.json"
    ))
    .unwrap()
    .replace(
        r#""__identifier": "hp", "__type": "Int""#,
        r#""__identifier": "hp", "__type": "Array<Int>""#,
    );
    let error = LdtkProject::from_json(&json).unwrap_err();
    let text = error.to_string();
    assert!(text.contains("Player"), "{text}");
    assert!(text.contains("hp"), "{text}");
    assert!(LdtkProject::from_json("{").is_err());
}
