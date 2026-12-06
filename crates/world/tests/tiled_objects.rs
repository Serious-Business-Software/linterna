use std::path::Path;

use fixed::Fx;
use world::import::{MapObject, ObjectShape, PropertyValue, TiledMap, TiledUnits};

fn path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tiled_objects.tmj.json")
}

fn map() -> TiledMap {
    TiledMap::from_file(path()).unwrap()
}

fn point(x: i32, y: i32) -> world::import::MapPoint {
    world::import::MapPoint {
        x: Fx::from_int(x),
        y: Fx::from_int(y),
    }
}

#[test]
fn object_layers_produce_every_shape_with_names_classes_and_properties() {
    let map = map();
    assert_eq!(map.layers.len(), 1);
    assert_eq!(
        map.layers[0].tiles.get(world::TileCoord { x: 0, y: 0 }).id,
        1
    );
    assert_eq!(
        map.layers[0].tiles.get(world::TileCoord { x: 1, y: 0 }).id,
        2
    );
    assert_eq!(map.tilesets.len(), 1);
    assert_eq!(map.tilesets[0].first_gid, 5);
    assert_eq!(map.tilesets[0].name, "external");
    assert_eq!(map.object_layers.len(), 1);
    assert_eq!(map.object_layers[0].name, "Objects");
    assert_eq!(
        map.object_layers[0].properties.get("layer_tag"),
        Some(&PropertyValue::String("objects".into()))
    );

    assert_eq!(map.objects.len(), 4);
    let objects: std::collections::BTreeMap<_, _> = map
        .objects
        .iter()
        .map(|object| (object.name.as_str(), object))
        .collect();
    let box_object = objects["box"];
    assert_eq!(box_object.id, 1);
    assert_eq!(box_object.class, "trigger");
    assert_eq!(box_object.layer, "Objects");
    assert_eq!(box_object.shape, ObjectShape::Rectangle);
    assert_eq!(box_object.x, Fx::from_int(1));
    assert_eq!(box_object.y, Fx::from_int(2));
    assert_eq!(box_object.width, Fx::from_int(2));
    assert_eq!(box_object.height, Fx::from_int(3));
    assert_eq!(box_object.rotation, Fx::from_int(90));
    assert_eq!(
        box_object.properties.get("hp"),
        Some(&PropertyValue::Int(5))
    );
    assert_eq!(
        box_object.properties.get("solid"),
        Some(&PropertyValue::Bool(true))
    );

    let spawn = objects["spawn"];
    assert_eq!(spawn.class, "marker");
    assert_eq!(spawn.shape, ObjectShape::Point);
    assert_eq!(
        spawn.properties.get("target"),
        Some(&PropertyValue::Object(1))
    );

    let zone = objects["zone"];
    assert_eq!(zone.class, "area");
    assert_eq!(
        zone.shape,
        ObjectShape::Polygon(vec![point(0, 0), point(1, 0), point(1, 1)])
    );

    let route = objects["route"];
    assert_eq!(route.class, "path");
    assert_eq!(
        route.shape,
        ObjectShape::Polyline(vec![point(0, 0), point(2, 1)])
    );
}

#[test]
fn world_units_keep_tiled_pixel_coordinates() {
    let map = TiledMap::from_file_with(path(), TiledUnits::World).unwrap();
    let box_object: &MapObject = map
        .objects
        .iter()
        .find(|object| object.name == "box")
        .unwrap();
    assert_eq!(box_object.x, Fx::from_int(16));
    assert_eq!(box_object.y, Fx::from_int(32));
    assert_eq!(box_object.width, Fx::from_int(32));
    let zone = map
        .objects
        .iter()
        .find(|object| object.name == "zone")
        .unwrap();
    assert_eq!(
        zone.shape,
        ObjectShape::Polygon(vec![
            world::import::MapPoint {
                x: Fx::ZERO,
                y: Fx::ZERO
            },
            world::import::MapPoint {
                x: Fx::from_int(16),
                y: Fx::ZERO
            },
            world::import::MapPoint {
                x: Fx::from_int(16),
                y: Fx::from_int(16)
            },
        ])
    );
}

#[test]
fn external_tileset_and_object_errors_name_their_source() {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/tiled_objects.tmj.json"
    ))
    .unwrap()
    .replace("tiled_external.tsj.json", "missing.tsj.json");
    let error = TiledMap::from_json(&json).unwrap_err();
    assert!(error.to_string().contains("missing.tsj.json"), "{error}");

    let json = r#"{
        "orientation":"orthogonal","tilewidth":16,"tileheight":16,"width":1,"height":1,
        "tilesets":[],
        "layers":[{"type":"objectgroup","name":"Actors","objects":[
            {"id":1,"name":"spawn","x":0,"y":0,"point":true,
             "polygon":[{"x":0,"y":0}],"polyline":[{"x":1,"y":1}]}
        ]}]
    }"#;
    let error = TiledMap::from_json(json).unwrap_err();
    assert!(error.to_string().contains("spawn"), "{error}");
}
