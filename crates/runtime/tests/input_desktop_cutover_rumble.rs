//! Rumble is output only: it targets the assigned pad, stops on blur, and never reaches a tick.

use std::sync::{Arc, Mutex};

use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{
    DeviceEvent as D, HostEvent as H, InputBackend, PadId, Rumble, RumbleError, RunnerInput,
    import_legacy,
};

#[derive(Clone, Default)]
struct Outputs(Arc<Mutex<Vec<(PadId, Rumble)>>>);

struct Pads {
    connected: Vec<PadId>,
    outputs: Outputs,
    supported: bool,
}

impl Pads {
    fn new(outputs: Outputs) -> Self {
        Self {
            connected: Vec::new(),
            outputs,
            supported: true,
        }
    }
}

impl InputBackend for Pads {
    fn drain(&mut self, out: &mut Vec<H>) {
        for event in out {
            match event {
                H::Device(D::PadConnected(id)) => {
                    self.connected.retain(|pad| pad != id);
                    self.connected.push(*id);
                }
                H::Device(D::PadDisconnected(id)) => {
                    self.connected.retain(|pad| pad != id);
                }
                _ => {}
            }
        }
    }

    fn rumble(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError> {
        if !self.connected.contains(&pad) {
            return Err(RumbleError::Disconnected);
        }
        if !self.supported {
            return Err(RumbleError::Unsupported);
        }
        self.outputs.0.lock().unwrap().push((pad, effect));
        Ok(())
    }
}

fn runner(outputs: &Outputs) -> RunnerInput {
    RunnerInput::from_adapters(
        import_legacy(&LegacyMap::default()).unwrap(),
        [1280, 720],
        [Box::new(Pads::new(outputs.clone())) as Box<dyn InputBackend>],
    )
}

fn effect(low: u16) -> Rumble {
    Rumble {
        low,
        high: 0,
        duration_ms: 30,
    }
}

#[test]
fn rumble_targets_the_assigned_pad_and_stops_on_blur() {
    let outputs = Outputs::default();
    let mut input = runner(&outputs);
    input.add_adapter(Null);
    input.push_device(D::PadConnected(7));
    input.begin_frame();
    assert_eq!(input.pad_for_player(0), Some(7));

    assert_eq!(input.rumble(0, effect(100)), Ok(()));
    assert_eq!(input.rumble(1, effect(200)), Err(RumbleError::Disconnected));
    assert_eq!(outputs.0.lock().unwrap().as_slice(), [(7, effect(100))]);

    input.push_device(D::Focus(false));
    input.begin_frame();
    assert_eq!(
        outputs.0.lock().unwrap().as_slice(),
        [(7, effect(100)), (7, Rumble::default())]
    );
    assert_eq!(input.rumble(0, effect(300)), Err(RumbleError::Unavailable));
    assert_eq!(outputs.0.lock().unwrap().len(), 2);
}

struct Null;

impl InputBackend for Null {
    fn drain(&mut self, _out: &mut Vec<H>) {}

    fn rumble(&mut self, _pad: PadId, _effect: Rumble) -> Result<(), RumbleError> {
        Err(RumbleError::Unsupported)
    }
}

#[test]
fn an_unsupported_adapter_reports_unsupported() {
    let outputs = Outputs::default();
    let mut input = RunnerInput::from_adapters(
        import_legacy(&LegacyMap::default()).unwrap(),
        [1280, 720],
        [Box::new(Pads {
            connected: Vec::new(),
            outputs: outputs.clone(),
            supported: false,
        }) as Box<dyn InputBackend>],
    );
    input.push_device(D::PadConnected(3));
    input.begin_frame();
    assert_eq!(input.rumble(0, effect(1)), Err(RumbleError::Unsupported));
    assert!(outputs.0.lock().unwrap().is_empty());
}
