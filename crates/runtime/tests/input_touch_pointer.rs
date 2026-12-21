//! Touches as the pointer (M-31): for a game that sets `Game::TOUCH` to `TouchMode::Pointer`, the first finger down
//! moves the pointer and holds the left mouse button, as a mouse would, so a game that reads the mouse plays the
//! same with a finger. Other fingers are ignored while it is down, and a tap shorter than a frame still presses.

#[allow(dead_code)]
mod input_resolver;

use fixed::WorldPos;
use game::platform::{Orientation, TouchMode};
use game::{Game, Inputs, Space};
use input_resolver::manifest;
use render::present::Camera;
use runtime::input::{
    ActionMap, DefaultResolver, DeviceEvent, HostEvent, LiveInput, MouseButton, TouchPhase,
    TouchPointer,
};

fn drained(pointer: &mut TouchPointer) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    pointer.drain(&mut out);
    out
}

const DOWN: DeviceEvent = DeviceEvent::MouseButton(MouseButton::Left, true);
const UP: DeviceEvent = DeviceEvent::MouseButton(MouseButton::Left, false);
const LEFT: DeviceEvent = DeviceEvent::PointerLeft;
const VIEWPORT: [u32; 2] = [1280, 720];

fn live() -> LiveInput {
    LiveInput::new(
        ActionMap::from_profile(&manifest(), &Default::default()).unwrap(),
        VIEWPORT,
    )
}

/// Feeds `events` to `live` and samples a screen-space frame.
fn frame(live: &mut LiveInput, events: Vec<DeviceEvent>) -> Inputs {
    let events: Vec<HostEvent> = events.into_iter().map(HostEvent::Device).collect();
    live.ingest(&events);
    let camera = Camera::follow(WorldPos::default(), 10., 16. / 9.);
    live.sample(&DefaultResolver, &camera, Space::Screen)
}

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
    assert_eq!(
        drained(&mut pointer),
        vec![LEFT, UP],
        "a cancel leaves the screen pointer before lifting"
    );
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
fn cancel_is_distinct_from_end_and_touch_remains_reusable() {
    let mut pointer = TouchPointer::default();
    pointer.contact(1, TouchPhase::Start, [10.0, 20.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([10.0, 20.0]), DOWN]
    );
    pointer.contact(1, TouchPhase::End, [30.0, 40.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([30.0, 40.0]), UP],
        "a normal end keeps its release position and does not leave"
    );

    pointer.contact(2, TouchPhase::Start, [50.0, 60.0]);
    drained(&mut pointer);
    pointer.contact(2, TouchPhase::Cancel, [500.0, 600.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![LEFT, UP],
        "a cancel has no valid release position"
    );
    assert!(!pointer.is_down());
    assert!(drained(&mut pointer).is_empty());

    pointer.contact(3, TouchPhase::Start, [70.0, 80.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([70.0, 80.0]), DOWN],
        "a later finger can press normally"
    );
    pointer.contact(3, TouchPhase::End, [90.0, 100.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([90.0, 100.0]), UP],
        "a later finger can still commit a normal end"
    );
}

#[test]
fn a_press_and_cancel_inside_one_frame_keep_cancellation_deferred() {
    let mut pointer = TouchPointer::default();
    pointer.contact(9, TouchPhase::Start, [50.0, 60.0]);
    pointer.contact(9, TouchPhase::Cancel, [50.0, 60.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([50.0, 60.0]), DOWN],
        "the press is seen this frame"
    );
    assert_eq!(
        drained(&mut pointer),
        vec![LEFT, UP],
        "the whole cancellation waits for the next frame"
    );
    assert!(drained(&mut pointer).is_empty());

    pointer.contact(10, TouchPhase::Start, [70.0, 80.0]);
    pointer.contact(10, TouchPhase::End, [70.0, 80.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([70.0, 80.0]), DOWN]
    );
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([70.0, 80.0]), UP],
        "the next tap retains the normal End latching behavior"
    );
}

#[test]
fn focus_loss_release_all_cancels_without_a_stuck_button() {
    let mut pointer = TouchPointer::default();
    pointer.release_all();
    assert!(drained(&mut pointer).is_empty(), "nothing was down");
    pointer.contact(3, TouchPhase::Start, [1.0, 2.0]);
    drained(&mut pointer);
    pointer.release_all();
    assert_eq!(drained(&mut pointer), vec![LEFT, UP]);
    pointer.release_all();
    assert!(
        drained(&mut pointer).is_empty(),
        "repeated focus loss does not duplicate cancellation"
    );
    pointer.contact(3, TouchPhase::Move, [5.0, 5.0]);
    assert!(
        drained(&mut pointer).is_empty(),
        "the lifted finger no longer moves the pointer"
    );

    pointer.contact(3, TouchPhase::Start, [5.0, 5.0]);
    assert_eq!(
        drained(&mut pointer),
        vec![DeviceEvent::Pointer([5.0, 5.0]), DOWN],
        "touch input is reusable after focus returns"
    );
}

#[test]
fn live_cancellation_clears_the_screen_pointer_and_allows_reuse() {
    let mut pointer = TouchPointer::default();
    let mut live = live();

    pointer.contact(1, TouchPhase::Start, [640.0, 360.0]);
    let held = frame(&mut live, drained(&mut pointer));
    assert!(held.mouse.is_some_and(|m| m.buttons != 0));

    pointer.contact(1, TouchPhase::Cancel, [640.0, 360.0]);
    let cancelled = frame(&mut live, drained(&mut pointer));
    assert!(
        cancelled.mouse.is_none(),
        "cancel makes screen-space mouse input unavailable"
    );
    let after = frame(&mut live, drained(&mut pointer));
    assert!(
        after.mouse.is_none(),
        "no phantom pointer on the next frame"
    );

    // A press and cancel inside one frame: the whole cancellation lands on the next frame.
    pointer.contact(2, TouchPhase::Start, [640.0, 360.0]);
    pointer.contact(2, TouchPhase::Cancel, [640.0, 360.0]);
    frame(&mut live, drained(&mut pointer));
    let settled = frame(&mut live, drained(&mut pointer));
    assert!(settled.mouse.is_none());

    pointer.contact(3, TouchPhase::Start, [640.0, 360.0]);
    let again = frame(&mut live, drained(&mut pointer));
    assert!(again.mouse.is_some_and(|m| m.buttons != 0));
    pointer.contact(3, TouchPhase::End, [650.0, 370.0]);
    let released = frame(&mut live, drained(&mut pointer));
    assert!(released.mouse.is_some_and(|m| m.buttons == 0));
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
