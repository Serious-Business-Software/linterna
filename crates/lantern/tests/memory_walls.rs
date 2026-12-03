use game::{Color, DrawItem, DrawList, Game};
use lantern::draw::TILE_ID;
use lantern::rules::lit;
use lantern::{Lantern, LanternConfig, LanternState};

fn fresh() -> LanternState {
    let mut c: LanternConfig = serde_json::from_value(serde_json::json!({})).unwrap();
    // The plain look: these tests pin the shapes; tests/art.rs checks the sprite look draws the same tiles.
    c.art = false;
    Lantern::init(&c, 1).unwrap()
}

/// (tile index, colour, half width) of every tile drawn.
fn tiles(s: &LanternState) -> Vec<(usize, Color, i32)> {
    let mut list = DrawList::default();
    Lantern::draw(s, &mut list);
    list.items()
        .iter()
        .filter(|(id, _, _)| *id >= TILE_ID)
        .map(|(id, _, item)| match item {
            DrawItem::Rect { color, half, .. } => ((*id - TILE_ID) as usize, *color, half.x.0),
            other => panic!("a tile is a rect: {other:?}"),
        })
        .collect()
}

#[test]
fn the_whole_explored_map_shows_floor_and_wall_outline_in_dim() {
    let mut s = fresh();
    s.seen = vec![true; s.maze.cells()];
    s.player.at = s.exit;
    let light = lit(&s);
    let t = tiles(&s);
    assert_eq!(
        t.len(),
        31 * 23,
        "every floor and wall tile of an explored maze is drawn"
    );
    let w = 31;
    let cell = |c: usize| (c / 15 * 2 + 1) * w + c % 15 * 2 + 1;
    let dark = (0..s.maze.cells())
        .find(|&c| {
            !light[c]
                && !light
                    .iter()
                    .enumerate()
                    .any(|(n, &l)| l && s.maze.exits(n).any(|x| x == c))
        })
        .unwrap();
    let floor = t.iter().find(|x| x.0 == cell(dark)).unwrap();
    assert_eq!(floor.1, Color::Dim, "remembered floor");
    // The top-left corner is always wall and far from the exit's light.
    let corner = t.iter().find(|x| x.0 == 0).unwrap();
    assert_eq!(corner.1, Color::Dim, "remembered wall");
    assert!(
        corner.2 < floor.2,
        "remembered walls are drawn smaller than floor"
    );
}

#[test]
fn lit_tiles_keep_their_colours() {
    let s = fresh();
    let t = tiles(&s);
    assert!(t.iter().any(|x| x.1 == Color::Gray));
    assert!(t.iter().any(|x| x.1 == Color::Orange));
    assert!(
        t.iter().all(|x| x.1 != Color::Dim && x.1 != Color::Black),
        "nothing is only remembered yet"
    );
}
