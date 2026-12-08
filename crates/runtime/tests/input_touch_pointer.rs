//! Touches as the pointer (M-31): for a game that sets `Game::TOUCH` to `TouchMode::Pointer`, the first finger down
//! moves the pointer and holds the left mouse button, as a mouse would, so a game that reads the mouse plays the
//! same with a finger. Other fingers are ignored while it is down, and a tap shorter than a frame still presses.

use game::Game;
use game::platform::{Orientation, TouchMode};
use runtime::input::{DeviceEvent, MouseButton, TouchPhase, TouchPointer};

fn drained(pointer: &mut TouchPointer) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    pointer.drain(&mut out);
    out
}

const DOWN: DeviceEvent = DeviceEvent::MouseButton(MouseButton::Left, true);
const UP: DeviceEvent = DeviceEvent::MouseButton(MouseButton::Left, false);

#[test]
fn a_finger_moves_the_pointer_and_holds_the_left_button() {
    let mut pointer = TouchPointer::default();
    pointer.contact(4, TouchPhase::Start, [100.0, 200.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([100.0, 200.0]), DOWN]
    );
    assert!(pointer.is_down());
    pointer.contact(4, TouchPhase::Move, [130.0, 210.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([130.0, 210.0])]
    );
    pointer.contact(4, TouchPhase::End, [140.0, 212.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([140.0, 212.0]), UP]
    );
    assert!(!pointer.is_down());
    assert!(drained(&mut pointer).is_empty());
}

#[test]
fn a_second_finger_is_ignored_while_the_first_is_down() {
    let mut pointer = TouchPointer::default();
    pointer.contact(1, TouchPhase::Start, [10.0, 10.0]);
    pointer.contact(2, TouchPhase::Start, [500.0, 500.0]);
    pointer.contact(2, TouchPhase::Move, [510.0, 500.0]);
    pointer.contact(2, TouchPhase::End, [510.0, 500.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([10.0, 10.0]), DOWN]
    );
    assert!(pointer.is_down(), "the first finger still holds the button");
    pointer.contact(1, TouchPhase::Cancel, [12.0, 10.0]);
    assert_eq!(drained(&mut pointer), vec![UP], "a cancel lifts in place");
    pointer.contact(2, TouchPhase::Start, [300.0, 40.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([300.0, 40.0]), DOWN],
        "once it is up the next finger takes over"
    );
}

#[test]
fn a_tap_inside_one_frame_is_pressed_then_released_on_the_next() {
    let mut pointer = TouchPointer::default();
    pointer.contact(9, TouchPhase::Start, [50.0, 60.0]);
    pointer.contact(9, TouchPhase::End, [50.0, 60.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([50.0, 60.0]), DOWN],
        "the press is seen this frame"
    );
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([50.0, 60.0]), UP],
        "and the release the next"
    );
    assert!(drained(&mut pointer).is_empty());
}

#[test]
fn releasing_everything_lifts_a_held_finger() {
    let mut pointer = TouchPointer::default();
    pointer.release_all();
    assert!(drained(&mut pointer).is_empty(), "nothing was down");
    pointer.contact(3, TouchPhase::Start, [1.0, 2.0]);
    drained(&mut pointer);
    pointer.release_all();
    assert_eq!(drained(&mut pointer), vec![UP]);
    pointer.contact(3, TouchPhase::Move, [5.0, 5.0]);
    assert!(
        drained(&mut pointer).is_empty(),
        "the lifted finger no longer moves the pointer"
    );
}

struct Upright;

impl Game for Upright {
    type Config = ();
    type State = ();
    const NAME: &'static str = "upright";
    const TICK_RATE: u32 = 60;
    const ORIENTATION: Orientation = Orientation::Portrait;
    const TOUCH: TouchMode = TouchMode::Pointer;

    fn init(_config: &(), _seed: u32) -> Result<(), game::ConfigError> {
        Ok(())
    }

    fn tick(_state: &mut (), _inputs: &game::Inputs, _ctx: &mut game::TickCtx) {}

    fn hash(_state: &(), _h: &mut game::StateHasher) {}

    fn draw(_state: &(), _out: &mut game::DrawList) {}

    fn view(_state: &()) -> game::View {
        game::View {
            center: fixed::WorldPos::from_units(fixed::Fx::ZERO, fixed::Fx::ZERO),
            half_height: fixed::Fx::ONE,
        }
    }
}

#[test]
fn games_are_landscape_with_touch_controls_unless_they_say_otherwise() {
    assert_eq!(pong::Pong::ORIENTATION, Orientation::Landscape);
    assert_eq!(pong::Pong::TOUCH, TouchMode::Controls);
    assert_eq!(Orientation::default(), Orientation::Landscape);
    assert_eq!(TouchMode::default(), TouchMode::Controls);
    assert_eq!(Upright::ORIENTATION, Orientation::Portrait);
    assert_eq!(game::Shell::<Upright>::ORIENTATION, Orientation::Portrait);
    assert_eq!(game::Shell::<Upright>::TOUCH, TouchMode::Pointer);
}
