//! Tabs without a mouse and without buttons of their own (HG-8): left and right step the tab bar that has the focus,
//! and move on from it past its ends.

mod support;

use game::session::Session;
use game::{Game, Inputs, PlayerInput, UiAction, UiDir, UiTree};
use support::*;
use ui::{Host, Resolver, Theme, UiEnv, UiPointer};

fn settings() -> Session<Showcase> {
    let mut session = new_session();
    session.with_state(|s| s.screen = Screen::Settings);
    session.step(&act(UiAction::Focus(TABS)));
    session
}

/// Presses `axis` for a tick and lets go for one; returns what the press recorded.
fn press(session: &mut Session<Showcase>, host: &mut Host, axis: [i8; 2]) -> Option<UiAction> {
    let mut recorded = None;
    for axis in [axis, [0, 0]] {
        let tree = UiTree::of::<Showcase>(session.state());
        let mut inputs = Inputs::default();
        inputs.players[0] = PlayerInput { axis, buttons: 0 };
        let camera = Showcase::view(session.state());
        host.resolve(&tree, &camera, UiPointer::default(), &[], &[], &mut inputs);
        assert_eq!(inputs.players[0].axis, [0, 0], "the menu keeps the arrows");
        recorded = recorded.or(inputs.ui);
        session.step(&inputs);
    }
    recorded
}

#[test]
fn left_and_right_step_the_tabs() {
    let mut session = settings();
    let mut host = Host::new(Theme::default(), None, UiEnv::headless(), 60);
    let mut go = |x| press(&mut session, &mut host, [x, 0]);
    assert_eq!(go(1), Some(UiAction::Set(TABS, 1)));
    assert_eq!(go(1), Some(UiAction::Set(TABS, 2)));
    assert!(!matches!(go(1), Some(UiAction::Set(..))), "no tab is left");
    assert_eq!(session.state().tab, 2);

    let mut session = settings();
    session.with_state(|s| s.tab = 1);
    assert_eq!(
        press(&mut session, &mut host, [-1, 0]),
        Some(UiAction::Set(TABS, 0))
    );
}

#[test]
fn down_leaves_the_tabs_and_elsewhere_the_arrows_leave_them_alone() {
    let mut session = settings();
    let mut host = Host::new(Theme::default(), None, UiEnv::headless(), 60);
    let down = press(&mut session, &mut host, [0, -1]);
    assert!(matches!(down, Some(UiAction::Focus(to)) if to != TABS));
    press(&mut session, &mut host, [1, 0]);
    assert_eq!(session.state().tab, 0);
}

#[test]
fn an_agents_navigate_records_the_same() {
    let session = settings();
    let tree = UiTree::of::<Showcase>(session.state());
    let host = Host::new(Theme::default(), None, UiEnv::headless(), 60);
    let (laid, _) = host.layout(&tree, &Showcase::view(session.state()));
    let right = Resolver::navigate(&tree, &laid, UiDir::Right);
    assert_eq!(right, Some(UiAction::Set(TABS, 1)));
}
