//! Two fingers turning the mouse wheel, for a game that sets `Game::TOUCH` to `TouchMode::PointerAndPinch`. A pinch
//! never leaves a click behind, feels the same on every screen, and does not change what `TouchMode::Pointer` does.

#[allow(dead_code)]
mod input_resolver;

use fixed::WorldPos;
use game::platform::TouchMode;
use game::{Inputs, Space};
use input_resolver::manifest;
use render::present::Camera;
use runtime::input::desktop::{WindowInput, window_input};
use runtime::input::{
    ActionMap, DefaultResolver, DeviceEvent, HostEvent, LiveInput, MouseButton, TouchPhase,
    TouchPointer,
};
use winit::event::{DeviceId, WindowEvent};

const DOWN: DeviceEvent = DeviceEvent::MouseButton(MouseButton::Left, true);
const UP: DeviceEvent = DeviceEvent::MouseButton(MouseButton::Left, false);

fn drained(pointer: &mut TouchPointer) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    pointer.drain(&mut out);
    out
}

/// Two fingers landing together, `apart` pixels from each other.
fn pinching(scale: f32, apart: f32) -> TouchPointer {
    let mut pointer = TouchPointer::with_pinch();
    pointer.set_scale(scale);
    pointer.contact(1, TouchPhase::Start, [0., 300.]);
    pointer.contact(2, TouchPhase::Start, [apart, 300.]);
    assert_eq!(
        drained(&mut pointer),
        [],
        "two fingers together never press"
    );
    pointer
}

/// The wheel notches in `events`.
fn wheel(events: &[DeviceEvent]) -> f32 {
    let lines = events.iter().map(|e| match e {
        DeviceEvent::WheelLines(lines) => *lines,
        _ => 0.,
    });
    lines.sum()
}

#[test]
fn fingers_moving_apart_and_back_turn_the_wheel_as_far_each_way() {
    let mut pointer = pinching(1., 100.);
    pointer.contact(2, TouchPhase::Move, [120., 300.]);
    assert_eq!(drained(&mut pointer), [], "a small slip turns nothing");
    pointer.contact(2, TouchPhase::Move, [130., 300.]);
    assert_eq!(
        drained(&mut pointer),
        [
            DeviceEvent::Pointer([65., 300.]),
            DeviceEvent::WheelLines(1.)
        ],
        "the pointer is between the fingers"
    );
    pointer.contact(2, TouchPhase::Move, [400., 300.]);
    let out = wheel(&drained(&mut pointer));
    assert_eq!(out, 5., "one fast move turns every notch it passed");
    pointer.contact(2, TouchPhase::Move, [99., 300.]);
    assert_eq!(wheel(&drained(&mut pointer)), -6.);
    assert!(!pointer.is_down());
}

#[test]
fn a_pinch_feels_the_same_on_every_screen() {
    for scale in [1., 2., 3.] {
        let mut pointer = pinching(scale, 10. * scale);
        pointer.contact(2, TouchPhase::Move, [45. * scale, 300.]);
        assert_eq!(drained(&mut pointer), [], "close fingers slip at {scale}");
        pointer.contact(2, TouchPhase::Move, [90. * scale, 300.]);
        assert_eq!(wheel(&drained(&mut pointer)), 3., "scale {scale}");
        pointer.contact(2, TouchPhase::Move, [0., 300.]);
        pointer.contact(2, TouchPhase::Move, [1., 300.]);
        assert_eq!(wheel(&drained(&mut pointer)), -3., "scale {scale}");
    }
}

#[test]
fn the_finger_left_over_does_nothing_until_every_finger_lifts() {
    for phase in [TouchPhase::End, TouchPhase::Cancel] {
        let mut pointer = pinching(1., 100.);
        pointer.contact(2, phase, [100., 300.]);
        pointer.contact(1, TouchPhase::Move, [500., 300.]);
        pointer.contact(3, TouchPhase::Start, [50., 50.]);
        pointer.contact(3, TouchPhase::End, [50., 50.]);
        pointer.contact(1, phase, [500., 300.]);
        assert_eq!(drained(&mut pointer), []);
        pointer.contact(4, TouchPhase::Start, [30., 40.]);
        assert_eq!(
            drained(&mut pointer),
            [DeviceEvent::Pointer([30., 40.]), DOWN]
        );
    }
}

#[test]
fn a_second_finger_cancels_a_press_the_game_has_seen() {
    let mut pointer = TouchPointer::with_pinch();
    pointer.contact(1, TouchPhase::Start, [10., 10.]);
    assert_eq!(
        drained(&mut pointer),
        [DeviceEvent::Pointer([10., 10.]), DOWN]
    );
    pointer.contact(1, TouchPhase::Move, [20., 10.]);
    pointer.contact(2, TouchPhase::Start, [200., 10.]);
    assert_eq!(
        drained(&mut pointer),
        [
            DeviceEvent::Pointer([20., 10.]),
            DeviceEvent::PointerLeft,
            UP
        ]
    );
    pointer.release_all();
    assert_eq!(drained(&mut pointer), [], "the press ends once");
    pointer.contact(1, TouchPhase::Move, [90., 10.]);
    pointer.contact(5, TouchPhase::Start, [7., 8.]);
    assert_eq!(
        drained(&mut pointer),
        [DeviceEvent::Pointer([7., 8.]), DOWN]
    );
}

#[test]
fn a_tap_just_before_a_pinch_still_counts() {
    let mut pointer = TouchPointer::with_pinch();
    pointer.contact(1, TouchPhase::Start, [10., 10.]);
    pointer.contact(1, TouchPhase::End, [10., 10.]);
    pointer.contact(2, TouchPhase::Start, [50., 10.]);
    pointer.contact(3, TouchPhase::Start, [150., 10.]);
    let at = || DeviceEvent::Pointer([10., 10.]);
    assert_eq!(drained(&mut pointer), [at(), DOWN]);
    assert_eq!(drained(&mut pointer), [at(), UP]);
    assert_eq!(drained(&mut pointer), []);
}

#[test]
fn a_second_finger_never_disturbs_the_other_modes() {
    let mut pointer = TouchPointer::default();
    pointer.contact(1, TouchPhase::Start, [10., 10.]);
    pointer.contact(2, TouchPhase::Start, [200., 10.]);
    pointer.contact(2, TouchPhase::Move, [600., 10.]);
    pointer.contact(1, TouchPhase::Move, [12., 10.]);
    let at = |x| DeviceEvent::Pointer([x, 10.]);
    assert_eq!(drained(&mut pointer), [at(10.), DOWN, at(12.)]);
    assert!(pointer.is_down());
    assert!(TouchMode::Pointer.is_pointer() && TouchMode::PointerAndPinch.is_pointer());
    assert!(!TouchMode::DualControls.is_pointer() && !TouchMode::Controls.is_pointer());
}

/// Feeds `events` to `live` and samples a screen-space frame.
fn frame(live: &mut LiveInput, events: Vec<DeviceEvent>) -> Inputs {
    let events: Vec<HostEvent> = events.into_iter().map(HostEvent::Device).collect();
    live.ingest(&events);
    let camera = Camera::follow(WorldPos::default(), 10., 16. / 9.);
    live.sample(&DefaultResolver, &camera, Space::Screen)
}

#[test]
fn the_game_reads_wheel_notches_and_no_button() {
    let map = ActionMap::from_profile(&manifest(), &Default::default()).unwrap();
    let mut live = LiveInput::new(map, [1280, 720]);
    let mut pointer = pinching(1., 200.);
    for (to, notches) in [(260., 1), (200., -1)] {
        pointer.contact(2, TouchPhase::Move, [to, 300.]);
        let mouse = frame(&mut live, drained(&mut pointer)).mouse.unwrap();
        assert_eq!((mouse.buttons, mouse.wheel), (0, notches));
    }
}

#[test]
fn a_trackpad_pinch_turns_the_wheel() {
    let pinch = |delta| {
        window_input(&WindowEvent::PinchGesture {
            device_id: DeviceId::dummy(),
            delta,
            phase: winit::event::TouchPhase::Moved,
        })
    };
    assert_eq!(pinch(0.5), Some(WindowInput::WheelLines(1.5)));
    assert_eq!(pinch(-1.), Some(WindowInput::WheelLines(-3.)));
    assert_eq!(pinch(f64::NAN), None);
}
