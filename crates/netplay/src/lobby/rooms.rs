//! The reference room server of `docs/netplay-protocol.md` (rules 29 to 32): pure, driven by connection events and an
//! injected clock and randomness. `MemoryRelay` and the development server wrap it; other providers follow its rules.

use crate::PeerId;
use crate::lobby::frames::{
    ClientFrame, MAX_ROOM_SLOTS, ServerFrame, check_hello, code_from_random, normalize_code,
    parse_client, to_text,
};
use crate::peer::RoomMember;
use crate::transport::Group;
use std::collections::{BTreeMap, VecDeque};

mod upkeep;
pub use upkeep::{EMPTY_ROOM_MS, HELLO_TIMEOUT_MS, RELAY_FRAMES_PER_SEC, ROOM_LIFETIME_MS};

/// Codes drawn before a create gives up with `busy`.
pub const CODE_TRIES: u32 = 8;
/// Live rooms one server holds; a create past this gets `busy`.
pub const MAX_ROOMS: usize = 4096;
/// Live rooms one address may have made; a create past this gets `busy`.
pub const MAX_ROOMS_PER_ADDRESS: usize = 8;

/// One client connection, named by the provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConnId(pub u64);

/// What a connection asked for in its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    Create,
    /// The code as it appeared in the path, before normalization.
    Join(String),
}

/// Something the provider must do on a connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    Text(String),
    Binary(Vec<u8>),
    /// Close the socket; the connection is already forgotten.
    Close,
}

struct Conn {
    intent: Intent,
    from: Option<String>,
    opened_ms: u64,
    joined: Option<(String, PeerId)>,
    sent: VecDeque<u64>,
}

struct Room {
    game: String,
    max_slots: u8,
    host: PeerId,
    members: Vec<(ConnId, RoomMember)>,
    next_id: u16,
    created_ms: u64,
    emptied_ms: Option<u64>,
    match_id: Option<u64>,
    creator: Option<String>,
}

/// Every room of one provider.
pub struct Rooms {
    rooms: BTreeMap<String, Room>,
    conns: BTreeMap<ConnId, Conn>,
    out: Vec<(ConnId, Out)>,
    random: Box<dyn FnMut() -> u64 + Send>,
    rate_dropped: u64,
}

impl Rooms {
    /// An empty server drawing join codes from `random`.
    pub fn new(random: Box<dyn FnMut() -> u64 + Send>) -> Self {
        Self {
            rooms: BTreeMap::new(),
            conns: BTreeMap::new(),
            out: Vec::new(),
            random,
            rate_dropped: 0,
        }
    }

    /// A socket opened on `/v1/rooms/new` (`Intent::Create`) or `/v1/rooms/<code>`.
    pub fn open(&mut self, conn: ConnId, intent: Intent, now_ms: u64) {
        self.open_conn(conn, intent, None, now_ms);
    }

    /// [`Rooms::open`] for a connection from the client address `from` (its IP, as the provider sees it): one
    /// address may hold at most [`MAX_ROOMS_PER_ADDRESS`] live rooms it made.
    pub fn open_from(&mut self, conn: ConnId, intent: Intent, from: &str, now_ms: u64) {
        self.open_conn(conn, intent, Some(from.to_string()), now_ms);
    }

    fn open_conn(&mut self, conn: ConnId, intent: Intent, from: Option<String>, now_ms: u64) {
        let missing = match &intent {
            Intent::Join(code) => {
                !normalize_code(code).is_some_and(|c| self.rooms.contains_key(&c))
            }
            Intent::Create => false,
        };
        self.conns.insert(conn, Conn::new(intent, from, now_ms));
        if missing {
            self.fatal(conn, "no_such_room", now_ms);
        }
    }

    /// A text frame from `conn`.
    pub fn text(&mut self, conn: ConnId, text: &str, now_ms: u64) {
        let Some(c) = self.conns.get(&conn) else {
            return;
        };
        let joined = c.joined.clone();
        let intent = c.intent.clone();
        match (parse_client(text), joined) {
            (
                Ok(ClientFrame::Hello {
                    protocol,
                    game,
                    name,
                    slots,
                    max_slots,
                    links,
                }),
                None,
            ) => {
                if let Err(reason) = check_hello(protocol, &game, &name, (slots, max_slots)) {
                    return self.fatal(conn, reason, now_ms);
                }
                let member = RoomMember {
                    peer: PeerId(0),
                    name,
                    slots,
                    links,
                };
                self.hello(conn, intent, (game, max_slots), member, now_ms);
            }
            (Ok(ClientFrame::Start { match_id }), Some((code, me))) => {
                if self.within_rate(conn, now_ms) {
                    self.start(conn, &code, me, match_id);
                }
            }
            _ => self.fatal(conn, "bad_frame", now_ms),
        }
    }

    /// `conn`'s socket closed.
    pub fn closed(&mut self, conn: ConnId, now_ms: u64) {
        let Some(c) = self.conns.remove(&conn) else {
            return;
        };
        let Some((code, me)) = c.joined else {
            return;
        };
        if let Some(room) = self.rooms.get_mut(&code) {
            room.members.retain(|(id, _)| *id != conn);
            if room.members.is_empty() && room.next_id == 2 && room.match_id.is_none() {
                // The creator left before anyone joined: nobody can use the room, so it goes at once.
                self.rooms.remove(&code);
                return;
            }
            if room.members.is_empty() {
                room.emptied_ms = Some(now_ms);
            }
            let left = to_text(&ServerFrame::MemberLeft { peer: me });
            let others: Vec<ConnId> = room.members.iter().map(|(id, _)| *id).collect();
            for id in others {
                self.out.push((id, Out::Text(left.clone())));
            }
        }
    }

    /// Everything the provider must do, in order.
    pub fn drain(&mut self) -> Vec<(ConnId, Out)> {
        std::mem::take(&mut self.out)
    }

    /// Live rooms.
    pub fn room_count(&self) -> usize {
        self.rooms.len()
    }

    fn hello(
        &mut self,
        conn: ConnId,
        intent: Intent,
        game: (String, u8),
        mut m: RoomMember,
        now: u64,
    ) {
        let (game, max_slots) = game;
        let code = match intent {
            Intent::Create => {
                let from = self.conns.get(&conn).and_then(|c| c.from.clone());
                let made = |r: &&Room| from.is_some() && r.creator == from;
                if self.rooms.values().filter(made).count() >= MAX_ROOMS_PER_ADDRESS {
                    return self.fatal(conn, "busy", now);
                }
                let Some(code) = self.free_code() else {
                    return self.fatal(conn, "busy", now);
                };
                let mut room = Room::new(game.clone(), max_slots, now);
                room.creator = from;
                self.rooms.insert(code.clone(), room);
                code
            }
            Intent::Join(typed) => normalize_code(&typed).unwrap_or_default(),
        };
        let Some(room) = self.rooms.get_mut(&code) else {
            return self.fatal(conn, "no_such_room", now);
        };
        let taken: u8 = room.members.iter().map(|(_, m)| m.slots).sum();
        let host_here = room.members.iter().any(|(_, m)| m.peer == room.host);
        let reason = if room.match_id.is_some() {
            Some("already_started")
        } else if room.next_id > 1 && !host_here {
            Some("host_left")
        } else if room.game != game {
            Some("wrong_game")
        } else if taken + m.slots > room.max_slots.min(MAX_ROOM_SLOTS)
            || room.next_id >= Group::Spectators.relay_id()
        {
            Some("room_full")
        } else {
            None
        };
        if let Some(reason) = reason {
            return self.fatal(conn, reason, now);
        }
        m.peer = PeerId(room.next_id);
        room.next_id += 1;
        room.emptied_ms = None;
        let joined_msg = to_text(&ServerFrame::MemberJoined { member: m.clone() });
        let others: Vec<ConnId> = room.members.iter().map(|(id, _)| *id).collect();
        room.members.push((conn, m.clone()));
        let joined = ServerFrame::Joined {
            me: m.peer,
            host: room.host,
            code: code.clone(),
            members: room.members.iter().map(|(_, m)| m.clone()).collect(),
            match_id: room.match_id,
        };
        if let Some(c) = self.conns.get_mut(&conn) {
            c.joined = Some((code, m.peer));
        }
        self.out.push((conn, Out::Text(to_text(&joined))));
        for id in others {
            self.out.push((id, Out::Text(joined_msg.clone())));
        }
    }

    fn start(&mut self, conn: ConnId, code: &str, me: PeerId, match_id: u64) {
        let Some(room) = self.rooms.get_mut(code) else {
            return;
        };
        if room.host != me {
            return self.send_error(conn, "not_host", false);
        }
        if room.match_id.is_some() {
            return self.send_error(conn, "already_starting", false);
        }
        room.match_id = Some(match_id);
        let members: Vec<RoomMember> = room.members.iter().map(|(_, m)| m.clone()).collect();
        let text = to_text(&ServerFrame::Starting { match_id, members });
        let all: Vec<ConnId> = room.members.iter().map(|(id, _)| *id).collect();
        for id in all {
            self.out.push((id, Out::Text(text.clone())));
        }
    }

    fn free_code(&mut self) -> Option<String> {
        if self.rooms.len() >= MAX_ROOMS {
            return None;
        }
        (0..CODE_TRIES)
            .map(|_| code_from_random((self.random)()))
            .find(|code| !self.rooms.contains_key(code))
    }

    fn send_error(&mut self, conn: ConnId, reason: &str, fatal: bool) {
        let reason = reason.to_string();
        self.out.push((
            conn,
            Out::Text(to_text(&ServerFrame::Error { reason, fatal })),
        ));
    }

    fn fatal(&mut self, conn: ConnId, reason: &str, now_ms: u64) {
        self.send_error(conn, reason, true);
        self.out.push((conn, Out::Close));
        self.closed(conn, now_ms);
    }
}

impl Conn {
    fn new(intent: Intent, from: Option<String>, opened_ms: u64) -> Self {
        Self {
            intent,
            from,
            opened_ms,
            joined: None,
            sent: VecDeque::new(),
        }
    }
}

impl Room {
    fn new(game: String, max_slots: u8, now_ms: u64) -> Self {
        Self {
            game,
            max_slots,
            host: PeerId(1),
            members: Vec::new(),
            next_id: 1,
            created_ms: now_ms,
            emptied_ms: None,
            match_id: None,
            creator: None,
        }
    }
}
