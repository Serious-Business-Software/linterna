//! The browser Gamepad API: polling snapshots and hotplug behind the shared backend interface.

use runtime::input::{HostEvent, InputBackend, PadId, Rumble, RumbleError};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Gamepad, GamepadButton, GamepadHapticActuator, GamepadMappingType, Navigator};

use super::{
    PadSnapshot, PadSnapshots, WEB_PAD_AXES, WEB_PAD_BUTTONS, haptic_pulse, haptic_target,
};

/// Browsers refuse an effect that is longer than this.
const LONGEST_EFFECT_MS: f64 = 5000.0;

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

    /// The pad's vibration actuator, when the browser exposes one.
    fn actuator(&self, pad: PadId) -> Result<GamepadHapticActuator, RumbleError> {
        haptic_target(&self.pads, pad)?;
        let index = u32::try_from(pad).map_err(|_| RumbleError::Disconnected)?;
        let list = self
            .navigator
            .get_gamepads()
            .map_err(|_| RumbleError::Unavailable)?;
        let gamepad = list
            .into_iter()
            .find_map(|value| {
                let gamepad = value.dyn_into::<Gamepad>().ok()?;
                (gamepad.index() == index && gamepad.connected()).then_some(gamepad)
            })
            .ok_or(RumbleError::Disconnected)?;
        let actuator = web_sys::js_sys::Reflect::get(
            gamepad.as_ref(),
            &JsValue::from_str("vibrationActuator"),
        )
        .map_err(|_| RumbleError::Unavailable)?;
        if actuator.is_undefined() || actuator.is_null() {
            return Err(RumbleError::Unsupported);
        }
        actuator
            .dyn_into::<GamepadHapticActuator>()
            .map_err(|_| RumbleError::Unsupported)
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

    fn resync_pads(&mut self) {
        self.pads.resync();
    }

    fn rumble(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError> {
        let actuator = self.actuator(pad)?;
        let (intensity, duration) =
            haptic_pulse(effect).map_or((0.0, 0.0), |pulse| (pulse.intensity, pulse.duration_ms));
        // Chrome and Safari have `playEffect`, Firefox only the older `pulse`.
        let play = js_sys::Reflect::get(&actuator, &"playEffect".into());
        if let Some(play) = play
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        {
            let params = js_sys::Object::new();
            for (key, value) in [
                ("duration", duration.min(LONGEST_EFFECT_MS)),
                (
                    "strongMagnitude",
                    f64::from(effect.low) / f64::from(u16::MAX),
                ),
                (
                    "weakMagnitude",
                    f64::from(effect.high) / f64::from(u16::MAX),
                ),
            ] {
                let _ = js_sys::Reflect::set(&params, &key.into(), &value.into());
            }
            let promise = play
                .call2(&actuator, &"dual-rumble".into(), &params)
                .ok()
                .and_then(|p| p.dyn_into::<js_sys::Promise>().ok())
                .ok_or(RumbleError::Unavailable)?;
            // Waited for only so that a refusal is not an error in the page's console.
            wasm_bindgen_futures::spawn_local(async move {
                let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
            });
            return Ok(());
        }
        match actuator.pulse(intensity, duration) {
            Ok(_) => Ok(()),
            Err(_) => Err(RumbleError::Unavailable),
        }
    }
}
