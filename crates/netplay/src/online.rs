//! `OnlineMatch`: one member of a two-to-four player match through a relay, from the room to the end, behind one
//! `frame` call (a stand-in for the contract's `NetSession` until RN-18; it has no drops, joins or spectators).

use crate::clock::OwedTicks;
use crate::links::Links;
use crate::lobby::{LobbyProvider, RoomConnection, RoomEvent, RoomTarget};
use crate::peer::{Peer, RoomMember, Update};
use crate::start::{DEFAULT_PREDICTION, DelayPolicy};
use crate::{PeerId, SlotInput};
use game::Game;
use std::collections::BTreeMap;

mod play;

/// How long a member may be unreachable before the match ends (there is no drop protocol before RN-15).
pub const OPPONENT_GONE_MS: u64 = 10_000;

/// What the host of a match brings; a joiner's `config` and `seed` are not used (rule 2).
pub struct OnlineOptions {
    pub name: String,
    pub config: serde_json::Value,
    pub seed: u32,
    pub delay: DelayPolicy,
    /// Unpredictable 64-bit values: the match id and rejoin tokens.
    pub random: Box<dyn FnMut() -> u64>,
}

/// Where a member is, for the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnlinePhase {
    Connecting,
    /// In the room, waiting for players; `code` is what the others type.
    Waiting {
        code: String,
    },
    Playing,
    Ended(String),
}

/// One member of an online match.
pub struct OnlineMatch<G: Game> {
    client: RoomConnection,
    opts: Option<OnlineOptions>,
    is_host: bool,
    me: PeerId,
    host: PeerId,
    members: Vec<RoomMember>,
    start_sent: bool,
    peer: Option<Peer<G>>,
    links: Links,
    clock: OwedTicks,
    prediction_set: bool,
    stalled: bool,
    phase: OnlinePhase,
    down_since: BTreeMap<PeerId, u64>,
}

impl<G: Game> OnlineMatch<G> {
    /// Creates a room and hosts its match, which starts by itself once `G::NETPLAY.min_players()` players are in.
    pub fn host(provider: &mut dyn LobbyProvider, opts: OnlineOptions) -> Result<Self, String> {
        serde_json::from_value::<G::Config>(opts.config.clone())
            .map_err(|e| format!("invalid {} config: {e}", G::NAME))?;
        Self::open(provider, &RoomTarget::Create, opts, true)
    }

    /// Joins the room with `code` as a player.
    pub fn join(
        provider: &mut dyn LobbyProvider,
        code: &str,
        opts: OnlineOptions,
    ) -> Result<Self, String> {
        Self::open(provider, &RoomTarget::Join(code.into()), opts, false)
    }

    fn open(
        provider: &mut dyn LobbyProvider,
        target: &RoomTarget,
        opts: OnlineOptions,
        is_host: bool,
    ) -> Result<Self, String> {
        if !G::NETPLAY.is_on() {
            return Err(format!("{} does not play online", G::NAME));
        }
        let slots = (1, G::NETPLAY.max_players());
        let client = RoomConnection::connect(provider, target, G::NAME, &opts.name, slots)?;
        Ok(Self {
            client,
            opts: Some(opts),
            is_host,
            me: PeerId(0),
            host: PeerId(0),
            members: Vec::new(),
            start_sent: false,
            peer: None,
            links: Links::new(),
            clock: OwedTicks::new(G::TICK_RATE, DEFAULT_PREDICTION),
            prediction_set: false,
            stalled: false,
            phase: OnlinePhase::Connecting,
            down_since: BTreeMap::new(),
        })
    }

    /// One frame: reads the relay, runs the due ticks with `sample` giving this member's slot inputs for each new
    /// tick (rule 4), and sends. `now_ms` is the caller's clock; `elapsed_ns` the time since the last frame.
    pub fn frame(
        &mut self,
        now_ms: u64,
        elapsed_ns: u64,
        sample: &mut dyn FnMut(&G::State) -> Vec<SlotInput>,
    ) -> Update {
        if matches!(self.phase, OnlinePhase::Ended(_)) {
            return Update::default();
        }
        for event in self.client.poll() {
            self.on_room_event(event);
        }
        self.play(now_ms, elapsed_ns, sample)
    }

    fn on_room_event(&mut self, event: RoomEvent) {
        match event {
            RoomEvent::Joined {
                me,
                host,
                code,
                members,
            } => {
                (self.me, self.host, self.members) = (me, host, members);
                self.phase = OnlinePhase::Waiting { code };
                if self.is_host != (host == me) {
                    self.end("the relay named the wrong host".into());
                }
            }
            RoomEvent::MemberJoined(m) => self.members.push(m),
            RoomEvent::MemberLeft(p) => {
                self.members.retain(|m| m.peer != p);
                let before_start = matches!(self.phase, OnlinePhase::Waiting { .. });
                if p == self.host && before_start {
                    self.end("the host left before the match started".into());
                }
            }
            RoomEvent::Starting { match_id, members }
                if matches!(self.phase, OnlinePhase::Waiting { .. }) =>
            {
                let slots: u32 = members.iter().map(|m| u32::from(m.slots)).sum();
                if slots < u32::from(G::NETPLAY.min_players()) {
                    return self.end("the other player left before the start".into());
                }
                self.begin(match_id, members);
            }
            RoomEvent::Closed(reason) | RoomEvent::Error { reason, .. } => self.end(reason),
            RoomEvent::Starting { .. } => {}
        }
        let slots: u32 = self.members.iter().map(|m| u32::from(m.slots)).sum();
        let ready = slots >= u32::from(G::NETPLAY.min_players())
            && slots <= u32::from(G::NETPLAY.max_players());
        let waiting = matches!(self.phase, OnlinePhase::Waiting { .. });
        if self.is_host
            && ready
            && !self.start_sent
            && waiting
            && let Some(opts) = self.opts.as_mut()
        {
            self.start_sent = true;
            self.client.start((opts.random)());
        }
    }

    fn end(&mut self, reason: String) {
        if !matches!(self.phase, OnlinePhase::Ended(_)) {
            self.client.close();
            self.phase = OnlinePhase::Ended(reason);
        }
    }

    /// Where this member is.
    pub fn phase(&self) -> &OnlinePhase {
        &self.phase
    }

    /// This member's id in the room (0 until joined).
    pub fn me(&self) -> PeerId {
        self.me
    }

    /// Leaves the match and closes the connection.
    pub fn leave(&mut self) {
        self.end("left".into());
    }
}

impl<G: Game> Drop for OnlineMatch<G> {
    fn drop(&mut self) {
        self.client.close();
    }
}
