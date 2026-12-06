//! Text draw items name a font by id; the id lays text out with the font's packed metrics.

use fixed::{Fx, WorldPos};
use game::text::{Align, FontId, default_font, layout};
use game::{Color, DrawItem, DrawList, Space};

#[test]
fn the_default_font_id_reaches_the_default_font() {
    assert_eq!(FontId::DEFAULT.font(), &default_font());
    assert_eq!(FontId::DEFAULT, FontId::DEFAULT);
    assert_eq!(format!("{:?}", FontId::DEFAULT), "FontId(\"default\")");
    assert!(!FontId::DEFAULT.asset().atlas.is_empty());
}

#[test]
fn a_font_id_lays_out_like_the_font() {
    let font = default_font();
    let want = layout(
        font.size(24).unwrap(),
        "Hi there",
        Some(Fx::from_int(50)),
        Align::Center,
    );
    let got = FontId::DEFAULT.layout(24, "Hi there", Some(Fx::from_int(50)), Align::Center);
    assert_eq!(got, Some(want));
    assert_eq!(FontId::DEFAULT.layout(17, "Hi", None, Align::Left), None);
}

#[test]
fn a_text_item_goes_in_a_space_like_any_other() {
    let item = DrawItem::Text {
        pos: WorldPos::from_units(Fx::from_int(640), Fx::from_int(40)),
        text: "3   7".to_string(),
        font: FontId::DEFAULT,
        px: 48,
        color: Color::White,
        align: Align::Center,
        max_width: None,
        layer: 2,
    };
    let mut list = DrawList::default();
    list.push_in(Space::Screen, 20, false, item.clone());
    assert_eq!(list.items()[0].2, item);
    assert_eq!(list.space(0), Space::Screen);
}
