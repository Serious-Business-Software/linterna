//! Best-effort desktop force feedback routing.

use std::collections::HashSet;

use crate::input::{PadId, Rumble, RumbleError};

/// The native effect output. Success or failure never feeds back into a tick.
pub trait RumbleSink {
    fn play(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError>;
}

/// Routes effects to connected pads that advertise force feedback.
///
/// A zero duration requests a stop, blur stops every live effect, and a disconnect stops the
/// pad's effect and forgets its assignment. Requests for absent or non-force-feedback pads
/// report the contract error without reaching the sink.
#[derive(Default)]
pub struct RumbleRouter {
    sink: Option<Box<dyn RumbleSink>>,
    connected: HashSet<PadId>,
    force_feedback: HashSet<PadId>,
}

impl RumbleRouter {
    /// A router that reports [`RumbleError::Unavailable`] for every request, for playback and
    /// headless runs.
    pub fn inert() -> Self {
        Self::default()
    }

    pub fn new(sink: impl RumbleSink + 'static) -> Self {
        Self {
            sink: Some(Box::new(sink)),
            ..Self::default()
        }
    }

    /// Record a pad connection and whether the backend advertises force feedback for it.
    pub fn connect(&mut self, pad: PadId, force_feedback: bool) {
        self.connected.insert(pad);
        if force_feedback {
            self.force_feedback.insert(pad);
        } else {
            self.force_feedback.remove(&pad);
        }
    }

    /// Stop the pad's effect and forget it, so late requests report `Disconnected`.
    pub fn disconnect(&mut self, pad: PadId) {
        if self.connected.remove(&pad) {
            self.stop(pad);
        }
        self.force_feedback.remove(&pad);
    }

    /// A lost focus stops every live effect; refocus needs no extra work.
    pub fn set_focused(&mut self, focused: bool) {
        if focused {
            return;
        }
        let pads: Vec<PadId> = self.force_feedback.iter().copied().collect();
        for pad in pads {
            self.stop(pad);
        }
    }

    /// Submit a best-effort effect. A zero duration requests a stop.
    pub fn submit(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError> {
        let Some(sink) = self.sink.as_mut() else {
            return Err(RumbleError::Unavailable);
        };
        if !self.connected.contains(&pad) {
            return Err(RumbleError::Disconnected);
        }
        if !self.force_feedback.contains(&pad) {
            return Err(RumbleError::Unsupported);
        }
        sink.play(pad, effect)
    }

    fn stop(&mut self, pad: PadId) {
        if !self.force_feedback.contains(&pad) {
            return;
        }
        if let Some(sink) = self.sink.as_mut() {
            let _ = sink.play(pad, Rumble::default());
        }
    }
}
