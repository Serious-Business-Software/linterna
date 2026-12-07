//! Popfall's default config file matches its `Default`, and its draw list shows every ball in its colour, the
//! launcher's two balls, an aim guide, the walls, and the score and level as numbers.

use linterna::prelude::*;
use samples::popfall::{PALETTE, Popfall, PopfallConfig};

fn hold(axis: [i8; 2], buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput { axis, buttons };
    inputs
}

fn drawn(session: &Session<Popfall>) -> Vec<DrawItem> {
    let mut out = DrawList::default();
    Popfall::draw(session.state(), &mut out);
    out.items()
        .iter()
        .map(|(_, _, item)| item.clone())
        .collect()
}

fn circles(items: &[DrawItem]) -> Vec<Color> {
    items
        .iter()
        .filter_map(|item| match item {
            DrawItem::Circle { color, .. } => Some(*color),
            _ => None,
        })
        .collect()
}

fn numbers(items: &[DrawItem]) -> Vec<u32> {
    items
        .iter()
        .filter_map(|item| match item {
            DrawItem::Number { value, .. } => Some(*value),
            _ => None,
        })
        .collect()
}

#[test]
fn popfall_json_matches_the_default() {
    let file: PopfallConfig = serde_json::from_str(include_str!("../popfall.json")).unwrap();
    assert_eq!(
        serde_json::to_value(file).unwrap(),
        serde_json::to_value(PopfallConfig::default()).unwrap()
    );
}

#[test]
fn the_board_launcher_guide_and_numbers_are_drawn() {
    let session = Session::<Popfall>::new(PopfallConfig::default(), 2, 60).unwrap();
    let items = drawn(&session);
    let state = session.state();
    let colors = circles(&items);
    let big = state.grid.count() as usize + 2;
    assert!(colors.len() >= big + 3, "{} circles", colors.len());
    let white = colors.iter().filter(|c| **c == Color::White).count();
    assert!(white >= 3, "aim guide dots: {white}");
    let ball = |c: u8| PALETTE[usize::from(c) - 1];
    assert!(colors.contains(&ball(state.current)));
    assert!(colors.contains(&ball(state.next)));
    let rects = items
        .iter()
        .filter(|i| matches!(i, DrawItem::Rect { .. }))
        .count();
    assert!(rects >= 5, "{rects} rects");
    assert_eq!(numbers(&items), vec![1, 0]);
}

#[test]
fn a_finished_run_draws_its_balls_gray() {
    let mut session = Session::<Popfall>::new(PopfallConfig::default(), 2, 60).unwrap();
    for t in 0..20_000u32 {
        if session.state().over {
            break;
        }
        let fire = if t % 2 == 0 { buttons::ACTION } else { 0 };
        session.step(&hold([0, 0], fire));
    }
    assert!(session.state().over);
    let items = drawn(&session);
    let colors = circles(&items);
    assert!(colors.iter().all(|c| *c == Color::Gray), "{colors:?}");
    assert_eq!(numbers(&items)[1], session.state().score);
}
