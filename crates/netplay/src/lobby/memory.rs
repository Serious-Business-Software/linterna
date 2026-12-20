//! `MemoryRelay`: the in-process relay provider (tests and local development), [`Rooms`] behind sockets that deliver
//! immediately, with a clock the caller sets.

use crate::lobby::client::{LobbyProvider, LobbySocket, RoomTarget, SocketEvent};
use crate::lobby::rooms::{ConnId, Intent, Out, Rooms};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

struct Server {
    rooms: Rooms,
    queues: BTreeMap<ConnId, VecDeque<SocketEvent>>,
    closed: BTreeSet<ConnId>,
    next: u64,
    now_ms: u64,
}

impl Server {
    fn route(&mut self) {
        for (conn, out) in self.rooms.drain() {
            let event = match out {
                Out::Text(text) => SocketEvent::Text(text),
                Out::Binary(bytes) => SocketEvent::Binary(bytes),
                Out::Close => {
                    self.closed.insert(conn);
                    SocketEvent::Closed("closed by the relay".into())
                }
            };
            self.queues.entry(conn).or_default().push_back(event);
        }
    }
}

/// An in-process relay; clones share one server.
#[derive(Clone)]
pub struct MemoryRelay {
    server: Rc<RefCell<Server>>,
}

impl MemoryRelay {
    /// A relay whose join codes come from `seed` (a SplitMix64 sequence).
    pub fn new(seed: u64) -> Self {
        let mut state = seed;
        let random = Box::new(move || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        });
        let server = Server {
            rooms: Rooms::new(random),
            queues: BTreeMap::new(),
            closed: BTreeSet::new(),
            next: 1,
            now_ms: 0,
        };
        Self {
            server: Rc::new(RefCell::new(server)),
        }
    }

    /// Moves the relay's clock to `now_ms` (never backwards), running hello timeouts and room expiry.
    pub fn set_now(&self, now_ms: u64) {
        let mut s = self.server.borrow_mut();
        s.now_ms = s.now_ms.max(now_ms);
        let now = s.now_ms;
        s.rooms.tick(now);
        s.route();
    }

    /// The relay's clock.
    pub fn now_ms(&self) -> u64 {
        self.server.borrow().now_ms
    }

    /// Live rooms.
    pub fn room_count(&self) -> usize {
        self.server.borrow().rooms.room_count()
    }
}

impl LobbyProvider for MemoryRelay {
    fn connect(&mut self, target: &RoomTarget) -> Result<Box<dyn LobbySocket>, String> {
        let mut s = self.server.borrow_mut();
        let conn = ConnId(s.next);
        s.next += 1;
        let intent = match target {
            RoomTarget::Create => Intent::Create,
            RoomTarget::Join(code) => Intent::Join(code.clone()),
        };
        s.queues
            .entry(conn)
            .or_default()
            .push_back(SocketEvent::Open);
        let now = s.now_ms;
        s.rooms.open(conn, intent, now);
        s.route();
        Ok(Box::new(MemorySocket {
            server: Rc::clone(&self.server),
            conn,
        }))
    }
}

struct MemorySocket {
    server: Rc<RefCell<Server>>,
    conn: ConnId,
}

impl MemorySocket {
    fn with_open(&mut self, f: impl FnOnce(&mut Rooms, ConnId, u64)) {
        let mut s = self.server.borrow_mut();
        if !s.closed.contains(&self.conn) {
            let now = s.now_ms;
            f(&mut s.rooms, self.conn, now);
            s.route();
        }
    }
}

impl LobbySocket for MemorySocket {
    fn send_text(&mut self, text: &str) {
        self.with_open(|rooms, conn, now| rooms.text(conn, text, now));
    }

    fn send_binary(&mut self, bytes: &[u8]) {
        self.with_open(|rooms, conn, now| rooms.binary(conn, bytes, now));
    }

    fn poll(&mut self, out: &mut Vec<SocketEvent>) {
        if let Some(queue) = self.server.borrow_mut().queues.get_mut(&self.conn) {
            out.extend(queue.drain(..));
        }
    }

    fn close(&mut self) {
        self.with_open(|rooms, conn, now| rooms.closed(conn, now));
        let mut s = self.server.borrow_mut();
        s.closed.insert(self.conn);
        s.queues.remove(&self.conn);
    }
}
