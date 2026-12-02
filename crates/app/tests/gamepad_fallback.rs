//! Unit tests for gamepad fallback and slot allocation without opening any real gamepad device.

use app::bindings::ActionMap;
use app::gamepad::{GamepadPoller, GamepadSlots};
use app::input_state::InputState;

#[test]
fn poller_from_open_error_is_unavailable_and_polls_safely() {
    let mut poller = GamepadPoller::from_open_result::<&str>(Err("no gamepad subsystem"));
    assert!(!poller.is_available());

    let mut input = InputState::new(ActionMap::default());
    poller.poll(&mut input);
}

#[test]
fn gamepad_slots_handles_reconnect_disconnect_and_full_table() {
    let mut slots = GamepadSlots::new();
    assert_eq!(slots.disconnect(99), None);
    assert_eq!(slots.connect(1), Some(0));
    assert_eq!(slots.connect(1), Some(0));
    assert_eq!(slots.connect(2), Some(1));
    assert_eq!(slots.connect(3), Some(2));
    assert_eq!(slots.connect(4), Some(3));
    assert_eq!(slots.connect(5), None);
    assert_eq!(slots.connected_count(), 4);

    assert_eq!(slots.disconnect(2), Some(1));
    assert_eq!(slots.disconnect(2), None);
    assert_eq!(slots.connect(5), Some(1));
    assert_eq!(slots.slot_of(5), Some(1));
}
