use fixed::Fx;
use serde_json::{Value, json};
use world::import::{PropertyValue, TiledMap};
use world::rooms::{ObjectKind, RoomError, RoomTemplate, Side};

const T: i64 = 16;

/// A 8 by 6 room: a solid border, open wherever a door object lies, plus the layers and objects
/// given.
fn room(props: Value, layers: Vec<Value>, objects: Vec<Value>) -> Value {
    let (w, h) = (8, 6);
    let tile = |v: &Value| v.as_i64().unwrap_or(0) / T;
    let in_door = |x: i64, y: i64| {
        objects.iter().any(|o| {
            o["class"] == "door"
                && (tile(&o["x"])..tile(&o["x"]) + tile(&o["width"]).max(1)).contains(&x)
                && (tile(&o["y"])..tile(&o["y"]) + tile(&o["height"]).max(1)).contains(&y)
        })
    };
    let mut solid = vec![0u32; w * h];
    for y in 0..h {
        for x in 0..w {
            let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            if edge && !in_door(x as i64, y as i64) {
                solid[y * w + x] = 1;
            }
        }
    }
    let mut all = vec![
        json!({"type": "tilelayer", "name": "solid", "width": w, "height": h, "x": 0, "y": 0, "data": solid}),
    ];
    all.extend(layers);
    all.push(json!({"type": "objectgroup", "name": "objects", "objects": objects}));
    json!({
        "width": w, "height": h, "tilewidth": T, "tileheight": T, "orientation": "orthogonal",
        "properties": props,
        "tilesets": [{"firstgid": 1, "name": "crypt", "tilewidth": T, "tileheight": T, "tilecount": 64, "columns": 8}],
        "layers": all,
    })
}

fn tags(v: &str) -> Value {
    json!([{"name": "tags", "type": "string", "value": v}])
}

fn rect(class: &str, [x, y, w, h]: [i64; 4], props: Value) -> Value {
    json!({"id": 1, "name": class, "class": class, "x": x * T, "y": y * T, "width": w * T, "height": h * T, "rotation": 0, "properties": props})
}

fn point(class: &str, x: i64, y: i64, props: Value) -> Value {
    json!({"id": 2, "name": format!("{class}_pt"), "class": class, "point": true, "x": x * T, "y": y * T, "width": 0, "height": 0, "rotation": 0, "properties": props})
}

fn left_door() -> Value {
    rect("door", [0, 2, 1, 3], json!([]))
}

fn load(map: &Value) -> Result<RoomTemplate, RoomError> {
    let map = TiledMap::from_json(&map.to_string()).expect("the test map parses");
    RoomTemplate::from_tiled("test_room", &map)
}

fn refused(map: &Value, needle: &str) {
    match load(map) {
        Err(RoomError::Template { id, message }) => {
            assert_eq!(id, "test_room");
            assert!(
                message.contains(needle),
                "{message:?} should mention {needle:?}"
            );
        }
        other => panic!("expected a refusal mentioning {needle:?}, got {other:?}"),
    }
}

#[test]
fn a_template_reads_its_size_tags_layers_doors_and_objects() {
    let props = json!([
        {"name": "tags", "type": "string", "value": "crypt, combat"},
        {"name": "weight", "type": "int", "value": 7},
        {"name": "seal_tile", "type": "int", "value": 9}
    ]);
    let mut back = vec![0u32; 48];
    back[9] = 4;
    let layers = vec![
        json!({"type": "tilelayer", "name": "back", "width": 8, "height": 6, "x": 0, "y": 0, "data": back}),
        json!({"type": "tilelayer", "name": "spikes", "width": 8, "height": 6, "x": 0, "y": 0, "data": vec![0u32; 48],
               "properties": [{"name": "solid", "type": "bool", "value": true}, {"name": "into", "type": "string", "value": "ignored"}]}),
        json!({"type": "tilelayer", "name": "moss", "width": 8, "height": 6, "x": 0, "y": 0, "data": vec![0u32; 48],
               "properties": [{"name": "into", "type": "string", "value": "decor"}]}),
    ];
    let objects = vec![
        left_door(),
        rect(
            "door",
            [7, 1, 1, 2],
            json!([{"name": "kind", "type": "string", "value": "wide"}]),
        ),
        rect("door", [3, 0, 2, 1], json!([])),
        rect("door", [2, 5, 3, 1], json!([])),
        point(
            "spawn",
            3,
            5,
            json!([{"name": "table", "type": "string", "value": "enemies"}]),
        ),
        point("loot", 5, 5, json!([])),
        rect(
            "waypoint",
            [1, 1, 2, 2],
            json!([{"name": "hp", "type": "int", "value": 3}]),
        ),
    ];
    let t = load(&room(props, layers, objects)).unwrap();
    assert_eq!(t.id, "test_room");
    assert_eq!(t.size, [8, 6]);
    assert_eq!(
        t.tags.iter().map(String::as_str).collect::<Vec<_>>(),
        ["combat", "crypt"]
    );
    assert_eq!((t.weight, t.seal_tile), (7, 9));
    assert_eq!(t.tileset.as_deref(), Some("crypt"));
    let summary: Vec<_> = t
        .layers
        .iter()
        .map(|l| (l.name.as_str(), l.collision))
        .collect();
    assert_eq!(
        summary,
        [
            ("solid", true),
            ("back", false),
            ("ignored", true),
            ("decor", false)
        ]
    );
    assert_eq!(t.layers[0].tiles.len(), 48);
    assert_eq!(t.layers[0].tiles[0], 1);
    assert_eq!(t.layers[0].tiles[2 * 8], 0, "the door cell stays open");
    assert_eq!(t.layers[1].tiles[9], 4);
    let doors: Vec<_> = t
        .doors
        .iter()
        .map(|d| (d.side, d.offset, d.width, d.kind.as_str()))
        .collect();
    assert_eq!(
        doors,
        [
            (Side::Left, 2, 3, ""),
            (Side::Right, 1, 2, "wide"),
            (Side::Top, 3, 2, ""),
            (Side::Bottom, 2, 3, "")
        ]
    );
    assert_eq!(t.objects.len(), 3);
    let spawn = &t.objects[0];
    assert_eq!(spawn.kind, ObjectKind::Spawn);
    assert_eq!((spawn.x, spawn.y), (Fx::from_int(3), Fx::from_int(5)));
    assert_eq!(spawn.table.as_deref(), Some("enemies"));
    assert_eq!(t.objects[1].kind, ObjectKind::Loot);
    assert_eq!(t.objects[1].table, None);
    let marker = &t.objects[2];
    assert_eq!(
        (marker.kind, marker.class.as_str()),
        (ObjectKind::Marker, "waypoint")
    );
    assert_eq!(
        (marker.width, marker.height),
        (Fx::from_int(2), Fx::from_int(2))
    );
    assert_eq!(marker.properties.get("hp"), Some(&PropertyValue::Int(3)));
    assert!(t.variant_weights.is_empty());
    assert!(t.objects.iter().all(|o| o.variant.is_none()));
}

#[test]
fn door_sides_come_from_the_edge_and_corners_need_a_side() {
    let corner = rect("door", [0, 0, 1, 1], json!([]));
    refused(&room(tags("a"), vec![], vec![corner]), "side");
    let named = rect(
        "door",
        [0, 0, 1, 1],
        json!([{"name": "side", "type": "string", "value": "top"}]),
    );
    let t = load(&room(tags("a"), vec![], vec![named])).unwrap();
    assert_eq!((t.doors[0].side, t.doors[0].offset), (Side::Top, 0));
    let wrong = rect(
        "door",
        [0, 2, 1, 3],
        json!([{"name": "side", "type": "string", "value": "top"}]),
    );
    refused(&room(tags("a"), vec![], vec![wrong]), "side");
    refused(
        &room(
            tags("a"),
            vec![],
            vec![rect("door", [3, 2, 1, 2], json!([]))],
        ),
        "edge",
    );
    refused(
        &room(
            tags("a"),
            vec![],
            vec![rect("door", [0, 2, 2, 2], json!([]))],
        ),
        "edge",
    );
    let half = json!({"id": 1, "name": "door", "class": "door", "x": 0, "y": 24, "width": 16, "height": 32, "rotation": 0});
    refused(&room(tags("a"), vec![], vec![half]), "whole-tile");
}

#[test]
fn bad_maps_and_objects_are_refused_naming_the_template() {
    refused(&room(json!([]), vec![], vec![left_door()]), "tags");
    let heavy = json!([{"name": "tags", "type": "string", "value": "a"}, {"name": "weight", "type": "int", "value": 1001}]);
    refused(&room(heavy, vec![], vec![left_door()]), "weight");
    let seal = json!([{"name": "tags", "type": "string", "value": "a"}, {"name": "seal_tile", "type": "int", "value": 70000}]);
    refused(&room(seal, vec![], vec![left_door()]), "seal_tile");
    let mut iso = room(tags("a"), vec![], vec![left_door()]);
    iso["orientation"] = json!("isometric");
    refused(&iso, "orthogonal");
    let small = json!({"type": "tilelayer", "name": "back", "width": 4, "height": 6, "x": 0, "y": 0, "data": vec![0u32; 24]});
    refused(&room(tags("a"), vec![small], vec![left_door()]), "\"back\"");
    let mut two = room(tags("a"), vec![], vec![left_door()]);
    two["tilesets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"firstgid": 65, "name": "other", "tilewidth": T, "tileheight": T, "tilecount": 4, "columns": 2}));
    refused(&two, "tileset");
    let mut turned = point("spawn", 2, 2, json!([]));
    turned["rotation"] = json!(90);
    refused(&room(tags("a"), vec![], vec![turned]), "rotated");
    refused(
        &room(tags("a"), vec![], vec![point("loot", 9, 2, json!([]))]),
        "outside",
    );
    let mut flipped = vec![0u32; 48];
    flipped[10] = 0x8000_0003;
    let layer = json!({"type": "tilelayer", "name": "back", "width": 8, "height": 6, "x": 0, "y": 0, "data": flipped});
    refused(&room(tags("a"), vec![layer], vec![left_door()]), "flips");
}
