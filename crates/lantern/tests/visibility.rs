//! A wanderer is visible only while the cell nearest its drawn position is lit, for drawing and for the bot. Also a
//! hand-computed draw list on a 2x2 maze.

use game::{Color, DrawItem, DrawList, Game};
use lantern::draw::{TILE_ID, WANDERER_ID};
use lantern::rules::{Mover, nearest_cell};
use lantern::{Lantern, LanternConfig, LanternState, Wanderer};

fn fresh(extra: serde_json::Value) -> LanternState {
    let mut c: LanternConfig = serde_json::from_value(extra).unwrap();
    // The plain look: these tests pin the shapes; tests/art.rs checks the sprite look draws the same tiles.
    c.art = false;
    Lantern::init(&c, 1).unwrap()
}

fn drawn(s: &LanternState) -> Vec<(u32, DrawItem)> {
    let mut list = DrawList::default();
    Lantern::draw(s, &mut list);
    list.items()
        .iter()
        .map(|(id, _, item)| (*id, item.clone()))
        .collect()
}

fn moving(at: usize, next: usize, left: u32) -> Wanderer {
    Wanderer {
        mover: Mover {
            at,
            next: Some(next),
            left,
            dur: 14,
        },
        came_from: None,
        target: None,
    }
}

#[test]
fn the_nearest_cell_is_at_for_the_first_half_of_a_move_then_next() {
    assert_eq!(nearest_cell(&Mover::new(5)), 5);
    for (left, cell) in [(14, 1), (8, 1), (7, 2), (1, 2)] {
        let m = Mover {
            at: 1,
            next: Some(2),
            left,
            dur: 14,
        };
        assert_eq!(nearest_cell(&m), cell, "left {left}");
    }
}

#[test]
fn a_2x2_maze_draws_exactly_the_tiles_around_the_lit_cell() {
    // Light 0 lights only the start cell (0, 0), which is tile (1, 1) of the 5x5 tile grid. Drawn: the 3x3 block of
    // tiles around it, indices 0, 1, 2, 5, 6, 7, 10, 11, 12. Tile (tx, ty) is centred at (512 + tx - 2, 512 + 2 - ty).
    let s =
        fresh(serde_json::json!({"width": 2, "height": 2, "loops": 0, "wanderers": 0, "light": 0}));
    let items = drawn(&s);
    let tiles: Vec<(u32, [i32; 2], Color)> = items
        .iter()
        .filter(|(id, _)| *id >= TILE_ID)
        .map(|(id, item)| match item {
            DrawItem::Rect { center, color, .. } => (
                id - TILE_ID,
                [center.local[0].0 >> 16, center.local[1].0 >> 16],
                *color,
            ),
            other => panic!("{other:?}"),
        })
        .collect();
    let ids: Vec<u32> = tiles.iter().map(|t| t.0).collect();
    assert_eq!(ids, vec![0, 1, 2, 5, 6, 7, 10, 11, 12]);
    assert_eq!(
        tiles[0],
        (0, [510, 514], Color::Orange),
        "top-left corner, always wall"
    );
    assert_eq!(tiles[4], (6, [511, 513], Color::Gray), "the start cell");
    // The start cell has one or two open sides (east is tile 7, south is tile 11); every other tile here is wall.
    let open = [7, 11]
        .iter()
        .filter(|&&t| tiles.iter().any(|x| x.0 == t && x.2 == Color::Gray))
        .count();
    assert_eq!(open, s.maze.exits(0).count());
    assert_eq!(
        tiles.iter().filter(|x| x.2 == Color::Gray).count(),
        1 + open
    );
}

#[test]
fn a_wanderer_coming_out_of_the_dark_shows_only_past_halfway() {
    let mut s =
        fresh(serde_json::json!({"width": 2, "height": 2, "loops": 0, "wanderers": 0, "light": 0}));
    let shown = |s: &LanternState| drawn(s).iter().any(|(id, _)| *id == WANDERER_ID);
    s.wanderers.push(moving(3, 0, 10));
    assert!(!shown(&s), "4 of 14 ticks done: nearest the dark cell");
    s.wanderers[0] = moving(3, 0, 7);
    assert!(shown(&s), "7 of 14 ticks done: nearest the lit cell");
    s.wanderers[0] = moving(0, 3, 8);
    assert!(shown(&s), "leaving the lit cell, still nearest it");
    s.wanderers[0] = moving(0, 3, 7);
    assert!(!shown(&s), "past halfway into the dark");
}

#[test]
fn the_bot_reacts_only_to_wanderers_it_can_see_by_the_same_rule() {
    let mut s = fresh(serde_json::json!({"wanderers": 1, "bot": true, "light": 1}));
    let to_exit = s.maze.distances(&[s.exit]);
    let ahead = |c: usize| {
        s.maze
            .exits(c)
            .find(|&n| to_exit[n] + 1 == to_exit[c])
            .unwrap()
    };
    let (next, after) = (ahead(0), ahead(ahead(0)));
    // Coming from two cells ahead (dark at light 1) toward the next cell (lit).
    s.wanderers[0] = moving(after, next, 12);
    assert_eq!(
        lantern::bot::next_cell(&s),
        Some(next),
        "not visible yet: keep going"
    );
    s.wanderers[0] = moving(after, next, 7);
    assert_ne!(
        lantern::bot::next_cell(&s),
        Some(next),
        "visible and ahead: step back"
    );
}
