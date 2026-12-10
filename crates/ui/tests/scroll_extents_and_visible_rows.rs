//! Conformance test 14 of the UI toolkit contract: scroll areas and lists lay their content out at its full
//! length, report it as their content size, shift it by the view's offset (clamped to the content and floored to
//! a whole pixel) and clip every descendant to the viewport, so which rows are visible follows from the offset.
//! An area whose content overflows reserves its 6 pixel scroll bar across its axis (Clarifications, owner-approved
//! 2026-12-10): an overflowing list's rows are 6 narrower than it, and an overflowing strip is 6 taller than its
//! tiles.

use fixed::Fx;
use game::WidgetId;
use game::widget::{Anchor, Axis, Node, Place, Size, UiTree};
use ui::{Layout, Strings, Theme, UiEnv, UiRect, UiView, UiWarning, layout};

const LIST: WidgetId = WidgetId::of("list", 0);
const STRIP: WidgetId = WidgetId::of("strip", 0);

fn lay(view: &UiView, f: impl FnOnce(&mut Node)) -> (UiTree, Layout) {
    let mut tree = UiTree::default();
    tree.screen(WidgetId::of("root", 0), Place::screen(Anchor::TopLeft), f);
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let (out, warnings) = layout(&tree, &Theme::default(), &env, &strings, view, None);
    assert_eq!(warnings, Vec::<UiWarning>::new());
    (tree, out)
}

/// A list 300 by 200 of ten rows 48 high, 4 apart: tree indices 2 to 11.
fn rows(n: &mut Node) {
    n.list(LIST, |n| {
        for _ in 0..10 {
            n.spacer().width(Size::Fill(1)).height(Size::Px(48));
        }
    })
    .width(Size::Px(300))
    .height(Size::Px(200))
    .gap(4);
}

fn scrolled(id: WidgetId, x: Fx, y: Fx) -> UiView {
    let mut view = UiView::new();
    view.set_scroll(id, [x, y]);
    view
}

fn meets(a: UiRect, b: UiRect) -> bool {
    let [ax, ay, aw, ah] = a.to_px();
    let [bx, by, bw, bh] = b.to_px();
    ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah
}

/// The rows (0 to 9) that show any pixel inside the list's viewport.
fn visible(out: &Layout) -> Vec<usize> {
    let clip = out.clip(2).unwrap();
    (0..10)
        .filter(|r| meets(out.rect_at(2 + r), clip))
        .collect()
}

#[test]
fn a_list_reports_its_content_and_clips_its_rows() {
    let (tree, out) = lay(&UiView::new(), rows);
    assert_eq!(out.rect(LIST).unwrap().to_px(), [0, 0, 300, 200]);
    let size = out.content_size(LIST).unwrap().map(|v| v.0 >> 16);
    assert_eq!(size, [294, 10 * 48 + 9 * 4]);
    for r in 2..12 {
        assert_eq!(out.clip(r), out.rect(LIST), "row {r}");
    }
    assert_eq!(
        (out.clip(0), out.clip(1)),
        (None, None),
        "the list itself is not clipped"
    );
    assert_eq!(out.rect_at(5).to_px(), [0, 156, 294, 48]);
    assert_eq!(visible(&out), [0, 1, 2, 3]);
    assert_eq!(tree.widgets().len(), 12);
    assert_eq!(out.content_size(WidgetId::of("root", 0)), None);
}

#[test]
fn offsets_move_rows_and_clamp_to_the_content() {
    let cases = [
        (Fx::from_int(100), 100, vec![2, 3, 4, 5]),
        (Fx(100 * 65536 + 32768), 100, vec![2, 3, 4, 5]),
        (Fx::from_int(10_000), 316, vec![6, 7, 8, 9]),
        (Fx::from_int(-50), 0, vec![0, 1, 2, 3]),
    ];
    for (offset, used, shown) in cases {
        let (_, out) = lay(&scrolled(LIST, Fx::from_int(7), offset), rows);
        assert_eq!(
            out.rect_at(2).to_px()[1],
            -used,
            "row 0 at offset {offset:?}"
        );
        assert_eq!(out.rect_at(11).to_px()[1], 468 - used);
        assert_eq!(
            out.rect_at(2).to_px()[0],
            0,
            "a list never scrolls sideways"
        );
        assert_eq!(visible(&out), shown, "offset {offset:?}");
    }
    let (_, out) = lay(&scrolled(STRIP, Fx::ZERO, Fx::from_int(100)), rows);
    assert_eq!(
        out.rect_at(2).to_px()[1],
        0,
        "another area's offset is ignored"
    );
}

#[test]
fn short_content_fills_the_viewport() {
    let (_, out) = lay(&scrolled(LIST, Fx::ZERO, Fx::from_int(40)), |n| {
        n.list(LIST, |n| {
            n.spacer().height(Size::Px(48));
            n.spacer().height(Size::Fill(1));
        })
        .width(Size::Px(300))
        .height(Size::Px(200));
    });
    let size = out.content_size(LIST).unwrap().map(|v| v.0 >> 16);
    assert_eq!(size, [300, 200]);
    assert_eq!(out.rect_at(2).to_px()[1], 0, "nothing to scroll");
    assert_eq!(
        out.rect_at(3).to_px(),
        [0, 48, 0, 152],
        "the fill child takes the rest of the viewport"
    );
}

#[test]
fn a_horizontal_strip_inside_a_list_clips_to_both() {
    let mut view = scrolled(LIST, Fx::ZERO, Fx::from_int(30));
    view.set_scroll(STRIP, [Fx::from_int(90), Fx::ZERO]);
    let (_, out) = lay(&view, |n| {
        n.list(LIST, |n| {
            n.spacer().height(Size::Px(48));
            n.scroll(STRIP, Axis::Horizontal, |n| {
                for _ in 0..6 {
                    n.spacer().width(Size::Px(64)).height(Size::Px(64));
                }
            })
            .width(Size::Fill(1))
            .gap(8);
            n.spacer().height(Size::Px(200));
        })
        .width(Size::Px(300))
        .height(Size::Px(200));
    });
    assert_eq!(out.rect(STRIP).unwrap().to_px(), [0, 18, 294, 70]);
    let size = out.content_size(STRIP).unwrap().map(|v| v.0 >> 16);
    assert_eq!(size, [6 * 64 + 5 * 8, 64]);
    assert_eq!(
        out.rect_at(4).to_px(),
        [-90, 18, 64, 64],
        "the first tile, scrolled left"
    );
    assert_eq!(out.clip(4).unwrap().to_px(), [0, 18, 294, 70]);
    let (_, out) = lay(&scrolled(LIST, Fx::ZERO, Fx::from_int(60)), |n| {
        n.list(LIST, |n| {
            n.spacer().height(Size::Px(48));
            n.scroll(STRIP, Axis::Horizontal, |n| {
                n.spacer().width(Size::Px(400)).height(Size::Px(64));
            })
            .width(Size::Fill(1));
            n.spacer().height(Size::Px(200));
        })
        .width(Size::Px(300))
        .height(Size::Px(200));
    });
    assert_eq!(out.rect(STRIP).unwrap().to_px(), [0, -12, 294, 70]);
    assert_eq!(
        out.clip(4).unwrap().to_px(),
        [0, 0, 294, 58],
        "the overlap of both viewports"
    );
}
