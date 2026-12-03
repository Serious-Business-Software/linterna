//! Lantern's art look: the same visibility as the plain look, drawn with the packed sprites, and never part of the
//! simulation.

use game::session::Session;
use game::{Color, DrawItem, DrawList, Game, Inputs, SpriteId};
use lantern::draw::{EXIT_ID, PLAYER_ID, TILE_ID, WANDERER_ID};
use lantern::rules::Mover;
use lantern::sprites::{EXIT, FLOOR, PLAYER, WALL, WANDERER};
use lantern::{Lantern, LanternConfig, LanternState};

fn fresh(art: bool, wanderers: u32) -> LanternState {
    let json = serde_json::json!({"art": art, "wanderers": wanderers});
    let c: LanternConfig = serde_json::from_value(json).unwrap();
    Lantern::init(&c, 1).unwrap()
}

fn drawn(s: &LanternState) -> Vec<(u32, bool, DrawItem)> {
    let mut list = DrawList::default();
    Lantern::draw(s, &mut list);
    list.items().to_vec()
}

/// The sprite, frame, flip, tint and layer of a sprite item.
fn look(item: &DrawItem) -> (SpriteId, u16, bool, Color, i8) {
    match item {
        DrawItem::Sprite {
            sprite,
            frame,
            flip_x,
            tint,
            layer,
            ..
        } => (*sprite, *frame, *flip_x, *tint, *layer),
        other => panic!("not a sprite: {other:?}"),
    }
}

fn find(items: &[(u32, bool, DrawItem)], id: u32) -> &DrawItem {
    &items.iter().find(|e| e.0 == id).unwrap().2
}

#[test]
fn the_art_switch_is_on_by_default_and_in_the_shipped_config() {
    let c: LanternConfig = serde_json::from_value(serde_json::json!({})).unwrap();
    assert!(c.art);
    let shipped: LanternConfig = serde_json::from_str(include_str!("../lantern.json")).unwrap();
    assert!(shipped.art);
}

#[test]
fn art_draws_the_same_tiles_as_the_plain_look() {
    let (mut plain, mut art) = (fresh(false, 4), fresh(true, 4));
    let d = plain.maze.distances(&[0]);
    let seen: Vec<bool> = d.iter().map(|&x| x <= 8).collect();
    plain.seen = seen.clone();
    art.seen = seen;
    let (a, b) = (drawn(&plain), drawn(&art));
    let ids = |v: &[(u32, bool, DrawItem)]| v.iter().map(|e| e.0).collect::<Vec<_>>();
    assert_eq!(ids(&a), ids(&b));
    let mut kinds = Vec::new();
    for ((id, _, p), (_, _, s)) in a.iter().zip(&b) {
        if *id < TILE_ID {
            continue;
        }
        let DrawItem::Rect {
            center,
            half,
            color,
        } = p
        else {
            panic!("plain tiles are rects")
        };
        let DrawItem::Sprite {
            center: c2,
            half: h2,
            ..
        } = s
        else {
            panic!("art tiles are sprites")
        };
        assert_eq!((center, half), (c2, h2), "tile {}", id - TILE_ID);
        let (sprite, frame, flip, tint, layer) = look(s);
        assert_eq!((frame, flip, layer), (0, false, 0));
        let want = match color {
            Color::Gray => (FLOOR, Color::White),
            Color::Orange => (WALL, Color::White),
            _ => (sprite, Color::Gray),
        };
        assert_eq!((sprite, tint), want, "tile {} was {color:?}", id - TILE_ID);
        assert!(sprite == FLOOR || sprite == WALL);
        kinds.push((sprite == FLOOR, tint));
    }
    for k in [
        (true, Color::White),
        (false, Color::White),
        (true, Color::Gray),
        (false, Color::Gray),
    ] {
        assert!(kinds.contains(&k), "{k:?} drawn");
    }
}

#[test]
fn the_player_wanderers_and_exit_are_sprites_above_the_maze() {
    let mut s = fresh(true, 1);
    s.seen = vec![true; s.maze.cells()];
    let near = s.maze.exits(0).next().unwrap();
    s.wanderers[0].mover = Mover::new(near);
    let items = drawn(&s);
    let (player, _, _, _, p_layer) = look(find(&items, PLAYER_ID));
    let (wanderer, _, _, _, w_layer) = look(find(&items, WANDERER_ID));
    let (exit, _, _, _, e_layer) = look(find(&items, EXIT_ID));
    assert_eq!((player, wanderer, exit), (PLAYER, WANDERER, EXIT));
    assert!(0 < e_layer && e_layer < w_layer && w_layer < p_layer);
    assert_eq!(PLAYER.frames(), 2);
    assert_eq!(WANDERER.frames(), 2);
}

#[test]
fn the_player_faces_its_move_and_animates_while_walking() {
    let mut s = fresh(true, 0);
    let w = s.maze.width as usize;
    let at = w + 1;
    let player = |s: &LanternState| look(find(&drawn(s), PLAYER_ID));
    s.player = Mover::new(at);
    assert_eq!(player(&s).1, 0, "standing still: frame 0");
    let mut frames = Vec::new();
    for ticks in 0..8 {
        s.ticks = ticks;
        s.player = Mover {
            at,
            next: Some(at - 1),
            left: 4,
            dur: 8,
        };
        assert!(player(&s).2, "walking west faces left");
        frames.push(player(&s).1);
        s.player.next = Some(at + 1);
        assert!(!player(&s).2, "walking east faces right");
    }
    assert!(frames.contains(&0) && frames.contains(&1), "{frames:?}");
}

#[test]
fn art_never_changes_the_hash() {
    let run = |art: bool| {
        let json = serde_json::json!({"bot": true, "art": art});
        let mut session = Session::<Lantern>::from_json(json, 1, 60).unwrap();
        for _ in 0..600 {
            session.step(&Inputs::default());
        }
        session.hash().to_hex()
    };
    assert_eq!(run(false), "e8aecd14507a9b7f");
    assert_eq!(run(true), "e8aecd14507a9b7f");
}
