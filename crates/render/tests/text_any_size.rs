//! Text at a size its font was not packed at draws from the nearest packed size, scaled, instead of vanishing;
//! text that still cannot draw (0 px, or a font packed at no size) is named in the frame for the composer to
//! report once, never dropped silently. Packed sizes draw exactly as before.

use fixed::{Fx, WorldPos};
use game::text::{Align, FontAsset, FontId};
use game::{Color, DrawItem, DrawList, Space, View};
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame, undrawn_text_message};

static NO_SIZES: FontAsset = FontAsset::new(
    r#"{"name":"no-sizes","replacement":"?","atlas":[1,1],"sizes":[]}"#,
    &[],
);

fn text(font: FontId, px: u16, s: &str) -> DrawItem {
    DrawItem::Text {
        pos: WorldPos::from_units(Fx::from_int(100), Fx::from_int(50)),
        text: s.to_string(),
        font,
        px,
        color: Color::White,
        align: Align::Left,
        max_width: None,
        layer: 0,
    }
}

fn build(item: DrawItem) -> Frame {
    let mut list = DrawList::default();
    list.push_in(Space::Screen, 1, false, item);
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(400),
    };
    let camera = camera_for_view(&view, 16.0 / 9.0);
    let mut frame = Frame::default();
    build_frame(&list, &list, 1.0, &camera, &mut frame);
    frame
}

#[test]
fn an_unpacked_size_draws_from_the_nearest_packed_size_scaled() {
    let base = build(text(FontId::DEFAULT, 16, "Hello"));
    let scaled = build(text(FontId::DEFAULT, 14, "Hello"));
    assert!(!base.sprites.is_empty());
    assert_eq!(scaled.sprites.len(), base.sprites.len());
    assert!(scaled.undrawn_text.is_empty());
    let k = 14.0 / 16.0;
    for (s, b) in scaled.sprites.iter().zip(&base.sprites) {
        assert_eq!(s.rect, b.rect, "the same glyphs of the 16 px size");
        assert!((s.half[0] - b.half[0] * k).abs() < 1e-4);
        assert!((s.half[1] - b.half[1] * k).abs() < 1e-4);
    }
    let width = |f: &Frame| {
        let last = f.sprites.last().unwrap();
        last.pos[0] + last.half[0] - (f.sprites[0].pos[0] - f.sprites[0].half[0])
    };
    let ratio = width(&scaled) / width(&base);
    assert!((ratio - k).abs() < 0.08, "width ratio {ratio}");
}

#[test]
fn every_size_from_1_to_120_px_draws_with_the_default_font() {
    for px in 1..=120 {
        let frame = build(text(FontId::DEFAULT, px, "Ag"));
        assert_eq!(frame.sprites.len(), 2, "{px} px");
        assert!(frame.undrawn_text.is_empty(), "{px} px");
    }
}

#[test]
fn text_that_cannot_draw_is_named_once_not_dropped_silently() {
    let mut list = DrawList::default();
    list.push_in(Space::Screen, 1, false, text(FontId::DEFAULT, 0, "zero"));
    list.push_in(Space::Screen, 2, false, text(FontId::DEFAULT, 0, "again"));
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(400),
    };
    let camera = camera_for_view(&view, 16.0 / 9.0);
    let mut frame = Frame::default();
    build_frame(&list, &list, 1.0, &camera, &mut frame);
    assert!(frame.sprites.is_empty());
    assert_eq!(frame.undrawn_text, vec![(FontId::DEFAULT, 0)]);
    assert!(undrawn_text_message(FontId::DEFAULT, 0).contains("0 px is not drawn"));

    let empty = FontId::new(&NO_SIZES);
    let frame = build(text(empty, 16, "nothing"));
    assert!(frame.sprites.is_empty());
    assert_eq!(frame.undrawn_text, vec![(empty, 16)]);
    let message = undrawn_text_message(empty, 16);
    assert!(message.contains("16 px is not drawn"), "{message}");
    assert!(message.contains("\"no-sizes\""), "{message}");
}
