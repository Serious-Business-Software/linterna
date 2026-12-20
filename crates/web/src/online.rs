//! Online play in the browser (OP-9): the event queue a browser WebSocket's callbacks feed, the room URLs of any
//! provider, and on wasm32 the `BrowserSocket` and `BrowserLobby` themselves.

use netplay::lobby::frames::normalize_code;
use netplay::lobby::{RoomTarget, SocketEvent};
use std::collections::VecDeque;

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::{BrowserLobby, BrowserSocket};

/// Events held between two polls; a hidden tab that stops frames stops polling, and past this datagrams are dropped
/// (the match then recovers through retransmission, or ends by the 10-second rule or a desync, never silently).
pub const MAX_QUEUED_EVENTS: usize = 4096;

/// What the socket's callbacks push and `poll` drains, in order. The browser is single threaded, so it is shared
/// through `Rc<RefCell<_>>`.
#[derive(Debug, Default)]
pub struct SocketQueue {
    events: VecDeque<SocketEvent>,
    dropped: u64,
    closed: bool,
}

impl SocketQueue {
    pub fn new() -> SocketQueue {
        SocketQueue::default()
    }

    /// Queues an event. Nothing follows a close. A datagram past [`MAX_QUEUED_EVENTS`] is dropped and counted; a text
    /// frame past it closes the queue instead, since a lost room frame would leave the room client wrong.
    pub fn push(&mut self, event: SocketEvent) {
        if self.closed {
            return;
        }
        let full = self.events.len() >= MAX_QUEUED_EVENTS;
        match event {
            SocketEvent::Binary(_) if full => self.dropped += 1,
            SocketEvent::Text(_) if full => {
                self.closed = true;
                let reason = "the page fell too far behind the relay".to_string();
                self.events.push_back(SocketEvent::Closed(reason));
            }
            SocketEvent::Closed(reason) => {
                self.closed = true;
                self.events.push_back(SocketEvent::Closed(reason));
            }
            event => self.events.push_back(event),
        }
    }

    /// Moves every queued event to `out`, in order.
    pub fn drain_into(&mut self, out: &mut Vec<SocketEvent>) {
        out.extend(self.events.drain(..));
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Datagrams dropped because the queue was full.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }
}

/// The URL a target connects to under a provider's base URL; a join code is normalized and checked first, so nothing
/// typed reaches the path unchecked (the same paths as `netplay_native::UrlLobby`).
pub fn room_url(base: &str, target: &RoomTarget) -> Result<String, String> {
    let base = base.trim_end_matches('/');
    match target {
        RoomTarget::Create => Ok(format!("{base}/v1/rooms/new")),
        RoomTarget::Join(typed) => normalize_code(typed)
            .map(|code| format!("{base}/v1/rooms/{code}"))
            .ok_or_else(|| format!("{typed:?} is not a join code (6 letters and digits)")),
    }
}
