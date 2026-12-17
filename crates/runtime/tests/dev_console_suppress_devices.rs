//! Suppressing mouse pointer buttons, wheel, and gamepad buttons/axes via `clear_controls` (and
//! UI pointer buttons/wheel via `UiFeed::clear_pointer`) while the developer console is open,
//! without losing pad assignments, cursor position, or capture mode.

use game::{Space, buttons, mouse_buttons};
use render::present::Camera;
use runtime::bindings::{MouseButton, PadButton};
use runtime::input::{
    ActionManifest, ActionMap, AimSource, AxisSlot, AxisSource, Binding, Capture, DeviceEvent as D,
    DigitalSource, HostEvent, KeyCode, PadAxis, RecordedControl, RunnerInput, SignedAxis,
};
use runtime::ui_feed::UiFeed;

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10.0, 16.0 / 9.0)
}

fn test_map() -> ActionMap {
    let mut manifest = ActionManifest::default();
    manifest
        .targets
        .insert("move_x".into(), RecordedControl::Axis(AxisSlot::X));
    manifest
        .targets
        .insert("move_y".into(), RecordedControl::Axis(AxisSlot::Y));
    manifest
        .targets
        .insert("action".into(), RecordedControl::Button(0));
    manifest
        .targets
        .insert("secondary".into(), RecordedControl::Button(3));
    manifest.targets.insert("aim".into(), RecordedControl::Aim);
    manifest.defaults[0].insert(
        "move_x".into(),
        Binding::Axis {
            negative: vec![DigitalSource::Key(KeyCode::KeyA)],
            positive: vec![DigitalSource::Key(KeyCode::KeyD)],
            analog: vec![SignedAxis {
                source: AxisSource::Pad(PadAxis::LeftX),
                inverted: false,
            }],
        },
    );
    manifest.defaults[0].insert(
        "move_y".into(),
        Binding::Axis {
            negative: vec![DigitalSource::Key(KeyCode::KeyS)],
            positive: vec![DigitalSource::Key(KeyCode::KeyW)],
            analog: vec![SignedAxis {
                source: AxisSource::Pad(PadAxis::LeftY),
                inverted: false,
            }],
        },
    );
    manifest.defaults[0].insert(
        "action".into(),
        Binding::Button(vec![DigitalSource::Pad(PadButton::South)]),
    );
    manifest.defaults[0].insert(
        "secondary".into(),
        Binding::Button(vec![DigitalSource::Mouse(MouseButton::Left)]),
    );
    manifest.defaults[0].insert(
        "aim".into(),
        Binding::Aim(vec![AimSource::Pad([PadAxis::RightX, PadAxis::RightY])]),
    );
    ActionMap::from_profile(&manifest, &Default::default()).unwrap()
}

#[test]
fn clear_controls_suppresses_pointer_buttons_and_pad_buttons_and_axes() {
    let mut input = RunnerInput::new(test_map(), [1280, 720]);

    // Connect pad 1, move cursor, hold mouse button + wheel, hold pad button + stick axes.
    input.push_device(D::PadConnected(1));
    input.push_device(D::Pointer([640.0, 360.0]));
    input.push_device(D::MouseButton(MouseButton::Left, true));
    input.push_device(D::WheelLines(2.0));
    input.push_device(D::PadButton(1, PadButton::South, true));
    input.push_device(D::PadAxis(1, PadAxis::LeftX, 1.0));
    input.push_device(D::PadAxis(1, PadAxis::RightX, 0.9));
    input.push_device(D::PadAxis(1, PadAxis::RightY, 0.0));
    input.begin_frame();

    let live = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(live.players[0].axis[0], 1);
    assert_ne!(live.players[0].buttons & buttons::ACTION, 0);
    assert_ne!(live.players[0].buttons & buttons::SECONDARY, 0);
    assert!(live.aim[0].is_some());
    let mouse = live.mouse.expect("mouse seen");
    assert_eq!(mouse.buttons, mouse_buttons::LEFT);
    assert_eq!(mouse.wheel, 2);

    // Console opens: clear_controls suppresses held keys, mouse buttons/wheel, and pad buttons/axes.
    input.clear_controls();
    let suppressed = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(suppressed.players[0].axis, [0, 0]);
    assert_eq!(suppressed.players[0].buttons, 0);
    assert_eq!(suppressed.aim[0], None);
    let mouse_suppressed = suppressed.mouse.expect("cursor remains known");
    assert_eq!(mouse_suppressed.buttons, 0);
    assert_eq!(mouse_suppressed.wheel, 0);

    // New mouse click, wheel, pad button, and pad axis arriving while console is open are also
    // suppressed when clear_controls runs before sampling.
    input.push_device(D::MouseButton(MouseButton::Right, true));
    input.push_device(D::WheelLines(-1.0));
    input.push_device(D::PadButton(1, PadButton::South, true));
    input.push_device(D::PadAxis(1, PadAxis::LeftY, -1.0));
    input.push_device(D::PadAxis(1, PadAxis::RightY, 0.8));
    input.begin_frame();
    input.clear_controls();
    let still_suppressed = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(still_suppressed.players[0].axis, [0, 0]);
    assert_eq!(still_suppressed.players[0].buttons, 0);
    assert_eq!(still_suppressed.aim[0], None);
    let mouse_still = still_suppressed.mouse.expect("cursor remains known");
    assert_eq!(mouse_still.buttons, 0);
    assert_eq!(mouse_still.wheel, 0);

    // Pad 1 stays assigned and immediately works again once the console closes.
    input.push_device(D::PadButton(1, PadButton::South, true));
    input.push_device(D::PadAxis(1, PadAxis::LeftX, -1.0));
    input.push_device(D::MouseButton(MouseButton::Left, true));
    input.begin_frame();
    let resumed = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(resumed.players[0].axis[0], -1);
    assert_ne!(resumed.players[0].buttons & buttons::ACTION, 0);
    assert_eq!(resumed.mouse.unwrap().buttons, mouse_buttons::LEFT);

    // clear_controls still preserves Capture::TextField mode.
    input.push(HostEvent::Capture(Capture::TextField));
    input.begin_frame();
    input.clear_controls();
    input.push_device(D::Key(KeyCode::KeyW, true));
    input.begin_frame();
    let in_text_field = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(in_text_field.players[0].axis[1], 0);
}

#[test]
fn ui_feed_clear_pointer_suppresses_buttons_and_wheel_while_keeping_cursor() {
    let mut feed = UiFeed::new([1280, 720]);
    feed.ingest(
        &[
            HostEvent::Device(D::Pointer([640.0, 360.0])),
            HostEvent::Device(D::MouseButton(MouseButton::Left, true)),
            HostEvent::Device(D::WheelLines(3.0)),
        ],
        false,
    );
    feed.clear_pointer();
    let tick = feed.take_tick();
    assert!(tick.pointer.pos.is_some());
    assert_eq!(tick.pointer.buttons, 0);
    assert_eq!(tick.pointer.wheel, 0);
}
