//! The toast the runners show for a newly unlocked achievement (Q-8): one at a time in unlock order, each for three
//! seconds of play, drawn at the top centre of the screen in screen space after the game's own items.

use game::progress::Achievement;
use game::{DrawItem, DrawList, Space};
use runtime::progress::{MemoryProgress, ProgressKeeper};
use runtime::toast::{DRAW_ID, SHOW_NS, Toasts};

static ACHIEVEMENTS: [Achievement; 2] = [
    Achievement::new("first-win", "First win", "Win a match."),
    Achievement::new("secret", "Secret room", "Find the secret room.").hidden(),
];

#[test]
fn toasts_show_one_at_a_time_for_three_seconds_each() {
    let mut toasts = Toasts::default();
    assert!(!toasts.is_shown());
    toasts.advance(SHOW_NS * 5);
    toasts.push(&ACHIEVEMENTS[0]);
    toasts.push(&ACHIEVEMENTS[1]);
    assert_eq!(toasts.current().map(|a| a.id), Some("first-win"));
    assert_eq!(
        toasts.lines(),
        Some(["Achievement unlocked".to_string(), "First win".to_string()])
    );
    toasts.advance(SHOW_NS - 1);
    assert_eq!(toasts.current().map(|a| a.id), Some("first-win"));
    toasts.advance(1);
    assert_eq!(toasts.current().map(|a| a.id), Some("secret"));
    toasts.advance(SHOW_NS / 2);
    toasts.advance(SHOW_NS / 2);
    assert!(!toasts.is_shown());
    assert_eq!(toasts.lines(), None);
}

#[test]
fn the_toast_draws_centred_at_the_top_after_the_games_items() {
    let mut out = DrawList::default();
    let game_item = DrawItem::Text {
        pos: fixed::WorldPos::from_units(fixed::Fx::ZERO, fixed::Fx::ZERO),
        text: "score".into(),
        font: game::text::FontId::DEFAULT,
        px: 16,
        color: game::Color::White,
        align: game::text::Align::Left,
        max_width: None,
        layer: 0,
    };
    out.push(1, false, game_item);
    let mut toasts = Toasts::default();
    toasts.draw(&mut out);
    assert_eq!(out.items().len(), 1, "nothing to show draws nothing");

    toasts.push(&ACHIEVEMENTS[1]);
    toasts.draw(&mut out);
    let items = out.items();
    assert_eq!(items.len(), 4);
    assert_eq!(items[0].0, 1);
    assert_eq!(out.space(0), Space::World);
    let ids: Vec<_> = items[1..].iter().map(|(id, _, _)| *id).collect();
    assert_eq!(ids, [DRAW_ID, DRAW_ID + 1, DRAW_ID + 2]);
    assert!((1..4).all(|i| out.space(i) == Space::Screen));
    let DrawItem::Fill { center, half, .. } = &items[1].2 else {
        panic!("a backing first: {:?}", items[1].2);
    };
    let centre_x = center.local[0].raw() >> 16;
    assert!((centre_x - 640).abs() <= 1, "centred: {centre_x}");
    assert!(
        center.local[1].raw() - half.y.raw() == 8 << 16,
        "8 from the top"
    );
    let texts: Vec<_> = items[2..]
        .iter()
        .map(|(_, _, item)| match item {
            DrawItem::Text { text, .. } => text.as_str(),
            other => panic!("text expected: {other:?}"),
        })
        .collect();
    assert_eq!(texts, ["Achievement unlocked", "Secret room"]);
}

#[test]
fn a_keepers_new_unlocks_become_toasts_in_order() {
    let (mut keeper, _) =
        ProgressKeeper::for_run(MemoryProgress::default(), &ACHIEVEMENTS, &[], false);
    let mut ctx = game::TickCtx::new(1, 0);
    ctx.unlock(1);
    ctx.unlock(0);
    keeper.after_tick(ctx.events()).unwrap();
    let mut toasts = Toasts::default();
    toasts.push_all(keeper.take_unlocked());
    assert_eq!(toasts.current().map(|a| a.id), Some("secret"));
    toasts.advance(SHOW_NS);
    assert_eq!(toasts.current().map(|a| a.id), Some("first-win"));
}
