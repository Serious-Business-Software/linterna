use world::rooms::{Failure, Movement, Platformer, ReachGrid};
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, TileRect};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

/// A map from rows of `#` (solid) and `.` (open), with one room covering it all.
fn map(rows: &[&str]) -> (TileMap, TileRect) {
    let w = rows[0].len() as u32;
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
    let rect = TileRect {
        min: TileCoord { x: 0, y: 0 },
        size: [w, rows.len() as u32],
    };
    (TileMap::from_grid(0, 0, empty, w, &tiles), rect)
}

fn jumper(
    jump_height: u32,
    jump_distance: u32,
    dash: u32,
    wall_jump: bool,
    height: u32,
) -> Movement {
    Movement::Platformer(Platformer {
        jump_height,
        jump_distance,
        dash,
        wall_jump,
        height,
    })
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

/// Whether `to` is reached from `from` on `rows`.
fn reaches(rows: &[&str], movement: Movement, from: TileCoord, to: TileCoord) -> bool {
    let (tiles, rect) = map(rows);
    let grid = ReachGrid::new(&tiles, &[rect], rect, movement).unwrap();
    grid.search(from).unwrap().steps(to).is_some()
}

/// A 12 by 12 room with a ledge whose top needs a rise of `rise` from the floor (feet on row 10).
fn ledge(rise: usize) -> Vec<String> {
    (0..12)
        .map(|y| {
            (0..12)
                .map(|x| {
                    let border = x == 0 || x == 11 || y == 0 || y == 11;
                    if border || (y == 11 - rise && (7..11).contains(&x)) {
                        '#'
                    } else {
                        '.'
                    }
                })
                .collect()
        })
        .collect()
}

#[test]
fn a_ledge_jump_height_up_is_reached_and_one_higher_is_not() {
    for jh in 1..=6u32 {
        for rise in 1..=7usize {
            let rows = ledge(rise);
            let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
            let top = at(8, 10 - rise as i32);
            let got = reaches(&rows, jumper(jh, 4, 0, false, 1), at(2, 10), top);
            assert_eq!(got, rise as u32 <= jh, "jump height {jh}, rise {rise}");
        }
    }
}

/// Two platforms with their tops on row 2, a pit `gap` columns wide too deep to climb out of.
fn gap(gap: usize) -> Vec<String> {
    let w = 4 + gap + 6;
    (0..12)
        .map(|y| {
            (0..w)
                .map(|x| {
                    let pit = (4..4 + gap).contains(&x);
                    let border = x == 0 || x == w - 1 || y == 0 || y == 11;
                    if border || (y >= 3 && !pit) { '#' } else { '.' }
                })
                .collect()
        })
        .collect()
}

#[test]
fn a_gap_of_jump_distance_plus_dash_is_crossed_and_one_wider_is_not() {
    for (jd, dash) in [(1, 0), (3, 0), (4, 2), (2, 3)] {
        for g in 1..=8usize {
            let rows = gap(g);
            let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
            let far = at(4 + g as i32 + 1, 2);
            let got = reaches(&rows, jumper(3, jd, dash, false, 1), at(3, 2), far);
            assert_eq!(
                got,
                g as u32 <= jd + dash,
                "distance {jd}, dash {dash}, gap {g}"
            );
        }
    }
}

#[test]
fn the_player_needs_headroom_for_its_height() {
    let low = [
        "##########",
        "#........#",
        "#####....#",
        "#........#",
        "##########",
    ];
    let tall = [
        "##########",
        "#####....#",
        "#........#",
        "#........#",
        "##########",
    ];
    // A tunnel one tile high along the floor's left end.
    assert!(reaches(&low, jumper(1, 2, 0, false, 1), at(7, 3), at(1, 3)));
    assert!(!reaches(
        &low,
        jumper(1, 2, 0, false, 2),
        at(7, 3),
        at(1, 3)
    ));
    assert!(reaches(
        &tall,
        jumper(1, 2, 0, false, 2),
        at(7, 3),
        at(1, 3)
    ));
    let (tiles, rect) = map(&low);
    let grid = ReachGrid::new(&tiles, &[rect], rect, jumper(1, 2, 0, false, 2)).unwrap();
    assert!(!grid.fits(at(2, 3)) && grid.fits(at(6, 3)));
    assert!(
        matches!(grid.search(at(2, 3)), Err(Failure::Reach(why)) if why.contains("not a node"))
    );
}

#[test]
fn falls_go_any_distance_and_nothing_outside_the_area_is_reached() {
    let mut rows = vec!["####".to_string(), "#..#".into(), "#.##".into()];
    rows.extend((0..40).map(|_| "#.##".to_string()));
    rows.push("####".into());
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let (tiles, rect) = map(&rows);
    let grid = ReachGrid::new(&tiles, &[rect], rect, jumper(2, 2, 0, false, 1)).unwrap();
    let reach = grid.search(at(2, 1)).unwrap();
    assert_eq!(
        reach.steps(at(1, 42)),
        Some(1),
        "one move falls the whole shaft"
    );
    assert_eq!(grid.landing(at(1, 5)), Some(at(1, 42)));
    assert_eq!(reach.steps(at(2, 0)), None);
    assert_eq!(reach.steps(at(-1, 1)), None);
    assert_eq!(reach.steps(at(5, 1)), None);
    // A room rectangle that leaves out the shaft makes it solid.
    let top = TileRect {
        min: at(0, 0),
        size: [4, 3],
    };
    let grid = ReachGrid::new(&tiles, &[top], rect, jumper(2, 2, 0, false, 1)).unwrap();
    let reach = grid.search(at(2, 1)).unwrap();
    assert_eq!(reach.steps(at(1, 42)), None);
    assert_eq!(reach.steps(at(1, 2)), Some(1), "the room's edge is a floor");
}

const SHAFT: [&str; 12] = [
    "#####", "#..##", "#..##", "#..##", "#..##", "#..##", "#..##", "#..##", "#..##", "#..##",
    "#...#", "#####",
];

#[test]
fn a_two_tile_shaft_is_climbed_only_with_wall_jumps() {
    // Walls on both sides of a 2-wide shaft; the floor at the bottom is wider so it can start.
    let shaft: Vec<&str> = SHAFT.to_vec();
    assert!(!reaches(
        &shaft,
        jumper(3, 2, 0, false, 1),
        at(2, 10),
        at(1, 1)
    ));
    assert!(reaches(
        &shaft,
        jumper(3, 2, 0, true, 1),
        at(2, 10),
        at(1, 1)
    ));
    assert!(reaches(
        &shaft,
        jumper(3, 2, 0, true, 2),
        at(2, 10),
        at(2, 2)
    ));
}

#[test]
fn a_single_wall_is_never_climbed() {
    // A ledge high on the left wall, above jump height from the floor, in a room too wide
    // for jumps between the walls: wall jumps off the single left wall cannot get there.
    let rows: Vec<String> = (0..12)
        .map(|y| {
            (0..20)
                .map(|x| {
                    let border = x == 0 || x == 19 || y == 0 || y == 11;
                    if border || (y == 4 && x < 5) {
                        '#'
                    } else {
                        '.'
                    }
                })
                .collect()
        })
        .collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    assert!(!reaches(
        &rows,
        jumper(3, 3, 0, true, 1),
        at(6, 10),
        at(2, 3)
    ));
    assert!(
        reaches(&rows, jumper(3, 3, 0, true, 1), at(6, 10), at(1, 7)),
        "the wall is caught"
    );
    assert!(reaches(
        &rows,
        jumper(7, 3, 0, false, 1),
        at(6, 10),
        at(2, 3)
    ));
}

#[test]
fn with_wall_jumps_the_player_still_falls_down_narrow_shafts_and_beside_walls() {
    let narrow = [
        "#####", "#..##", "#.###", "#.###", "#.###", "#.###", "#...#", "#####",
    ];
    assert!(reaches(
        &narrow,
        jumper(2, 2, 0, true, 1),
        at(2, 1),
        at(3, 6)
    ));
    let (tiles, rect) = map(&narrow);
    let grid = ReachGrid::new(&tiles, &[rect], rect, jumper(2, 2, 0, true, 1)).unwrap();
    assert!(
        grid.is_node(at(1, 3)),
        "a cell in a 1-wide shaft is a wall cell"
    );
    assert_eq!(grid.landing(at(1, 3)), Some(at(1, 6)));
    let beside = ["######", "#....#", "#.####", "#.####", "#....#", "######"];
    let (tiles, rect) = map(&beside);
    let grid = ReachGrid::new(&tiles, &[rect], rect, jumper(1, 1, 0, true, 1)).unwrap();
    let reach = grid.search(at(4, 1)).unwrap();
    assert!(
        reach.steps(at(4, 4)).is_some(),
        "slides down beside the wall to the floor"
    );
}

#[test]
fn steps_count_moves_breadth_first() {
    let flat = [
        "##############",
        "#............#",
        "#............#",
        "##############",
    ];
    let (tiles, rect) = map(&flat);
    let grid = ReachGrid::new(&tiles, &[rect], rect, jumper(1, 4, 0, false, 1)).unwrap();
    let reach = grid.search(at(1, 2)).unwrap();
    // One move travels up to jump_distance + dash + 1 tiles along the floor.
    let steps: Vec<_> = (1..=12).map(|x| reach.steps(at(x, 2)).unwrap()).collect();
    assert_eq!(steps, [0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 3]);
    assert_eq!(reach.reached(), 12);
    assert!(reach.moves().iter().all(|[a, b]| a != b));
    let top_down = ReachGrid::new(&tiles, &[rect], rect, Movement::TopDown).unwrap();
    let walk = top_down.search(at(1, 1)).unwrap();
    assert_eq!(walk.steps(at(12, 2)), Some(12));
    assert_eq!(walk.reached(), 24);
    let huge = TileRect {
        min: at(0, 0),
        size: [2048, 1024],
    };
    assert!(matches!(
        ReachGrid::new(&tiles, &[rect], huge, Movement::TopDown),
        Err(Failure::Reach(_))
    ));
}
