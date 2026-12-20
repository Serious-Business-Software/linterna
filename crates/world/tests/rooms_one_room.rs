use serde_json::{Value, json};
use world::TileCoord;
use world::rooms::{Failure, GenError, Recipe, RoomError, TemplateSet, generate};

const T: i64 = 16;

/// A 16 by 10 arena: a solid border, feet on row 8, and a ledge on row 6 from x 10 to the right
/// wall, so its top needs a rise of 3. A `player` spawn stands at x 2 and a waypoint on the ledge
/// at x 12.
fn arena() -> String {
    let (w, h) = (16usize, 10usize);
    let mut solid = vec![0u32; w * h];
    for y in 0..h {
        for x in 0..w {
            let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            if edge || (y == 6 && x >= 10) {
                solid[y * w + x] = 1;
            }
        }
    }
    let point = |class: &str, x: i64, y: i64, props: Value| {
        json!({"id": 1, "name": class, "class": class, "point": true, "x": x * T, "y": y * T,
               "width": 0, "height": 0, "rotation": 0, "properties": props})
    };
    let player = json!([{"name": "kind", "type": "string", "value": "player"}]);
    json!({
        "width": w, "height": h, "tilewidth": T, "tileheight": T, "orientation": "orthogonal",
        "properties": [{"name": "tags", "type": "string", "value": "boss"}],
        "tilesets": [{"firstgid": 1, "name": "crypt", "tilewidth": T, "tileheight": T, "tilecount": 64, "columns": 8}],
        "layers": [
            {"type": "tilelayer", "name": "solid", "width": w, "height": h, "x": 0, "y": 0, "data": solid},
            {"type": "objectgroup", "name": "objects", "objects": [
                point("spawn", 2, 9, player),
                point("waypoint", 12, 6, json!([])),
            ]},
        ],
    })
    .to_string()
}

fn recipe(jump_height: u32) -> Recipe {
    let json = json!({
        "version": 1,
        "name": "arena",
        "movement": {"mode": "platformer", "jump_height": jump_height, "jump_distance": 4, "height": 1},
        "main": [{"tag": "boss"}],
        "bounds": [64, 64],
        "max_attempts": 3
    });
    Recipe::from_json(&json.to_string()).expect("a one-room recipe parses")
}

fn set() -> TemplateSet {
    let arena = arena();
    TemplateSet::from_tiled_json(&[("arena", arena.as_str())]).unwrap()
}

#[test]
fn a_one_room_level_is_both_entrance_and_exit() {
    let level = generate(&set(), &recipe(3), 7).unwrap();
    assert_eq!(level.rooms.len(), 1);
    let room = &level.rooms[0];
    assert!(room.main_path && room.required && room.parent.is_none());
    assert_eq!(room.template, "arena");
    assert!(level.links.is_empty());
    assert_eq!(level.start, Some(TileCoord { x: 2, y: 8 }));
    assert_eq!(level.exit, Some(TileCoord { x: 12, y: 5 }));
    assert!(level.stats.path_steps.is_some_and(|s| s >= 1));
    assert_eq!(level.stats.main_rooms, 1);
    assert_eq!(level.stats.dead_ends, 0);
}

#[test]
fn a_one_room_level_still_checks_the_way_from_start_to_exit() {
    match generate(&set(), &recipe(2), 7) {
        Err(GenError::NoLayout {
            attempts: 3,
            reach: 3,
            last: Failure::Reach(why),
            ..
        }) => assert!(why.contains("room 0 (arena)"), "{why}"),
        other => panic!("expected a reach failure, got {other:?}"),
    }
}

#[test]
fn a_recipe_with_no_main_step_is_refused() {
    let json = json!({"version": 1, "name": "none", "movement": {"mode": "none"}, "main": []});
    assert!(matches!(
        Recipe::from_json(&json.to_string()),
        Err(RoomError::Recipe { field, .. }) if field == "main"
    ));
}
