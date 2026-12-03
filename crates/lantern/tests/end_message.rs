//! Lantern says how a run ended in the game itself: screen-space text over a dark band, with the escape time in
//! seconds to one decimal, rounded, from the tick count.

use game::text::Align;
use game::{Color, DrawItem, DrawList, Game, Inputs, Space, TickCtx};
use lantern::draw::{MESSAGE_BAND_ID, MESSAGE_ID, end_message};
use lantern::{Lantern, LanternConfig, LanternState, Phase};

fn fresh() -> LanternState {
    let c: LanternConfig = serde_json::from_value(serde_json::json!({})).unwrap();
    Lantern::init(&c, 1).unwrap()
}

fn drawn(s: &LanternState) -> DrawList {
    let mut list = DrawList::default();
    Lantern::draw(s, &mut list);
    list
}

#[test]
fn no_message_while_playing() {
    let s = fresh();
    assert_eq!(end_message(&s), None);
    let list = drawn(&s);
    assert!(
        list.items()
            .iter()
            .all(|e| !matches!(e.2, DrawItem::Text { .. }))
    );
    assert!((0..list.items().len()).all(|i| list.space(i) == Space::World));
}

#[test]
fn an_idle_player_is_caught_and_told_so_on_screen() {
    let mut s = fresh();
    let mut t = 0;
    while s.phase == Phase::Playing && t < 2000 {
        Lantern::tick(&mut s, &Inputs::default(), &mut TickCtx::new(1, t));
        t += 1;
    }
    assert!(matches!(s.phase, Phase::Caught { .. }), "{:?}", s.phase);
    let msg = "A wanderer caught you. Press Space to try again.";
    assert_eq!(end_message(&s).as_deref(), Some(msg));
    let list = drawn(&s);
    let n = list.items().len();
    assert_eq!(list.items()[n - 2].0, MESSAGE_BAND_ID);
    assert!(matches!(
        list.items()[n - 2].2,
        DrawItem::Rect {
            color: Color::Black,
            ..
        }
    ));
    let (id, _, item) = &list.items()[n - 1];
    assert_eq!(*id, MESSAGE_ID);
    assert_eq!(
        (list.space(n - 2), list.space(n - 1)),
        (Space::Screen, Space::Screen)
    );
    let DrawItem::Text { text, align, .. } = item else {
        panic!("{item:?}");
    };
    assert_eq!((text.as_str(), *align), (msg, Align::Center));
}

#[test]
fn the_escape_time_is_seconds_to_one_decimal_rounded() {
    let mut s = fresh();
    s.phase = Phase::Escaped;
    for (ticks, secs) in [
        (754, "12.6"),
        (60, "1.0"),
        (3, "0.1"),
        (2, "0.0"),
        (8996, "149.9"),
        (8997, "150.0"),
    ] {
        s.ticks = ticks;
        let want = format!("You escaped in {secs} seconds. Press Space to play again.");
        assert_eq!(end_message(&s), Some(want));
    }
}
