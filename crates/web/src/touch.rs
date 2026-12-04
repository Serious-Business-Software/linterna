//! Canvas touch capture for the browser player.
//!
//! The DOM glue lives in the `canvas` submodule on wasm targets. Everything here is
//! native-testable translation: event names, client to canvas coordinates, and the
//! ordered queue into the shared input state.

use runtime::input::{CanvasMetrics, ContactId, HostEvent, TouchCapture, TouchPhase, TouchReport};

/// One changed browser touch: its DOM identifier and client (page) position in CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrowserTouch {
    pub id: i32,
    pub client: [f32; 2],
}

/// Maps a DOM touch event name to its phase, or `None` for any other event.
pub fn event_phase(event: &str) -> Option<TouchPhase> {
    match event {
        "touchstart" => Some(TouchPhase::Start),
        "touchmove" => Some(TouchPhase::Move),
        "touchend" => Some(TouchPhase::End),
        "touchcancel" => Some(TouchPhase::Cancel),
        _ => None,
    }
}

/// Converts changed touches to canvas-local touch reports, dropping negative identifiers.
pub fn reports(phase: TouchPhase, touches: &[BrowserTouch], origin: [f32; 2]) -> Vec<TouchReport> {
    touches
        .iter()
        .filter_map(|touch| {
            let id = u64::try_from(touch.id).ok()?;
            Some(TouchReport {
                id,
                phase,
                css: [touch.client[0] - origin[0], touch.client[1] - origin[1]],
            })
        })
        .collect()
}

/// One ordered canvas touch path into the shared input state.
///
/// It keeps the canvas sizes current, scales every report to drawable pixels, and
/// remembers that a touch happened in the current tick so the compatibility mouse
/// reports a browser synthesizes around touches never reach the game.
#[derive(Debug)]
pub struct TouchQueue {
    capture: TouchCapture,
    pending: Vec<HostEvent>,
    touched: bool,
}

impl TouchQueue {
    pub fn new(metrics: CanvasMetrics) -> Self {
        Self {
            capture: TouchCapture::new(metrics),
            pending: Vec::new(),
            touched: false,
        }
    }

    /// Updates the CSS and drawable canvas sizes, for example after a resize.
    pub fn set_metrics(&mut self, metrics: CanvasMetrics) {
        self.capture.set_metrics(metrics);
    }

    /// Appends the events for one browser touch event batch.
    pub fn touch(&mut self, phase: TouchPhase, touches: &[BrowserTouch], origin: [f32; 2]) {
        self.touched = true;
        let mut events = Vec::new();
        self.capture
            .ingest(&reports(phase, touches, origin), &mut events);
        self.pending
            .extend(events.into_iter().map(HostEvent::Device));
    }

    /// Cancels every live contact, for example when the canvas or page loses focus.
    pub fn cancel(&mut self) {
        let mut events = Vec::new();
        self.capture.cancel(&mut events);
        self.pending
            .extend(events.into_iter().map(HostEvent::Device));
    }

    /// Moves the queued events into `out` and ends the current touch tick.
    pub fn drain(&mut self, out: &mut Vec<HostEvent>) {
        out.append(&mut self.pending);
        self.touched = false;
    }

    pub fn is_live(&self, id: ContactId) -> bool {
        self.capture.is_live(id)
    }

    /// True when a pointer or mouse report merely duplicates touch input.
    ///
    /// A report with no pointer type is a compatibility mouse event, which is dropped
    /// for the rest of the tick that saw a touch.
    pub fn suppress_mouse(&self, pointer_type: Option<&str>) -> bool {
        self.capture.suppress_mouse(pointer_type, false) || (pointer_type.is_none() && self.touched)
    }
}

#[cfg(target_arch = "wasm32")]
mod canvas;

#[cfg(target_arch = "wasm32")]
pub use canvas::CanvasTouch;
