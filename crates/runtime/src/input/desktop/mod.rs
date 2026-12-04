//! Desktop device adapters. They translate winit window reports and polled native pads into
//! the contract's ordered host stream and own desktop force feedback. The web adapters stay
//! separate, and the runners cut over to this seam in a later lane.

mod window;

pub use window::*;

use super::{HostEvent, InputBackend, PadId, Rumble, RumbleError};

/// The desktop backend queue: translated window reports, polled pads, and best-effort rumble.
#[derive(Default)]
pub struct DesktopBackend {
    queue: Vec<HostEvent>,
}

impl DesktopBackend {
    pub fn new() -> Self {
        Self::default()
    }

    /// Translate one recorded window report and queue the host events it produces.
    ///
    /// Returns false when the report carries nothing for the host stream.
    pub fn push(&mut self, input: WindowInput) -> bool {
        match window::translate(input) {
            Some(event) => {
                self.queue.push(event);
                true
            }
            None => false,
        }
    }
}

impl InputBackend for DesktopBackend {
    fn drain(&mut self, out: &mut Vec<HostEvent>) {
        out.append(&mut self.queue);
    }

    fn rumble(&mut self, _pad: PadId, _effect: Rumble) -> Result<(), RumbleError> {
        Err(RumbleError::Unavailable)
    }
}
