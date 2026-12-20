use std::collections::BTreeSet;

use serde_json::{Value, json};
use world::import::TiledMap;
use world::rooms::{
    GenError, Movement, PREVIEW_LEDGE, PREVIEW_OPEN, Platformer, ReachGrid, Recipe, RoomError,
    RoomTemplate, TemplateSet, generate,
};
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, TileRect};

const T: i64 = 16;
const LEDGE: Tile = Tile {
    id: 2,
    solid: false,
    opaque: false,
};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

/// A map from rows of `#` (solid), `-` (one-way ledge) and `.` (open), one room covering it.
fn grid(rows: &[&str], movement: Movement) -> ReachGrid {
    let wall = Tile {
        id: 1,
        solid: true,
        opaque: true,
    };
    let tiles: Vec<Tile> = rows
        .iter()
        .flat_map(|r| {
            r.bytes().map(|b| match b {
                b'#' => wall,
                b'-' => LEDGE,
                _ => Tile::EMPTY,
            })
        })
        .collect();
    let w = rows[0].len() as u32;
    let map = TileMap::from_grid(0, 0, empty, w, &tiles);
    let rect = TileRect {
        min: at(0, 0),
        size: [w, rows.len() as u32],
    };
    ReachGrid::new(&map, &[rect], rect, movement).unwrap()
}

fn jumper(jump_height: u32, height: u32) -> Movement {
    Movement::Platformer(Platformer {
        jump_height,
        jump_distance: 2,
        dash: 0,
        wall_jump: false,
        height,
    })
}

/// A floor (feet on row 8) under a wall-to-wall row 6 of `ledge`, which needs a rise of 3.
fn spanned(ledge: char) -> Vec<String> {
    (0..10)
        .map(|y| {
            (0..12)
                .map(|x| match (x, y) {
                    (0 | 11, _) | (_, 0 | 9) => '#',
                    (_, 6) => ledge,
                    _ => '.',
                })
                .collect()
        })
        .collect()
}

fn reaches(rows: &[String], movement: Movement, from: TileCoord, to: TileCoord) -> bool {
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let g = grid(&rows, movement);
    g.search(from).unwrap().steps(to).is_some()
}

#[test]
fn a_one_way_ledge_is_jumped_through_from_below_and_dropped_through_from_above() {
    let (floor, top) = (at(2, 8), at(5, 5));
    let ledges = spanned('-');
    assert!(reaches(&ledges, jumper(3, 1), floor, top));
    assert!(!reaches(&ledges, jumper(2, 1), floor, top), "a rise of 3");
    assert!(reaches(&ledges, jumper(3, 1), top, floor));
    let solid = spanned('#');
    assert!(!reaches(&solid, jumper(3, 1), floor, top));
    assert!(!reaches(&solid, jumper(3, 1), top, floor));
}

#[test]
fn a_one_way_ledge_is_stood_on_and_caught_by_a_fall_but_is_open_to_fit() {
    let rows = spanned('-');
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let g = grid(&rows, jumper(3, 2));
    assert!(g.is_node(at(4, 5)));
    assert!(
        !g.is_node(at(4, 6)),
        "feet inside a ledge do not rest on it"
    );
    assert_eq!(g.landing(at(4, 2)), Some(at(4, 5)));
    assert!(
        g.fits(at(4, 7)),
        "a two-tall player fits with its head in the ledge"
    );
    let top = grid(&rows, Movement::TopDown);
    assert!(top.is_node(at(4, 6)), "top-down treats ledges as open");
}

/// A 16 by 10 arena with a solid border, feet on row 8 and a wall-to-wall row 6 of tile 2; a
/// `player` spawn at x 2 on the floor and a waypoint at x 12 on the ledge.
fn arena(props: Value) -> Value {
    let (w, h) = (16usize, 10usize);
    let mut solid = vec![0u32; w * h];
    for y in 0..h {
        for x in 0..w {
            let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            solid[y * w + x] = if edge { 1 } else { u32::from(y == 6) * 2 };
        }
    }
    let point = |class: &str, x: i64, y: i64, props: Value| {
        json!({"id": 1, "name": class, "class": class, "point": true, "x": x * T, "y": y * T,
               "width": 0, "height": 0, "rotation": 0, "properties": props})
    };
    let player = json!([{"name": "kind", "type": "string", "value": "player"}]);
    json!({
        "width": w, "height": h, "tilewidth": T, "tileheight": T, "orientation": "orthogonal",
        "properties": props,
        "tilesets": [{"firstgid": 1, "name": "crypt", "tilewidth": T, "tileheight": T, "tilecount": 64, "columns": 8}],
        "layers": [
            {"type": "tilelayer", "name": "solid", "width": w, "height": h, "x": 0, "y": 0, "data": solid},
            {"type": "objectgroup", "name": "objects", "objects": [
                point("spawn", 2, 9, player),
                point("waypoint", 12, 6, json!([])),
            ]},
        ],
    })
}

fn props(one_way: Option<Value>) -> Value {
    let mut list = vec![json!({"name": "tags", "type": "string", "value": "boss"})];
    if let Some(v) = one_way {
        let kind = if v.is_string() { "string" } else { "int" };
        list.push(json!({"name": "one_way_tiles", "type": kind, "value": v}));
    }
    Value::Array(list)
}

fn load(map: &Value) -> Result<RoomTemplate, RoomError> {
    let map = TiledMap::from_json(&map.to_string()).expect("the test map parses");
    RoomTemplate::from_tiled("arena", &map)
}

fn recipe() -> Recipe {
    let json = json!({
        "version": 1,
        "name": "arena",
        "movement": {"mode": "platformer", "jump_height": 3, "jump_distance": 4, "height": 1},
        "main": [{"tag": "boss"}],
        "bounds": [64, 64],
        "max_attempts": 2,
        "decor": [{"pass": "scatter", "layer": "decor", "tiles": [9], "chance": [1, 1], "on": "floor"}]
    });
    Recipe::from_json(&json.to_string()).unwrap()
}

#[test]
fn templates_name_one_way_tiles_by_map_or_tileset_property() {
    let ids = |t: RoomTemplate| t.one_way.into_iter().collect::<Vec<_>>();
    assert_eq!(
        ids(load(&arena(props(Some(json!("2, 5"))))).unwrap()),
        [2, 5]
    );
    assert_eq!(ids(load(&arena(props(Some(json!(2))))).unwrap()), [2]);
    assert!(load(&arena(props(None))).unwrap().one_way.is_empty());
    let mut on_tileset = arena(props(None));
    on_tileset["tilesets"][0]["properties"] =
        json!([{"name": "one_way_tiles", "type": "string", "value": "2"}]);
    assert_eq!(ids(load(&on_tileset).unwrap()), [2]);
    for bad in [json!("2,x"), json!("0"), json!(70000)] {
        let err = load(&arena(props(Some(bad)))).unwrap_err();
        assert!(err.to_string().contains("one_way_tiles"), "{err}");
    }
    let err = load(&arena(props(Some(json!("1,2")))))
        .unwrap_err()
        .to_string();
    assert!(err.contains("seal_tile"), "{err}");
    let mut t = load(&arena(props(None))).unwrap();
    t.layers[0].tiles[16] = 2;
    t.one_way = BTreeSet::from([2]);
    let err = t.validate().unwrap_err().to_string();
    assert!(err.contains("open outside a door"), "{err}");
}

#[test]
fn a_level_stitches_ledges_as_open_tiles_and_checks_them_as_ledges() {
    let ledges = arena(props(Some(json!("2")))).to_string();
    let set = TemplateSet::from_tiled_json(&[("arena", ledges.as_str())]).unwrap();
    let level = generate(&set, &recipe(), 3).unwrap();
    assert_eq!(level.tiles.get(at(5, 6)), LEDGE);
    assert!(
        level.tiles.get(at(0, 6)).solid,
        "a solid tile is never a ledge"
    );
    assert_eq!(level.start, Some(at(2, 8)));
    assert_eq!(level.exit, Some(at(12, 5)));
    let decor = &level.layers["decor"];
    assert_eq!(decor.get(at(5, 6)).id, 0, "no scatter on a ledge");
    assert_eq!(
        decor.get(at(5, 5)).id,
        9,
        "a ledge is floor for the cell above"
    );
    let (size, pixels) = level.preview_rgba(&set, 1);
    let rgb = |c: TileCoord| {
        let i = 4 * (c.y as usize * size[0] as usize + c.x as usize);
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    assert_eq!(rgb(at(5, 6)), PREVIEW_LEDGE);
    assert_eq!(rgb(at(5, 7)), PREVIEW_OPEN);

    let solid = arena(props(None)).to_string();
    let set = TemplateSet::from_tiled_json(&[("arena", solid.as_str())]).unwrap();
    assert!(matches!(
        generate(&set, &recipe(), 3),
        Err(GenError::NoLayout { reach: 2, .. })
    ));
}
