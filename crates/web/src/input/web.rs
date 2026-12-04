//! The browser Gamepad API: polling snapshots and hotplug behind the shared backend interface.

use runtime::input::{HostEvent, InputBackend, PadId, Rumble, RumbleError};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Gamepad, GamepadButton, GamepadMappingType, Navigator};

use super::{PadSnapshot, PadSnapshots, WEB_PAD_AXES, WEB_PAD_BUTTONS};

/// Polls `navigator.getGamepads()` on every drain. Pads that vanish from the list become
/// disconnects in the shared snapshot tracker, so hotplug needs no DOM listeners.
pub struct WebGamepads {
    navigator: Navigator,
    pads: PadSnapshots,
}

impl WebGamepads {
    /// Fails when there is no browser window to read pads from.
    pub fn new() -> Result<Self, JsValue> {
        let window = web_sys::window().ok_or_else(|| JsValue::from_str("no browser window"))?;
        Ok(Self {
            navigator: window.navigator(),
            pads: PadSnapshots::new(),
        })
    }

    fn snapshots(&self) -> Vec<PadSnapshot> {
        let Ok(list) = self.navigator.get_gamepads() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for value in list {
            let Ok(gamepad) = value.dyn_into::<Gamepad>() else {
                continue;
            };
            if gamepad.connected() && gamepad.mapping() == GamepadMappingType::Standard {
                out.push(snapshot(&gamepad));
            }
        }
        out
    }
}

/// Reads one standard-mapped pad into the pure snapshot shape.
fn snapshot(gamepad: &Gamepad) -> PadSnapshot {
    let mut snapshot = PadSnapshot::new(u64::from(gamepad.index()));
    let buttons = gamepad.buttons();
    for index in 0..WEB_PAD_BUTTONS {
        let Ok(button) = buttons.get(index as u32).dyn_into::<GamepadButton>() else {
            continue;
        };
        snapshot.buttons[index] = button.pressed();
        snapshot.values[index] = button.value() as f32;
    }
    let axes = gamepad.axes();
    for index in 0..WEB_PAD_AXES {
        snapshot.axes[index] = axes.get(index as u32).as_f64().unwrap_or(0.0) as f32;
    }
    snapshot
}

impl InputBackend for WebGamepads {
    fn drain(&mut self, out: &mut Vec<HostEvent>) {
        out.extend(self.pads.update(&self.snapshots()));
    }

    fn rumble(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError> {
        let _ = (pad, effect);
        Err(RumbleError::Unsupported)
    }
}
