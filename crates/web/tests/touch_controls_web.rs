//! Touch controls in the browser (TC-10): a finger is a widget's, the controls' or a 3D game's look, the three modes
//! press their keys, and the player's layout is kept in the page's storage under the game's own key.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use game::platform::{InputKind, Platform, TouchMode};
use game::touch_controls::TouchControl;
use game::widget::{Anchor, Place, Size};
use game::{ConfigError, Game, Inputs, Screen, StateHasher, TickCtx, UiTree, WidgetId};
use runtime::input::{DeviceEvent, KeyCode, MouseButton, TouchPhase};
use runtime::runner_ui::RunnerUi;
use web::settings::Storage;
use web::touch_controls::{Finger, PageTouchLayout, WebTouchControls};

const CLASSIC: u8 = 0;
const DUAL: u8 = 1;
const PINBALL: u8 = 2;
const POINTER: u8 = 3;
const FINGERS: u8 = 4;

/// A game in the touch mode `M`. Its state is which widgets are up: none, a button, a modal or a menu.
struct Toy<const M: u8>;

impl<const M: u8> Game for Toy<M> {
    type Config = ();
    type State = u8;
    const NAME: &'static str = "Toy";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = match M {
        CLASSIC => TouchMode::Controls,
        DUAL => TouchMode::DualControls,
        PINBALL => TouchMode::Pinball,
        FINGERS => TouchMode::Fingers,
        _ => TouchMode::Pointer,
    };
    const SCREEN: Screen = match M {
        PINBALL => Screen::PORTRAIT,
        _ => Screen::LANDSCAPE,
    };
    fn init(_: &(), _: u32) -> Result<u8, ConfigError> {
        Ok(0)
    }
    fn tick(_: &mut u8, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &u8, h: &mut StateHasher) {
        h.write_i32(i32::from(*state));
    }
    fn ui(state: &u8, ui: &mut UiTree) {
        let id = WidgetId::of("toy", 0);
        let place = Place::screen(Anchor::TopLeft).offset(100, 100);
        match state {
            1 | 3 => ui.screen(id, place, |n| {
                n.button(WidgetId::of("toy.go", 0), "toy.go")
                    .width(Size::Px(200))
                    .height(Size::Px(60));
            }),
            2 => ui.modal(id, place, |n| {
                n.button(WidgetId::of("toy.go", 0), "toy.go");
            }),
            _ => {}
        }
        ui.capture_navigation(*state == 3);
    }
}

/// Page storage the test can look into.
#[derive(Clone, Default)]
struct Page(Rc<RefCell<BTreeMap<String, String>>>);

impl Storage for Page {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.0.borrow().get(key).cloned())
    }
    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.0.borrow_mut().insert(key.into(), value.into());
        Ok(())
    }
}

fn controls<const M: u8>(page: &Page) -> WebTouchControls {
    let store = PageTouchLayout::new(page.clone(), "Toy");
    let mut controls = WebTouchControls::for_game::<Toy<M>>(true, Some(Box::new(store)));
    controls
        .desk
        .set_viewport(<Toy<M> as Game>::SCREEN.size.map(u32::from));
    controls
}

fn land(controls: &mut WebTouchControls, id: u64, at: [f32; 2]) -> Finger {
    controls.contact((id, TouchPhase::Start, at), false, |_| false)
}

fn lift(controls: &mut WebTouchControls, id: u64, at: [f32; 2]) -> Finger {
    controls.contact((id, TouchPhase::End, at), false, |_| false)
}

fn drained(controls: &mut WebTouchControls) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    controls.drain(&mut out);
    out
}

/// The keys that went down when a finger lands at `at`.
fn pressed(controls: &mut WebTouchControls, at: [f32; 2]) -> Vec<KeyCode> {
    land(controls, 1, at);
    let keys = drained(controls)
        .into_iter()
        .filter_map(|event| match event {
            DeviceEvent::Key(code, true) => Some(code),
            _ => None,
        })
        .collect();
    lift(controls, 1, at);
    drained(controls);
    keys
}

#[test]
fn each_mode_presses_its_keys() {
    let page = Page::default();
    let mut classic = controls::<CLASSIC>(&page);
    assert_eq!(pressed(&mut classic, [1100., 600.]), [KeyCode::KeyJ]);
    assert_eq!(pressed(&mut classic, [640., 60.]), [KeyCode::Space]);
    let mut dual = controls::<DUAL>(&page);
    assert_eq!(pressed(&mut dual, [1192., 446.]), [KeyCode::KeyK]);
    assert_eq!(pressed(&mut dual, [1192., 124.]), [KeyCode::KeyP]);
    let mut pinball = controls::<PINBALL>(&page);
    assert_eq!(pressed(&mut pinball, [100., 900.]), [KeyCode::KeyJ]);
    assert_eq!(pressed(&mut pinball, [646., 1212.]), [KeyCode::Space]);
}

#[test]
fn dual_controls_also_move_the_pointer_unless_a_widget_has_the_finger() {
    let mut dual = controls::<DUAL>(&Page::default());
    let press = DeviceEvent::MouseButton(MouseButton::Left, true);
    assert_eq!(land(&mut dual, 1, [900., 300.]), Finger::Controls);
    assert!(drained(&mut dual).contains(&press));
    lift(&mut dual, 1, [900., 300.]);
    drained(&mut dual);
    let at = [900., 300.];
    let finger = dual.contact((2, TouchPhase::Start, at), false, |_| true);
    assert_eq!(finger, Finger::Game);
    // It slides off the widget and stays the widget's until it lifts.
    let moved = dual.contact((2, TouchPhase::Move, [1192., 446.]), false, |_| false);
    assert_eq!((moved, drained(&mut dual)), (Finger::Game, vec![]));
    lift(&mut dual, 2, at);
    assert_eq!(land(&mut dual, 2, at), Finger::Controls);
}

#[test]
fn a_look_leaves_only_the_drawn_controls() {
    let mut classic = controls::<CLASSIC>(&Page::default());
    let action = classic.desk.controls().unwrap().spot(TouchControl::Action);
    let action = action.unwrap().at.map(|v| v as f32);
    let mut land = |id, at| classic.contact((id, TouchPhase::Start, at), true, |_| false);
    // Nothing is drawn before the first touch, so that one turns the view and brings the controls up.
    assert_eq!(land(1, action), Finger::Game);
    assert_eq!(land(2, action), Finger::Controls);
    assert_eq!(land(3, [800., 300.]), Finger::Game);
}

#[test]
fn widgets_take_the_fingers_on_them_and_every_one_under_a_modal_or_menu() {
    let mut ui = RunnerUi::new(
        ui::Host::new(ui::Theme::default(), None, ui::UiEnv::headless(), 60),
        [1280, 720],
    );
    ui.ingest(&[], [1280, 720]);
    let on = |state: u8, px| ui.takes_touch::<Toy<CLASSIC>>(&state, px);
    let (button, away) = ([150., 130.], [900., 600.]);
    assert!(!on(0, button));
    assert!(on(1, button) && !on(1, away));
    assert!(on(2, button) && on(2, away));
    assert!(on(3, button) && on(3, away));
}

#[test]
fn a_layout_is_kept_on_the_page_under_the_games_name() {
    let page = Page::default();
    let mut classic = controls::<CLASSIC>(&page);
    classic.desk.show();
    classic.desk.request();
    let start = |c: &WebTouchControls| c.desk.controls().unwrap().spot(TouchControl::Start);
    let [x, y] = start(&classic).unwrap().at.map(|v| v as f32);
    let mut touch = |phase, at| classic.contact((1, phase, at), false, |_| true);
    assert_eq!(touch(TouchPhase::Start, [x, y]), Finger::Adjusting);
    touch(TouchPhase::Move, [x - 200., y + 40.]);
    touch(TouchPhase::End, [x - 200., y + 40.]);
    classic.desk.finish();
    let saved: Vec<String> = page.0.borrow().keys().cloned().collect();
    assert_eq!(saved, ["linterna.touch.Toy"]);
    let again = controls::<CLASSIC>(&page);
    assert_eq!(start(&again), start(&classic));
    assert_ne!(start(&again), start(&controls::<CLASSIC>(&Page::default())));
}

#[test]
fn hiding_the_page_lets_everything_go() {
    let mut dual = controls::<DUAL>(&Page::default());
    land(&mut dual, 1, [1192., 446.]);
    drained(&mut dual);
    dual.leave();
    let left = drained(&mut dual);
    assert!(left.contains(&DeviceEvent::Key(KeyCode::KeyK, false)));
    assert!(left.contains(&DeviceEvent::MouseButton(MouseButton::Left, false)));
}

#[test]
fn a_phone_shows_the_controls_at_once_and_other_modes_and_recordings_never_do() {
    let mut platform = Platform::default();
    let mut classic = controls::<CLASSIC>(&Page::default());
    classic.on_device(false, &mut platform);
    assert_eq!(platform, Platform::default());
    assert!(!classic.desk.is_shown());
    classic.on_device(true, &mut platform);
    assert!(classic.desk.is_shown());
    assert!(platform.touch && platform.mobile && platform.prefers_touch_prompts());
    // A key was pressed since: turning the phone does not take it back.
    platform.last_input = InputKind::KeyboardMouse;
    classic.on_device(true, &mut platform);
    assert_eq!(platform.last_input, InputKind::KeyboardMouse);

    let mut pointer = controls::<POINTER>(&Page::default());
    let mut fingers = controls::<FINGERS>(&Page::default());
    let mut watched = WebTouchControls::for_game::<Toy<CLASSIC>>(false, None);
    for controls in [&mut pointer, &mut fingers, &mut watched] {
        controls.on_device(true, &mut Platform::default());
        assert_eq!(land(controls, 1, [1100., 600.]), Finger::Game);
        assert!(!controls.desk.is_shown() && drained(controls).is_empty());
    }
}
