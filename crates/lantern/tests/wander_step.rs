//! A wanderer's step: the shortest-path tie-break (north, east, south, west) and avoiding the cell it just left.
//! Also the `wanderers` config error text.

use game::Game;
use lantern::maze::{EAST, Maze, NORTH, SOUTH, WEST};
use lantern::rules::wanderer_step;
use lantern::{Lantern, LanternConfig};

/// A 2x2 maze with every inner side open: a ring 0 - 1 - 3 - 2 - 0.
fn ring() -> Maze {
    Maze {
        width: 2,
        height: 2,
        open: vec![EAST | SOUTH, WEST | SOUTH, NORTH | EAST, NORTH | WEST],
    }
}

#[test]
fn two_shortest_paths_are_broken_north_east_south_west() {
    let m = ring();
    // From 0 to 3, through 1 (east) or 2 (south): east comes first.
    assert_eq!(wanderer_step(&m, 0, None, Some(3), 0), Some(1));
    // From 3 to 0, through 1 (north) or 2 (west): north comes first.
    assert_eq!(wanderer_step(&m, 3, None, Some(0), 0), Some(1));
    // The random number plays no part with a target.
    assert_eq!(wanderer_step(&m, 0, None, Some(3), u32::MAX), Some(1));
}

#[test]
fn a_random_step_avoids_the_cell_just_left_unless_it_is_the_only_way() {
    let m = ring();
    for r in [0, 1 << 31, u32::MAX] {
        assert_eq!(wanderer_step(&m, 0, Some(1), None, r), Some(2), "r {r}");
        assert_eq!(wanderer_step(&m, 0, Some(2), None, r), Some(1), "r {r}");
    }
    // With nothing to avoid, both ways are possible.
    assert_eq!(wanderer_step(&m, 0, None, None, 0), Some(1));
    assert_eq!(wanderer_step(&m, 0, None, None, u32::MAX), Some(2));
    // A dead end: the only way out is back.
    let corridor = Maze {
        width: 3,
        height: 1,
        open: vec![EAST, WEST | EAST, WEST],
    };
    assert_eq!(wanderer_step(&corridor, 2, Some(1), None, 0), Some(1));
}

#[test]
fn too_many_wanderers_names_both_placement_rules() {
    let c: LanternConfig = serde_json::from_value(
        serde_json::json!({"width": 3, "height": 3, "loops": 0, "wanderers": 9}),
    )
    .unwrap();
    let e = Lantern::init(&c, 1).err().unwrap().to_string();
    assert!(e.starts_with("wanderers: "), "{e}");
    assert!(
        e.ends_with("cells are at least 6 from the start, and not on the exit"),
        "{e}"
    );
}
