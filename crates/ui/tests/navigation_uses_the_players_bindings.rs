//! Conformance test 31 of the UI toolkit contract (Fixed rule 10): the confirm, back and tab bits of `UiControls`
//! drive the UI from player one's recorded buttons, so rebinding them changes navigation; and the axes and bits
//! the UI uses are cleared from the recorded input only when the tree captures navigation. Directions arrive as
//! the recorded axis, which the runtime's action map already rebinds before the UI sees it.

mod support;

use game::buttons::{ACTION, BACK, INTERACT, RUN, SECONDARY, START};
use game::session::Session;
use game::widget::{Anchor, Place};
use game::{Game, Inputs, PlayerInput, UiAction, UiTree, WidgetId};
use locale::{Catalog, Locale};
use support::*;
use ui::{Resolver, Strings, Theme, UiControls, UiEnv, UiPointer, UiView, layout};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

struct Host {
    session: Session<Showcase>,
    resolver: Resolver,
    view: UiView,
    catalog: Catalog,
    env: UiEnv,
}

impl Host {
    fn new(screen: Screen, controls: UiControls) -> Host {
        let mut session = new_session();
        session.with_state(|s| s.screen = screen);
        Host {
            session,
            resolver: Resolver::new(),
            view: UiView::new(),
            catalog: catalog(),
            env: UiEnv {
                controls,
                ..UiEnv::headless()
            },
        }
    }

    /// One tick with player one holding `buttons` and `axis`; returns the recorded input.
    fn tick(&mut self, buttons: u16, axis: [i8; 2]) -> Inputs {
        let state = self.session.state();
        let tree = UiTree::of::<Showcase>(state);
        let strings = Strings::new(Some(&self.catalog), &self.env.locale);
        let camera = Showcase::view(state);
        let theme = Theme::default();
        let (laid, _) = layout(
            &tree,
            &theme,
            &self.env,
            &strings,
            &self.view,
            Some(&camera),
        );
        let mut inputs = Inputs::default();
        inputs.players[0] = PlayerInput { axis, buttons };
        inputs.players[1] = PlayerInput { axis, buttons };
        let pointer = UiPointer::default();
        self.resolver.resolve(
            &tree,
            &laid,
            &self.env,
            &mut self.view,
            pointer,
            &[],
            &[],
            &mut inputs,
        );
        self.session.step(&inputs);
        *self.session.record().inputs.last().unwrap()
    }

    /// Presses `buttons` for one tick and lets go for one; the action recorded on the press.
    fn press(&mut self, buttons: u16) -> Option<UiAction> {
        let got = self.tick(buttons, [0, 0]).ui;
        self.tick(0, [0, 0]);
        got
    }
}

#[test]
fn default_controls_confirm_and_go_back() {
    let mut host = Host::new(Screen::Title, UiControls::default());
    assert_eq!(host.press(ACTION), Some(UiAction::Activate(PLAY)));
    assert_eq!(host.session.state().screen, Screen::Tactics);
    assert_eq!(host.press(BACK), Some(UiAction::Back));
    assert_eq!(host.session.state().screen, Screen::Title);
    assert_eq!(
        host.press(START),
        Some(UiAction::Activate(PLAY)),
        "start confirms too"
    );
}

#[test]
fn a_held_confirm_acts_once() {
    let mut host = Host::new(Screen::Settings, UiControls::default());
    host.session.step(&act(UiAction::Focus(MUTE)));
    let held: Vec<_> = (0..30).map(|_| host.tick(ACTION, [0, 0]).ui).collect();
    assert_eq!(held[0], Some(UiAction::Activate(MUTE)));
    assert!(held[1..].iter().all(Option::is_none));
    assert!(host.session.state().muted);
}

#[test]
fn confirm_on_a_widget_that_takes_no_activation_does_nothing() {
    let mut host = Host::new(Screen::Settings, UiControls::default());
    host.session.step(&act(UiAction::Focus(VOLUME)));
    assert_eq!(host.press(ACTION), None);
}

#[test]
fn rebound_controls_change_what_drives_the_ui() {
    let controls = UiControls {
        confirm: INTERACT,
        back: SECONDARY,
        next_tab: 0,
        prev_tab: 0,
    };
    let mut host = Host::new(Screen::Title, controls);
    assert_eq!(host.press(ACTION), None);
    assert_eq!(host.press(BACK), None);
    assert_eq!(host.session.state().screen, Screen::Title);
    assert_eq!(host.press(INTERACT), Some(UiAction::Activate(PLAY)));
    assert_eq!(host.press(SECONDARY), Some(UiAction::Back));
    assert_eq!(host.session.state().screen, Screen::Title);
}

#[test]
fn tab_controls_step_the_first_tabs_widget_in_scope() {
    let controls = UiControls {
        next_tab: RUN,
        prev_tab: SECONDARY,
        ..UiControls::default()
    };
    let mut host = Host::new(Screen::Settings, controls);
    assert_eq!(host.press(SECONDARY), None, "already on the first tab");
    assert_eq!(host.press(RUN), Some(UiAction::Set(TABS, 1)));
    assert_eq!(host.press(RUN), Some(UiAction::Set(TABS, 2)));
    assert_eq!(host.press(RUN), None, "no tab past the last");
    assert_eq!(host.press(SECONDARY), Some(UiAction::Set(TABS, 1)));
    assert_eq!(host.session.state().tab, 1);
    assert_eq!(UiControls::default().next_tab, 0, "unbound by default");
}

#[test]
fn captured_navigation_clears_what_the_ui_used() {
    let mut host = Host::new(Screen::Settings, UiControls::default());
    let got = host.tick(ACTION | BACK | RUN, [1, -1]);
    assert_eq!(got.players[0].buttons, RUN, "the bound bits are taken");
    assert_eq!(got.players[0].axis, [0, 0]);
    assert_eq!(
        got.players[1],
        PlayerInput {
            axis: [1, -1],
            buttons: ACTION | BACK | RUN,
        },
        "other players are the game's"
    );
    let held = host.tick(ACTION, [1, 0]);
    assert_eq!((held.players[0].buttons, held.players[0].axis), (0, [0, 0]));
}

#[test]
fn without_captured_navigation_nothing_is_cleared() {
    let id = WidgetId::of("free", 0);
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("free.screen", 0),
        Place::screen(Anchor::Center),
        |n| {
            n.button(id, "Free");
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
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [-1, 1],
        buttons: ACTION | BACK,
    };
    let before = inputs;
    let mut resolver = Resolver::new();
    resolver.resolve(
        &tree,
        &laid,
        &env,
        &mut UiView::new(),
        UiPointer::default(),
        &[],
        &[],
        &mut inputs,
    );
    assert_eq!(inputs, before);
}
