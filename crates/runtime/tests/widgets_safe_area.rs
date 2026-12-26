//! Resize and fold contract: the runner lays the widgets at `Place::safe` out clear of what the device covers, where a
//! finger finds them, and the ones at `Place::screen` stay on the whole frame.

use game::widget::{Anchor, Place, UiState, UiTree};
use game::{
    ConfigError, DrawList, Game, Inputs, Screen, ScreenSetup, StateHasher, TickCtx, WidgetId,
};
use runtime::input::{DeviceEvent, HostEvent};
use runtime::runner_ui::RunnerUi;
use serde::Serialize;
use ui::{Host, Insets, Theme, UiEnv};

#[derive(Clone, Debug, Default, Serialize)]
struct State {
    ui: UiState,
}

struct Corners;

impl Game for Corners {
    type Config = ();
    type State = State;
    const NAME: &'static str = "corners";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<State, ConfigError> {
        Ok(State::default())
    }
    fn tick(_: &mut State, _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &State, _: &mut StateHasher) {}
    fn draw(_: &State, _: &mut DrawList) {}
    fn ui(state: &State, ui: &mut UiTree) {
        ui.begin(&state.ui);
        let button = |ui: &mut UiTree, name: &'static str, place| {
            ui.screen(WidgetId::of(name, 0), place, |n| {
                n.button(WidgetId::of(name, 1), "Go");
            });
        };
        button(ui, "safe", Place::safe(Anchor::Right));
        button(ui, "whole", Place::screen(Anchor::TopRight));
    }
}

/// A closed iPhone Duo on its side, with the camera strip on the right.
const CLOSED: [u32; 2] = [2034, 1398];
/// The same phone open on its side, where only the bar below the frame is covered.
const OPEN: [u32; 2] = [2853, 2007];

fn on(insets: [u32; 4]) -> ScreenSetup {
    ScreenSetup {
        screen: Screen::LANDSCAPE,
        insets,
        phone: true,
    }
}

/// Whether a finger at `at` on the game's screen is a widget's.
fn hit(ui: &RunnerUi, setup: ScreenSetup, size: [u32; 2], at: [i32; 2]) -> bool {
    let [x, y, w, h] = setup.place(size).rect.map(|v| v as f32);
    let [sw, sh] = setup.screen.size.map(f32::from);
    let px = [x + at[0] as f32 * w / sw, y + at[1] as f32 * h / sh];
    ui.takes_touch::<Corners>(&State::default(), px)
}

#[test]
fn a_safe_widget_leaves_the_strip_and_returns_when_the_phone_opens() {
    let host = Host::new(Theme::default(), None, UiEnv::headless(), 60);
    let mut ui = RunnerUi::new(host, [1280, 720]);
    let (closed, open) = (on([0, 0, 252, 102]), on([0, 0, 0, 102]));

    ui.set_viewport(CLOSED);
    ui.set_screen(closed);
    let covered = ui.host().env.safe_area;
    assert_eq!(covered, Insets::from(closed.place(CLOSED).safe));
    assert!(
        covered.right > 150,
        "the strip is on the frame: {covered:?}"
    );
    let edge = 1280 - i32::from(covered.right);
    assert!(hit(&ui, closed, CLOSED, [edge - 20, 360]), "beside it");
    assert!(!hit(&ui, closed, CLOSED, [1260, 360]), "not under it");
    assert!(hit(&ui, closed, CLOSED, [1260, 20]), "the frame's corner");

    // The size alone may change first, with the frame's events.
    ui.set_screen(open);
    ui.ingest(&[], OPEN);
    assert_eq!(ui.host().env.safe_area, Insets::default());
    assert!(hit(&ui, open, OPEN, [1260, 360]), "at the edge again");
}

#[test]
fn losing_focus_keeps_the_screen_where_it_is() {
    let host = Host::new(Theme::default(), None, UiEnv::headless(), 60);
    let mut ui = RunnerUi::new(host, [1280, 720]);
    let lost = [HostEvent::Device(DeviceEvent::Focus(false))];

    let closed = on([0, 0, 252, 102]);
    ui.set_viewport(CLOSED);
    ui.set_screen(closed);
    let covered = ui.host().env.safe_area;
    ui.ingest(&lost, CLOSED);
    assert_eq!(ui.host().env.safe_area, covered);
    assert!(!hit(&ui, closed, CLOSED, [1260, 360]), "not under it");

    let upright = ScreenSetup {
        screen: Screen::PORTRAIT,
        ..on([0, 186, 0, 102])
    };
    let tall = [1206, 2622];
    ui.set_viewport(tall);
    ui.set_screen(upright);
    assert!(hit(&ui, upright, tall, [700, 20]));
    ui.ingest(&lost, tall);
    assert!(hit(&ui, upright, tall, [700, 20]), "where it is drawn");
    assert!(!hit(&ui, upright, tall, [360, 900]), "nothing is there");
}
