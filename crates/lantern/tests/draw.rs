use game::{Color, DrawItem, DrawList, Game, Inputs, TickCtx, buttons};
use lantern::draw::{EXIT_ID, PLAYER_ID, RING_ID, TILE_ID, WANDERER_ID};
use lantern::maze::SIDES;
use lantern::rules::{Mover, RING_TICKS, lit};
use lantern::{Lantern, LanternConfig, LanternState};

fn fresh(extra: serde_json::Value) -> LanternState {
    let mut c: LanternConfig = serde_json::from_value(extra).unwrap();
    // The plain look: these tests pin the shapes; tests/art.rs checks the sprite look draws the same tiles.
    c.art = false;
    Lantern::init(&c, 1).unwrap()
}

fn drawn(s: &LanternState) -> Vec<(u32, bool, DrawItem)> {
    let mut list = DrawList::default();
    Lantern::draw(s, &mut list);
    list.items().to_vec()
}

fn ids(items: &[(u32, bool, DrawItem)]) -> Vec<u32> {
    items.iter().map(|(id, _, _)| *id).collect()
}

fn tiles(items: &[(u32, bool, DrawItem)]) -> Vec<(u32, Color)> {
    items
        .iter()
        .filter(|(id, _, _)| *id >= TILE_ID)
        .map(|(id, _, item)| match item {
            DrawItem::Rect { color, .. } => (*id - TILE_ID, *color),
            other => panic!("a tile is a rect: {other:?}"),
        })
        .collect()
}

/// The tile index of a cell in the (2w+1) by (2h+1) tile grid.
fn cell_tile(s: &LanternState, c: usize) -> u32 {
    let w = s.maze.width as usize;
    (((c / w) * 2 + 1) * (2 * w + 1) + (c % w) * 2 + 1) as u32
}

#[test]
fn only_lit_and_remembered_tiles_are_drawn_and_the_exit_and_wanderers_start_dark() {
    let s = fresh(serde_json::json!({}));
    let items = drawn(&s);
    let shown: Vec<u32> = tiles(&items).iter().map(|t| t.0).collect();
    let l = lit(&s);
    for (c, lit) in l.iter().enumerate() {
        assert_eq!(shown.contains(&cell_tile(&s, c)), *lit, "cell {c}");
    }
    let all = (2 * 15 + 1) * (2 * 11 + 1);
    assert!(shown.len() < all / 4, "{} of {all} tiles", shown.len());
    let ids = ids(&items);
    assert!(ids.contains(&PLAYER_ID));
    assert!(!ids.contains(&EXIT_ID));
    assert!(!ids.iter().any(|&i| (WANDERER_ID..RING_ID).contains(&i)));
}

#[test]
fn remembered_floor_is_dimmer_than_lit_floor_and_all_floor_shows_once_seen() {
    // Partly explored: every cell within 8 of the start has been lit at some point, the lantern lights 3 now.
    let mut s = fresh(serde_json::json!({}));
    let d = s.maze.distances(&[0]);
    s.seen = d.iter().map(|&x| x <= 8).collect();
    let items = drawn(&s);
    let t = tiles(&items);
    let (w, h) = (s.maze.width as usize, s.maze.height as usize);
    let (tw, th) = (2 * w + 1, 2 * h + 1);
    // A tile is lit whenever a cell it touches is lit, so it was ever lit exactly when it touches a seen cell.
    let ever_lit = |i: usize| {
        let (tx, ty) = (i % tw, i / tw);
        let xs = (tx.saturating_sub(1) / 2)..=(tx / 2).min(w - 1);
        let ys = (ty.saturating_sub(1) / 2)..=(ty / 2).min(h - 1);
        ys.flat_map(|y| xs.clone().map(move |x| y * w + x))
            .any(|c| s.seen[c])
    };
    for i in 0..tw * th {
        let times = t.iter().filter(|x| x.0 as usize == i).count();
        assert_eq!(times, usize::from(ever_lit(i)), "tile {i}");
    }
    assert!(t.len() < tw * th, "the maze is only partly explored");
    let lit_floor = t.iter().find(|x| x.0 == cell_tile(&s, 0)).unwrap().1;
    let far = (0..s.maze.cells()).find(|&c| d[c] == 7).unwrap();
    let dim_floor = t.iter().find(|x| x.0 == cell_tile(&s, far)).unwrap().1;
    assert_ne!(lit_floor, dim_floor);
    // Fully explored: every floor tile shows, the exit too, and ids stay unique.
    s.seen = vec![true; s.maze.cells()];
    let items = drawn(&s);
    let t = tiles(&items);
    for c in 0..s.maze.cells() {
        assert!(t.iter().any(|x| x.0 == cell_tile(&s, c)), "cell {c}");
    }
    assert!(ids(&items).contains(&EXIT_ID));
    let mut unique = ids(&items);
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), items.len(), "ids are unique");
}

#[test]
fn a_wanderer_is_drawn_only_while_lit() {
    let mut s = fresh(serde_json::json!({"wanderers": 1}));
    let near = s.maze.exits(0).next().unwrap();
    s.wanderers[0].mover = Mover::new(near);
    assert!(ids(&drawn(&s)).contains(&WANDERER_ID));
    s.seen = vec![true; s.maze.cells()];
    s.wanderers[0].mover = Mover::new(s.exit);
    assert!(
        !ids(&drawn(&s)).contains(&WANDERER_ID),
        "remembered is not lit"
    );
}

#[test]
fn a_noise_shows_a_ring_that_fades_out() {
    let mut s = fresh(serde_json::json!({"wanderers": 0}));
    let side = SIDES
        .into_iter()
        .find(|&d| s.maze.step(0, d).is_some())
        .unwrap();
    let mut run = Inputs::default();
    run.players[0].axis = match side {
        1 => [0, 1],
        2 => [1, 0],
        4 => [0, -1],
        _ => [-1, 0],
    };
    run.players[0].buttons = buttons::ACTION;
    Lantern::tick(&mut s, &run, &mut TickCtx::new(1, 0));
    let ring = |s: &LanternState| {
        ids(&drawn(s))
            .iter()
            .filter(|&&i| (RING_ID..TILE_ID).contains(&i))
            .count()
    };
    assert!(ring(&s) >= 8);
    for t in 1..=RING_TICKS {
        Lantern::tick(&mut s, &Inputs::default(), &mut TickCtx::new(1, t));
    }
    assert_eq!(ring(&s), 0);
}

#[test]
fn the_player_moves_smoothly_between_cells() {
    let mut s = fresh(serde_json::json!({"wanderers": 0, "bot": true}));
    let x = |s: &LanternState| {
        drawn(s)
            .into_iter()
            .find(|(id, _, _)| *id == PLAYER_ID)
            .map(|(_, _, item)| match item {
                DrawItem::Circle { center, .. } => (center.local[0].0, center.local[1].0),
                _ => panic!("the player is a circle"),
            })
            .unwrap()
    };
    let mut seen = vec![x(&s)];
    for t in 0..8 {
        Lantern::tick(&mut s, &Inputs::default(), &mut TickCtx::new(1, t));
        seen.push(x(&s));
    }
    seen.dedup();
    assert_eq!(
        seen.len(),
        9,
        "a new position every tick of the move: {seen:?}"
    );
}
