//! The provider-agnostic client seam (`LobbySocket`, `LobbyProvider`) and the sans-IO room client, which checks every
//! server frame before trusting it (rules 28, 33, 36).

use crate::PeerId;
use crate::lobby::frames::{
    ClientFrame, MAX_ROOM_SLOTS, RELAY_PROTOCOL, ServerFrame, decode_relay, member_ok,
    parse_server, roster_ok, to_text,
};
use crate::peer::{LinkCaps, RoomMember};
use crate::transport::LinkEvent;
use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;

/// What happened on a [`LobbySocket`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketEvent {
    Open,
    Text(String),
    Binary(Vec<u8>),
    Closed(String),
}

/// One member's connection to a relay provider. Non-blocking; polled.
pub trait LobbySocket {
    fn send_text(&mut self, text: &str);
    fn send_binary(&mut self, bytes: &[u8]);
    /// Everything that happened since the last call, in order.
    fn poll(&mut self, out: &mut Vec<SocketEvent>);
    fn close(&mut self);
}

/// Whether a connection creates a room or joins one by code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomTarget {
    Create,
    /// The code as the player typed it; the provider puts it in the path.
    Join(String),
}

/// Where rooms come from: the provider-agnostic seam (an in-process server, a URL of any provider, the browser).
pub trait LobbyProvider {
    fn connect(&mut self, target: &RoomTarget) -> Result<Box<dyn LobbySocket>, String>;
}

/// What the room client reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomEvent {
    Joined {
        me: PeerId,
        host: PeerId,
        code: String,
        members: Vec<RoomMember>,
    },
    MemberJoined(RoomMember),
    MemberLeft(PeerId),
    Starting {
        match_id: u64,
        members: Vec<RoomMember>,
    },
    Error {
        reason: String,
        fatal: bool,
    },
    Closed(String),
}

/// Datagrams held for the match before anyone reads them; more are dropped.
const MAX_INBOX: usize = 1024;

/// The state one [`RoomConnection`] shares with its [`RelayTransport`](super::RelayTransport).
pub(super) struct Shared {
    pub(super) socket: Box<dyn LobbySocket>,
    hello: String,
    pub(super) me: Option<PeerId>,
    host: Option<PeerId>,
    members: BTreeSet<PeerId>,
    started: bool,
    pub(super) closed: bool,
    events: Vec<RoomEvent>,
    pub(super) links: Vec<LinkEvent>,
    pub(super) inbox: VecDeque<(PeerId, Vec<u8>)>,
    pub(super) oversize_refused: u64,
    pub(super) malformed: u64,
}

impl Shared {
    /// Reads the socket. Stops at the first failure: nothing a server sends after that is believed.
    pub(super) fn pump(&mut self) {
        let mut got = Vec::new();
        self.socket.poll(&mut got);
        for event in got {
            if self.closed {
                return;
            }
            match event {
                SocketEvent::Open => self.socket.send_text(&self.hello),
                SocketEvent::Text(text) => match parse_server(&text) {
                    Ok(frame) => self.on_frame(frame),
                    Err(e) => self.fail(format!("bad server frame: {e:?}")),
                },
                SocketEvent::Binary(bytes) => match decode_relay(&bytes) {
                    Ok((from, data)) if self.is_member(PeerId(from)) => {
                        if self.inbox.len() < MAX_INBOX {
                            self.inbox.push_back((PeerId(from), data.to_vec()));
                        }
                    }
                    _ => self.malformed += 1,
                },
                SocketEvent::Closed(reason) => self.fail(reason),
            }
        }
    }

    /// A sender the server may stamp: another member of the room, never a group id or this member (rule 36a).
    fn is_member(&self, peer: PeerId) -> bool {
        self.me.is_some_and(|me| me != peer) && self.members.contains(&peer)
    }

    fn on_frame(&mut self, frame: ServerFrame) {
        if let Err(why) = self.check(&frame) {
            return self.fail(format!("bad server frame: {why}"));
        }
        match frame {
            ServerFrame::Joined {
                me,
                host,
                code,
                members,
                ..
            } => {
                (self.me, self.host) = (Some(me), Some(host));
                self.members = members.iter().map(|m| m.peer).collect();
                let others = members.iter().filter(|m| m.peer != me);
                self.links.extend(others.map(|m| LinkEvent::Up(m.peer)));
                self.events.push(RoomEvent::Joined {
                    me,
                    host,
                    code,
                    members,
                });
            }
            ServerFrame::MemberJoined { member } => {
                self.members.insert(member.peer);
                self.links.push(LinkEvent::Up(member.peer));
                self.events.push(RoomEvent::MemberJoined(member));
            }
            ServerFrame::MemberLeft { peer } => {
                self.members.remove(&peer);
                self.links.push(LinkEvent::Down(peer));
                self.events.push(RoomEvent::MemberLeft(peer));
            }
            ServerFrame::Starting { match_id, members } => {
                // The match's link history starts here, so a member leaving later in this same batch still reaches
                // it as `Down` (anything earlier is replaced by `Up` for the starting roster).
                self.started = true;
                self.links.clear();
                let me = self.me;
                let others = members.iter().filter(|m| Some(m.peer) != me);
                self.links.extend(others.map(|m| LinkEvent::Up(m.peer)));
                self.events.push(RoomEvent::Starting { match_id, members });
            }
            ServerFrame::Error { reason, fatal } => {
                self.events.push(RoomEvent::Error {
                    reason: reason.clone(),
                    fatal,
                });
                if fatal {
                    self.fail(reason);
                }
            }
        }
    }

    /// Server frames are untrusted too (rule 36): members are valid and never repeated, `joined` and `starting`
    /// come once each, and `starting` names exactly the members this client knows, host and self included.
    fn check(&self, frame: &ServerFrame) -> Result<(), &'static str> {
        let list_ok = roster_ok;
        let has = |members: &[RoomMember], p: PeerId| members.iter().any(|m| m.peer == p);
        let ok = match frame {
            ServerFrame::Joined {
                me, host, members, ..
            } => self.me.is_none() && list_ok(members) && has(members, *me) && has(members, *host),
            ServerFrame::MemberJoined { member } => {
                self.me.is_some()
                    && !self.started
                    && member_ok(member)
                    && !self.members.contains(&member.peer)
                    && self.members.len() < usize::from(MAX_ROOM_SLOTS)
            }
            ServerFrame::Starting { members, .. } => {
                let ids: BTreeSet<PeerId> = members.iter().map(|m| m.peer).collect();
                !self.started
                    && list_ok(members)
                    && ids == self.members
                    && self.host.is_some_and(|h| ids.contains(&h))
            }
            ServerFrame::MemberLeft { peer } => {
                self.me.is_some_and(|me| me != *peer) && self.members.contains(peer)
            }
            ServerFrame::Error { .. } => true,
        };
        if ok {
            Ok(())
        } else {
            Err("inconsistent room membership")
        }
    }

    fn fail(&mut self, reason: String) {
        if !self.closed {
            self.closed = true;
            self.socket.close();
            self.links.push(LinkEvent::Failed(reason.clone()));
            self.events.push(RoomEvent::Closed(reason));
        }
    }
}

/// The sans-IO room client over one [`LobbySocket`]: sends `hello` when the socket opens and turns server frames into
/// [`RoomEvent`]s.
pub struct RoomConnection {
    pub(super) shared: Rc<RefCell<Shared>>,
}

impl RoomConnection {
    /// Connects through `provider` and introduces this member as `name` wanting `slots` player slots of `game`.
    pub fn connect(
        provider: &mut dyn LobbyProvider,
        target: &RoomTarget,
        game: &str,
        name: &str,
        (slots, max_slots): (u8, u8),
    ) -> Result<Self, String> {
        let socket = provider.connect(target)?;
        let hello = to_text(&ClientFrame::Hello {
            protocol: RELAY_PROTOCOL,
            game: game.into(),
            name: name.into(),
            slots,
            max_slots,
            links: LinkCaps::RELAY_ONLY,
        });
        let shared = Shared {
            socket,
            hello,
            me: None,
            host: None,
            members: BTreeSet::new(),
            started: false,
            closed: false,
            events: Vec::new(),
            links: Vec::new(),
            inbox: VecDeque::new(),
            oversize_refused: 0,
            malformed: 0,
        };
        Ok(Self {
            shared: Rc::new(RefCell::new(shared)),
        })
    }

    /// Reads the socket and returns the room events since the last call.
    pub fn poll(&mut self) -> Vec<RoomEvent> {
        let mut s = self.shared.borrow_mut();
        s.pump();
        std::mem::take(&mut s.events)
    }

    /// The host starts the match: every member then gets [`RoomEvent::Starting`].
    pub fn start(&mut self, match_id: u64) {
        let mut s = self.shared.borrow_mut();
        if !s.closed {
            s.socket
                .send_text(&to_text(&ClientFrame::Start { match_id }));
        }
    }

    /// This member's id once joined.
    pub fn me(&self) -> Option<PeerId> {
        self.shared.borrow().me
    }

    /// Closes the socket.
    pub fn close(&mut self) {
        self.shared
            .borrow_mut()
            .fail("closed by this member".into());
    }
}
