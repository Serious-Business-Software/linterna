//! Polled pad snapshots become the ordered pad reports the desktop seam already carries (F-144). Apple's
//! GameController framework is read by polling, so a frame's controllers are compared with the last frame's.

use runtime::input::desktop::{AppleGamepad, PadInput, PadReports, PadSnapshot, SnapshotPads};
use runtime::input::{PadAxis, PadButton};
use std::cell::RefCell;
use std::rc::Rc;

type Frames = Rc<RefCell<Vec<(u64, PadSnapshot)>>>;

fn source() -> (SnapshotPads, Frames) {
    let frames: Frames = Rc::default();
    let shared = frames.clone();
    let pads = SnapshotPads::new(move |out: &mut Vec<(u64, PadSnapshot)>| {
        out.extend(shared.borrow().iter().copied());
    });
    (pads, frames)
}

fn drain(pads: &mut SnapshotPads) -> Vec<PadInput> {
    std::iter::from_fn(|| pads.next_report()).collect()
}

#[test]
fn a_new_pad_connects_then_reports_what_it_holds() {
    let (mut pads, frames) = source();
    assert_eq!(drain(&mut pads), vec![]);
    let mut held = PadSnapshot::default();
    held.set_button(PadButton::South, true);
    held.set_axis(PadAxis::LeftX, 0.5);
    frames.borrow_mut().push((7, held));
    assert_eq!(
        drain(&mut pads),
        vec![
            PadInput::Connected(7),
            PadInput::Button(7, PadButton::South, true),
            PadInput::Axis(7, PadAxis::LeftX, 0.5),
        ]
    );
    assert_eq!(drain(&mut pads), vec![], "an unchanged pad reports nothing");
    assert_eq!(pads.connected(), vec![7]);
}

#[test]
fn changes_are_reported_in_button_then_axis_order() {
    let (mut pads, frames) = source();
    frames.borrow_mut().push((1, PadSnapshot::default()));
    drain(&mut pads);
    let mut next = PadSnapshot::default();
    next.set_button(PadButton::Start, true);
    next.set_button(PadButton::DPadLeft, true);
    next.set_axis(PadAxis::RightTrigger, 1.0);
    frames.borrow_mut()[0].1 = next;
    assert_eq!(
        drain(&mut pads),
        vec![
            PadInput::Button(1, PadButton::DPadLeft, true),
            PadInput::Button(1, PadButton::Start, true),
            PadInput::Axis(1, PadAxis::RightTrigger, 1.0),
        ]
    );
    frames.borrow_mut()[0].1 = PadSnapshot::default();
    assert_eq!(
        drain(&mut pads),
        vec![
            PadInput::Button(1, PadButton::DPadLeft, false),
            PadInput::Button(1, PadButton::Start, false),
            PadInput::Axis(1, PadAxis::RightTrigger, 0.0),
        ]
    );
}

#[test]
fn a_missing_pad_disconnects() {
    let (mut pads, frames) = source();
    frames
        .borrow_mut()
        .extend([(3, PadSnapshot::default()), (2, PadSnapshot::default())]);
    assert_eq!(
        drain(&mut pads),
        vec![PadInput::Connected(2), PadInput::Connected(3)],
        "pads are visited in id order"
    );
    frames.borrow_mut().retain(|(id, _)| *id == 2);
    assert_eq!(drain(&mut pads), vec![PadInput::Disconnected(3)]);
    assert_eq!(pads.connected(), vec![2]);
}

#[test]
fn a_pressed_button_marks_the_pads_as_used() {
    let (mut pads, frames) = source();
    let used = pads.used();
    let mut moved = PadSnapshot::default();
    moved.set_axis(PadAxis::LeftY, 0.1);
    frames.borrow_mut().push((1, moved));
    drain(&mut pads);
    assert!(!used.get(), "connecting or a small stick move is not use");
    moved.set_button(PadButton::East, true);
    frames.borrow_mut()[0].1 = moved;
    drain(&mut pads);
    assert!(used.get());
}

#[test]
fn an_apple_extended_gamepad_maps_to_the_standard_layout() {
    let pad = AppleGamepad {
        a: true,
        b: false,
        x: true,
        y: false,
        dpad: [true, false, false, true],
        left_shoulder: true,
        right_shoulder: false,
        left_trigger: 0.75,
        right_trigger: 0.25,
        menu: true,
        options: false,
        left_thumb: false,
        right_thumb: true,
        left_stick: [-1.0, 0.5],
        right_stick: [0.0, -0.25],
    };
    let snap = pad.snapshot();
    let down = |b| snap.button(b);
    assert!(down(PadButton::South) && down(PadButton::West));
    assert!(!down(PadButton::East) && !down(PadButton::North));
    assert!(down(PadButton::DPadUp) && down(PadButton::DPadRight));
    assert!(!down(PadButton::DPadDown) && !down(PadButton::DPadLeft));
    assert!(down(PadButton::LeftBumper) && !down(PadButton::RightBumper));
    assert!(
        down(PadButton::LeftTrigger) && !down(PadButton::RightTrigger),
        "a trigger is pressed past half way"
    );
    assert!(down(PadButton::Start) && !down(PadButton::Select));
    assert!(!down(PadButton::LeftThumb) && down(PadButton::RightThumb));
    assert_eq!(snap.axis(PadAxis::LeftX), -1.0);
    assert_eq!(
        snap.axis(PadAxis::LeftY),
        0.5,
        "up is positive, as with gilrs"
    );
    assert_eq!(snap.axis(PadAxis::RightY), -0.25);
    assert_eq!(snap.axis(PadAxis::LeftTrigger), 0.75);
    assert_eq!(snap.axis(PadAxis::RightTrigger), 0.25);
}

#[test]
fn out_of_range_values_are_clamped() {
    let pad = AppleGamepad {
        left_stick: [3.0, f32::NAN],
        ..AppleGamepad::default()
    };
    let snap = pad.snapshot();
    assert_eq!(snap.axis(PadAxis::LeftX), 1.0);
    assert_eq!(snap.axis(PadAxis::LeftY), 0.0);
}
