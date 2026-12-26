//! The touch controls are not drawn over a menu that takes every finger (HG-10): there they could not be pressed. They
//! stay over a heads-up display, whose widgets take only the fingers on them.

use game::platform::TouchMode;
use game::widget::{Anchor, Place};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, UiTree, WidgetId};
use runtime::input::TouchDesk;
use runtime::runner_ui::RunnerUi;

#[derive(Clone, Copy, serde::Serialize)]
enum Up {
    Nothing,
    Display,
    Menu,
    Dialog,
}

struct Screens;

impl Game for Screens {
    type Config = ();
    type State = Up;
    const NAME: &'static str = "Screens";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::Controls;
    fn init(_: &(), _: u32) -> Result<Up, ConfigError> {
        Ok(Up::Nothing)
    }
    fn tick(_: &mut Up, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &Up, h: &mut StateHasher) {
        h.write_i32(*state as i32);
    }
    fn ui(state: &Up, ui: &mut UiTree) {
        let (id, place) = (WidgetId::of("screen", 0), Place::screen(Anchor::Center));
        let button = WidgetId::of("go", 0);
        match state {
            Up::Nothing => {}
            Up::Dialog => ui.modal(id, place, |n| {
                n.button(button, "Go");
            }),
            Up::Display | Up::Menu => ui.screen(id, place, |n| {
                n.button(button, "Go");
            }),
        }
        ui.capture_navigation(matches!(state, Up::Menu));
    }
}

/// How many items the controls add over `state`, with the adjusting screen open or not.
fn drawn(state: Up, adjusting: bool) -> usize {
    let size = [1280, 720];
    let env = ui::UiEnv::headless();
    let host = ui::Host::new(ui::Theme::default(), None, env, 60);
    let mut ui = RunnerUi::new(host, size);
    let mut desk = TouchDesk::for_game::<Screens>(true, None);
    desk.set_viewport(size);
    desk.show();
    if adjusting {
        desk.request();
    }
    ui.ingest(&[], size);
    ui.frame::<Screens>(&state, 16);
    let mut out = DrawList::default();
    ui.draw_touch(&desk, &mut out);
    out.items().len()
}

#[test]
fn a_menu_or_a_dialog_hides_the_controls() {
    assert!(drawn(Up::Nothing, false) > 0);
    assert_eq!(drawn(Up::Display, false), drawn(Up::Nothing, false));
    assert_eq!(drawn(Up::Menu, false), 0);
    assert_eq!(drawn(Up::Dialog, false), 0);
}

#[test]
fn the_adjusting_screen_shows_over_a_menu() {
    assert!(drawn(Up::Menu, true) > 0);
}
