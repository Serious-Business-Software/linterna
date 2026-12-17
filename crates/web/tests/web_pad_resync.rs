//! After the console clears the controls, the browser pads report every axis of each pad that stays connected on
//! the next poll (QW2-5c), so a stick held all along reads its real position. Buttons are not re-reported.

use runtime::input::{DeviceEvent, HostEvent, PadAxis, PadButton};
use web::input::{PadSnapshot, PadSnapshots};

fn axis(id: u64, axis: PadAxis, value: f32) -> HostEvent {
    HostEvent::Device(DeviceEvent::PadAxis(id, axis, value))
}

#[test]
fn a_resync_reports_every_axis_once_and_no_buttons() {
    let mut pads = PadSnapshots::new();
    let mut held = PadSnapshot::new(2);
    held.axes[0] = 1.0;
    held.buttons[0] = true;
    assert_eq!(pads.update(&[held]).len(), 3, "connect, button, axis");
    assert_eq!(pads.update(&[held]), vec![], "nothing changed");

    pads.resync();
    assert_eq!(
        pads.update(&[held]),
        vec![
            axis(2, PadAxis::LeftX, 1.0),
            axis(2, PadAxis::LeftY, -0.0),
            axis(2, PadAxis::RightX, 0.0),
            axis(2, PadAxis::RightY, -0.0),
            axis(2, PadAxis::LeftTrigger, 0.0),
            axis(2, PadAxis::RightTrigger, 0.0),
        ]
    );
    assert_eq!(pads.update(&[held]), vec![], "a resync reports once");

    // A change during the resync poll still reports its button, and every axis at its new value.
    held.buttons[0] = false;
    held.axes[0] = -1.0;
    pads.resync();
    let events = pads.update(&[held]);
    assert_eq!(
        events[0],
        HostEvent::Device(DeviceEvent::PadButton(2, PadButton::South, false))
    );
    assert_eq!(events[1], axis(2, PadAxis::LeftX, -1.0));
    assert_eq!(events.len(), 7);
}
