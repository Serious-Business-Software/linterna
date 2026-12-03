//! Platform adapters share this event and output ABI.

use runtime::input::{
    Capture, DeviceEvent, HostEvent, InputBackend, KeyCode, MouseButton, PadAxis, PadButton, PadId,
    Rumble, RumbleError, TextEvent, TouchPhase,
};

struct Queued(Vec<HostEvent>);

impl InputBackend for Queued {
    fn drain(&mut self, out: &mut Vec<HostEvent>) {
        out.append(&mut self.0);
    }

    fn rumble(&mut self, _pad: PadId, _effect: Rumble) -> Result<(), RumbleError> {
        Err(RumbleError::Unsupported)
    }
}

#[test]
fn backends_exchange_platform_independent_events_in_delivery_order() {
    let pad = 0xfedc_ba98_7654_3210;
    let events = vec![
        HostEvent::Viewport([1280, 720]),
        HostEvent::Device(DeviceEvent::Focus(true)),
        HostEvent::Device(DeviceEvent::Key(KeyCode::KeyA, true)),
        HostEvent::Device(DeviceEvent::PadConnected(pad)),
        HostEvent::Device(DeviceEvent::PadAxis(pad, PadAxis::RightX, 0.5)),
        HostEvent::Device(DeviceEvent::PadButton(pad, PadButton::East, true)),
        HostEvent::Device(DeviceEvent::Pointer([2., 3.])),
        HostEvent::Device(DeviceEvent::MouseButton(MouseButton::Left, true)),
        HostEvent::Device(DeviceEvent::Touch {
            id: 9,
            phase: TouchPhase::Start,
            px: [4., 5.],
        }),
        HostEvent::Capture(Capture::TextField),
        HostEvent::Text(TextEvent::Preedit("é".into())),
        HostEvent::Text(TextEvent::Commit("é".into())),
    ];
    let mut source = Queued(events.clone());
    let backend: &mut dyn InputBackend = &mut source;
    let mut actual = vec![HostEvent::Capture(Capture::Play)];
    backend.drain(&mut actual);
    backend.drain(&mut actual);
    assert_eq!(&actual[1..], events);
    assert_eq!(
        backend.rumble(
            pad,
            Rumble {
                low: 0,
                high: 0,
                duration_ms: 0
            }
        ),
        Err(RumbleError::Unsupported)
    );
    assert_eq!(
        serde_json::to_string(&KeyCode::NumpadEnter).unwrap(),
        r#""NumpadEnter""#
    );
}
