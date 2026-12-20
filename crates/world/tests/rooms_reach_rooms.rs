use std::collections::{BTreeMap, BTreeSet};

use fixed::Fx;
use world::import::{PropertyMap, PropertyValue};
use world::rooms::{
    Failure, Level, LevelStats, Movement, ObjectKind, PlacedObject, PlacedRoom, Platformer,
    ReachGrid, RoomTemplate, TemplateLayer, TemplateObject, check_level, check_spots, object_cell,
};
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, TileRect};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn rect(x: i32, w: u32, h: u32) -> TileRect {
    TileRect {
        min: at(x, 0),
        size: [w, h],
    }
}

fn map(rows: &[&str]) -> TileMap {
    let wall = Tile {
        id: 1,
        solid: true,
        opaque: true,
    };
    let tiles: Vec<Tile> = rows
        .iter()
        .flat_map(|r| {
            r.bytes()
                .map(|b| if b == b'#' { wall } else { Tile::EMPTY })
        })
        .collect();
    TileMap::from_grid(0, 0, empty, rows[0].len() as u32, &tiles)
}

fn jumper() -> Movement {
    Movement::Platformer(Platformer {
        jump_height: 2,
        jump_distance: 2,
        dash: 0,
        wall_jump: false,
        height: 1,
    })
}

/// A 1 by 1 object over the cell `(x, y)`.
fn object(room: u32, kind: ObjectKind, class: &str, x: i32, y: i32, player: bool) -> PlacedObject {
    let mut properties = PropertyMap::new();
    if player {
        properties.insert("kind".into(), PropertyValue::String("player".into()));
    }
    PlacedObject {
        room,
        kind,
        class: class.into(),
        name: format!("{class}_{x}_{y}"),
        x: Fx::from_int(x),
        y: Fx::from_int(y),
        width: Fx::ONE,
        height: Fx::ONE,
        pick: None,
        properties,
    }
}

fn waypoint(room: u32, x: i32, y: i32) -> PlacedObject {
    object(room, ObjectKind::Marker, "waypoint", x, y, false)
}

/// Rooms given as (rect, parent, required, main path), on the map drawn by `rows`.
fn level(
    rows: &[&str],
    rooms: &[(TileRect, Option<u32>, bool, bool)],
    objects: Vec<PlacedObject>,
) -> Level {
    let rooms = rooms
        .iter()
        .enumerate()
        .map(|(i, &(rect, parent, required, main_path))| PlacedRoom {
            node: i as u32,
            template: format!("t{i}"),
            tag: "room".into(),
            rect,
            parent,
            depth: 0,
            required,
            main_path,
            variants: BTreeMap::new(),
        })
        .collect();
    let bounds = TileRect {
        min: at(0, 0),
        size: [rows[0].len() as u32, rows.len() as u32],
    };
    Level {
        seed: 0,
        attempt: 0,
        sub_seed: 0,
        recipe: "test".into(),
        bounds,
        tiles: map(rows),
        layers: BTreeMap::new(),
        rooms,
        links: Vec::new(),
        objects,
        start: None,
        exit: None,
        stats: LevelStats::default(),
    }
}

/// Three rooms on one floor (feet on row 4): the entrance, the exit and a side room behind a
/// wall too tall to jump, with a pillar too tall to jump inside it at x 20.
const THREE: [&str; 6] = [
    "########################",
    "#...............#......#",
    "#...............#...#..#",
    "#...............#...#..#",
    "#...............#...#..#",
    "########################",
];

fn three(side_required: bool, objects: Vec<PlacedObject>) -> Level {
    let rooms = [
        (rect(0, 8, 6), None, true, true),
        (rect(8, 8, 6), Some(0), true, true),
        (rect(16, 8, 6), Some(1), side_required, false),
    ];
    level(&THREE, &rooms, objects)
}

#[test]
fn object_cells_are_the_cells_above_their_bottom_edge() {
    let n = Fx::from_int;
    let half = Fx::ratio(1, 2);
    assert_eq!(
        object_cell(Fx::ratio(5, 2), n(5), Fx::ZERO, Fx::ZERO),
        at(2, 4)
    );
    assert_eq!(object_cell(n(2), n(3), n(1), n(2)), at(2, 4));
    assert_eq!(
        object_cell(n(2), Fx::ratio(196_609, 65_536), n(1), n(1)),
        at(2, 4)
    );
    assert_eq!(object_cell(n(-1), n(-1), n(1), half), at(-1, -1));
}

#[test]
fn top_down_matches_reachable_with_cells_in_no_room_solid() {
    let rows = [
        "##########",
        "#...#....#",
        "#.#...#..#",
        "#...#.#..#",
        "##########",
    ];
    let tiles = map(&rows);
    let area = TileRect {
        min: at(0, 0),
        size: [10, 5],
    };
    let rooms = [
        TileRect {
            min: at(0, 0),
            size: [6, 5],
        },
        TileRect {
            min: at(6, 0),
            size: [2, 3],
        },
    ];
    let mut masked = tiles.clone();
    for y in 0..5 {
        for x in 0..10 {
            let inside = |r: &TileRect| {
                (r.min.x..r.min.x + r.size[0] as i32).contains(&x)
                    && (r.min.y..r.min.y + r.size[1] as i32).contains(&y)
            };
            if !rooms.iter().any(inside) {
                masked.set(
                    at(x, y),
                    Tile {
                        id: 1,
                        solid: true,
                        opaque: true,
                    },
                );
            }
        }
    }
    let grid = ReachGrid::new(&tiles, &rooms, area, Movement::TopDown).unwrap();
    let ours = grid.search(at(1, 1)).unwrap();
    let theirs = masked.reachable(at(1, 1), area);
    for y in 0..5 {
        for x in 0..10 {
            assert_eq!(
                ours.steps(at(x, y)),
                theirs.steps(at(x, y)),
                "cell {x}, {y}"
            );
        }
    }
    assert_eq!(ours.reached(), theirs.len());
}

#[test]
fn a_reachable_level_gets_its_start_exit_and_stats() {
    let mut level = three(false, Vec::new());
    check_level(&mut level, jumper(), true).unwrap();
    assert_eq!(
        level.start,
        Some(at(1, 4)),
        "the entrance's first node in row order"
    );
    assert_eq!(
        level.exit,
        Some(at(8, 4)),
        "the nearest node of the exit room"
    );
    assert_eq!(level.stats.path_steps, Some(3));
    assert_eq!(level.stats.reachable_cells, 15);
}

#[test]
fn only_required_rooms_must_be_reached() {
    assert_eq!(
        check_level(&mut three(false, Vec::new()), jumper(), true),
        Ok(())
    );
    let err = check_level(&mut three(true, Vec::new()), jumper(), true).unwrap_err();
    assert_eq!(err, Failure::Reach("room 2 (t2) is not reached".into()));
    let mut level = three(true, Vec::new());
    level.rooms[1].rect = rect(8, 9, 6);
    level.rooms[2].rect = rect(17, 7, 6);
    level.tiles.set(at(16, 1), Tile::EMPTY);
    level.tiles.set(at(16, 2), Tile::EMPTY);
    level.tiles.set(at(16, 3), Tile::EMPTY);
    level.tiles.set(at(16, 4), Tile::EMPTY);
    assert_eq!(
        check_level(&mut level, jumper(), true),
        Ok(()),
        "an opened wall"
    );
}

#[test]
fn movement_none_skips_the_check_but_finds_start_and_exit() {
    let mut level = three(true, vec![waypoint(1, 12, 4)]);
    check_level(&mut level, Movement::None, true).unwrap();
    assert_eq!(level.start, Some(at(1, 1)), "top-down: the first open cell");
    assert_eq!(level.exit, Some(at(12, 4)));
    assert_eq!(level.stats.path_steps, None);
    assert_eq!(level.stats.reachable_cells, 0);
}

#[test]
fn every_waypoint_of_a_room_must_be_reached() {
    let opened = |objects| {
        let mut level = three(true, objects);
        for y in 1..5 {
            level.tiles.set(at(16, y), Tile::EMPTY);
        }
        level.rooms[1].rect = rect(8, 9, 6);
        level.rooms[2].rect = rect(17, 7, 6);
        level
    };
    assert_eq!(
        check_level(&mut opened(vec![waypoint(2, 18, 4)]), jumper(), false),
        Ok(())
    );
    let top = vec![waypoint(2, 18, 4), waypoint(2, 20, 1)];
    let err = check_level(&mut opened(top), jumper(), false).unwrap_err();
    assert_eq!(err, Failure::Reach("room 2 (t2) is not reached".into()));
    // The exit's first waypoint is the exit, even when a nearer node exists.
    let mut level = opened(vec![waypoint(1, 14, 2)]);
    check_level(&mut level, jumper(), true).unwrap();
    assert_eq!(
        level.exit,
        Some(at(14, 4)),
        "the waypoint falls to the floor"
    );
    assert_eq!(level.stats.path_steps, Some(5));
}

#[test]
fn the_start_is_the_player_spawn_then_a_waypoint_then_the_first_node() {
    let spawn = |x, player| object(0, ObjectKind::Spawn, "spawn", x, 1, player);
    let start = |objects| {
        let mut level = three(false, objects);
        check_level(&mut level, jumper(), true).unwrap();
        level.start
    };
    assert_eq!(
        start(vec![waypoint(0, 3, 4), spawn(5, true)]),
        Some(at(5, 4))
    );
    assert_eq!(
        start(vec![spawn(5, false), waypoint(0, 3, 4), waypoint(0, 6, 4)]),
        Some(at(3, 4))
    );
    assert_eq!(start(vec![spawn(5, false)]), Some(at(1, 4)));
    assert_eq!(
        start(vec![waypoint(1, 12, 4)]),
        Some(at(1, 4)),
        "only the entrance's objects count"
    );
    let mut walled = three(false, Vec::new());
    for x in 1..8 {
        for y in 1..5 {
            walled.tiles.set(
                at(x, y),
                Tile {
                    id: 1,
                    solid: true,
                    opaque: true,
                },
            );
        }
    }
    let err = check_level(&mut walled, jumper(), true).unwrap_err();
    assert_eq!(err, Failure::Reach("room 0 (t0) has no start".into()));
}

#[test]
fn a_one_way_drop_into_a_required_room_fails_two_way() {
    let mut rows = vec!["#".repeat(24)];
    rows.extend((1..5).map(|_| format!("#{}#", ".".repeat(22))));
    rows.extend((5..11).map(|_| format!("{}{}#", "#".repeat(17), ".".repeat(6))));
    rows.push("#".repeat(24));
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let rooms = [
        (rect(0, 8, 12), None, true, true),
        (rect(8, 9, 12), Some(0), true, true),
        (rect(17, 7, 12), Some(1), true, false),
    ];
    let err = check_level(&mut level(&rows, &rooms, Vec::new()), jumper(), true).unwrap_err();
    assert_eq!(
        err,
        Failure::Reach("room 2 (t2) cannot get back to the exit".into())
    );
    assert_eq!(
        check_level(&mut level(&rows, &rooms, Vec::new()), jumper(), false),
        Ok(())
    );
}

/// An 8 by 6 template: a solid border with a 2-wide hole in the floor at x 3 and 4.
fn template(objects: Vec<TemplateObject>) -> RoomTemplate {
    let (w, h) = (8u32, 6u32);
    let tiles = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            u16::from(edge && !(y == h - 1 && (3..5).contains(&x)))
        })
        .collect();
    RoomTemplate {
        id: "pit".into(),
        size: [w, h],
        tags: BTreeSet::from(["room".to_string()]),
        weight: 1,
        seal_tile: 1,
        tileset: None,
        layers: vec![TemplateLayer {
            name: "solid".into(),
            collision: true,
            variant: None,
            tiles,
        }],
        one_way: Default::default(),
        doors: Vec::new(),
        objects,
        variant_weights: BTreeMap::new(),
    }
}

fn spot(class: &str, x: i32, y: i32) -> TemplateObject {
    let kind = if class == "spawn" {
        ObjectKind::Spawn
    } else {
        ObjectKind::Marker
    };
    let mut properties = PropertyMap::new();
    properties.insert("kind".into(), PropertyValue::String("player".into()));
    TemplateObject {
        kind,
        class: class.into(),
        name: "here".into(),
        x: Fx::from_int(x),
        y: Fx::from_int(y),
        width: Fx::ONE,
        height: Fx::ONE,
        table: None,
        variant: None,
        properties,
    }
}

#[test]
fn spots_must_fit_the_player_and_land_inside_their_template() {
    let tall = Movement::Platformer(Platformer {
        jump_height: 2,
        jump_distance: 2,
        dash: 0,
        wall_jump: false,
        height: 2,
    });
    let ok = template(vec![spot("waypoint", 1, 1), spot("spawn", 6, 4)]);
    assert_eq!(
        check_spots(&ok, jumper()),
        Ok(()),
        "a spot in mid-air lands on the floor"
    );
    let hole = template(vec![spot("waypoint", 3, 1)]);
    let err = check_spots(&hole, jumper()).unwrap_err();
    assert!(
        err.contains("waypoint") && err.contains("falls out of the template"),
        "{err}"
    );
    assert_eq!(
        check_spots(&hole, Movement::TopDown),
        Ok(()),
        "top-down never falls"
    );
    let wall = template(vec![spot("spawn", 0, 2)]);
    let err = check_spots(&wall, Movement::TopDown).unwrap_err();
    assert!(err.contains("does not fit the player"), "{err}");
    let low = template(vec![spot("spawn", 2, 1)]);
    assert_eq!(check_spots(&low, jumper()), Ok(()));
    assert!(
        check_spots(&low, tall)
            .unwrap_err()
            .contains("does not fit")
    );
    assert_eq!(
        check_spots(&wall, Movement::None),
        Ok(()),
        "no movement, no check"
    );
    let mut other = spot("spawn", 0, 2);
    other.properties.clear();
    assert_eq!(
        check_spots(&template(vec![other]), jumper()),
        Ok(()),
        "only player spawns count"
    );
}
