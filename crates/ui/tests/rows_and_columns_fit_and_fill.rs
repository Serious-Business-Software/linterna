//! Fixed rule 8 for rows and columns: fit sizes are content plus padding and gaps; fixed and percent sizes; fill
//! weights split the space left with the remainder going to the first fill children; min and max; justify and
//! align with floored halves; neighbours share edges; leaf controls without text take the frozen sizes.

use fixed::Fx;
use game::WidgetId;
use game::widget::{Anchor, Justify, Node, Place, Size, UiTree};
use ui::{Strings, Theme, UiEnv, UiView, layout};

/// Lays out one root at the top left holding what `f` declares; returns each widget's `[x, y, w, h]`.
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
fn a_column_fits_its_content_padding_and_gaps() {
    let r = lay(|n| {
        n.column(|n| {
            block(n, 100, 10);
            block(n, 50, 20);
        })
        .padding([10, 20, 30, 40])
        .gap(5);
    });
    assert_eq!(r[0], [0, 0, 160, 75], "the root fits its column");
    assert_eq!(r[1], [0, 0, 160, 75]);
    assert_eq!(r[2], [40, 10, 100, 10]);
    assert_eq!(r[3], [40, 25, 50, 20]);
}

#[test]
fn align_places_children_across_with_floored_halves() {
    for (align, x) in [
        (Anchor::TopLeft, 0),
        (Anchor::Top, 25),
        (Anchor::BottomRight, 51),
    ] {
        let r = lay(|n| {
            n.column(|n| {
                block(n, 101, 10);
                block(n, 50, 10);
            })
            .align(align);
        });
        assert_eq!(r[3][0], x, "{align:?}");
    }
    let r = lay(|n| {
        n.row(|n| {
            block(n, 10, 31);
            block(n, 10, 10);
        })
        .align(Anchor::Center);
    });
    assert_eq!(r[3], [10, 10, 10, 10]);
}

#[test]
fn fill_weights_split_the_space_left_exactly() {
    let r = lay(|n| {
        n.row(|n| {
            block(n, 50, 10);
            n.spacer().width(Size::Fill(1)).height(Size::Px(10));
            n.spacer().width(Size::Fill(2)).height(Size::Px(10));
        })
        .width(Size::Px(300));
    });
    assert_eq!(
        &r[2..],
        [[0, 0, 50, 10], [50, 0, 83, 10], [133, 0, 167, 10]]
    );
    let r = lay(|n| {
        n.row(|n| {
            for _ in 0..3 {
                n.spacer().width(Size::Fill(1)).height(Size::Px(4));
            }
        })
        .width(Size::Px(100))
        .gap(1);
    });
    assert_eq!(&r[2..], [[0, 0, 32, 4], [33, 0, 33, 4], [67, 0, 33, 4]]);
    for pair in r[2..].windows(2) {
        assert_eq!(
            pair[0][0] + pair[0][2] + 1,
            pair[1][0],
            "one gap, no overlap"
        );
    }
}

#[test]
fn percent_min_and_max_hold() {
    let r = lay(|n| {
        n.row(|n| {
            n.spacer()
                .width(Size::Percent(25))
                .height(Size::Percent(50));
            n.spacer().width(Size::Percent(33)).height(Size::Fill(1));
            n.spacer()
                .width(Size::Fill(1))
                .max(40, 8)
                .height(Size::Px(3));
            n.spacer().min(30, 12);
        })
        .width(Size::Px(200))
        .height(Size::Px(100));
    });
    assert_eq!(
        &r[2..],
        [
            [0, 0, 50, 50],
            [50, 0, 66, 100],
            [116, 0, 40, 3],
            [156, 0, 30, 12]
        ]
    );
}

#[test]
fn justify_spends_the_spare_space() {
    let cases = [
        (Justify::Start, [0, 60]),
        (Justify::Center, [95, 155]),
        (Justify::End, [190, 250]),
        (Justify::SpaceBetween, [0, 250]),
    ];
    for (justify, xs) in cases {
        let r = lay(|n| {
            n.row(|n| {
                block(n, 50, 5);
                block(n, 50, 5);
            })
            .width(Size::Px(300))
            .gap(10)
            .justify(justify);
        });
        assert_eq!([r[2][0], r[3][0]], xs, "{justify:?}");
    }
}

#[test]
fn leaf_controls_without_text_take_their_frozen_sizes() {
    let r = lay(|n| {
        n.column(|n| {
            n.progress(Fx::ONE);
            n.slot(WidgetId::of("slot", 0), None, 1);
            n.spacer();
        });
    });
    assert_eq!(&r[2..], [[0, 0, 200, 16], [0, 16, 64, 64], [0, 80, 0, 0]]);
}
