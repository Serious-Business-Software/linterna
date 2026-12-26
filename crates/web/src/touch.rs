//! Canvas touch capture for the browser player.
//!
//! The DOM glue lives in the `canvas` submodule on wasm targets. Everything here is
//! native-testable translation: event names, client to canvas coordinates, and the
//! ordered queue into the shared input state.

use runtime::input::{
    CanvasMetrics, ContactId, DeviceEvent, HostEvent, TouchCapture, TouchPhase, TouchPointer,
    TouchReport,
};
use runtime::runner_ui::RunnerUi;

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
    /// For a game whose `Game::TOUCH` makes a finger the pointer: that pointer, in place of touch events.
    pointer: Option<TouchPointer>,
}

impl TouchQueue {
    pub fn new(metrics: CanvasMetrics) -> Self {
        Self {
            capture: TouchCapture::new(metrics),
            pending: Vec::new(),
            touched: false,
            pointer: None,
        }
    }

    /// A queue for a game that sets `TouchMode::Pointer` (M-31): the first finger down moves the pointer and holds the
    /// left mouse button until it lifts, exactly as on iOS, and no touch event reaches the gesture recognizer.
    pub fn pointer(metrics: CanvasMetrics) -> Self {
        Self {
            pointer: Some(TouchPointer::default()),
            ..Self::new(metrics)
        }
    }

    /// As [`TouchQueue::pointer`] for a game that sets `TouchMode::PointerAndPinch`: two fingers turn the wheel.
    pub fn pinch(metrics: CanvasMetrics) -> Self {
        let mut queue = Self {
            pointer: Some(TouchPointer::with_pinch()),
            ..Self::new(metrics)
        };
        queue.set_metrics(metrics);
        queue
    }

    /// As [`TouchQueue::pointer`] for a game that sets `TouchMode::Fingers`: every finger is in [`TouchQueue::fingers`]
    /// too, and the pointer's presses and releases wait for ticks.
    pub fn with_fingers(metrics: CanvasMetrics) -> Self {
        Self {
            pointer: Some(TouchPointer::with_fingers()),
            ..Self::new(metrics)
        }
    }

    /// The fingers for the tick `ui` has just had ([`RunnerUi::fingers`]), none in any other touch mode.
    pub fn fingers(&mut self, ui: &RunnerUi) -> [Option<game::Finger>; 5] {
        self.pointer
            .as_mut()
            .map_or([None; 5], |pointer| ui.fingers(pointer))
    }

    /// Hands the events a capture produced to the pointer, or queues them as touch events.
    fn deliver(&mut self, events: Vec<DeviceEvent>) {
        let Some(pointer) = self.pointer.as_mut() else {
            self.pending
                .extend(events.into_iter().map(HostEvent::Device));
            return;
        };
        for event in events {
            if let DeviceEvent::Touch { id, phase, px } = event {
                pointer.contact(id, phase, px);
            }
        }
    }

    /// Updates the CSS and drawable canvas sizes, for example after a resize.
    pub fn set_metrics(&mut self, metrics: CanvasMetrics) {
        self.capture.set_metrics(metrics);
        if let Some(pointer) = self.pointer.as_mut() {
            pointer.set_scale(metrics.drawable[0] as f32 / metrics.css[0]);
        }
    }

    /// Appends the events for one browser touch event batch.
    pub fn touch(&mut self, phase: TouchPhase, touches: &[BrowserTouch], origin: [f32; 2]) {
        self.touched = true;
        let mut events = Vec::new();
        self.capture
            .ingest(&reports(phase, touches, origin), &mut events);
        self.deliver(events);
    }

    /// Cancels every live contact, for example when the canvas or page loses focus.
    pub fn cancel(&mut self) {
        let mut events = Vec::new();
        self.capture.cancel(&mut events);
        self.deliver(events);
        if let Some(pointer) = self.pointer.as_mut() {
            pointer.release_all();
        }
    }

    /// Lets go of every contact because the window changed under them. What is queued holds pixels of the old one: a
    /// touch nobody was told of is forgotten, a whole tap too, and one that was told is canceled. A finger still on
    /// the glass does nothing until it lands again.
    pub fn let_go(&mut self) {
        // Each contact by the first that is queued of it: one that starts there was never told.
        let mut contacts: Vec<(ContactId, TouchPhase, [f32; 2])> = Vec::new();
        let mut live = Vec::new();
        self.capture.cancel(&mut live);
        let queued = self.pending.drain(..).filter_map(|event| match event {
            HostEvent::Device(event) => Some(event),
            _ => None,
        });
        for event in queued.chain(live) {
            if let DeviceEvent::Touch { id, phase, px } = event
                && !contacts.iter().any(|(known, ..)| *known == id)
            {
                contacts.push((id, phase, px));
            }
        }
        if let Some(pointer) = self.pointer.as_mut() {
            pointer.let_go();
            return;
        }
        let told = contacts.into_iter().filter(|c| c.1 != TouchPhase::Start);
        self.pending.extend(told.map(|(id, _, px)| {
            HostEvent::Device(DeviceEvent::Touch {
                id,
                phase: TouchPhase::Cancel,
                px,
            })
        }));
    }

    /// Moves the queued events into `out` and ends the current touch tick.
    pub fn drain(&mut self, out: &mut Vec<HostEvent>) {
        out.append(&mut self.pending);
        if let Some(pointer) = self.pointer.as_mut() {
            let mut events = Vec::new();
            pointer.drain(&mut events);
            out.extend(events.into_iter().map(HostEvent::Device));
        }
        self.touched = false;
    }

    /// The next [`TouchQueue::drain`] holds something a finger did: since the last one, or a release that had to wait.
    pub fn touched(&self) -> bool {
        self.touched || self.pointer.as_ref().is_some_and(TouchPointer::is_waiting)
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
