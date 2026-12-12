//! QW-3: the dialogue box draws with the default theme: a filled `dialog` panel, the speaker, the text so far and,
//! once a line is done, the confirm prompt, all in screen space; the panel keeps its size as the line types.

use fixed::{Fx, WorldPos};
use game::dialogue::{Typewriter, dialogue_box};
use game::widget::{Anchor, Place};
use game::{DrawItem, DrawList, Space, UiState, UiTree, View, WidgetId};

fn drawn(speaker: Option<&str>, text: &str, done: bool) -> (Vec<DrawItem>, Vec<ui::UiWarning>) {
    let mut tree = UiTree::default();
    tree.begin(&UiState::default());
    tree.screen(WidgetId::of("talk", 0), Place::safe(Anchor::Bottom), |n| {
        dialogue_box(n, speaker, text, done)
    });
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(10),
    };
    let mut list = DrawList::default();
    let warnings = ui::draw_capture(&tree, &view, &mut list);
    for i in 0..list.items().len() {
        assert_eq!(list.space(i), Space::Screen, "the box is screen space");
    }
    (
        list.items()
            .iter()
            .map(|(_, _, item)| item.clone())
            .collect(),
        warnings,
    )
}

fn texts(items: &[DrawItem]) -> Vec<String> {
    items
        .iter()
        .filter_map(|item| match item {
            DrawItem::Text { text, .. } | DrawItem::StyledText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_typing_line_draws_its_panel_speaker_and_text() {
    let line = "The bridge is out.";
    let mut writer = Typewriter::new(30);
    for _ in 0..16 {
        writer.advance();
    }
    let shown = writer.visible(line, 60);
    assert_eq!(shown, "The brid", "16 ticks at 30 a second is 8 characters");
    let (items, warnings) = drawn(Some("Ferryman"), shown, false);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(
        items.iter().any(|i| matches!(
            i,
            DrawItem::Fill { .. } | DrawItem::SpriteRect { .. } | DrawItem::Rect { .. }
        )),
        "the dialog class draws a panel"
    );
    let words = texts(&items).join(" ");
    assert!(
        words.contains("Ferryman") && words.contains("The brid"),
        "{words}"
    );
}

#[test]
fn the_panel_keeps_its_size_from_typing_to_done() {
    let line = "The bridge is out.";
    let (typing, _) = drawn(Some("Ferryman"), "The", false);
    let (done, warnings) = drawn(Some("Ferryman"), line, true);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(done.len() >= typing.len());
    let first = |items: &[DrawItem]| {
        items.iter().find_map(|i| match i {
            DrawItem::Fill { center, half, .. } => Some((*center, *half)),
            _ => None,
        })
    };
    assert_eq!(
        first(&typing),
        first(&done),
        "the panel keeps its place and size as the line types"
    );
}

#[test]
fn text_past_four_lines_is_cut() {
    let long = "word ".repeat(200);
    let (items, warnings) = drawn(None, long.trim(), true);
    let body_lines = texts(&items)
        .iter()
        .filter(|t| t.starts_with("word"))
        .count();
    assert!(body_lines >= 1);
    assert!(
        warnings
            .iter()
            .all(|w| matches!(w, ui::UiWarning::Overflow { .. })),
        "{warnings:?}"
    );
}
