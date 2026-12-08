//! Conformance test 10 of the UI toolkit contract (Fixed rule 8): fit, fixed, fill and percent; remainders to
//! the first fill children; min and max; padding and gaps; justify and align; grids and stacks; neighbours share
//! edges.

use game::WidgetId;
use game::widget::{Anchor, Justify, Node, Place, Size, UiTree};
use ui::{Strings, Theme, UiEnv, UiView, layout};

fn lay(f: impl FnOnce(&mut Node)) -> Vec<[i32; 4]> {
    let mut tree = UiTree::default();
    tree.screen(WidgetId::of("root", 0), Place::screen(Anchor::TopLeft), f);
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let (layout, warnings) = layout(
        &tree,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        None,
    );
    assert_eq!(warnings, []);
    (0..tree.widgets().len())
        .map(|i| layout.rect_at(i).to_px())
        .collect()
}

fn block(n: &mut Node, w: u16, h: u16) {
    n.spacer().width(Size::Px(w)).height(Size::Px(h));
}

#[test]
fn a_row_mixes_every_size_rule_and_shares_edges() {
    let r = lay(|n| {
        n.row(|n| {
            block(n, 50, 5);
            n.spacer().min(10, 5);
            n.spacer().width(Size::Percent(10)).height(Size::Px(5));
            n.spacer().width(Size::Fill(1)).height(Size::Fill(1));
            n.spacer().width(Size::Fill(1)).height(Size::Px(5));
        })
        .width(Size::Px(301))
        .padding([1, 2, 3, 4]);
    });
    assert_eq!(r[1], [0, 0, 301, 9]);
    let kids = &r[2..];
    assert_eq!(
        kids,
        [
            [4, 1, 50, 5],
            [54, 1, 10, 5],
            [64, 1, 29, 5],
            [93, 1, 103, 5],
            [196, 1, 103, 5]
        ]
    );
    for pair in kids.windows(2) {
        assert_eq!(pair[0][0] + pair[0][2], pair[1][0], "shared edge");
    }
    assert_eq!(
        kids[4][0] + kids[4][2],
        301 - 2,
        "the last edge meets the padding"
    );
}

#[test]
fn a_column_splits_height_clamps_and_justifies_the_spare() {
    let r = lay(|n| {
        n.column(|n| {
            n.spacer().width(Size::Px(8)).height(Size::Fill(3));
            n.spacer()
                .width(Size::Px(8))
                .height(Size::Fill(1))
                .max(100, 7);
            block(n, 8, 10);
        })
        .height(Size::Px(110))
        .gap(5)
        .justify(Justify::End);
    });
    assert_eq!(&r[2..], [[0, 15, 8, 68], [0, 88, 8, 7], [0, 100, 8, 10]]);
}

#[test]
fn grid_columns_take_the_widest_fit_and_rows_the_tallest() {
    let sizes = [(10, 5), (20, 8), (5, 5), (15, 3), (5, 9)];
    let r = lay(|n| {
        n.grid(3, |n| {
            for (w, h) in sizes {
                block(n, w, h);
            }
        })
        .gap(2);
    });
    assert_eq!(r[1], [0, 0, 44, 19]);
    assert_eq!(
        &r[2..],
        [
            [0, 0, 10, 5],
            [17, 0, 20, 8],
            [39, 0, 5, 5],
            [0, 10, 15, 3],
            [17, 10, 5, 9]
        ]
    );
}

#[test]
fn a_wider_grid_shares_its_extra_width_and_aligns_in_cells() {
    let r = lay(|n| {
        n.grid(3, |n| {
            for _ in 0..3 {
                n.spacer().width(Size::Fill(1)).height(Size::Px(4));
            }
            block(n, 10, 10);
        })
        .width(Size::Px(100))
        .gap(2)
        .align(Anchor::Center);
    });
    assert_eq!(&r[2..5], [[0, 0, 38, 4], [40, 0, 29, 4], [71, 0, 29, 4]]);
    assert_eq!(r[5], [14, 6, 10, 10], "centred in its first column");
}

#[test]
fn stacks_overlay_children_aligned_in_their_box() {
    let r = lay(|n| {
        n.stack(|n| {
            block(n, 100, 50);
            block(n, 20, 11);
            n.spacer().width(Size::Fill(1)).height(Size::Percent(50));
        })
        .align(Anchor::Center);
    });
    assert_eq!(
        &r[1..],
        [
            [0, 0, 100, 50],
            [0, 0, 100, 50],
            [40, 19, 20, 11],
            [0, 12, 100, 25]
        ]
    );
}
