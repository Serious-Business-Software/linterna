use world::Tile;
use world::import::{PropertyValue, TileTransform, TiledMap};

fn map() -> TiledMap {
    TiledMap::from_json(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/tiled_tiles.tmj.json"
        ))
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn finite_layers_decode_gids_flips_and_properties() {
    let map = map();
    assert_eq!(map.width, 4);
    assert_eq!(map.height, 4);
    assert_eq!(map.tile_width, 16);
    assert_eq!(map.tile_height, 16);
    assert_eq!(
        map.properties.get("title"),
        Some(&PropertyValue::String("tile test".into()))
    );
    assert_eq!(
        map.properties.get("scroll"),
        Some(&PropertyValue::Float(fixed::Fx::parse("1.5").unwrap()))
    );
    assert_eq!(map.tilesets.len(), 1);
    let tileset = &map.tilesets[0];
    assert_eq!(tileset.first_gid, 1);
    assert_eq!(tileset.name, "embedded");
    assert_eq!(tileset.tile_count, 8);
    assert_eq!(
        tileset.properties.get("kind"),
        Some(&PropertyValue::String("ground".into()))
    );

    assert_eq!(map.layers.len(), 2);
    let ground = &map.layers[0];
    assert_eq!(ground.name, "Ground");
    assert_eq!(ground.x, 2);
    assert_eq!(ground.y, 1);
    assert_eq!(
        ground.properties.get("collides"),
        Some(&PropertyValue::Bool(true))
    );
    assert_eq!(ground.properties.get("depth"), Some(&PropertyValue::Int(2)));
    assert_eq!(
        ground.tiles.get(world::TileCoord { x: 2, y: 1 }),
        Tile {
            id: 1,
            solid: false,
            opaque: false,
        }
    );
    assert_eq!(
        ground.tiles.get(world::TileCoord { x: 5, y: 2 }),
        Tile::EMPTY
    );

    let cell = |x, y| world::TileCoord { x, y };
    let flag = |x, y| ground.transforms.get(&cell(x, y)).copied();
    assert_eq!(flag(2, 1), Some(TileTransform::NONE));
    assert_eq!(
        flag(3, 1),
        Some(TileTransform {
            flip_x: true,
            ..TileTransform::NONE
        })
    );
    assert_eq!(
        flag(4, 1),
        Some(TileTransform {
            flip_y: true,
            ..TileTransform::NONE
        })
    );
    assert_eq!(
        flag(5, 1),
        Some(TileTransform {
            diagonal: true,
            ..TileTransform::NONE
        })
    );
    assert_eq!(
        flag(2, 2),
        Some(TileTransform {
            flip_x: true,
            flip_y: true,
            diagonal: true,
        })
    );
    assert_eq!(
        flag(3, 2),
        Some(TileTransform {
            flip_x: true,
            diagonal: true,
            ..TileTransform::NONE
        })
    );
    assert_eq!(
        flag(4, 2),
        Some(TileTransform {
            flip_y: true,
            diagonal: true,
            ..TileTransform::NONE
        })
    );
    assert_eq!(flag(5, 2), None);
}

#[test]
fn infinite_chunks_keep_negative_coordinates() {
    let map = map();
    let layer = &map.layers[1];
    assert_eq!(layer.name, "Infinite");
    assert_eq!(layer.tiles.get(world::TileCoord { x: -16, y: -16 }).id, 2);
    assert_eq!(layer.tiles.get(world::TileCoord { x: -15, y: -16 }).id, 3);
    assert_eq!(
        layer.tiles.get(world::TileCoord { x: -14, y: -16 }),
        Tile::EMPTY
    );
    assert_eq!(
        layer.tiles.get(world::TileCoord { x: -16, y: -15 }),
        Tile::EMPTY
    );
}

#[test]
fn unsupported_orientations_and_malformed_maps_are_named_errors() {
    for orientation in ["staggered", "hexagonal"] {
        let json = format!(
            r#"{{"orientation":"{orientation}","tilewidth":16,"tileheight":16,"width":1,"height":1,"layers":[],"tilesets":[]}}"#
        );
        let error = TiledMap::from_json(&json).unwrap_err();
        let text = error.to_string();
        assert!(text.contains(orientation), "{text}");
        assert!(text.contains("orientation"), "{text}");
    }

    let error = TiledMap::from_json("{ not json").unwrap_err();
    assert!(error.to_string().contains("map"), "{error}");

    let json = r#"{
        "orientation":"orthogonal","tilewidth":16,"tileheight":16,"width":2,"height":2,
        "tilesets":[{"firstgid":1,"name":"t","tilewidth":16,"tileheight":16,"tilecount":1,"columns":1}],
        "layers":[{"type":"tilelayer","name":"Bad","width":2,"height":2,"x":0,"y":0,"data":[1]}]
    }"#;
    let error = TiledMap::from_json(json).unwrap_err();
    assert!(error.to_string().contains("Bad"), "{error}");

    let json = r#"{
        "orientation":"orthogonal","tilewidth":16,"tileheight":16,"width":1,"height":1,
        "tilesets":[{"firstgid":1,"name":"t","tilewidth":16,"tileheight":16,"tilecount":1,"columns":1}],
        "layers":[{"type":"tilelayer","name":"Far","width":1,"height":1,"x":0,"y":0,"data":[9]}]
    }"#;
    let error = TiledMap::from_json(json).unwrap_err();
    assert!(error.to_string().contains("Far"), "{error}");
}
