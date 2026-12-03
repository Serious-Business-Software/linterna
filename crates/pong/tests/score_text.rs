//! Pong draws its scores as screen-space text, centred over each half, instead of digit sprites.

use fixed::{Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, Game, Space};
use pong::{Pong, PongConfig};

fn bots() -> PongConfig {
    serde_json::from_value(serde_json::json!({"p1": "bot", "p2": "bot"})).unwrap()
}

#[test]
fn the_scores_are_screen_text_over_each_half() {
    let mut s = Pong::init(&bots(), 1).unwrap();
    s.scores = [3, 12];
    let mut list = DrawList::default();
    Pong::draw(&s, &mut list);
    let texts: Vec<(u32, Space, DrawItem)> = list
        .items()
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e.2, DrawItem::Text { .. }))
        .map(|(i, e)| (e.0, list.space(i), e.2.clone()))
        .collect();
    let score = |x: i32, value: &str| DrawItem::Text {
        pos: WorldPos::from_units(Fx::from_int(x), Fx::from_int(32)),
        text: value.to_string(),
        font: FontId::DEFAULT,
        px: 48,
        color: Color::White,
        align: Align::Center,
        max_width: None,
        layer: 0,
    };
    assert_eq!(
        texts,
        vec![
            (20, Space::Screen, score(440, "3")),
            (21, Space::Screen, score(840, "12")),
        ]
    );
    assert!(
        !list
            .items()
            .iter()
            .any(|e| matches!(e.2, DrawItem::Number { .. }))
    );
}
