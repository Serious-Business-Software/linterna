//! A scroll area draws its bar exactly when layout reserved the bar's column, that is when its content overflows
//! its content box (inside its padding), and sizes the track and thumb from the content box, so a list whose
//! rows overflow by less than its vertical padding still shows the bar it made room for.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::widget::{Anchor, Node, Place, Size, UiTree};
use game::{DrawItem, DrawList, Rgba, WidgetId};
use ui::{Contrast, Layout, Strings, Theme, UiEnv, UiView, UiWarning, draw, layout};

const LIST: WidgetId = WidgetId::of("list", 0);

/// A list 300 by 200 with 20 pixels of padding above and below (a content box 160 high) holding one row
/// `long` high, laid out at `offset` and drawn.
fn lay(long: u16, offset: i32) -> (Layout, Vec<DrawItem>) {
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("root", 0),
        Place::screen(Anchor::TopLeft),
        |n: &mut Node| {
            n.list(LIST, |n| {
                n.spacer().width(Size::Fill(1)).height(Size::Px(long));
            })
            .width(Size::Px(300))
            .height(Size::Px(200))
            .padding([20, 0, 20, 0]);
        },
    );
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let theme = Theme::default();
    let mut view = UiView::new();
    view.set_scroll(LIST, [Fx::ZERO, Fx::from_int(offset)]);
    let (out, warnings) = layout(&tree, &theme, &env, &strings, &view, None);
    assert_eq!(warnings, Vec::<UiWarning>::new());
    let mut list = DrawList::default();
    draw(&tree, &out, &theme, &env, &strings, &view, &mut list);
    let items = list.items().iter().map(|e| e.2.clone()).collect();
    (out, items)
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

fn fills(items: &[DrawItem], name: &str) -> Vec<DrawItem> {
    let c = color(name);
    items
        .iter()
        .filter(|i| matches!(i, DrawItem::Fill { color, .. } if *color == c))
        .cloned()
        .collect()
}

#[test]
fn overflowing_by_less_than_the_padding_reserves_and_draws_the_bar() {
    // 170 overflows the 160 high content box but not the 200 high list.
    let (out, items) = lay(170, 0);
    assert_eq!(out.rect(LIST).unwrap().to_px(), [0, 0, 300, 200]);
    assert_eq!(
        out.rect_at(2).to_px(),
        [0, 20, 294, 170],
        "the column is reserved"
    );
    let thumb = 160 * 160 / 170;
    assert_eq!(
        fills(&items, "track"),
        [fill([294, 20, 6, 160], color("track"))]
    );
    assert_eq!(
        fills(&items, "edge"),
        [fill([294, 20, 6, thumb], color("edge"))]
    );
}

#[test]
fn the_thumb_reaches_the_content_box_end_at_the_largest_offset() {
    let (out, items) = lay(170, 1000);
    assert_eq!(
        out.rect_at(2).to_px()[1],
        20 - 10,
        "scrolled by the 10 that overflows"
    );
    let thumb = 160 * 160 / 170;
    let at = 20 + 160 - thumb;
    assert_eq!(
        fills(&items, "edge"),
        [fill([294, at, 6, thumb], color("edge"))]
    );
}

#[test]
fn content_that_fits_the_content_box_reserves_and_draws_nothing() {
    let (out, items) = lay(160, 0);
    assert_eq!(out.rect_at(2).to_px(), [0, 20, 300, 160]);
    assert_eq!(fills(&items, "track"), []);
    assert_eq!(fills(&items, "edge"), []);
}
