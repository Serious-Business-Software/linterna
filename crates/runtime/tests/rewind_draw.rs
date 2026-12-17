//! The rewind bar and ghost (ML-7): the bar draws in screen space only while open, its cursor sits where the
//! cursor's tick falls in the window, no tick runs while it is open, and the ghost marks the game's ghost position.

use game::{DrawItem, DrawList, Game, Inputs, Space};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::rewind::{DRAW_ID, Rewind};

type Live = LiveSession<pong::Pong, MemoryProfile, ScriptedClock>;

fn played(ticks: u32) -> Live {
    let config = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    let mut live: Live = LiveSession::live(config, 3, None, 60).unwrap();
    for t in 0..ticks {
        let mut i = Inputs::default();
        i.players[0].axis = [0, [1, -1][(t / 30 % 2) as usize]];
        i.players[0].buttons = if t == 5 { game::buttons::START } else { 0 };
        live.step(&i);
    }
    live
}

#[test]
fn the_bar_shows_only_while_open_and_stops_ticks() {
    let mut live = played(600);
    let mut r = Rewind::<pong::Pong>::new();
    let mut out = DrawList::default();
    r.draw_on(&mut out, pong::Pong::SCREEN.size);
    assert!(out.items().is_empty());
    assert!(!r.shows());
    assert_eq!(r.frame_ticks(3), 3);
    r.open(&live);
    r.seek(&mut live, 150).unwrap();
    assert!(r.shows());
    assert_eq!(r.frame_ticks(3), 0);
    r.draw_on(&mut out, [1000, 500]);
    assert!(!out.items().is_empty());
    for (i, (id, _, _)) in out.items().iter().enumerate() {
        assert_eq!(out.space(i), Space::Screen);
        assert!((DRAW_ID..DRAW_ID + 16).contains(id));
    }
    let cursor = out
        .items()
        .iter()
        .find(|(id, _, _)| *id == DRAW_ID + 4)
        .map(|(_, _, item)| item.clone());
    let Some(DrawItem::Fill { center, .. }) = cursor else {
        panic!("no cursor");
    };
    // The window is the whole 600 ticks (shorter than 30 seconds), so tick 150 is a quarter along 24..976.
    let x = Rewind::<pong::Pong>::bar_x(0, 600, 150, [24, 976]);
    assert_eq!(center.local[0], fixed::Fx::from_int(x));
    assert_eq!(
        Rewind::<pong::Pong>::bar_x(0, 600, 150, [24, 976]),
        24 + 238
    );
    let text = out.items().iter().find_map(|(_, _, item)| match item {
        DrawItem::Text { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert!(text.unwrap().contains("tick 150 of 600"));
}

#[test]
fn the_ghost_marks_the_old_futures_ball() {
    let mut live = played(600);
    let mut r = Rewind::<pong::Pong>::new();
    r.open(&live);
    r.seek(&mut live, 300).unwrap();
    r.resume();
    for _ in 0..40 {
        live.step(&Inputs::default());
        r.after_step();
    }
    let ghost = r.ghost().expect("a ghost");
    let ball = pong::Pong::ghost(ghost.state()).expect("pong exposes its ball");
    let mut out = DrawList::default();
    r.draw_on(&mut out, pong::Pong::SCREEN.size);
    assert!(r.shows());
    assert_eq!(out.items().len(), 1, "only the ghost: the bar is closed");
    assert_eq!(out.space(0), Space::World);
    let (_, _, DrawItem::Fill { center, .. }) = &out.items()[0] else {
        panic!("the ghost is a fill");
    };
    assert_eq!(*center, ball);
}
