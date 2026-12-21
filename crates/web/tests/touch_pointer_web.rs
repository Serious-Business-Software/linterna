//! Browser touches as the pointer (M-31): for a game that sets `Game::TOUCH` to `TouchMode::Pointer`, the first
//! finger down moves the pointer (in drawable pixels) and holds the left mouse button until it lifts, as on iOS.
//! Other fingers are ignored while it is down, a tap inside one frame still presses, the held finger lifts on a
//! cancel, blur or page hide, and no touch event reaches the gesture recognizer.

use runtime::input::{CanvasMetrics, DeviceEvent, HostEvent, MouseButton, TouchPhase};
use web::touch::{BrowserTouch, TouchQueue};

fn queue() -> TouchQueue {
    TouchQueue::pointer(CanvasMetrics::new([640., 400.], [1280, 800]))
}

fn touch(id: i32, client: [f32; 2]) -> BrowserTouch {
    BrowserTouch { id, client }
}

fn drained(queue: &mut TouchQueue) -> Vec<HostEvent> {
    let mut out = vec![];
    queue.drain(&mut out);
    out
}

fn pointer(px: [f32; 2]) -> HostEvent {
    HostEvent::Device(DeviceEvent::Pointer(px))
}

const DOWN: HostEvent = HostEvent::Device(DeviceEvent::MouseButton(MouseButton::Left, true));
const UP: HostEvent = HostEvent::Device(DeviceEvent::MouseButton(MouseButton::Left, false));
const LEFT: HostEvent = HostEvent::Device(DeviceEvent::PointerLeft);

#[test]
fn a_finger_moves_the_pointer_and_holds_the_left_button() {
    let mut q = queue();
    q.touch(TouchPhase::Start, &[touch(4, [50., 100.])], [0., 0.]);
    assert_eq!(drained(&mut q), [pointer([100., 200.]), DOWN]);
    q.touch(TouchPhase::Move, &[touch(4, [65., 105.])], [0., 0.]);
    assert_eq!(drained(&mut q), [pointer([130., 210.])]);
    q.touch(TouchPhase::End, &[touch(4, [70., 106.])], [0., 0.]);
    assert_eq!(drained(&mut q), [pointer([140., 212.]), UP]);
    assert!(drained(&mut q).is_empty());
}

#[test]
fn a_second_finger_is_ignored_while_the_first_is_down() {
    let mut q = queue();
    q.touch(TouchPhase::Start, &[touch(1, [5., 5.])], [0., 0.]);
    q.touch(TouchPhase::Start, &[touch(2, [250., 250.])], [0., 0.]);
    q.touch(TouchPhase::Move, &[touch(2, [255., 250.])], [0., 0.]);
    q.touch(TouchPhase::End, &[touch(2, [255., 250.])], [0., 0.]);
    assert_eq!(drained(&mut q), [pointer([10., 10.]), DOWN]);
    q.touch(TouchPhase::End, &[touch(1, [6., 5.])], [0., 0.]);
    assert_eq!(drained(&mut q), [pointer([12., 10.]), UP]);
    q.touch(TouchPhase::Start, &[touch(2, [150., 20.])], [0., 0.]);
    assert_eq!(drained(&mut q), [pointer([300., 40.]), DOWN]);
}

#[test]
fn a_tap_inside_one_frame_is_pressed_then_released_on_the_next() {
    let mut q = queue();
    q.touch(TouchPhase::Start, &[touch(9, [25., 30.])], [0., 0.]);
    q.touch(TouchPhase::End, &[touch(9, [25., 30.])], [0., 0.]);
    assert_eq!(drained(&mut q), [pointer([50., 60.]), DOWN]);
    assert_eq!(drained(&mut q), [pointer([50., 60.]), UP]);
    assert!(drained(&mut q).is_empty());
}

#[test]
fn a_touch_cancel_leaves_the_pointer_and_lifts_the_held_finger() {
    let mut q = queue();
    q.touch(TouchPhase::Start, &[touch(3, [10., 10.])], [0., 0.]);
    drained(&mut q);
    q.touch(TouchPhase::Cancel, &[touch(3, [10., 10.])], [0., 0.]);
    assert_eq!(drained(&mut q), [LEFT, UP]);
    q.touch(TouchPhase::Move, &[touch(3, [20., 20.])], [0., 0.]);
    assert!(drained(&mut q).is_empty());
}

#[test]
fn blur_or_page_hide_lifts_the_held_finger() {
    let mut q = queue();
    q.cancel();
    assert!(drained(&mut q).is_empty(), "nothing was down");
    q.touch(TouchPhase::Start, &[touch(3, [10., 10.])], [0., 0.]);
    drained(&mut q);
    q.cancel();
    assert_eq!(drained(&mut q), [LEFT, UP]);
    q.touch(TouchPhase::End, &[touch(3, [10., 10.])], [0., 0.]);
    assert!(drained(&mut q).is_empty(), "the lifted finger is gone");
}

#[test]
fn no_touch_event_reaches_the_gesture_path_and_mouse_stays_suppressed() {
    let mut q = queue();
    q.touch(TouchPhase::Start, &[touch(1, [5., 5.])], [0., 0.]);
    q.touch(TouchPhase::Move, &[touch(1, [6., 6.])], [0., 0.]);
    q.touch(TouchPhase::End, &[touch(1, [6., 6.])], [0., 0.]);
    assert!(
        q.suppress_mouse(None),
        "the compatibility mouse is still dropped"
    );
    let out = drained(&mut q);
    assert!(
        out.iter()
            .all(|e| !matches!(e, HostEvent::Device(DeviceEvent::Touch { .. })))
    );
}

#[test]
fn a_controls_queue_still_emits_touch_events() {
    let mut q = TouchQueue::new(CanvasMetrics::new([640., 400.], [1280, 800]));
    q.touch(TouchPhase::Start, &[touch(1, [5., 5.])], [0., 0.]);
    assert_eq!(
        drained(&mut q),
        [HostEvent::Device(DeviceEvent::Touch {
            id: 1,
            phase: TouchPhase::Start,
            px: [10., 10.]
        })]
    );
}
