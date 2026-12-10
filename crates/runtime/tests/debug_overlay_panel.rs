//! The debug overlay's panel: its text for known numbers, the headless `describe()` form, and the screen-space
//! draw items it adds after the game's own.

use fixed::{Fx, StateHash, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, Rgba, Space};
use runtime::overlay::{DRAW_ID, LAYER, OverlayStats, TEXT_PX, ms};
use runtime::stats::StatsSummary;

fn known() -> OverlayStats {
    OverlayStats {
        frame: StatsSummary {
            median_ns: 8_500_000,
            p99_ns: 12_004_999,
            max_ns: 20_000_000,
            count: 600,
        },
        tick_ns: 250_000,
        ticks_per_second: 60,
        draw_items: 42,
        tick: 1200,
        hash: StateHash {
            a: 0x1a2b_3c4d,
            b: 0x5e6f_7080,
        },
    }
}

#[test]
fn milliseconds_round_to_two_places() {
    assert_eq!(ms(0), "0.00");
    assert_eq!(ms(4_999), "0.00");
    assert_eq!(ms(5_000), "0.01");
    assert_eq!(ms(250_000), "0.25");
    assert_eq!(ms(16_666_667), "16.67");
    assert_eq!(ms(1_234_000_000), "1234.00");
}

#[test]
fn the_panel_reads_the_numbers_it_was_given() {
    assert_eq!(
        known().lines(),
        [
            "frame 8.50 ms, p99 12.00 ms",
            "sim 0.25 ms a tick, 60 ticks/s",
            "42 draw items",
            "tick 1200, hash 1a2b3c4d",
        ]
    );
}

#[test]
fn describe_is_the_panel_on_one_line() {
    assert_eq!(
        known().describe(),
        "frame 8.50 ms, p99 12.00 ms; sim 0.25 ms a tick, 60 ticks/s; 42 draw items; tick 1200, hash 1a2b3c4d"
    );
    let empty = OverlayStats::default().describe();
    assert_eq!(
        empty,
        "frame 0.00 ms, p99 0.00 ms; sim 0.00 ms a tick, 0 ticks/s; 0 draw items; tick 0, hash 00000000"
    );
}

#[test]
fn the_panel_draws_after_the_game_in_screen_space() {
    let mut list = DrawList::default();
    list.push(
        7,
        false,
        DrawItem::Circle {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            radius: Fx::ONE,
            color: Color::Red,
        },
    );
    let before = list.items().to_vec();
    known().draw(&mut list);
    let items = list.items();
    assert_eq!(
        items.len(),
        1 + 1 + 4,
        "the game's item, a backing and four lines"
    );
    assert_eq!(items[0], before[0], "the game's items are kept in place");
    assert_eq!(list.space(0), Space::World);
    for (i, (id, snap, _)) in items.iter().enumerate().skip(1) {
        assert_eq!(list.space(i), Space::Screen);
        assert_eq!(*id, DRAW_ID + (i as u32 - 1));
        assert!(*snap, "panel items never interpolate");
    }
    assert!(list.duplicate_ids().is_empty());

    let DrawItem::Fill {
        center,
        half,
        color,
        layer,
        ..
    } = items[1].2.clone()
    else {
        panic!("the backing is a fill, got {:?}", items[1].2)
    };
    assert_eq!(layer, LAYER - 1);
    assert!(color.a > 0 && color.a < 255, "the backing is see-through");
    assert_eq!(color, Rgba::new(0, 0, 0, color.a));
    // The panel sits in the top-left corner: its left and top edges are 8 pixels in.
    assert_eq!(center.local[0].sub(half.x), Fx::from_int(8));
    assert_eq!(center.local[1].sub(half.y), Fx::from_int(8));

    let font = FontId::DEFAULT
        .font()
        .size(TEXT_PX)
        .expect("panel size packed");
    let mut last_y = Fx::from_int(8);
    for (n, line) in known().lines().iter().enumerate() {
        let DrawItem::Text {
            pos,
            text,
            font: id,
            px,
            color,
            align,
            max_width,
            layer,
        } = items[2 + n].2.clone()
        else {
            panic!("line {n} is text, got {:?}", items[2 + n].2)
        };
        assert_eq!(&text, line);
        assert_eq!(id, FontId::DEFAULT);
        assert_eq!(px, TEXT_PX);
        assert_eq!(color, Color::White);
        assert_eq!(align, Align::Left);
        assert_eq!(max_width, None);
        assert_eq!(layer, LAYER);
        assert!(pos.local[1] > last_y, "lines go down the screen");
        last_y = pos.local[1];
        let right = pos.local[0].add(game::text::measure(font, line));
        assert!(
            right < center.local[0].add(half.x),
            "line {n} fits inside the backing"
        );
        assert!(pos.local[0] > Fx::from_int(8));
    }
    let bottom = center.local[1].add(half.y);
    assert!(last_y.add(font.line_height) <= bottom);
}
