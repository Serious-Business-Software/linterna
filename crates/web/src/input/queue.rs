//! The web player's ordered host input queue and its adapter extension point.

use runtime::input::{DeviceEvent, HostEvent, InputBackend, PadId, Rumble, RumbleError};
use winit::event::{ElementState, MouseButton as WinitMouseButton};
use winit::keyboard::KeyCode as WinitKeyCode;

use super::{focus_event, key, mouse_button_event, viewport_event};

/// The web player's ordered input queue.
///
/// Window reports, pad snapshots, canvas touches, and text field reports all append here, so the
/// player drains one ordered stream into the shared live input.
#[derive(Default)]
pub struct WebInput {
    queue: Vec<HostEvent>,
}

impl WebInput {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends one complete host event for an adapter to deliver in order.
    pub fn push(&mut self, event: HostEvent) {
        self.queue.push(event);
    }

    /// Appends one device event for an adapter to deliver in order.
    pub fn device(&mut self, event: DeviceEvent) {
        self.push(HostEvent::Device(event));
    }

    /// Queues a translated key edge, reporting whether the key belongs to the engine.
    pub fn key(&mut self, code: WinitKeyCode, down: bool) -> bool {
        key(code).is_some_and(|key| {
            self.device(DeviceEvent::Key(key, down));
            true
        })
    }

    pub fn pointer(&mut self, position: [f32; 2]) {
        self.device(DeviceEvent::Pointer(position));
    }

    pub fn pointer_left(&mut self) {
        self.device(DeviceEvent::PointerLeft);
    }

    /// Queues a translated mouse button edge, reporting whether the button belongs to the engine.
    pub fn mouse_button(&mut self, button: WinitMouseButton, down: bool) -> bool {
        let state = if down {
            ElementState::Pressed
        } else {
            ElementState::Released
        };
        mouse_button_event(button, state).is_some_and(|event| {
            self.device(event);
            true
        })
    }

    pub fn wheel_lines(&mut self, lines: f32) {
        self.device(DeviceEvent::WheelLines(lines));
    }

    pub fn wheel_pixels(&mut self, pixels: f32) {
        self.device(DeviceEvent::WheelPixels(pixels));
    }

    pub fn focus(&mut self, focused: bool) {
        self.device(focus_event(focused));
    }

    pub fn viewport(&mut self, size: [u32; 2]) {
        self.push(viewport_event(size));
    }
}

impl InputBackend for WebInput {
    fn drain(&mut self, out: &mut Vec<HostEvent>) {
        out.append(&mut self.queue);
    }

    fn rumble(&mut self, _pad: PadId, _effect: Rumble) -> Result<(), RumbleError> {
        Err(RumbleError::Unsupported)
    }
}
