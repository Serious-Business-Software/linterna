//! Input while the game runs no tick, because a tool paused it or its inputs run again. The game would otherwise get all of
//! it at once with its next tick.

use crate::input::{DeviceEvent as D, HostEvent};

/// The presses the game has not been told of.
#[derive(Debug, Default)]
pub struct Held {
    down: Vec<HostEvent>,
}

/// Whether both are of the same key, button or finger.
fn same(a: &HostEvent, b: &HostEvent) -> bool {
    let (HostEvent::Device(a), HostEvent::Device(b)) = (a, b) else {
        return false;
    };
    match (a, b) {
        (D::Key(a, _), D::Key(b, _)) => a == b,
        (D::MouseButton(a, _), D::MouseButton(b, _)) => a == b,
        (D::PadButton(p, a, _), D::PadButton(q, b, _)) => (p, a) == (q, b),
        _ => false,
    }
}

impl Held {
    /// What of a frame's `events` the game gets. With `hold` it gets no press, no wheel and no text; it does get where
    /// things are and the release of what it saw pressed. Afterwards it first gets the presses that are still held.
    pub fn pass(&mut self, events: Vec<HostEvent>, hold: bool) -> Vec<HostEvent> {
        let mut out = match hold {
            true => Vec::new(),
            false => std::mem::take(&mut self.down),
        };
        if !hold && out.is_empty() {
            return events;
        }
        for event in events {
            match event {
                HostEvent::Device(
                    D::Key(_, true) | D::MouseButton(_, true) | D::PadButton(_, _, true),
                ) if hold => self.down.push(event),
                HostEvent::Device(
                    D::Key(_, false) | D::MouseButton(_, false) | D::PadButton(_, _, false),
                ) if hold => {
                    let held = self.down.len();
                    self.down.retain(|down| !same(down, &event));
                    if self.down.len() == held {
                        out.push(event);
                    }
                }
                HostEvent::Text(_) if hold => {}
                HostEvent::Device(D::WheelLines(_) | D::WheelPixels(_) | D::RawMouseDelta(_))
                    if hold => {}
                HostEvent::Device(D::Focus(false)) => {
                    self.down.clear();
                    out.push(event);
                }
                event => out.push(event),
            }
        }
        out
    }
}
