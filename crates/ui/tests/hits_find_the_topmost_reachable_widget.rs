//! Hit testing for pointer input (Fixed rule 10): `Layout::hit` gives the topmost widget an action could reach
//! under a point. Later siblings are above earlier ones, later screens above earlier screens, an open modal above
//! every screen, and disabled widgets, widgets out of scope and empty space are never hit.

mod support;

use fixed::{Fx, Vec2Fx};
use game::widget::{Anchor, Place, Size};
use game::{UiTree, WidgetId};
use locale::{Catalog, Locale};
use support::*;
use ui::{Layout, Strings, Theme, UiEnv, UiView, layout};

const A: WidgetId = WidgetId::of("hit.a", 0);
const B: WidgetId = WidgetId::of("hit.b", 0);
const C: WidgetId = WidgetId::of("hit.c", 0);
const D: WidgetId = WidgetId::of("hit.d", 0);

fn at([x, y]: [i32; 2]) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn centre(laid: &Layout, id: WidgetId) -> [i32; 2] {
    let [x, y, w, h] = laid.rect(id).expect("laid out").to_px();
    [x + w / 2, y + h / 2]
}

fn laid_out(tree: &UiTree, catalog: Option<&Catalog>) -> Layout {
    let env = UiEnv::headless();
    let strings = Strings::new(catalog, &env.locale);
    let theme = Theme::default();
    layout(tree, &theme, &env, &strings, &UiView::new(), None).0
}

#[test]
fn the_topmost_reachable_widget_is_hit() {
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("hit.one", 0),
        Place::screen(Anchor::Center),
        |n| {
            n.stack(|n| {
                n.button(A, "A").width(Size::Px(200)).height(Size::Px(60));
                n.button(B, "B").width(Size::Px(100)).height(Size::Px(60));
                n.button(D, "D")
                    .width(Size::Px(60))
                    .height(Size::Px(60))
                    .enabled(false);
            });
        },
    );
    tree.screen(
        WidgetId::of("hit.two", 0),
        Place::screen(Anchor::Center).offset(80, 0),
        |n| {
            n.button(C, "C").width(Size::Px(40)).height(Size::Px(60));
        },
    );
    let laid = laid_out(&tree, None);
    let [x, y, _, _] = laid.rect(A).unwrap().to_px();
    let hit = |p: [i32; 2]| laid.hit(at(p), false).map(|h| h.id);
    assert_eq!(
        hit([x + 10, y + 10]),
        Some(B),
        "the later sibling, over a disabled one"
    );
    assert_eq!(hit([x + 120, y + 10]), Some(A));
    assert_eq!(hit(centre(&laid, C)), Some(C), "a later screen is above");
    assert_eq!(hit([x - 5, y + 10]), None);
    let found = laid.hit(at([x + 120, y + 10]), false).unwrap();
    assert_eq!(found.rect, laid.rect(A).unwrap());
    assert_eq!(found.touch_rect, found.rect);
}

#[test]
fn an_open_modal_is_above_every_screen() {
    let en = Locale::parse("en").unwrap();
    let mut catalog = Catalog::new(en.clone());
    catalog.load(en, "en.json", STRINGS_EN).unwrap();
    let open = |confirm| {
        let state = ShowState { confirm, ..start() };
        laid_out(&UiTree::of::<Showcase>(&state), Some(&catalog))
    };
    let title = open(None);
    let quit = centre(&title, QUIT);
    assert_eq!(title.hit(at(quit), false).map(|h| h.id), Some(QUIT));
    let asking = open(Some(Ask::Quit));
    let under = asking.hit(at(quit), false).map(|h| h.id);
    assert_ne!(
        under,
        Some(QUIT),
        "the screen under the modal is out of scope"
    );
    let yes = centre(&asking, YES);
    assert_eq!(asking.hit(at(yes), false).map(|h| h.id), Some(YES));
}
