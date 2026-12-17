//! Regression tests for Round 2 adversarial review fixes:
//! 1. `RunnerInput::clear_controls` resets active and newly arriving touch gestures (tap, drag,
//!    pinch) so touch contacts cannot leak into gameplay inputs while the developer console is open.
//! 2. `UiFeed::clear_pointer` clears queued `HostEvent::Text` so pre-console text on a 0-tick
//!    frame does not linger until a later tick.

use game::Space;
use render::present::Camera;
use runtime::input::{
    ActionManifest, ActionMap, AxisSlot, AxisSource, Binding, DeviceEvent as D, DigitalSource,
    HostEvent, RecordedControl, RunnerInput, SignedAxis, TextEvent, TouchPhase,
};
use runtime::ui_feed::UiFeed;

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10.0, 16.0 / 9.0)
}

fn gesture_map() -> ActionMap {
    let mut manifest = ActionManifest::default();
    manifest
        .targets
        .insert("drag_x".into(), RecordedControl::Axis(AxisSlot::X));
    manifest
        .targets
        .insert("pinch".into(), RecordedControl::Axis(AxisSlot::Y));
    manifest
        .targets
        .insert("tap".into(), RecordedControl::Button(0));
    manifest.defaults[0].insert(
        "drag_x".into(),
        Binding::Axis {
            negative: Vec::new(),
            positive: Vec::new(),
            analog: vec![SignedAxis {
                source: AxisSource::DragX,
                inverted: false,
            }],
        },
    );
    manifest.defaults[0].insert(
        "pinch".into(),
        Binding::Axis {
            negative: Vec::new(),
            positive: Vec::new(),
            analog: vec![SignedAxis {
                source: AxisSource::Pinch,
                inverted: false,
            }],
        },
    );
    manifest.defaults[0].insert("tap".into(), Binding::Button(vec![DigitalSource::Tap]));
    ActionMap::from_profile(&manifest, &Default::default()).unwrap()
}

#[test]
fn clear_controls_suppresses_touch_tap_drag_and_pinch_gestures() {
    let mut input = RunnerInput::new(gesture_map(), [1280, 720]);

    // Sanity: a quick tap without clear_controls produces DigitalSource::Tap (button bit 0).
    input.push_device(D::Touch {
        id: 1,
        phase: TouchPhase::Start,
        px: [400.0, 360.0],
    });
    input.push_device(D::Touch {
        id: 1,
        phase: TouchPhase::End,
        px: [400.0, 360.0],
    });
    input.begin_frame();
    let tapped = input.take_tick_inputs(&camera(), Space::World);
    assert_ne!(tapped.players[0].buttons, 0, "sanity: tap must register");

    // Start a drag and open the console: clear_controls must reset gestures so drag does not leak.
    input.push_device(D::Touch {
        id: 2,
        phase: TouchPhase::Start,
        px: [200.0, 360.0],
    });
    input.push_device(D::Touch {
        id: 2,
        phase: TouchPhase::Move,
        px: [320.0, 360.0],
    });
    input.begin_frame();
    input.clear_controls();
    let drag_suppressed = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(
        drag_suppressed.players[0].axis[0], 0,
        "drag gesture must be cleared on console open"
    );

    // Same for a tap and a two-finger pinch arriving while the console is open.
    input.push_device(D::Touch {
        id: 3,
        phase: TouchPhase::Start,
        px: [500.0, 360.0],
    });
    input.push_device(D::Touch {
        id: 3,
        phase: TouchPhase::End,
        px: [500.0, 360.0],
    });
    input.push_device(D::Touch {
        id: 4,
        phase: TouchPhase::Start,
        px: [300.0, 360.0],
    });
    input.push_device(D::Touch {
        id: 5,
        phase: TouchPhase::Start,
        px: [500.0, 360.0],
    });
    input.push_device(D::Touch {
        id: 4,
        phase: TouchPhase::Move,
        px: [150.0, 360.0],
    });
    input.push_device(D::Touch {
        id: 5,
        phase: TouchPhase::Move,
        px: [650.0, 360.0],
    });
    input.begin_frame();
    input.clear_controls();
    let pinch_suppressed = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(
        pinch_suppressed.players[0].buttons, 0,
        "tap gesture must be cleared while console is open"
    );
    assert_eq!(
        pinch_suppressed.players[0].axis,
        [0, 0],
        "pinch gesture must be cleared while console is open"
    );
}

#[test]
fn ui_feed_clear_pointer_clears_queued_text_events() {
    let mut feed = UiFeed::new([1280, 720]);
    feed.ingest(
        &[
            HostEvent::Device(D::Pointer([100.0, 100.0])),
            HostEvent::Text(TextEvent::Commit("hello".into())),
            HostEvent::Text(TextEvent::Preedit("wo".into())),
        ],
        false,
    );
    feed.clear_pointer();
    let tick = feed.take_tick();
    assert!(tick.pointer.pos.is_some(), "cursor position stays intact");
    assert!(
        tick.text.is_empty(),
        "clear_pointer must clear queued text events"
    );
}
