//! Desktop gamepad slot assignment, gilrs button mapping, and headless polling safety.

use app::bindings::{ActionMap, PadButton};
use app::gamepad::{GamepadPoller, GamepadSlots, map_gilrs_button};
use app::input_state::InputState;

#[test]
fn slots_assign_lowest_free_and_reuse_on_disconnect() {
    let mut slots = GamepadSlots::new();
    assert_eq!(slots.connected_count(), 0);
    assert_eq!(slots.connect(10), Some(0));
    assert_eq!(slots.connect(20), Some(1));
    assert_eq!(slots.connect(30), Some(2));
    assert_eq!(slots.connect(40), Some(3));
    assert_eq!(slots.connected_count(), 4);
    assert_eq!(slots.connect(50), None);

    assert_eq!(slots.slot_of(20), Some(1));
    assert_eq!(slots.disconnect(20), Some(1));
    assert_eq!(slots.slot_of(20), None);
    assert_eq!(slots.connected_count(), 3);

    assert_eq!(slots.connect(50), Some(1));
    assert_eq!(slots.connect(10), Some(0));
    assert_eq!(slots.connected_count(), 4);
}

#[test]
fn gilrs_button_mapping_covers_standard_buttons() {
    use gilrs::Button;
    let pairs = [
        (Button::South, PadButton::South),
        (Button::East, PadButton::East),
        (Button::West, PadButton::West),
        (Button::North, PadButton::North),
        (Button::DPadUp, PadButton::DPadUp),
        (Button::DPadDown, PadButton::DPadDown),
        (Button::DPadLeft, PadButton::DPadLeft),
        (Button::DPadRight, PadButton::DPadRight),
        (Button::LeftTrigger, PadButton::LeftBumper),
        (Button::RightTrigger, PadButton::RightBumper),
        (Button::LeftTrigger2, PadButton::LeftTrigger),
        (Button::RightTrigger2, PadButton::RightTrigger),
        (Button::Start, PadButton::Start),
        (Button::Select, PadButton::Select),
        (Button::LeftThumb, PadButton::LeftThumb),
        (Button::RightThumb, PadButton::RightThumb),
    ];
    for (g, expected) in pairs {
        assert_eq!(map_gilrs_button(g), Some(expected), "{g:?}");
    }
    assert_eq!(map_gilrs_button(Button::Unknown), None);
}

#[test]
fn poller_initializes_and_polls_without_panicking_headless() {
    let mut poller = GamepadPoller::try_new();
    let _ = poller.is_available();
    let mut input = InputState::new(ActionMap::default());
    poller.poll(&mut input);
}
