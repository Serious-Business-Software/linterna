//! In a phone app with touch controls, a finger on a widget is the widget's (HG-2): a tap presses the button under it
//! and none of the controls' keys, also when the button is where Action is. Everything the window's runner does with a
//! touch is here but the window.

use game::platform::TouchMode;
use game::widget::{Anchor, Place, Size};
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx, UiAction, UiTree, WidgetId};
use render::present::Camera;
use runtime::bindings::ActionMap;
use runtime::input::{DeviceEvent, Finger, RunnerInput, TouchDesk, TouchPhase, import_legacy};
use runtime::runner_ui::RunnerUi;

const GO: WidgetId = WidgetId::of("menu.go", 0);

/// Its state is whether the menu captures navigation. The button is over Action.
struct Menu;

impl Game for Menu {
    type Config = ();
    type State = bool;
    const NAME: &'static str = "Menu";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::Controls;
    fn init(_: &(), _: u32) -> Result<bool, ConfigError> {
        Ok(false)
    }
    fn tick(_: &mut bool, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &bool, h: &mut StateHasher) {
        h.write_i32(i32::from(*state));
    }
    fn ui(state: &bool, ui: &mut UiTree) {
        let place = Place::screen(Anchor::TopLeft).offset(900, 500);
        ui.screen(WidgetId::of("menu", 0), place, |n| {
            n.button(GO, "Go")
                .width(Size::Px(300))
                .height(Size::Px(120));
        });
        ui.capture_navigation(*state);
    }
}

struct Phone {
    desk: TouchDesk,
    input: RunnerInput,
    ui: RunnerUi,
}

impl Phone {
    fn new() -> Phone {
        let map = import_legacy(&ActionMap::default()).expect("the default keys");
        let env = ui::UiEnv::headless();
        let mut phone = Phone {
            desk: TouchDesk::for_game::<Menu>(true, None),
            input: RunnerInput::new(map, [1280, 720]),
            ui: RunnerUi::new(
                ui::Host::new(ui::Theme::default(), None, env, 60),
                [1280, 720],
            ),
        };
        phone.desk.set_viewport([1280, 720]);
        phone
    }

    /// One frame with these touches of finger 1, and its tick.
    fn frame(&mut self, state: bool, touches: &[(TouchPhase, [f32; 2])]) -> Inputs {
        let mut events = Vec::new();
        for &(phase, px) in touches {
            let on_widget = |px| self.ui.takes_touch::<Menu>(&state, px);
            if self.desk.finger((1, phase, px), on_widget) == Finger::Game {
                events.push(DeviceEvent::Touch { id: 1, phase, px });
            }
        }
        self.desk.drain(&mut events);
        events
            .into_iter()
            .for_each(|event| self.input.push_device(event));
        self.input.begin_frame();
        self.ui.ingest(self.input.frame_events(), [1280, 720]);
        let camera = Camera::follow(fixed::WorldPos::default(), 10.0, 16.0 / 9.0);
        let space = Menu::mouse_space(&state);
        let mut inputs = self.input.take_tick_inputs(&camera, space);
        self.ui.tick::<Menu>(&state, &mut inputs);
        inputs
    }
}

#[test]
fn a_tap_presses_the_button_and_not_the_control_under_it() {
    for capturing in [false, true] {
        let mut phone = Phone::new();
        let at = [1050., 560.];
        let down = phone.frame(capturing, &[(TouchPhase::Start, at)]);
        assert_eq!((down.ui, down.players[0].buttons), (None, 0));
        let up = phone.frame(capturing, &[(TouchPhase::End, at)]);
        assert_eq!(up.ui, Some(UiAction::Activate(GO)));
        assert_eq!(up.players[0].buttons, 0);
    }
}

#[test]
fn a_tap_beside_the_button_is_the_controls_unless_a_menu_has_the_screen() {
    let at = [1000., 200.];
    let mut phone = Phone::new();
    let playing = phone.frame(false, &[(TouchPhase::Start, at)]);
    assert_eq!(playing.players[0].buttons, game::buttons::ACTION);
    let mut phone = Phone::new();
    let menu = phone.frame(true, &[(TouchPhase::Start, at), (TouchPhase::End, at)]);
    assert_eq!((menu.ui, menu.players[0].buttons), (None, 0));
}

#[test]
fn a_window_that_changes_cancels_the_fingers_on_widgets() {
    let mut phone = Phone::new();
    let at = [1050., 560.];
    phone.frame(false, &[(TouchPhase::Start, at)]);
    let cancels: Vec<DeviceEvent> = phone.desk.cancel_others().collect();
    phone.desk.let_go();
    let phase = TouchPhase::Cancel;
    let cancel = DeviceEvent::Touch {
        id: 1,
        phase,
        px: [0.; 2],
    };
    assert_eq!(cancels, std::slice::from_ref(&cancel));
    phone.input.push_device(cancel);
    let after = phone.frame(false, &[(TouchPhase::End, at)]);
    assert_eq!((after.ui, after.players[0].buttons), (None, 0));
}
