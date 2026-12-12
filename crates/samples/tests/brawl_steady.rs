//! Nothing on Knockabout's screens jumps when text blinks or appears: hidden blinking text is left out, and since its
//! draw id is keyed every other item keeps its draw id and position on the blink-on and blink-off ticks; every screen item is
//! snapped rather than blended between ticks, with no draw id used twice; and the fighters keep their own ids when
//! they swap depth.

use linterna::prelude::*;
use samples::brawl::flow::{BrawlState, DEMO_AFTER, Phase, Screen};
use samples::brawl::hud::blink_on;
use samples::brawl::{DEFAULT, Knockabout};

/// A drawn item: its draw id, whether it snaps, whether it is on the screen, where it is and its colour (for text).
type Item = (u32, bool, bool, String, Option<Color>);

/// Every drawn item as its draw id, whether it snaps, whether it is on the screen, where it is and its colour (for
/// text), in draw order.
fn items(state: &BrawlState) -> Vec<Item> {
    let mut out = DrawList::default();
    Knockabout::draw(state, &mut out);
    let mut all = Vec::new();
    for (i, (id, snap, item)) in out.items().iter().enumerate() {
        let (at, color) = match item {
            DrawItem::Text { pos, color, .. } | DrawItem::StyledText { pos, color, .. } => {
                (format!("{pos:?}"), Some(*color))
            }
            DrawItem::Fill { center, half, .. } => (format!("{center:?} {half:?}"), None),
            DrawItem::Sprite { center, .. } | DrawItem::SpriteRect { center, .. } => {
                (format!("{center:?}"), None)
            }
            other => (format!("{other:?}"), None),
        };
        all.push((*id, *snap, out.space(i) == Space::Screen, at, color));
    }
    all
}

fn text_color(state: &BrawlState, text: &str) -> Option<Color> {
    let mut out = DrawList::default();
    Knockabout::draw(state, &mut out);
    out.items().iter().find_map(|(_, _, item)| match item {
        DrawItem::StyledText { text: t, color, .. } if t == text => Some(*color),
        _ => None,
    })
}

fn press(s: &mut Session<Knockabout>, button: u16) {
    let mut held = Inputs::default();
    held.players[0].buttons = button;
    s.step(&held);
    s.step(&Inputs::default());
}

/// Steps to the next tick whose blink is `on`, then checks the screen against the tick before, whose blink is not.
fn across_a_blink(s: &mut Session<Knockabout>, on: bool) -> (Vec<Item>, Vec<Item>) {
    while blink_on(s.state().tick + 1) != on || blink_on(s.state().tick) == on {
        s.step(&Inputs::default());
    }
    let before = items(s.state());
    s.step(&Inputs::default());
    (before, items(s.state()))
}

/// Ids, snapping, spaces and positions alike, apart from the keyed blinking text.
fn same_layout(a: &[Item], b: &[Item]) {
    let strip = |v: &[Item]| -> Vec<(u32, bool, bool, String)> {
        v.iter()
            .filter(|(id, ..)| id & DrawIds::KEYED == 0)
            .map(|(id, snap, screen, at, _)| (*id, *snap, *screen, at.clone()))
            .collect()
    };
    assert_eq!(strip(a), strip(b));
}

#[test]
fn press_enter_blinks_without_moving_anything() {
    let mut s = Session::<Knockabout>::new(DEFAULT, 2, 60).unwrap();
    for _ in 0..40 {
        s.step(&Inputs::default());
    }
    for on in [false, true, false] {
        let (before, after) = across_a_blink(&mut s, on);
        same_layout(&before, &after);
        let shown = text_color(s.state(), "PRESS ENTER");
        assert_eq!(
            shown,
            on.then_some(Color::White),
            "PRESS ENTER is left out when off"
        );
    }
}

#[test]
fn every_screen_item_snaps_and_no_id_is_used_twice() {
    let mut s = Session::<Knockabout>::new(DEFAULT, 4, 60).unwrap();
    let mut seen = Vec::new();
    let mut check = |s: &Session<Knockabout>| {
        let all = items(s.state());
        let mut ids: Vec<u32> = all.iter().map(|i| i.0).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(
            ids.len(),
            all.len(),
            "a draw id is used twice on {:?}",
            s.state().screen
        );
        assert!(
            all.iter().filter(|i| i.2).all(|i| i.1),
            "an unsnapped screen item on {:?}",
            s.state().screen
        );
        seen.push(s.state().screen);
    };
    check(&s);
    press(&mut s, buttons::START);
    check(&s);
    press(&mut s, buttons::ACTION);
    while s.state().screen != Screen::Match {
        if s.state().screen == Screen::Stages && !s.state().stage_picked {
            check(&s);
            press(&mut s, buttons::ACTION);
        }
        s.step(&Inputs::default());
    }
    // The intro, the round call, "FIGHT!" appearing, the fight, the knockout call and the victory, every tick.
    while s.state().screen != Screen::Victory || s.state().t < 120 {
        s.step(&Inputs::default());
        check(&s);
    }
    for screen in [
        Screen::Title,
        Screen::Select,
        Screen::Stages,
        Screen::Match,
        Screen::Victory,
    ] {
        assert!(seen.contains(&screen), "{screen:?}");
    }
}

#[test]
fn the_replay_banner_blinks_without_moving_anything() {
    let mut s = Session::<Knockabout>::new(DEFAULT, 6, 60).unwrap();
    press(&mut s, buttons::START);
    press(&mut s, buttons::ACTION);
    while s.state().screen != Screen::Stages {
        s.step(&Inputs::default());
    }
    press(&mut s, buttons::ACTION);
    while s.state().screen != Screen::Victory {
        s.step(&Inputs::default());
    }
    press(&mut s, buttons::INTERACT);
    assert!(s.state().replay.is_some());
    for on in [true, false] {
        let (before, after) = across_a_blink(&mut s, on);
        // The fighters move while the round replays; the screen items must not.
        let screen = |v: Vec<Item>| v.into_iter().filter(|i| i.2).collect::<Vec<_>>();
        same_layout(&screen(before), &screen(after));
        assert_eq!(text_color(s.state(), "REPLAY"), on.then_some(Color::Cyan));
    }
}

#[test]
fn the_fighters_keep_their_ids_when_they_swap_depth() {
    let mut s = Session::<Knockabout>::new(DEFAULT, 11, 60).unwrap();
    for _ in 0..DEMO_AFTER + 1 {
        s.step(&Inputs::default());
    }
    let mut swaps = 0;
    let mut front = None;
    while s.state().screen == Screen::Match && swaps < 3 {
        s.step(&Inputs::default());
        let game = s.state().game.as_ref().unwrap();
        if game.phase != Phase::Fighting {
            continue;
        }
        let fight = &game.fight;
        let [a, b] = &fight.fighters;
        if a.pos.y == b.pos.y || a.brawler == b.brawler {
            continue;
        }
        let near = usize::from(b.pos.y < a.pos.y);
        if front.is_some_and(|f| f != near) {
            swaps += 1;
        }
        front = Some(near);
        let mut out = DrawList::default();
        Knockabout::draw(s.state(), &mut out);
        for (n, f) in fight.fighters.iter().enumerate() {
            let id = out.items().iter().find_map(|(id, _, item)| match item {
                DrawItem::Sprite { sprite, .. } if *sprite == f.brawler.sprite() => Some(*id),
                _ => None,
            });
            assert_eq!(
                id,
                Some(101 + 10 * n as u32),
                "fighter {n}'s body keeps its id"
            );
        }
    }
    assert!(swaps >= 1, "the demo never swapped depth");
}
