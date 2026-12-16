//! Developer console screen-space drawing: closed draws nothing, open draws a bottom panel with
//! scrolling output lines above the input line on a copy of the draw list, fits landscape and
//! portrait screens, and produces no duplicate draw ids.

use fixed::{Fx, WorldPos};
use game::{Color, DrawItem, DrawList, Screen, Space};
use runtime::console::{DRAW_ID, DevConsole, VISIBLE_OUTPUT_LINES};
use runtime::input::KeyCode;

#[test]
fn closed_console_draws_nothing() {
    let console = DevConsole::new(true);
    let mut list = DrawList::default();
    console.draw(&mut list);
    assert!(list.items().is_empty());
}

#[test]
fn open_console_draws_scrolling_output_above_input_line_in_screen_space() {
    let mut console = DevConsole::new(true);
    console.open();
    for i in 0..(VISIBLE_OUTPUT_LINES + 3) {
        console.push_output(format!("out-{i}"));
    }
    console.handle_key(KeyCode::KeyH, true, false, Some("hash"));

    let mut list = DrawList::default();
    list.push(
        42,
        false,
        DrawItem::Circle {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            radius: Fx::ONE,
            color: Color::Blue,
        },
    );
    let before = list.items().to_vec();
    console.draw(&mut list);

    assert_eq!(list.items()[0], before[0]);
    assert!(list.duplicate_ids().is_empty());
    // 1 game item + 1 backing + VISIBLE_OUTPUT_LINES output rows + 1 input line.
    assert_eq!(list.items().len(), 1 + 1 + VISIBLE_OUTPUT_LINES + 1);
    for (i, (id, snap, _)) in list.items().iter().enumerate().skip(1) {
        assert_eq!(list.space(i), Space::Screen);
        assert_eq!(*id, DRAW_ID + (i as u32 - 1));
        assert!(*snap);
    }

    let texts: Vec<&str> = list
        .items()
        .iter()
        .skip(2)
        .map(|(_, _, item)| match item {
            DrawItem::Text { text, .. } => text.as_str(),
            other => panic!("expected text item, got {other:?}"),
        })
        .collect();
    // Oldest three scrolled off; newest VISIBLE_OUTPUT_LINES sit above the input line.
    assert_eq!(texts[0], "out-3");
    assert_eq!(
        texts[VISIBLE_OUTPUT_LINES - 1],
        format!("out-{}", VISIBLE_OUTPUT_LINES + 2)
    );
    assert_eq!(texts[VISIBLE_OUTPUT_LINES], "> hash_");
}

#[test]
fn console_draw_on_fits_portrait_screen_and_truncates_long_lines() {
    let mut console = DevConsole::new(true);
    console.open();
    console.push_output("a".repeat(200));
    console.handle_key(KeyCode::KeyB, true, false, Some(&"b".repeat(200)));

    let mut list = DrawList::default();
    console.draw_on(&mut list, Screen::PORTRAIT.size);
    assert!(list.duplicate_ids().is_empty());
    // Backing + 1 output line + 1 input line.
    assert_eq!(list.items().len(), 3);

    let DrawItem::Fill { center, half, .. } = &list.items()[0].2 else {
        panic!("expected backing fill");
    };
    let right = center.local[0].add(half.x);
    let bottom = center.local[1].add(half.y);
    assert!(right <= Fx::from_int(i32::from(Screen::PORTRAIT.size[0])));
    assert!(bottom <= Fx::from_int(i32::from(Screen::PORTRAIT.size[1])));

    let DrawItem::Text { text: out_line, .. } = &list.items()[1].2 else {
        panic!("expected output text");
    };
    assert!(out_line.ends_with("..."));

    let DrawItem::Text { text: in_line, .. } = &list.items()[2].2 else {
        panic!("expected input text");
    };
    assert!(in_line.starts_with("> ..."));
    assert!(in_line.ends_with('_'));
}
