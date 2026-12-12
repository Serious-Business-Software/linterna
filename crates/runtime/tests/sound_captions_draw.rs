//! QW-4b: sound captions drawn at the bottom centre of the safe area, in screen space, at the player's text scale.

use game::text::FontId;
use game::{DrawItem, DrawList, Space};
use runtime::captions::{DRAW_ID, LAYER, WANTED_PX, draw, text_px};
use ui::{Insets, TextScale};

fn lines(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|t| t.to_string()).collect()
}

fn texts(list: &DrawList) -> Vec<(String, u16, i32, i32)> {
    list.items()
        .iter()
        .filter_map(|(_, _, item)| match item {
            DrawItem::Text { text, px, pos, .. } => Some((
                text.clone(),
                *px,
                pos.local[0].raw() >> 16,
                pos.local[1].raw() >> 16,
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn nothing_is_drawn_without_captions() {
    let mut list = DrawList::default();
    draw(&mut list, &[], TextScale::P100, Insets::default());
    assert!(list.items().is_empty());
}

#[test]
fn captions_stack_up_from_the_bottom_centre() {
    let mut list = DrawList::default();
    draw(
        &mut list,
        &lines(&["< footsteps", "door creaks >"]),
        TextScale::P100,
        Insets::default(),
    );
    assert_eq!(list.items().len(), 4, "a backing and a line each");
    for (i, (id, snap, item)) in list.items().iter().enumerate() {
        assert_eq!(list.space(i), Space::Screen);
        assert!(*snap);
        assert_eq!(*id, DRAW_ID + i as u32);
        let layer = match item {
            DrawItem::Fill { layer, .. } | DrawItem::Text { layer, .. } => *layer,
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(layer, if i % 2 == 0 { LAYER - 1 } else { LAYER });
    }
    let drawn = texts(&list);
    assert_eq!(drawn[0].0, "door creaks >", "the newest is lowest");
    assert_eq!(drawn[1].0, "< footsteps");
    assert!(drawn.iter().all(|t| t.2 == 640), "centred");
    assert!(drawn[1].3 < drawn[0].3, "older captions sit above");
    assert!(drawn[0].3 > 600 && drawn[0].3 < 720);
    assert!(list.duplicate_ids().is_empty());
}

#[test]
fn text_grows_with_the_text_scale() {
    assert_eq!(text_px(TextScale::P100), ui::packed_px(WANTED_PX));
    assert!(text_px(TextScale::P200) > text_px(TextScale::P100));
    assert!(text_px(TextScale::P200) <= WANTED_PX * 2);
    let mut list = DrawList::default();
    draw(
        &mut list,
        &lines(&["thunder"]),
        TextScale::P200,
        Insets::default(),
    );
    assert_eq!(texts(&list)[0].1, text_px(TextScale::P200));
}

#[test]
fn captions_keep_inside_the_safe_area() {
    let safe = Insets {
        top: 0,
        right: 200,
        bottom: 60,
        left: 100,
    };
    let long = "a very long caption ".repeat(20);
    let mut list = DrawList::default();
    draw(&mut list, &lines(&[long.trim()]), TextScale::P200, safe);
    let (text, px, x, y) = texts(&list)[0].clone();
    assert_eq!(x, (100 + 1080) / 2, "centred in the safe area");
    assert!(y < 720 - 60);
    assert!(text.ends_with("..."), "{text}");
    let font = FontId::DEFAULT.font().size(px).unwrap();
    let width = game::text::measure(font, &text).raw() >> 16;
    assert!(width <= 1080 - 100, "the cut line fits: {width}");
}
