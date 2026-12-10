//! Sliders, tabs, lists, slots and text fields draw their values: the slider's rail across its content box (the
//! track U-4's drags read) filled to the value with a knob on it, each tab with the open one selected and barred,
//! a list's scroll bar when its rows are longer than its viewport, a slot's item at the largest whole scale with
//! its count, and a field's text.

mod support;

use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::FontId;
use game::{DrawItem, DrawList, Game, Rgba, UiTree, WidgetId};
use locale::{Catalog, Locale};
use support::*;
use ui::{Contrast, Layout, Strings, Theme, UiEnv, UiView, draw, layout};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

fn screen(name: &str) -> ShowState {
    every_screen()
        .into_iter()
        .find(|(n, _)| *n == name)
        .expect("a fixture screen")
        .1
}

fn drawn(state: &ShowState) -> (UiTree, Layout, Vec<DrawItem>) {
    let catalog = catalog();
    let tree = UiTree::of::<Showcase>(state);
    let env = UiEnv::headless();
    let strings = Strings::new(Some(&catalog), &env.locale);
    let (theme, view) = (Theme::default(), UiView::new());
    let camera = Showcase::view(state);
    let (out, _) = layout(&tree, &theme, &env, &strings, &view, Some(&camera));
    let mut list = DrawList::default();
    draw(&tree, &out, &theme, &env, &strings, &view, &mut list);
    let items = list.items().iter().map(|e| e.2.clone()).collect();
    (tree, out, items)
}

fn color(name: &str) -> Rgba {
    Theme::default().color(name, Contrast::Normal).unwrap()
}

fn fill(r: [i32; 4], color: Rgba) -> DrawItem {
    let half = Vec2Fx::new(Fx(r[2] << 15), Fx(r[3] << 15));
    DrawItem::Fill {
        center: WorldPos::from_units(Fx(r[0] << 16).add(half.x), Fx(r[1] << 16).add(half.y)),
        half,
        shape: game::FillShape::Rect,
        color,
        layer: 100,
    }
}

fn rect(out: &Layout, id: WidgetId) -> [i32; 4] {
    out.rect(id).unwrap().to_px()
}

fn width(s: &str, px: u16) -> i32 {
    let font = FontId::DEFAULT.font().size(px).unwrap();
    (game::text::measure(font, s).0 + 65535) >> 16
}

fn text_at(items: &[DrawItem], s: &str) -> Option<[i32; 2]> {
    items.iter().find_map(|i| match i {
        DrawItem::Text { pos, text, .. } if text == s => {
            let at = WorldPos::default().delta_to(*pos);
            Some([at.x.raw() >> 16, at.y.raw() >> 16])
        }
        _ => None,
    })
}

#[test]
fn sliders_fill_their_rail_to_the_value_under_a_knob() {
    let (_, out, items) = drawn(&screen("settings_sound"));
    let [x, y, w, h] = rect(&out, VOLUME);
    let c = [x + 8, y + 8, w - 16, h - 16];
    let row = c[1] + c[3] - 32;
    let at = c[2] * 3 / 4;
    let rail = fill([c[0], row + 12, c[2], 8], color("track"));
    let i = items.iter().position(|i| *i == rail).expect("the rail");
    assert_eq!(items[i + 1], fill([c[0], row + 12, at, 8], color("accent")));
    assert_eq!(
        items[i + 2],
        fill([c[0] + at - 6, row, 12, 32], color("control"))
    );
    assert_eq!(text_at(&items, "Volume"), Some([c[0], c[1]]));
    // A slider at its minimum has no filled part and its knob half off the rail's start.
    let quiet = ShowState {
        volume: 0,
        ..screen("settings_sound")
    };
    let (_, _, items) = drawn(&quiet);
    let i = items.iter().position(|i| *i == rail).expect("the rail");
    assert_eq!(
        items[i + 1],
        fill([c[0] - 6, row, 12, 32], color("control"))
    );
}

#[test]
fn tabs_draw_each_tab_and_bar_the_open_one() {
    for open in 0..3u16 {
        let state = ShowState {
            tab: open,
            ..screen("settings_sound")
        };
        let (_, out, items) = drawn(&state);
        let [x, y, _, h] = rect(&out, TABS);
        let tall = h - 4;
        let mut left = x;
        for (k, label) in ["Sound", "Video", "Controls"].iter().enumerate() {
            let wide = width(label, 24) + 40;
            let at = text_at(&items, label).expect("each tab's label");
            assert_eq!(at[0], left + 20, "{label}");
            let bar = fill([left, y + tall, wide, 4], color("focus"));
            assert_eq!(items.contains(&bar), k == usize::from(open), "{label}");
            let selected = fill([left, y, wide, tall], color("accent"));
            assert_eq!(items.contains(&selected), k == usize::from(open), "{label}");
            left += wide + 4;
        }
    }
}

#[test]
fn lists_longer_than_their_viewport_draw_a_scroll_bar() {
    let (_, out, items) = drawn(&screen("settings_controls"));
    let [x, y, w, h] = rect(&out, CONTROLS);
    assert_eq!(h, 120);
    let total = out.content_size(CONTROLS).unwrap()[1].raw() >> 16;
    assert!(total > h);
    let track = fill([x + w - 6, y, 6, h], color("track"));
    let i = items.iter().position(|i| *i == track).expect("the track");
    let thumb = (h * h / total).max(6);
    assert_eq!(items[i + 1], fill([x + w - 6, y, 6, thumb], color("edge")));
    // The bar comes after every row it lies over.
    let last_row = text_at(&items, "Pause").map(|_| ());
    assert!(last_row.is_some());
    let row = items
        .iter()
        .position(|it| matches!(it, DrawItem::Text { text, .. } if text == "Pause"));
    assert!(row.unwrap() < i);
    // A list whose rows fit draws no bar: the sound tab has none.
    let (_, _, sound) = drawn(&screen("settings_sound"));
    assert!(!sound.iter().any(|it| {
        matches!(it, DrawItem::Fill { half, color: c, .. } if half.x == Fx(3 << 16) && *c == color("track"))
    }));
}

#[test]
fn slots_draw_their_item_at_a_whole_scale_with_its_count() {
    let (_, out, items) = drawn(&screen("inventory"));
    let sprites: Vec<_> = items
        .iter()
        .filter_map(|i| match i {
            DrawItem::Sprite {
                center,
                half,
                sprite,
                ..
            } => Some((*center, *half, sprite.name())),
            _ => None,
        })
        .collect();
    // The coin image, then the five filled bag slots in order.
    let names: Vec<_> = sprites.iter().map(|s| s.2).collect();
    assert_eq!(
        names,
        ["coin", "sword", "shield", "potion", "gem", "potion"]
    );
    for (slot, n) in [(0, 1), (2, 3)] {
        let [x, y, w, h] = rect(&out, bag_slot(slot));
        assert_eq!([w, h], [56, 56]);
        // A 16 by 16 frame at three times its size, centred.
        let (center, half, _) = sprites[n];
        assert_eq!(half, Vec2Fx::new(Fx::from_int(24), Fx::from_int(24)));
        assert_eq!(
            center,
            WorldPos::from_units(Fx::from_int(x + 28), Fx::from_int(y + 28))
        );
        let _ = h;
    }
    // Three potions show their count at the bottom right in small text; a single sword shows none.
    let [x, y, w, h] = rect(&out, bag_slot(2));
    let small = FontId::DEFAULT.font().size(20).unwrap();
    let tall = (small.line_height.raw() + 65535) >> 16;
    let want = [x + w - 4 - width("3", 20), y + h - 4 - tall];
    assert_eq!(text_at(&items, "3"), Some(want));
    assert!(text_at(&items, "1").is_none());
}

#[test]
fn text_fields_draw_their_value() {
    let (_, out, items) = drawn(&screen("name"));
    let [x, y, _, h] = rect(&out, NAME_FIELD);
    let font = FontId::DEFAULT.font().size(24).unwrap();
    let tall = (font.line_height.raw() + 65535) >> 16;
    let c = [x + 12, y + 12, h - 24];
    assert_eq!(
        text_at(&items, "Ada"),
        Some([c[0], c[1] + (c[2] - tall) / 2])
    );
    let long = ShowState {
        name: "W".repeat(40),
        ..screen("name")
    };
    let (_, out, items) = drawn(&long);
    let [_, _, w, _] = rect(&out, NAME_FIELD);
    let shown = items.iter().find_map(|i| match i {
        DrawItem::Text { text, .. } if text.chars().all(|c| c == 'W') => Some(text.clone()),
        _ => None,
    });
    let shown = shown.expect("the end of a long name");
    assert!(shown.len() < 40 && width(&shown, 24) <= w - 24);
    assert!(width(&format!("W{shown}"), 24) > w - 24);
}
