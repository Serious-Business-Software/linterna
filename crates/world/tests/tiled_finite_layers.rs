use fixed::Fx;
use world::Tile;
use world::import::{PropertyValue, TiledMap};

fn map() -> TiledMap {
    TiledMap::from_json(
        r#"{
            "orientation":"orthogonal","width":3,"height":2,
            "tilewidth":16,"tileheight":16,
            "properties":[
                {"name":"title","type":"string","value":"finite"},
                {"name":"scroll","type":"float","value":1.5},
                {"name":"depth","type":"int","value":2},
                {"name":"collides","type":"bool","value":true}
            ],
            "tilesets":[{
                "firstgid":1,"name":"embedded","tilewidth":16,"tileheight":16,
                "tilecount":4,"columns":2,
                "properties":[{"name":"kind","type":"string","value":"ground"}]
            }],
            "layers":[{
                "type":"tilelayer","name":"Ground","width":2,"height":2,
                "x":2,"y":1,"data":[1,2,0,3],
                "properties":[{"name":"tag","type":"string","value":"floor"}]
            }]
        }"#,
    )
    .unwrap()
}

#[test]
fn finite_layers_decode_gids_offsets_and_properties() {
    let map = map();
    assert_eq!(map.width, 3);
    assert_eq!(map.height, 2);
    assert_eq!(map.tile_width, 16);
    assert_eq!(map.tile_height, 16);
    assert_eq!(
        map.properties.get("title"),
        Some(&PropertyValue::String("finite".into()))
    );
    assert_eq!(
        map.properties.get("scroll"),
        Some(&PropertyValue::Float(Fx::parse("1.5").unwrap()))
    );
    assert_eq!(map.properties.get("depth"), Some(&PropertyValue::Int(2)));
    assert_eq!(
        map.properties.get("collides"),
        Some(&PropertyValue::Bool(true))
    );

    assert_eq!(map.tilesets.len(), 1);
    let tileset = &map.tilesets[0];
    assert_eq!(tileset.first_gid, 1);
    assert_eq!(tileset.name, "embedded");
    assert_eq!(tileset.tile_count, 4);
    assert_eq!(
        tileset.properties.get("kind"),
        Some(&PropertyValue::String("ground".into()))
    );

    assert_eq!(map.layers.len(), 1);
    let ground = &map.layers[0];
    assert_eq!(ground.name, "Ground");
    assert_eq!((ground.x, ground.y), (2, 1));
    assert_eq!((ground.width, ground.height), (2, 2));
    assert!(!ground.infinite);
    assert_eq!(
        ground.properties.get("tag"),
        Some(&PropertyValue::String("floor".into()))
    );
    assert_eq!(
        ground.tiles.get(world::TileCoord { x: 2, y: 1 }),
        Tile {
            id: 1,
            solid: false,
            opaque: false,
        }
    );
    assert_eq!(ground.tiles.get(world::TileCoord { x: 3, y: 1 }).id, 2);
    assert_eq!(ground.tiles.get(world::TileCoord { x: 3, y: 2 }).id, 3);
    assert_eq!(
        ground.tiles.get(world::TileCoord { x: 2, y: 2 }),
        Tile::EMPTY
    );
}

#[test]
fn finite_layer_errors_name_the_map_or_layer() {
    let json = r#"{"orientation":"staggered","tilewidth":16,"tileheight":16,"width":1,"height":1,"layers":[],"tilesets":[]}"#;
    let error = TiledMap::from_json(json).unwrap_err();
    assert!(error.to_string().contains("staggered"), "{error}");
    assert!(error.to_string().contains("orientation"), "{error}");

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

#[test]
fn property_floats_store_their_raw_fixed_point_value() {
    let value = PropertyValue::Float(Fx::parse("1.5").unwrap());
    let json = serde_json::to_value(&value).unwrap();
    assert_eq!(json, serde_json::json!({"Float": 98_304}));
    let back: PropertyValue = serde_json::from_value(json).unwrap();
    assert_eq!(back, value);
}
