//! Resize and fold contract: when the window changes under them, fingers let go of the controls, the pointer and
//! their places, and one that is still on the glass does nothing until it lands again.

use game::platform::TouchMode;
use game::session::Session;
use game::touch_controls::TouchControl;
use game::{ConfigError, Game, Inputs, ScreenSetup, Space, StateHasher, TickCtx};
use render::present::Camera;
use runtime::bindings::ActionMap;
use runtime::input::{
    DeviceEvent, KeyCode, MouseButton, RunnerInput, TouchDesk, TouchPhase, TouchPointer,
    TouchStore, import_legacy,
};
use runtime::window::{WindowChange, WindowPlace};

const DOWN: DeviceEvent = DeviceEvent::MouseButton(MouseButton::Left, true);
const UP: DeviceEvent = DeviceEvent::MouseButton(MouseButton::Left, false);
const START: [f32; 2] = [640., 40.];

fn drained(pointer: &mut TouchPointer) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    pointer.drain(&mut out);
    out
}

fn keys(desk: &mut TouchDesk) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    desk.drain(&mut out);
    out
}

fn desk(mode: TouchMode) -> TouchDesk {
    struct Nowhere;
    impl TouchStore for Nowhere {
        fn load(&self) -> Result<Option<String>, String> {
            Ok(None)
        }
        fn save(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }
    let mut desk = TouchDesk::new(mode, true, Some(Box::new(Nowhere)));
    desk.set_viewport([1280, 720]);
    desk
}

fn wait(desk: &mut TouchDesk, frames: u32) {
    (0..frames).for_each(|_| desk.advance(1_000_000_000 / 60));
}

#[test]
fn a_held_press_is_canceled_before_it_is_released() {
    for mut pointer in [
        TouchPointer::default(),
        TouchPointer::with_pinch(),
        TouchPointer::with_fingers(),
    ] {
        pointer.contact(1, TouchPhase::Start, [100., 100.]);
        assert_eq!(drained(&mut pointer).last(), Some(&DOWN));
        pointer.take_fingers(false, |_| [0, 0]);
        pointer.contact(1, TouchPhase::Move, [700., 100.]);
        pointer.let_go();
        assert_eq!(drained(&mut pointer), [DeviceEvent::PointerLeft, UP]);
        assert_eq!(pointer.take_fingers(false, |_| [0, 0]), [None; 5]);
        // The same finger goes on, lifts, and is a finger again when it lands.
        pointer.contact(1, TouchPhase::Move, [710., 100.]);
        pointer.contact(1, TouchPhase::End, [710., 100.]);
        assert_eq!(drained(&mut pointer), []);
        pointer.contact(1, TouchPhase::Start, [50., 50.]);
        assert_eq!(drained(&mut pointer).last(), Some(&DOWN));
    }
}

#[test]
fn a_touch_that_was_never_reported_is_forgotten() {
    for lifts in [false, true] {
        for mut pointer in [
            TouchPointer::default(),
            TouchPointer::with_pinch(),
            TouchPointer::with_fingers(),
        ] {
            pointer.contact(1, TouchPhase::Start, [100., 100.]);
            if lifts {
                pointer.contact(1, TouchPhase::End, [100., 100.]);
            }
            pointer.let_go();
            assert_eq!(drained(&mut pointer), []);
            assert_eq!(pointer.take_fingers(false, |_| [0, 0]), [None; 5]);
        }
    }
}

#[test]
fn a_held_control_is_released_and_waits_for_a_new_landing() {
    let mut desk = desk(TouchMode::Controls);
    let press = DeviceEvent::Key(KeyCode::Space, true);
    let release = DeviceEvent::Key(KeyCode::Space, false);
    desk.contact(1, TouchPhase::Start, START);
    assert_eq!(keys(&mut desk), std::slice::from_ref(&press));
    desk.let_go();
    assert_eq!(keys(&mut desk), [release]);
    assert!(!desk.contact(1, TouchPhase::Move, START));
    assert_eq!(keys(&mut desk), []);
    // Its end never came, and iOS gave the id to the next finger.
    assert!(desk.contact(1, TouchPhase::Start, START));
    assert_eq!(keys(&mut desk), [press]);
}

#[test]
fn a_finger_whose_end_never_came_does_not_keep_the_screen_from_opening() {
    let mut desk = desk(TouchMode::Controls);
    desk.contact(1, TouchPhase::Start, [300., 300.]);
    desk.let_go();
    desk.contact(1, TouchPhase::Move, [310., 300.]);
    desk.contact(2, TouchPhase::Start, START);
    wait(&mut desk, 130);
    assert!(desk.is_adjusting());
}

#[test]
fn a_control_that_is_being_dragged_stays_where_it_is() {
    let mut desk = desk(TouchMode::Controls);
    desk.show();
    desk.request();
    let spot = |desk: &TouchDesk| {
        desk.controls()
            .unwrap()
            .spot(TouchControl::Stick)
            .unwrap()
            .at
    };
    let at = spot(&desk).map(|v| v as f32);
    desk.contact(1, TouchPhase::Start, at);
    desk.contact(1, TouchPhase::Move, [at[0] + 60., at[1] - 80.]);
    let moved = spot(&desk);
    assert_ne!(moved.map(|v| v as f32), at);
    desk.let_go();
    desk.contact(1, TouchPhase::Move, [at[0] + 200., at[1] - 200.]);
    assert_eq!(spot(&desk), moved);
    assert!(desk.is_adjusting());
    // Closing the screen does not give the ignored finger back.
    desk.finish();
    desk.contact(1, TouchPhase::Move, START);
    assert_eq!(keys(&mut desk), []);
}

/// Adds up the ticks the arrow is held.
struct Tally;

impl Game for Tally {
    type Config = ();
    type State = i32;
    const NAME: &'static str = "Tally";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::DualControls;
    fn init(_: &(), _: u32) -> Result<i32, ConfigError> {
        Ok(0)
    }
    fn tick(state: &mut i32, inputs: &Inputs, _: &mut TickCtx) {
        *state += i32::from(inputs.players[0].axis[0]);
    }
    fn hash(state: &i32, h: &mut StateHasher) {
        h.write_i32(*state);
    }
}

#[test]
fn a_game_played_while_the_phone_folds_records_a_released_key_and_verifies() {
    let mut desk = TouchDesk::for_game::<Tally>(true, None);
    let map = import_legacy(&ActionMap::default()).expect("the default keys");
    let mut input = RunnerInput::new(map, [1280, 720]);
    let camera = Camera::follow(fixed::WorldPos::default(), 10.0, 16.0 / 9.0);
    let mut session = Session::<Tally>::new((), 1, 60).expect("no config to refuse");
    let mut place = WindowPlace::default();
    let setup = ScreenSetup::default();
    for tick in 0..60 {
        // Opened at tick 15 and closed again at tick 40, with a thumb that stays on the glass.
        let size = match tick {
            15..40 => [2853, 2007],
            _ => [1280, 720],
        };
        if place.update(setup, size, None) == WindowChange::Moved {
            desk.set_viewport(size);
            desk.set_screen(setup);
            desk.let_go();
        }
        let phase = match tick {
            5 => TouchPhase::Start,
            _ => TouchPhase::Move,
        };
        if tick >= 5 {
            desk.contact(1, phase, [150., 544.]);
        }
        keys(&mut desk)
            .into_iter()
            .for_each(|key| input.push_device(key));
        input.begin_frame();
        session.step(&input.take_tick_inputs(&camera, Space::World));
    }
    assert_eq!(*session.state(), 10, "held for ticks 5 to 14 only");
    let replay = session.record();
    assert_eq!(
        game::replay::verify::<Tally>(&replay).expect("it runs"),
        None
    );
}
