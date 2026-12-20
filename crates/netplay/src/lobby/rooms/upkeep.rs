//! Relay delivery, rate limits, hello timeouts and room expiry (rules 30, 31, 36a).

use super::{ConnId, Out, Rooms};
use crate::lobby::frames::{decode_relay, encode_relay};
use crate::transport::Group;

/// Relay frames one member may send in any rolling second (rule 31).
pub const RELAY_FRAMES_PER_SEC: usize = 240;
/// How long a new connection has to send `hello`.
pub const HELLO_TIMEOUT_MS: u64 = 5_000;
/// A room with no members expires after this long (rule 30).
pub const EMPTY_ROOM_MS: u64 = 10 * 60 * 1000;
/// Every room expires this long after it was made (rule 30).
pub const ROOM_LIFETIME_MS: u64 = 6 * 60 * 60 * 1000;

impl Rooms {
    /// A binary frame from `conn`: relayed with the sender stamped from the connection (rules 31, 36a).
    pub fn binary(&mut self, conn: ConnId, frame: &[u8], now_ms: u64) {
        let Some(c) = self.conns.get(&conn) else {
            return;
        };
        let (Some((code, me)), Ok((dest, datagram))) = (c.joined.clone(), decode_relay(frame))
        else {
            return self.fatal(conn, "bad_frame", now_ms);
        };
        if !self.within_rate(conn, now_ms) {
            return;
        }
        let Some(room) = self.rooms.get(&code) else {
            return;
        };
        let Ok(stamped) = encode_relay(me.0, datagram) else {
            return;
        };
        for (to, m) in &room.members {
            let wanted = match dest {
                d if d == Group::Members.relay_id() => true,
                d if d == Group::Players.relay_id() => m.slots > 0,
                d if d == Group::Spectators.relay_id() => m.slots == 0,
                d => m.peer.0 == d,
            };
            if wanted && m.peer != me {
                self.out.push((*to, Out::Binary(stamped.clone())));
            }
        }
    }

    /// Hello timeouts and room expiry (rule 30).
    pub fn tick(&mut self, now_ms: u64) {
        let late: Vec<ConnId> = self
            .conns
            .iter()
            .filter(|(_, c)| c.joined.is_none() && now_ms >= c.opened_ms + HELLO_TIMEOUT_MS)
            .map(|(id, _)| *id)
            .collect();
        for conn in late {
            self.fatal(conn, "hello_timeout", now_ms);
        }
        let expired: Vec<String> = self
            .rooms
            .iter()
            .filter(|(_, r)| {
                now_ms >= r.created_ms + ROOM_LIFETIME_MS
                    || r.emptied_ms.is_some_and(|t| now_ms >= t + EMPTY_ROOM_MS)
            })
            .map(|(code, _)| code.clone())
            .collect();
        for code in expired {
            if let Some(room) = self.rooms.remove(&code) {
                for (conn, _) in room.members {
                    self.conns.remove(&conn);
                    self.send_error(conn, "expired", true);
                    self.out.push((conn, Out::Close));
                }
            }
        }
    }

    /// Relay frames dropped by the per-member rate limit.
    pub fn rate_dropped(&self) -> u64 {
        self.rate_dropped
    }

    /// Counts a frame against `conn`'s 240 per rolling second (rule 31); `false` drops it.
    pub(super) fn within_rate(&mut self, conn: ConnId, now_ms: u64) -> bool {
        let Some(c) = self.conns.get_mut(&conn) else {
            return false;
        };
        while c.sent.front().is_some_and(|&t| t + 1000 <= now_ms) {
            c.sent.pop_front();
        }
        if c.sent.len() >= RELAY_FRAMES_PER_SEC {
            self.rate_dropped += 1;
            return false;
        }
        c.sent.push_back(now_ms);
        true
    }
}
