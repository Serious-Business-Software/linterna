//! The relay as a `Transport` sharing the room client's socket (rules 31, 36a).

use crate::PeerId;
use crate::lobby::client::RoomConnection;
use crate::lobby::client::Shared;
use crate::lobby::frames::encode_relay;
use crate::transport::{Group, LinkEvent, Transport};
use crate::wire::MAX_DATAGRAM;
use std::cell::RefCell;
use std::rc::Rc;

impl RoomConnection {
    /// The relay as a [`Transport`] sharing this client's socket. At `starting` its pending link events are replaced
    /// by `Up` for every other starting member; `Down` follows as members leave.
    pub fn transport(&self) -> RelayTransport {
        RelayTransport {
            shared: Rc::clone(&self.shared),
        }
    }
}

/// The relay as a [`Transport`] (`kind() == "relay"`): senders are stamped by the server (rule 36a).
pub struct RelayTransport {
    shared: Rc<RefCell<Shared>>,
}

impl RelayTransport {
    fn send_to(&mut self, addr: u16, bytes: &[u8]) {
        let mut s = self.shared.borrow_mut();
        if bytes.len() > MAX_DATAGRAM {
            s.oversize_refused += 1;
            return;
        }
        if s.me.is_none() || s.closed {
            return;
        }
        if let Ok(frame) = encode_relay(addr, bytes) {
            s.socket.send_binary(&frame);
        }
    }

    /// Server frames that could not be read (malformed binary frames or frames before `joined`).
    pub fn malformed(&self) -> u64 {
        self.shared.borrow().malformed
    }
}

impl Transport for RelayTransport {
    fn send(&mut self, to: PeerId, bytes: &[u8]) {
        if !to.is_reserved() {
            self.send_to(to.0, bytes);
        }
    }

    fn oversize_refused(&self) -> u64 {
        self.shared.borrow().oversize_refused
    }

    fn send_group(&mut self, group: Group, bytes: &[u8]) -> bool {
        self.send_to(group.relay_id(), bytes);
        true
    }

    fn poll(&mut self, _now_ms: u64, out: &mut Vec<(PeerId, Vec<u8>)>) {
        let mut s = self.shared.borrow_mut();
        s.pump();
        out.extend(s.inbox.drain(..));
    }

    fn take_link_events(&mut self) -> Vec<LinkEvent> {
        std::mem::take(&mut self.shared.borrow_mut().links)
    }

    fn kind(&self) -> &'static str {
        "relay"
    }
}
