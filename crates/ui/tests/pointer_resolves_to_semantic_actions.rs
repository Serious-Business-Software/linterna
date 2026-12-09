//! Conformance test 27 of the UI toolkit contract (Fixed rule 10): mouse presses and releases resolve to recorded
//! semantic actions on the fixture. A release over the pressed widget acts, a release elsewhere does nothing, the
//! right button takes the alternate action where allowed, the topmost widget wins, the letterbox bars are not
//! the screen, a modal blocks what is under it, and a consumed button is cleared from the recorded mouse until
//! release.

mod support;

use fixed::{Fx, Vec2Fx};
use game::mouse_buttons::{LEFT, RIGHT};
use game::session::Session;
use game::text::{FontId, measure};
use game::widget::{Anchor, Place, Size};
use game::{Game, Inputs, MouseInput, UiAction, UiTree, WidgetId};
use locale::{Catalog, Locale};
use support::*;
use ui::{Layout, Resolver, Strings, Theme, UiEnv, UiPointer, UiView, layout};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

fn at([x, y]: [i32; 2]) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn centre(laid: &Layout, id: WidgetId) -> [i32; 2] {
    let [x, y, w, h] = laid.rect(id).expect("laid out").to_px();
    [x + w / 2, y + h / 2]
}

struct Host {
    session: Session<Showcase>,
    resolver: Resolver,
    view: UiView,
    catalog: Catalog,
}

impl Host {
    fn new(state: Option<ShowState>) -> Host {
        let mut session = new_session();
        if let Some(state) = state {
            session.with_state(|s| *s = state);
        }
        Host {
            session,
            resolver: Resolver::new(),
            view: UiView::new(),
            catalog: catalog(),
        }
    }

    fn laid(&self) -> (UiTree, Layout) {
        let state = self.session.state();
        let tree = UiTree::of::<Showcase>(state);
        let env = UiEnv::headless();
        let strings = Strings::new(Some(&self.catalog), &env.locale);
        let camera = Showcase::view(state);
        let (laid, _) = layout(
            &tree,
            &Theme::default(),
            &env,
            &strings,
            &self.view,
            Some(&camera),
        );
        (tree, laid)
    }

    fn centre(&self, id: WidgetId) -> [i32; 2] {
        centre(&self.laid().1, id)
    }

    /// One tick with the pointer at `pos` holding `buttons`; returns the input the session recorded.
    fn tick(&mut self, pos: [i32; 2], buttons: u8) -> Inputs {
        let (tree, laid) = self.laid();
        let pointer = UiPointer {
            pos: Some(at(pos)),
            buttons,
            wheel: 0,
        };
        let mut inputs = Inputs {
            mouse: Some(MouseInput {
                buttons,
                ..MouseInput::default()
            }),
            ..Inputs::default()
        };
        let env = UiEnv::headless();
        self.resolver.resolve(
            &tree,
            &laid,
            &env,
            &mut self.view,
            pointer,
            &[],
            &[],
            &mut inputs,
        );
        self.session.step(&inputs);
        *self.session.record().inputs.last().unwrap()
    }

    /// Press, hold and release `button` at `pos`: the three recorded inputs.
    fn click(&mut self, pos: [i32; 2], button: u8) -> Vec<Inputs> {
        vec![
            self.tick(pos, button),
            self.tick(pos, button),
            self.tick(pos, 0),
        ]
    }
}

fn actions(recorded: &[Inputs]) -> Vec<Option<UiAction>> {
    recorded.iter().map(|i| i.ui).collect()
}

#[test]
fn a_click_activates_on_release_over_the_pressed_widget() {
    let mut host = Host::new(None);
    let play = host.centre(PLAY);
    let got = host.click(play, LEFT);
    assert_eq!(actions(&got), [None, None, Some(UiAction::Activate(PLAY))]);
    assert_eq!(host.session.state().screen, Screen::Tactics);
}

#[test]
fn a_release_elsewhere_does_nothing() {
    let mut host = Host::new(None);
    let settings = host.centre(SETTINGS);
    let mut got = vec![host.tick(settings, LEFT), host.tick([100, 100], LEFT)];
    got.push(host.tick([100, 100], 0));
    // Pressed on nothing, released on a widget: nothing either.
    let play = host.centre(PLAY);
    got.extend([
        host.tick([100, 100], LEFT),
        host.tick(play, LEFT),
        host.tick(play, 0),
    ]);
    assert!(actions(&got).iter().all(Option::is_none), "{got:?}");
    assert_eq!(host.session.state().screen, Screen::Title);
}

#[test]
fn the_right_button_takes_the_alternate_action_where_allowed() {
    let mut host = Host::new(None);
    let play = host.centre(PLAY);
    assert!(
        actions(&host.click(play, RIGHT))
            .iter()
            .all(Option::is_none)
    );
    let inventory = host.centre(INVENTORY);
    host.click(inventory, LEFT);
    assert_eq!(host.session.state().screen, Screen::Inventory);
    let slot = host.centre(bag_slot(2));
    let got = host.click(slot, RIGHT);
    assert_eq!(actions(&got)[2], Some(UiAction::Alternate(bag_slot(2))));
    assert_eq!(host.session.state().confirm, Some(Ask::Discard(2)));
}

#[test]
fn a_modal_blocks_what_is_under_it_and_takes_its_own_clicks() {
    let confirm = ShowState {
        confirm: Some(Ask::Quit),
        ..start()
    };
    let mut host = Host::new(Some(confirm));
    let quit = host.centre(QUIT);
    let got = host.click(quit, LEFT);
    assert!(actions(&got).iter().all(Option::is_none));
    assert_eq!(got[0].mouse.unwrap().buttons, 0, "the press is consumed");
    assert_eq!(host.session.state().confirm, Some(Ask::Quit));
    let yes = host.centre(YES);
    assert_eq!(
        actions(&host.click(yes, LEFT))[2],
        Some(UiAction::Activate(YES))
    );
    assert!(host.session.state().quit);
}

#[test]
fn the_letterbox_bars_are_not_the_screen() {
    let confirm = ShowState {
        confirm: Some(Ask::Quit),
        ..start()
    };
    let mut host = Host::new(Some(confirm));
    for pos in [[-20, 300], [1300, 300], [640, -4], [640, 730]] {
        let got = host.click(pos, LEFT);
        assert!(actions(&got).iter().all(Option::is_none));
        assert_eq!(
            got[0].mouse.unwrap().buttons,
            LEFT,
            "{pos:?} is not consumed"
        );
    }
}

#[test]
fn consumed_buttons_are_cleared_until_release() {
    let mut host = Host::new(None);
    let empty = host.click([100, 100], LEFT);
    assert_eq!(
        empty[0].mouse.unwrap().buttons,
        LEFT,
        "a press on nothing reaches the game"
    );
    assert_eq!(empty[1].mouse.unwrap().buttons, LEFT);
    let settings = host.centre(SETTINGS);
    let got = [
        host.tick(settings, LEFT),
        host.tick([100, 100], LEFT),
        host.tick([100, 100], LEFT | RIGHT),
        host.tick([100, 100], RIGHT),
    ];
    let buttons: Vec<u8> = got.iter().map(|i| i.mouse.unwrap().buttons).collect();
    assert_eq!(buttons, [0, 0, RIGHT, RIGHT]);
}

#[test]
fn tabs_open_the_tab_under_the_pointer() {
    let mut host = Host::new(None);
    let settings = host.centre(SETTINGS);
    host.click(settings, LEFT);
    let rect = host.laid().1.rect(TABS).unwrap().to_px();
    let font = FontId::DEFAULT.font().size(24).unwrap();
    let width = |s: &str| (measure(font, s).raw() + 65535) / 65536 + 40;
    let second = rect[0] + width("Sound") + 4 + width("Video") / 2;
    let third = rect[0] + width("Sound") + width("Video") + 8 + 2;
    let y = rect[1] + 20;
    assert_eq!(
        actions(&host.click([second, y], LEFT))[2],
        Some(UiAction::Set(TABS, 1))
    );
    assert_eq!(host.session.state().tab, 1);
    assert!(
        actions(&host.click([second, y], LEFT))
            .iter()
            .all(Option::is_none),
        "already open"
    );
    let gap = rect[0] + width("Sound") + 1;
    assert!(
        actions(&host.click([gap, y], LEFT))
            .iter()
            .all(Option::is_none),
        "between tabs"
    );
    assert_eq!(
        actions(&host.click([third, y], LEFT))[2],
        Some(UiAction::Set(TABS, 2))
    );
}

const A: WidgetId = WidgetId::of("test.a", 0);
const B: WidgetId = WidgetId::of("test.b", 0);
const C: WidgetId = WidgetId::of("test.c", 0);
const D: WidgetId = WidgetId::of("test.d", 0);

#[test]
fn the_topmost_widget_wins() {
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("test.one", 0),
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
        WidgetId::of("test.two", 0),
        Place::screen(Anchor::Center).offset(80, 0),
        |n| {
            n.button(C, "C").width(Size::Px(40)).height(Size::Px(60));
        },
    );
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let (laid, _) = layout(
        &tree,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        None,
    );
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
    assert_eq!(
        laid.hit(at([x + 120, y + 10]), false).unwrap().rect,
        laid.rect(A).unwrap()
    );

    let mut resolver = Resolver::new();
    let mut view = UiView::new();
    let mut got = Vec::new();
    for buttons in [LEFT, 0] {
        let pointer = UiPointer {
            pos: Some(at([x + 10, y + 10])),
            buttons,
            wheel: 0,
        };
        let mut inputs = Inputs::default();
        resolver.resolve(
            &tree,
            &laid,
            &env,
            &mut view,
            pointer,
            &[],
            &[],
            &mut inputs,
        );
        got.push(inputs.ui);
    }
    assert_eq!(got, [None, Some(UiAction::Activate(B))]);
}
