use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Value, json};
use world::import::TiledMap;
use world::rooms::{RoomError, RoomTemplate, TemplateSet};

const T: i64 = 16;

/// An 8 by 6 room with a solid border, open at a left door on rows 2..5, plus extra layers and
/// object layers.
fn room(props: Value, layers: Vec<Value>, object_layers: Vec<Value>) -> Value {
    let (w, h) = (8usize, 6usize);
    let mut solid = vec![0u32; w * h];
    for y in 0..h {
        for x in 0..w {
            let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            if edge && !(x == 0 && (2..5).contains(&y)) {
                solid[y * w + x] = 1;
            }
        }
    }
    let door = json!({"id": 1, "name": "door", "class": "door", "x": 0, "y": 2 * T, "width": T, "height": 3 * T, "rotation": 0});
    let mut all = vec![
        json!({"type": "tilelayer", "name": "solid", "width": w, "height": h, "x": 0, "y": 0, "data": solid}),
    ];
    all.extend(layers);
    all.push(json!({"type": "objectgroup", "name": "objects", "objects": [door]}));
    all.extend(object_layers);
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

fn tiles(name: &str, set: &[(usize, u32)], props: Value) -> Value {
    let mut data = vec![0u32; 48];
    for &(i, id) in set {
        data[i] = id;
    }
    json!({"type": "tilelayer", "name": name, "width": 8, "height": 6, "x": 0, "y": 0, "data": data, "properties": props})
}

fn string_prop(name: &str, value: &str) -> Value {
    json!({"name": name, "type": "string", "value": value})
}

fn load(map: &Value) -> Result<RoomTemplate, RoomError> {
    let map = TiledMap::from_json(&map.to_string()).expect("the test map parses");
    RoomTemplate::from_tiled("test_room", &map)
}

fn refused(result: Result<RoomTemplate, RoomError>, needle: &str) {
    match result {
        Err(RoomError::Template { message, .. }) => {
            assert!(
                message.contains(needle),
                "{message:?} should mention {needle:?}"
            );
        }
        other => panic!("expected a refusal mentioning {needle:?}, got {other:?}"),
    }
}

#[test]
fn variant_layers_name_their_group_option_and_weight() {
    let layers = vec![
        tiles(
            "crates",
            &[(9, 5)],
            json!([string_prop("variant", "props"), string_prop("into", "decor"),
                   {"name": "variant_weight", "type": "int", "value": 3}]),
        ),
        tiles(
            "pillars",
            &[(10, 6)],
            json!([string_prop("variant", "props")]),
        ),
        tiles(
            "crates_again",
            &[(11, 5)],
            json!([string_prop("variant", "props"), string_prop("option", "crates"),
                   {"name": "variant_weight", "type": "int", "value": 9}]),
        ),
    ];
    let loot = json!({"id": 3, "name": "chest", "class": "loot", "point": true, "x": 32, "y": 64, "width": 0, "height": 0, "rotation": 0});
    let objects = vec![
        json!({"type": "objectgroup", "name": "crate_loot", "objects": [loot],
        "properties": [string_prop("variant", "props"), string_prop("option", "crates")]}),
    ];
    let t = load(&room(tags("a"), layers, objects)).unwrap();
    let key = |g: &str, o: &str| (g.to_owned(), o.to_owned());
    assert_eq!(t.layers[1].variant, Some(key("props", "crates")));
    assert_eq!(t.layers[1].name, "decor");
    assert_eq!(t.layers[2].variant, Some(key("props", "pillars")));
    assert_eq!(t.layers[3].variant, Some(key("props", "crates")));
    assert_eq!(t.variant_weights.len(), 2);
    assert_eq!(
        t.variant_weights[&key("props", "crates")],
        3,
        "the first layer of an option sets its weight"
    );
    assert_eq!(t.variant_weights[&key("props", "pillars")], 1);
    assert_eq!(t.objects[0].variant, Some(key("props", "crates")));
    assert_eq!(t.layers[0].variant, None);
}

#[test]
fn variants_refuse_duplicate_object_layers_doors_and_bad_weights() {
    let twice = vec![json!({"type": "objectgroup", "name": "objects", "objects": []})];
    refused(load(&room(tags("a"), vec![], twice)), "two object layers");
    let heavy = tiles(
        "x",
        &[],
        json!([string_prop("variant", "g"), {"name": "variant_weight", "type": "int", "value": 0}]),
    );
    refused(
        load(&room(tags("a"), vec![heavy], vec![])),
        "variant_weight",
    );
    let door = json!({"id": 9, "name": "d", "class": "door", "x": 7 * T, "y": T, "width": T, "height": T, "rotation": 0});
    let in_variant = vec![
        json!({"type": "objectgroup", "name": "extra", "objects": [door], "properties": [string_prop("variant", "g")]}),
    ];
    refused(load(&room(tags("a"), vec![], in_variant)), "variant layer");
}

#[test]
fn edges_are_closed_except_at_doors() {
    let mut open = room(tags("a"), vec![], vec![]);
    open["layers"][0]["data"][8 * 3 + 7] = json!(0);
    refused(load(&open), "edge cell [7, 3]");
    let blocks_door = tiles(
        "rubble",
        &[(8 * 3, 2)],
        json!([string_prop("variant", "g"), {"name": "solid", "type": "bool", "value": true}]),
    );
    refused(
        load(&room(tags("a"), vec![blocks_door], vec![])),
        "covers door cell [0, 3]",
    );
    let art_on_door = tiles("moss", &[(8 * 3, 2)], json!([]));
    assert!(
        load(&room(tags("a"), vec![art_on_door], vec![])).is_ok(),
        "art may cover a door"
    );
    let variant_edge = tiles(
        "wall",
        &[(8 * 3 + 7, 2)],
        json!([string_prop("variant", "g"), {"name": "solid", "type": "bool", "value": true}]),
    );
    let mut needs_base = room(tags("a"), vec![variant_edge], vec![]);
    needs_base["layers"][0]["data"][8 * 3 + 7] = json!(0);
    refused(load(&needs_base), "edge cell [7, 3]");
}

#[test]
fn validate_checks_tags_doors_and_sizes_of_hand_built_templates() {
    let base = load(&room(tags("a"), vec![], vec![])).unwrap();
    assert_eq!(base.validate(), Ok(()));
    let mut bad = base.clone();
    bad.tags.insert("Bad Tag".into());
    assert!(
        matches!(bad.validate(), Err(RoomError::Template { message, .. }) if message.contains("tags"))
    );
    let mut wide = base.clone();
    wide.doors[0].width = 65;
    assert!(
        matches!(wide.validate(), Err(RoomError::Template { message, .. }) if message.contains("door 0"))
    );
    let mut overlap = base.clone();
    let mut second = overlap.doors[0].clone();
    second.offset = 3;
    second.width = 1;
    overlap.doors.push(second);
    assert!(
        matches!(overlap.validate(), Err(RoomError::Template { message, .. }) if message.contains("overlaps"))
    );
    let mut tiny = base.clone();
    tiny.size = [3, 6];
    assert!(tiny.validate().is_err());
    let cells: Vec<_> = base.door_cells(&base.doors[0]).collect();
    assert_eq!(cells, [[0, 2], [0, 3], [0, 4]]);
}

fn named(id: &str, tileset: &str) -> RoomTemplate {
    let mut t = load(&room(tags("a"), vec![], vec![])).unwrap();
    t.id = id.into();
    t.tileset = Some(tileset.into());
    t
}

#[test]
fn a_set_sorts_by_id_and_refuses_duplicates_and_mixed_tilesets() {
    let set = TemplateSet::new(vec![named("b", "crypt"), named("a", "crypt")]).unwrap();
    let ids: Vec<_> = set.templates().iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
    let dup = TemplateSet::new(vec![named("a", "crypt"), named("a", "crypt")]);
    assert!(matches!(dup, Err(RoomError::Template { id, .. }) if id == "a"));
    let mixed = TemplateSet::new(vec![named("a", "crypt"), named("b", "ice")]);
    assert!(
        matches!(mixed, Err(RoomError::Template { id, message }) if id == "b" && message.contains("tileset"))
    );
    let json = room(tags("a"), vec![], vec![]).to_string();
    let set = TemplateSet::from_tiled_json(&[("z", &json), ("y", &json)]).unwrap();
    assert_eq!(set.templates()[0].id, "y");
    let broken = TemplateSet::from_tiled_json(&[("x", "{")]);
    assert!(matches!(broken, Err(RoomError::Template { id, .. }) if id == "x"));
}

fn temp_dir() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("linterna-rooms-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn load_dir_reads_tmj_files_in_name_order_and_skips_others() {
    let dir = temp_dir();
    let json = room(tags("a"), vec![], vec![]).to_string();
    std::fs::write(dir.join("b_room.tmj"), &json).unwrap();
    std::fs::write(dir.join("a_room.tmj.json"), &json).unwrap();
    std::fs::write(dir.join("notes.txt"), "not a room").unwrap();
    std::fs::write(dir.join("crypt.recipe.json"), "{}").unwrap();
    let set = TemplateSet::load_dir(&dir).unwrap();
    let ids: Vec<_> = set.templates().iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["a_room", "b_room"]);
    std::fs::write(dir.join("c_room.tmj"), "[]").unwrap();
    assert!(
        matches!(TemplateSet::load_dir(&dir), Err(RoomError::Template { id, .. }) if id == "c_room")
    );
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(TemplateSet::load_dir(&dir).is_err());
}
