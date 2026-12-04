//! Desktop device adapters. They translate winit window reports and polled native pads into
//! the contract's ordered host stream and own desktop force feedback. The web adapters stay
//! separate, and the runners cut over to this seam in a later lane.

mod pads;
mod window;

pub use pads::*;
pub use window::*;

use super::{HostEvent, InputBackend, PadId, Rumble, RumbleError};

/// The desktop backend queue: translated window reports, polled pads, and best-effort rumble.
#[derive(Default)]
pub struct DesktopBackend {
    queue: Vec<HostEvent>,
    pads: Option<DesktopPads<Box<dyn PadReports>>>,
}

impl DesktopBackend {
    pub fn new() -> Self {
        Self::default()
    }

    /// A backend that also drains the given native pad source on every drain.
    pub fn with_pads(source: impl PadReports + 'static) -> Self {
        Self {
            queue: Vec::new(),
            pads: Some(DesktopPads::new(Box::new(source))),
        }
    }

    /// Replace the native pad source; the sorted initial snapshot is emitted on the next drain.
    pub fn set_pads(&mut self, source: impl PadReports + 'static) {
        self.pads = Some(DesktopPads::new(Box::new(source)));
    }

    /// The native pad source, when one is attached.
    pub fn pads(&self) -> Option<&DesktopPads<Box<dyn PadReports>>> {
        self.pads.as_ref()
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
        if let Some(pads) = self.pads.as_mut() {
            pads.drain(&mut self.queue);
        }
        out.append(&mut self.queue);
    }

    fn rumble(&mut self, _pad: PadId, _effect: Rumble) -> Result<(), RumbleError> {
        Err(RumbleError::Unavailable)
    }
}
