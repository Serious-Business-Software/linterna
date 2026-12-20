//! Online play in the browser (OP-9): the event queue a browser WebSocket's callbacks feed, the room URLs of any
//! provider, the checks `start_online` makes and the JSON `online_status` reports; on wasm32 the `BrowserSocket`,
//! `BrowserLobby` and the online loop itself.

use game::Game;
use netplay::lobby::frames::{name_ok, normalize_code};
use netplay::lobby::{RoomTarget, SocketEvent};
use netplay::online::{OnlineMatch, OnlinePhase};
use netplay::{SlotInput, local_slots};
use runtime::game_keys::GameKeys;
use std::cell::RefCell;
use std::collections::VecDeque;

#[cfg(target_arch = "wasm32")]
mod browser;
/// The online loop; only Pong plays online, so a build without it has none.
#[cfg(all(target_arch = "wasm32", feature = "pong"))]
pub(crate) mod play;
#[cfg(target_arch = "wasm32")]
pub use browser::{BrowserLobby, BrowserSocket};

/// Events held between two polls; a hidden tab that stops frames stops polling, and past this datagrams are dropped
/// (the match then recovers through retransmission, or ends by the 10-second rule or a desync, never silently).
pub const MAX_QUEUED_EVENTS: usize = 4096;
/// The largest message a page accepts from the relay: the protocol's 16 KiB text limit (relay frames are far smaller).
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024;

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
    /// frame past it closes the queue instead, since a lost room frame would leave the room client wrong. A message
    /// over [`MAX_MESSAGE_BYTES`] is handled as [`SocketQueue::too_big`].
    pub fn push(&mut self, event: SocketEvent) {
        if self.closed {
            return;
        }
        let full = self.events.len() >= MAX_QUEUED_EVENTS;
        match event {
            SocketEvent::Binary(b) if b.len() > MAX_MESSAGE_BYTES => self.too_big(false),
            SocketEvent::Text(t) if t.len() > MAX_MESSAGE_BYTES => self.too_big(true),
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

    /// The relay sent a message over [`MAX_MESSAGE_BYTES`], which no honest relay does: a datagram is dropped and
    /// counted, and a text frame closes the queue. The browser's callback reports it before copying the message.
    pub fn too_big(&mut self, text: bool) {
        if self.closed {
            return;
        }
        if text {
            self.closed = true;
            let reason = "the relay sent a message over 16 KiB".to_string();
            self.events.push_back(SocketEvent::Closed(reason));
        } else {
            self.dropped += 1;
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

/// Whether this build plays `game` online (only the engine's Pong in OP).
pub fn plays_online(game: &str) -> bool {
    cfg!(feature = "pong") && game == "pong"
}

/// Hosting a room, or joining one by its (normalized) code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnlineAction {
    Host,
    Join(String),
}

/// A checked `start_online` request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineStart {
    pub game: String,
    pub lobby_url: String,
    pub name: String,
    pub action: OnlineAction,
}

/// Checks `start_online`'s arguments before anything connects: a game this build plays online, a `ws://` or
/// `wss://` relay, a name the protocol accepts, and `action` `"host"`, or `"join"` with a well-formed code.
pub fn plan_start(
    game: &str,
    lobby_url: &str,
    name: &str,
    action: &str,
    code: &str,
) -> Result<OnlineStart, String> {
    if !plays_online(game) {
        return Err(format!(
            "{game} does not play online in this build (try: pong)"
        ));
    }
    if !(lobby_url.starts_with("ws://") || lobby_url.starts_with("wss://")) {
        return Err(format!(
            "the relay must be a ws:// or wss:// URL, not {lobby_url:?}"
        ));
    }
    if !name_ok(name) {
        return Err("a name is 1 to 24 characters with no control characters".into());
    }
    let action = match action {
        "host" => OnlineAction::Host,
        "join" => OnlineAction::Join(
            normalize_code(code)
                .ok_or_else(|| format!("{code:?} is not a join code (6 letters and digits)"))?,
        ),
        other => {
            return Err(format!(
                "action must be \"host\" or \"join\", not {other:?}"
            ));
        }
    };
    let (game, lobby_url, name) = (game.to_string(), lobby_url.to_string(), name.to_string());
    Ok(OnlineStart {
        game,
        lobby_url,
        name,
        action,
    })
}

/// This member's slot inputs: W/S or the arrows (and the rest of either player's keys) all drive the one slot this
/// member owns, as in the desktop `linterna online` window.
pub fn online_inputs(keys: &GameKeys, owned_mask: u8) -> Vec<SlotInput> {
    let mut inputs = keys.inputs();
    let p2 = inputs.players[1];
    for axis in 0..2 {
        if inputs.players[0].axis[axis] == 0 {
            inputs.players[0].axis[axis] = p2.axis[axis];
        }
    }
    inputs.players[0].buttons |= p2.buttons;
    inputs.players[1] = Default::default();
    local_slots(&inputs, owned_mask)
        .into_iter()
        .flatten()
        .collect()
}

/// What the page shows about the online match; `phase` is `None` before a start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnlineView {
    pub phase: Option<OnlinePhase>,
    pub tick: Option<u32>,
    pub confirmed: Option<u32>,
    pub rtt_ms: Option<u32>,
    pub delay: Option<u8>,
    pub rollback_depth: u32,
}

/// The view of a running match.
pub fn view_of<G: Game>(m: &OnlineMatch<G>) -> OnlineView {
    let status = m.status();
    let ticks = m.ticks();
    OnlineView {
        phase: Some(m.phase().clone()),
        tick: ticks.map(|(t, _)| t),
        confirmed: ticks.and_then(|(_, c)| c),
        rtt_ms: status
            .as_ref()
            .and_then(|s| s.links.values().find_map(|l| l.rtt_ms)),
        delay: status.as_ref().and_then(|s| s.input_delay),
        rollback_depth: status.map_or(0, |s| s.last_rollback_depth),
    }
}

/// `{"phase", "code", "tick", "confirmed", "rtt_ms", "delay", "rollback_depth", "ended"}`: `phase` is `idle`,
/// `connecting`, `waiting` (with the `code` to read out), `playing` or `ended` (with the reason in `ended`).
pub fn status_json(view: &OnlineView) -> String {
    let (phase, code, ended) = match &view.phase {
        None => ("idle", None, None),
        Some(OnlinePhase::Connecting) => ("connecting", None, None),
        Some(OnlinePhase::Waiting { code }) => ("waiting", Some(code.clone()), None),
        Some(OnlinePhase::Playing) => ("playing", None, None),
        Some(OnlinePhase::Ended(why)) => ("ended", None, Some(why.clone())),
    };
    serde_json::json!({
        "phase": phase,
        "code": code,
        "tick": view.tick,
        "confirmed": view.confirmed,
        "rtt_ms": view.rtt_ms,
        "delay": view.delay,
        "rollback_depth": view.rollback_depth,
        "ended": ended,
    })
    .to_string()
}

thread_local! {
    /// The view the online loop last wrote; the browser is single threaded.
    static VIEW: RefCell<OnlineView> = RefCell::new(OnlineView::default());
}

/// The page's online status as [`status_json`].
pub fn online_status() -> String {
    VIEW.with(|v| status_json(&v.borrow()))
}

#[cfg(all(target_arch = "wasm32", feature = "pong"))]
pub(crate) fn set_view(view: OnlineView) {
    VIEW.with(|v| *v.borrow_mut() = view);
}
