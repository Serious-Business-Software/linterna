//! Fixed rule 9 on the screen frame: a root panel's anchor point goes on the same anchor point of the virtual
//! screen, then its offset is added, in whole virtual pixels. A root with nothing in it is empty.

use game::WidgetId;
use game::widget::{Anchor, Place, UiTree};
use ui::{Strings, Theme, UiEnv, UiRect, UiView, layout};

const ANCHORS: [(Anchor, [i32; 2]); 9] = [
    (Anchor::TopLeft, [0, 0]),
    (Anchor::Top, [640, 0]),
    (Anchor::TopRight, [1280, 0]),
    (Anchor::Left, [0, 360]),
    (Anchor::Center, [640, 360]),
    (Anchor::Right, [1280, 360]),
    (Anchor::BottomLeft, [0, 720]),
    (Anchor::Bottom, [640, 720]),
    (Anchor::BottomRight, [1280, 720]),
];

fn lay(tree: &UiTree) -> ui::Layout {
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let (layout, warnings) = layout(
        tree,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        None,
    );
    assert_eq!(warnings, []);
    layout
}

#[test]
fn empty_roots_sit_on_each_anchor_point_plus_their_offset() {
    let mut tree = UiTree::default();
    for (n, (anchor, _)) in ANCHORS.iter().enumerate() {
        let place = Place::screen(*anchor).offset(n as i16 * 3 - 12, 7 - n as i16);
        tree.screen(WidgetId::of("root", n as u32), place, |_| {});
    }
    let layout = lay(&tree);
    for (n, (anchor, [x, y])) in ANCHORS.into_iter().enumerate() {
        let id = WidgetId::of("root", n as u32);
        let want = UiRect::px(x + n as i32 * 3 - 12, y + 7 - n as i32, 0, 0);
        assert_eq!(layout.rect(id), Some(want), "{anchor:?}");
        assert_eq!(layout.rect_at(n), want);
    }
}

#[test]
fn modals_are_placed_like_screens() {
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("hud", 0),
        Place::screen(Anchor::TopLeft),
        |_| {},
    );
    let dialog = WidgetId::of("dialog", 0);
    tree.modal(dialog, Place::screen(Anchor::Center).offset(-5, 9), |_| {});
    let layout = lay(&tree);
    assert_eq!(layout.rect(dialog), Some(UiRect::px(635, 369, 0, 0)));
    assert_eq!(layout.rect(WidgetId::of("nope", 0)), None);
    assert_eq!(layout.rect_at(99), UiRect::default());
    assert_eq!(UiRect::px(-3, 4, 5, 6).to_px(), [-3, 4, 5, 6]);
}

#[test]
fn an_empty_tree_lays_out_nothing() {
    let layout = lay(&UiTree::default());
    assert_eq!(layout, ui::Layout::default());
}
