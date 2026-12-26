//! A press belongs to whoever had it first (HG-1): the button that closes a menu does not reach the game while it is
//! still held, and the button that opened a menu does nothing in it. The same holds for the mouse, and for a game
//! whose tree is empty while it plays.

use fixed::{Fx, Vec2Fx};
use game::buttons::{ACTION, BACK, RUN, START};
use game::mouse_buttons::LEFT;
use game::widget::{Anchor, Place};
use game::{Inputs, MouseInput, PlayerInput, UiAction, UiState, UiTree, View, WidgetId, WorldPos};
use ui::{Host, Theme, UiEnv, UiPointer};

const RESUME: WidgetId = WidgetId::of("resume", 0);

/// The tree of a paused game: one button.
fn menu() -> UiTree {
    let mut tree = UiTree::default();
    tree.begin(&UiState::default());
    tree.capture_navigation(true);
    tree.modal(
        WidgetId::of("menu", 0),
        Place::screen(Anchor::Center),
        |n| {
            n.button(RESUME, "Resume");
        },
    );
    tree
}

fn host() -> Host {
    Host::new(Theme::default(), None, UiEnv::headless(), 60)
}

fn camera() -> View {
    View {
        center: WorldPos::default(),
        half_height: Fx::from_int(10),
    }
}

/// One tick of `tree` with these buttons, the mouse's in the middle of the screen: what is recorded.
fn tick(host: &mut Host, tree: &UiTree, buttons: u16, mouse: u8) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [0, 0],
        buttons,
    };
    inputs.mouse = Some(MouseInput {
        buttons: mouse,
        ..MouseInput::default()
    });
    let pointer = UiPointer {
        pos: Some(Vec2Fx::new(Fx::from_int(640), Fx::from_int(360))),
        buttons: mouse,
        wheel: 0,
    };
    host.resolve(tree, &camera(), pointer, &[], &[], &mut inputs);
    inputs
}

fn held(inputs: Inputs) -> u16 {
    inputs.players[0].buttons
}

#[test]
fn the_press_that_closes_a_menu_waits_for_its_release() {
    let (mut host, menu, play) = (host(), menu(), UiTree::default());
    for (button, action) in [(BACK, UiAction::Back), (ACTION, UiAction::Activate(RESUME))] {
        tick(&mut host, &menu, 0, 0);
        let closed = tick(&mut host, &menu, button | RUN, 0);
        assert_eq!((closed.ui, held(closed)), (Some(action), RUN));
        let after = tick(&mut host, &play, button | RUN, 0);
        assert_eq!(
            held(after),
            RUN,
            "still held, so it is not a press of the game's"
        );
        assert_eq!(held(tick(&mut host, &play, 0, 0)), 0);
        assert_eq!(
            held(tick(&mut host, &play, button, 0)),
            button,
            "a new press"
        );
        tick(&mut host, &play, 0, 0);
    }
}

#[test]
fn the_press_that_opens_a_menu_does_nothing_in_it() {
    let (mut host, menu, play) = (host(), menu(), UiTree::default());
    for button in [BACK, START] {
        assert_eq!(held(tick(&mut host, &play, button, 0)), button);
        assert_eq!(tick(&mut host, &menu, button, 0).ui, None);
        assert_eq!(tick(&mut host, &menu, 0, 0).ui, None);
        assert!(
            tick(&mut host, &menu, button, 0).ui.is_some(),
            "a new press"
        );
        tick(&mut host, &play, 0, 0);
    }
}

#[test]
fn a_held_mouse_button_does_not_cross_either() {
    let (mut host, menu, play) = (host(), menu(), UiTree::default());
    let mouse = |inputs: Inputs| inputs.mouse.map(|m| m.buttons);
    assert_eq!(mouse(tick(&mut host, &play, 0, LEFT)), Some(LEFT));
    tick(&mut host, &menu, 0, LEFT);
    assert_eq!(
        tick(&mut host, &menu, 0, 0).ui,
        None,
        "it was the game's press"
    );
    assert_eq!(mouse(tick(&mut host, &menu, 0, LEFT)), Some(0));
    assert_eq!(
        mouse(tick(&mut host, &play, 0, LEFT)),
        Some(0),
        "still held"
    );
    assert_eq!(mouse(tick(&mut host, &play, 0, 0)), Some(0));
    assert_eq!(mouse(tick(&mut host, &play, 0, LEFT)), Some(LEFT));
}
