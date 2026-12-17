//! Desktop device adapters. They translate winit window reports and polled native pads into
//! the contract's ordered host stream and own desktop force feedback. The web adapters stay
//! separate, and the runners cut over to this seam in a later lane.

mod pads;
mod rumble;
mod snapshot;
mod window;

pub use pads::*;
pub use rumble::*;
pub use snapshot::*;
pub use window::*;

use std::cell::RefCell;
use std::rc::Rc;

use super::{DeviceEvent, HostEvent, InputBackend, PadId, Rumble, RumbleError};

/// The desktop backend queue: translated window reports, polled pads, and best-effort rumble.
#[derive(Default)]
pub struct DesktopBackend {
    queue: Vec<HostEvent>,
    pads: Option<DesktopPads<Box<dyn PadReports>>>,
    rumble: RumbleRouter,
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
            rumble: RumbleRouter::inert(),
        }
    }

    /// A backend that submits effects through the given native sink.
    pub fn with_rumble(sink: impl RumbleSink + 'static) -> Self {
        Self {
            queue: Vec::new(),
            pads: None,
            rumble: RumbleRouter::new(sink),
        }
    }

    /// Replace the effect sink.
    pub fn set_rumble(&mut self, sink: impl RumbleSink + 'static) {
        self.rumble = RumbleRouter::new(sink);
    }

    /// The effect router, for host cues that target a player slot.
    pub fn rumble_router(&self) -> &RumbleRouter {
        &self.rumble
    }

    /// A backend with gilrs pads and the same gilrs instance behind force feedback.
    #[cfg(feature = "gamepad")]
    pub fn with_gilrs() -> Self {
        let shared = SharedGilrs::new(GilrsPads::try_new());
        Self {
            queue: Vec::new(),
            pads: Some(DesktopPads::new(Box::new(shared.clone()))),
            rumble: RumbleRouter::new(shared),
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
        if let WindowInput::Focus(focused) = input {
            self.rumble.set_focused(focused);
        }
        match window::translate(input) {
            Some(event) => {
                self.queue.push(event);
                true
            }
            None => false,
        }
    }
}

/// A cloneable handle to one desktop backend. The runner pushes window reports through the
/// handle while the frame seam drains it as one registered adapter.
#[derive(Clone)]
pub struct SharedDesktop(Rc<RefCell<DesktopBackend>>);

impl SharedDesktop {
    pub fn new(backend: DesktopBackend) -> Self {
        Self(Rc::new(RefCell::new(backend)))
    }

    /// Translate one recorded window report and queue the host events it produces.
    pub fn push(&self, input: WindowInput) -> bool {
        self.0.borrow_mut().push(input)
    }
}

impl InputBackend for SharedDesktop {
    fn drain(&mut self, out: &mut Vec<HostEvent>) {
        self.0.borrow_mut().drain(out);
    }

    fn rumble(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError> {
        self.0.borrow_mut().rumble(pad, effect)
    }

    fn resync_pads(&mut self) {
        self.0.borrow_mut().resync_pads();
    }
}

impl InputBackend for DesktopBackend {
    fn drain(&mut self, out: &mut Vec<HostEvent>) {
        let first = self.queue.len();
        if let Some(pads) = self.pads.as_mut() {
            pads.drain(&mut self.queue);
        }
        for event in &self.queue[first..] {
            match event {
                HostEvent::Device(DeviceEvent::PadConnected(id)) => {
                    let force_feedback = self
                        .pads
                        .as_ref()
                        .is_some_and(|pads| pads.supports_force_feedback(*id));
                    self.rumble.connect(*id, force_feedback);
                }
                HostEvent::Device(DeviceEvent::PadDisconnected(id)) => self.rumble.disconnect(*id),
                _ => {}
            }
        }
        out.append(&mut self.queue);
    }

    fn rumble(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError> {
        self.rumble.submit(pad, effect)
    }

    fn resync_pads(&mut self) {
        if let Some(pads) = self.pads.as_mut() {
            pads.resync();
        }
    }
}
