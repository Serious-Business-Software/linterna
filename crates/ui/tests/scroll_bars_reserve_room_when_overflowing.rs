//! A scroll area reserves its scroll bar's room in layout (Clarifications, owner-approved 2026-12-10), but only
//! when its content overflows and it can scroll: an overflowing list's rows end at the bar's column, which sits
//! inside the list's content box, while a list whose rows fit gives its rows the full width.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::widget::{Anchor, Node, Place, Size, UiTree};
use game::{DrawItem, DrawList, Rgba, WidgetId};
use ui::{Contrast, Layout, SCROLL_BAR, Strings, Theme, UiEnv, UiView, UiWarning, draw, layout};

const LIST: WidgetId = WidgetId::of("list", 0);

fn lay(f: impl FnOnce(&mut Node)) -> (UiTree, Layout, Vec<DrawItem>) {
    let mut tree = UiTree::default();
    tree.screen(WidgetId::of("root", 0), Place::screen(Anchor::TopLeft), f);
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let (theme, view) = (Theme::default(), UiView::new());
    let (out, warnings) = layout(&tree, &theme, &env, &strings, &view, None);
    assert_eq!(warnings, Vec::<UiWarning>::new());
    let mut list = DrawList::default();
    draw(&tree, &out, &theme, &env, &strings, &view, &mut list);
    let items = list.items().iter().map(|e| e.2.clone()).collect();
    (tree, out, items)
}

/// A list 300 by 200 with right padding `pad`, of `n` rows 48 high, 4 apart: tree indices 2 onward.
fn list(n: usize, pad: u16) -> impl FnOnce(&mut Node) {
    move |node: &mut Node| {
        node.list(LIST, |node| {
            for _ in 0..n {
                node.spacer().width(Size::Fill(1)).height(Size::Px(48));
            }
        })
        .width(Size::Px(300))
        .height(Size::Px(200))
        .gap(4)
        .padding([0, pad, 0, 0]);
    }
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

#[test]
fn an_overflowing_list_keeps_its_rows_clear_of_the_bar() {
    assert_eq!(SCROLL_BAR, 6);
    let (_, out, items) = lay(list(10, 0));
    assert_eq!(out.rect(LIST).unwrap().to_px(), [0, 0, 300, 200]);
    let size = out.content_size(LIST).unwrap().map(|v| v.0 >> 16);
    assert_eq!(size, [294, 10 * 48 + 9 * 4]);
    for r in 2..12 {
        let row = out.rect_at(r).to_px();
        assert_eq!([row[0], row[2]], [0, 294], "row {r} at {row:?}");
    }
    let track = fill([294, 0, 6, 200], color("track"));
    assert!(
        items.contains(&track),
        "the bar sits in the reserved column"
    );
}

#[test]
fn the_bar_sits_inside_the_padding() {
    let (_, out, items) = lay(list(10, 10));
    let size = out.content_size(LIST).unwrap().map(|v| v.0 >> 16);
    assert_eq!(size[0], 300 - 10 - 6);
    for r in 2..12 {
        let row = out.rect_at(r).to_px();
        assert_eq!(row[0] + row[2], 284, "row {r} at {row:?}");
    }
    let track = fill([284, 0, 6, 200], color("track"));
    assert!(
        items.contains(&track),
        "the bar ends where the padding starts"
    );
}

#[test]
fn a_list_that_fits_uses_the_full_width() {
    let (_, out, items) = lay(list(3, 0));
    let size = out.content_size(LIST).unwrap().map(|v| v.0 >> 16);
    assert_eq!(size, [300, 200]);
    for r in 2..5 {
        assert_eq!(out.rect_at(r).to_px()[2], 300, "row {r}");
    }
    let track = color("track");
    let bars = items
        .iter()
        .filter(|i| matches!(i, DrawItem::Fill { color, .. } if *color == track))
        .count();
    assert_eq!(bars, 0, "no bar is drawn");
}

#[test]
fn one_pixel_of_overflow_reserves_the_bar() {
    // Exactly 200 long: it fits, so nothing is reserved; one pixel more and the rows narrow at once.
    let exact = |extra: u16| {
        move |n: &mut Node| {
            n.list(LIST, |n| {
                n.spacer()
                    .width(Size::Fill(1))
                    .height(Size::Px(200 + extra));
            })
            .width(Size::Px(300))
            .height(Size::Px(200));
        }
    };
    let (_, out, _) = lay(exact(0));
    assert_eq!(out.rect_at(2).to_px()[2], 300);
    let (_, out, _) = lay(exact(1));
    assert_eq!(out.rect_at(2).to_px()[2], 294);
}
