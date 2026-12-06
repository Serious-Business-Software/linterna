//! Browser Gamepad API snapshots become ordered pad connection, button, and axis events.

use runtime::input::{DeviceEvent, HostEvent, PadAxis, PadButton};
use web::input::{PadSnapshot, PadSnapshots};

fn device(event: DeviceEvent) -> HostEvent {
    HostEvent::Device(event)
}

fn connected(id: u64) -> HostEvent {
    device(DeviceEvent::PadConnected(id))
}

fn disconnected(id: u64) -> HostEvent {
    device(DeviceEvent::PadDisconnected(id))
}

fn button(id: u64, button: PadButton, down: bool) -> HostEvent {
    device(DeviceEvent::PadButton(id, button, down))
}

fn axis(id: u64, axis: PadAxis, value: f32) -> HostEvent {
    device(DeviceEvent::PadAxis(id, axis, value))
}

#[test]
fn initial_discovery_connects_in_backend_id_order() {
    let mut pads = PadSnapshots::new();
    let snapshots = [
        PadSnapshot::new(7),
        PadSnapshot::new(2),
        PadSnapshot::new(5),
    ];
    assert_eq!(
        pads.update(&snapshots),
        vec![connected(2), connected(5), connected(7)]
    );
}

#[test]
fn hotplug_announces_only_changes() {
    let mut pads = PadSnapshots::new();
    assert_eq!(pads.update(&[PadSnapshot::new(2)]), vec![connected(2)]);
    assert_eq!(
        pads.update(&[PadSnapshot::new(2), PadSnapshot::new(5)]),
        vec![connected(5)]
    );
    assert!(
        pads.update(&[PadSnapshot::new(2), PadSnapshot::new(5)])
            .is_empty()
    );
    assert_eq!(pads.update(&[PadSnapshot::new(5)]), vec![disconnected(2)]);
    assert!(pads.update(&[PadSnapshot::new(5)]).is_empty());
}

#[test]
fn standard_buttons_map_to_engine_buttons() {
    let cases = [
        (0, PadButton::South),
        (1, PadButton::East),
        (2, PadButton::West),
        (3, PadButton::North),
        (4, PadButton::LeftBumper),
        (5, PadButton::RightBumper),
        (6, PadButton::LeftTrigger),
        (7, PadButton::RightTrigger),
        (8, PadButton::Select),
        (9, PadButton::Start),
        (10, PadButton::LeftThumb),
        (11, PadButton::RightThumb),
        (12, PadButton::DPadUp),
        (13, PadButton::DPadDown),
        (14, PadButton::DPadLeft),
        (15, PadButton::DPadRight),
    ];
    for (index, expected) in cases {
        let mut pad = PadSnapshot::new(1);
        pad.buttons[index] = true;
        let mut pads = PadSnapshots::new();
        assert_eq!(
            pads.update(&[pad]),
            vec![connected(1), button(1, expected, true)],
            "button {index}"
        );
    }
}

#[test]
fn the_home_button_has_no_binding_target() {
    let mut pad = PadSnapshot::new(1);
    pad.buttons[16] = true;
    pad.values[16] = 1.0;
    let mut pads = PadSnapshots::new();
    assert_eq!(pads.update(&[pad]), vec![connected(1)]);
}

#[test]
fn presses_and_releases_are_reported_once() {
    let mut pads = PadSnapshots::new();
    let mut pad = PadSnapshot::new(4);
    assert_eq!(pads.update(&[pad]), vec![connected(4)]);
    pad.buttons[0] = true;
    assert_eq!(pads.update(&[pad]), vec![button(4, PadButton::South, true)]);
    assert!(pads.update(&[pad]).is_empty());
    pad.buttons[0] = false;
    assert_eq!(
        pads.update(&[pad]),
        vec![button(4, PadButton::South, false)]
    );
    assert!(pads.update(&[pad]).is_empty());
}

#[test]
fn sticks_are_positive_up_and_clamped() {
    let mut pad = PadSnapshot::new(1);
    pad.axes = [0.5, 0.5, -2.0, f32::NAN];
    let mut pads = PadSnapshots::new();
    assert_eq!(
        pads.update(&[pad]),
        vec![
            connected(1),
            axis(1, PadAxis::LeftX, 0.5),
            axis(1, PadAxis::LeftY, -0.5),
            axis(1, PadAxis::RightX, -1.0),
        ]
    );
    pad.axes = [0.0; 4];
    assert_eq!(
        pads.update(&[pad]),
        vec![
            axis(1, PadAxis::LeftX, 0.0),
            axis(1, PadAxis::LeftY, 0.0),
            axis(1, PadAxis::RightX, 0.0),
        ]
    );
}

#[test]
fn trigger_travel_is_analog_and_clamped() {
    let mut pads = PadSnapshots::new();
    let mut pad = PadSnapshot::new(2);
    assert_eq!(pads.update(&[pad]), vec![connected(2)]);
    pad.values[6] = 0.4;
    assert_eq!(
        pads.update(&[pad]),
        vec![axis(2, PadAxis::LeftTrigger, 0.4)]
    );
    pad.values[6] = 1.5;
    pad.buttons[7] = true;
    pad.values[7] = 1.0;
    assert_eq!(
        pads.update(&[pad]),
        vec![
            button(2, PadButton::RightTrigger, true),
            axis(2, PadAxis::LeftTrigger, 1.0),
            axis(2, PadAxis::RightTrigger, 1.0),
        ]
    );
    pad.values[6] = -0.5;
    pad.buttons[7] = false;
    pad.values[7] = 0.0;
    assert_eq!(
        pads.update(&[pad]),
        vec![
            button(2, PadButton::RightTrigger, false),
            axis(2, PadAxis::LeftTrigger, 0.0),
            axis(2, PadAxis::RightTrigger, 0.0),
        ]
    );
}

#[test]
fn reconnect_requires_fresh_reports() {
    let mut pads = PadSnapshots::new();
    let mut pad = PadSnapshot::new(9);
    pad.buttons[0] = true;
    assert_eq!(
        pads.update(&[pad]),
        vec![connected(9), button(9, PadButton::South, true)]
    );
    assert_eq!(pads.update(&[]), vec![disconnected(9)]);
    assert_eq!(
        pads.update(&[pad]),
        vec![connected(9), button(9, PadButton::South, true)]
    );
}

#[test]
fn duplicate_snapshots_keep_the_last_report() {
    let mut first = PadSnapshot::new(3);
    first.buttons[0] = true;
    let mut pads = PadSnapshots::new();
    assert_eq!(
        pads.update(&[first, PadSnapshot::new(3)]),
        vec![connected(3)]
    );
}
