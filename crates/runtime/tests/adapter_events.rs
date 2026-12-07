//! The runner tells which input the player used from the adapters' events alone (F-159): the touch controls and an
//! iOS hardware keyboard reach the input through `push_device`, so their keys must not read as a desktop keyboard.

use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{
    DeviceEvent, HostEvent, InputBackend, KeyCode, PadButton, PadId, Rumble, RumbleError,
    RunnerInput, import_legacy,
};

struct Pad(Vec<HostEvent>);

impl InputBackend for Pad {
    fn drain(&mut self, out: &mut Vec<HostEvent>) {
        out.append(&mut self.0);
    }

    fn rumble(&mut self, _pad: PadId, _effect: Rumble) -> Result<(), RumbleError> {
        Ok(())
    }
}

#[test]
fn adapter_events_leave_out_pushed_events() {
    let press = HostEvent::Device(DeviceEvent::PadButton(0, PadButton::South, true));
    let mut input = RunnerInput::new(import_legacy(&LegacyMap::default()).unwrap(), [1280, 720])
        .with_adapter(Pad(vec![press.clone()]));
    input.push_device(DeviceEvent::Key(KeyCode::Space, true));
    input.begin_frame();
    assert_eq!(input.adapter_events(), [press]);
    input.begin_frame();
    assert!(input.adapter_events().is_empty());
}
