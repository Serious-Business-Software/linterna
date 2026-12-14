# Linterna rollback netcode contract (RN)

## Purpose and scope

Give every deterministic Linterna game online multiplayer without networking code in the game. A game declares how many players it takes; the engine does the rest: a room to meet in, a transport that works in the browser and natively, input exchange with input delay and prediction, rollback and re-simulation when a prediction was wrong, time synchronization, desync detection with a bug report, replays of online matches, spectators, disconnects, rejoin and late join. This is GGPO-style peer-to-peer rollback: every peer runs the whole simulation and only inputs cross the network.

The contract covers: what a game declares and the few additive changes to `Inputs`; the session model (peers, player slots, input delay, prediction window, confirmation, the rollback timeline and its cost limits); the deterministic merge of peers' inputs into one `Inputs` per tick; the wire protocol and its versioning; the `Transport` trait and its first adapters (in-memory loopback, native UDP, a WebSocket relay for the browser and native, and WebRTC data channels in the browser); the lobby (rooms, join codes, signaling, relay) as a provider-agnostic service with a memory adapter, an in-repo development server and a Cloudflare adapter; desync detection by state hash and what happens on desync; replays of online matches; spectators; disconnect, rejoin and late join; host UI and pause semantics; presentation of events under rollback; cheating limits; performance budgets and how they are measured; a deterministic network simulator and the conformance suites that run all of this headless in the gate.

Outside this contract: server-authoritative netcode and dedicated game servers; more than four players (`Inputs` has four slots); per-player simultaneous menus (the UI toolkit is shared, UI contract scope); voice and text chat; accounts, friends lists, ranked matchmaking by skill, and anti-cheat; native WebRTC (direct native-to-browser peer links; queued as RN-F, needing its own dependency approval; v1 cross-play between native and browser goes through the relay); netplay of games wrapped in `Shell<G>` (decision 9); saving and resuming an online match.

## Current path (checked 2026-12-14 on `develop` e61c07a3)

- A game is a pure tick: `Game::tick(state, inputs, ctx)` over `Game::State: Clone + Serialize`, fixed-point only, randomness from `TickCtx::new(seed, tick)` ([game](../../../crates/game/src/lib.rs), [ctx](../../../crates/game/src/ctx.rs)). Cloning the state is a complete, exact checkpoint: physics keeps its full backend state in `State: Clone` and is rollback-tested (physics contract, P-0 `rollback_preserves_contacts_sleep_and_sensor_history`; SB-7 `stream_checkpoints_roll_back_identically`).
- `Inputs` ([input](../../../crates/game/src/input.rs)) is `Copy`: four `PlayerInput` slots (axis `[i8; 2]`, `buttons: u16`, bits 14 and 15 on player one are the recorded lifecycle `BACKGROUNDED` and `RESUMED`), one optional `MouseInput` (not per player), the per-player `aim` array (I-0) and one optional `UiAction` (U-1), each additive field omitted from JSON when empty. Three `Inputs` literals list every field (checked 2026-12-14 by a scan for literals without a top-level `..`): `Inputs::clamped` (`crates/game/src/input.rs:198`), `LiveInput::sample` (`crates/runtime/src/input/live.rs:132`), and the frozen test `crates/runtime/tests/input_coordinator_contract.rs:119`, which U0-1 already edited for `ui` with `--allow-protected-edits`; RN-1 does the same for `net`. Every other literal uses struct update syntax.
- `Session<G>` ([session](../../../crates/game/src/session.rs)) steps, clamps inputs, checks a UI action against the pre-tick tree (UI contract rule 3), records inputs, hashes and events, keeps at most 64 snapshots with a doubling interval, and seeks by re-running. It is built for record and seek, not for a per-tick rollback ring: its snapshot thinning and its truncate-on-step-after-seek make it the wrong core for rollback, but its replay format is exactly what an online match should record.
- `GameReplay` ([replay](../../../crates/game/src/replay.rs)) version 1 (no launch context) or 2 (with one); `verify::<G>` re-runs from config and seed and reports the first tick whose hash or events differ. The `replay` crate is the older scenario replay of the benchmark simulator and is not involved.
- Hosts: the desktop and iOS runner `GameRunner` ([game runner](../../../crates/runtime/src/game_runner.rs)) and the web `Player` ([player](../../../crates/web/src/player.rs)) step only through `LiveSession` ([live](../../../crates/runtime/src/launch/live.rs), E4 rule 17), driven by `TickClock` ([clock](../../../crates/runtime/src/clock.rs)), which drops due ticks past its cap (time dilation). Local input comes from the named-binding resolver (I-1 to I-8) for up to four local players; the UI resolver turns pointer and navigation into one recorded `UiAction` per tick (UI contract rules 10 and 12) against the current state's tree.
- Event consumers in the runners: audio cues, rumble, the progress keeper (achievements and scores), save and load requests (SV), the profile write (E4 `PROFILE`), session cycling (`END_SESSION`), toasts and captions. All read `session.events()` after each step.
- Provider-agnostic services already follow one pattern: `cloud_saves::CloudBackend` is an engine-owned trait with a memory adapter, a folder adapter, an HTTP adapter (`cloud_http`, over `ureq` with rustls) and a conformance suite any backend runs; the reference server is a Cloudflare Worker in the private `linterna-cloud` repository, specified by [cloud-protocol](../../cloud-protocol.md).
- Approved crates (`xtask/src/gate/checks/static_checks.rs` `APPROVED`) include `serde`, `serde_json`, `thiserror`, `web-sys`, `wasm-bindgen`, `wasm-bindgen-futures`, `web-time`, `ureq`, `tokio` and `rmcp`; `proptest` is dev-only. No WebSocket or WebRTC crate is approved. `web-sys` features are not checked by the gate (it checks crate names), so new `web-sys` features need no approval step. Tests may bind `127.0.0.1` sockets (as `crates/cloud_http/tests/support` does).
- Prior art: GGPO (input delay plus speculative execution, frame-advantage time sync, a sync-test mode that rolls back every frame to catch save and load bugs) and its Rust port GGRS. Linterna builds its own rather than adopting GGRS (decision 1).

## Crate ownership

| Crate | Owns | New dependencies |
| --- | --- | --- |
| `game` | `game::net`: `NetInputs` (the additive `Inputs::net` field), `Netplay` (the game's declaration), `Game::NETPLAY`; `Inputs::connected`, `Inputs::pointer`, `Inputs::ui_player`; `game::session::prepare_inputs`, the one function `Session::step` and the timeline use to clamp a tick's inputs and pick its UI action (rule 9) | none |
| `netplay` (new, `--allow-new-member netplay`) | Everything that is pure and I/O-free: `SlotInput`, the merge and prediction rules, `Timeline<G>` (the rollback core), `sync_test`, the wire codec, the reliable channel, the sans-IO `Peer` state machine (handshake, input exchange, time sync, checksums, drops, joins, spectators), the `Transport` and `Lobby` traits, `Loopback` and `MemoryLobby`, the deterministic network simulator `SimNet` with its virtual clock, `netplay::conformance` (library code), the `NetplayRecord` sidecar. No clock reads, no sockets, no threads: time is an input | none (`game`, `fixed`, `serde`, `serde_json`, `thiserror`; `proptest` dev-only) |
| `netplay_native` (new, `--allow-new-member netplay_native`) | `UdpTransport` over `std::net::UdpSocket`; `RoomClient` (the lobby protocol and the relay over one WebSocket) on `tungstenite`; `devserver`: an in-process lobby and relay server for tests and local play | `tungstenite` (RN-22 approval, merged first) with `rustls-tls-webpki-roots`, sharing `ureq`'s rustls and the `webpki-roots` license exception from SV-12 |
| `runtime` | `runtime::netplay`: `NetSession<G>` (the one stepping type an online runner uses, as `LiveSession` is for offline), `NetClock`, presentation-event dedupe, the host's netplay status for overlays, the desync bug report; `GameRunner` wiring; the host lobby panel | none |
| `web` | `FrameStep` (the player's per-frame stepping, sampling and event routing, moved out of the wasm-only `Player` so native tests drive it, RN-21a), `WsRelay` and `RtcTransport` over `web-sys` (`WebSocket`, `RtcPeerConnection`, `RtcDataChannel` and their event types; new `web-sys` features only), the JavaScript entry `start_online`, `Player` wiring | none |
| `linterna` | `Play::online`, the `netplay` feature, re-exports | none |
| `app` | `linterna netplay-server` (runs `netplay_native::devserver`) and `linterna netplay-bench <game>` (rule 49), as subcommands in `crates/app/src/cli.rs` | none |
| `xtask` | `tungstenite` in `APPROVED` (RN-22), `netplay` in `FLOAT_FREE_CRATES` (RN-7) | none |
| `linterna-cloud` (private repository, outside this workspace) | The Cloudflare adapter: a Worker plus one Durable Object per room speaking `docs/netplay-protocol.md`, and the TURN credential endpoint | Cloudflare's own tooling there |

## Glossary

- **Peer**: one running copy of the game in a match. A peer owns one or more **player slots** (0 to 3); one peer may hold two local players (couch plus online).
- **Spectator**: a connected copy that owns no slot and never sends inputs.
- **Member** and **watcher**: in the protocol rules, a **member** is a peer that currently owns at least one slot (it sends inputs, answers drop queries and is counted in acknowledgements); a **watcher** is a spectator or a joiner before its join tick (rule 16). The match host sends every roster change to watchers as well as members. Room membership in the lobby is a separate notion and is called that.
- **Tick `t`**: the tick whose inputs are applied to the state after `t` ticks, as in `Session` (`inputs[t]`, `hashes[t]` is the hash after it).
- **Input delay `D`**: a peer's local input sampled during frame `f` is scheduled for tick `current + D`.
- **Confirmed tick**: a tick whose inputs from every slot (and its presence) are known. The **confirmed frontier** `C` is the highest tick such that every tick `<= C` is confirmed (`C = -1`, written `None`, before any).
- **Prediction window `P`**: the most ticks the simulation may run past the confirmed frontier (`current - (C + 1) <= P`).
- **Rollback**: restoring the state before the first tick whose prediction was wrong and re-simulating to the current tick.
- **Match**: one online session from its start message to its end; it has a random 64-bit **match id**.

## Contract seam

Signatures omit visibility, derives and bodies unless they matter.

### `game::net` (game-facing)

```rust
/// How a game takes part in online play. The default, `Netplay::OFF`, keeps hosts from offering it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Netplay {
    /// Fewest and most players in a match, each 1..=4, min <= max. A match starts with at least `min` slots taken.
    min_players: u8,
    max_players: u8,
    /// Whether a new player may take a free slot in a running match (late join). Rejoining one's own slot after a
    /// drop is always allowed while the match runs.
    drop_in: bool,
    /// Whether spectators may watch.
    spectators: bool,
}
impl Netplay {
    const OFF: Netplay;                               // max_players 0: hosts never offer online play
    const fn players(min: u8, max: u8) -> Netplay;    // drop_in false, spectators true
    const fn drop_in(self, on: bool) -> Netplay;
    const fn spectators(self, on: bool) -> Netplay;
    fn is_on(self) -> bool;                           // max_players > 0
}

/// What the engine adds to a tick's inputs in an online match. `None` in every local session, so every existing
/// replay, save and agent input reads and writes unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
struct NetInputs {
    /// Bit `s` set when slot `s` is taken by a connected player on this tick (rule 14).
    present: u8,
    /// The slot whose peer issued this tick's `Inputs::ui` (rule 9); 0 when there is none.
    ui_player: u8,
    /// Each slot's pointer, in the game's `mouse_space`, from that slot's peer (rule 9).
    #[serde(skip_serializing_if = "no_pointers")]
    pointers: [Option<MouseInput>; 4],
}

// Additions to existing items:
struct Inputs { /* players, mouse, aim, ui unchanged */
    #[serde(default, skip_serializing_if = "Option::is_none")]
    net: Option<NetInputs>,
}
impl Inputs {
    /// Whether slot `s` has a connected player. Always true for every slot in a local session (`net` is None).
    fn connected(&self, slot: usize) -> bool;
    /// Slot `s`'s pointer: `net.pointers[s]` online; `mouse` for slot 0 and `None` for the others locally.
    fn pointer(&self, slot: usize) -> Option<MouseInput>;
    /// The slot that issued `ui`: `net.ui_player` online, 0 locally.
    fn ui_player(&self) -> usize;
}
trait Game {
    /// Online play. Off by default; sessions, hashing and replays never read it.
    const NETPLAY: Netplay = Netplay::OFF;
    /// The config an online match uses, given the room host's config (rule 2). Identity by default; a game whose
    /// default config gives a slot to a bot or a local menu changes that here (Pong makes both sides human).
    fn online_config(config: Self::Config) -> Self::Config { config }
}
/// Clamps `inputs` (whose own `ui` is ignored), then checks `candidates` (slot, action) in the order given against
/// `UiTree::of::<G>(state)` (UI contract rule 3) and keeps the first that passes as `ui`, with its slot as
/// `net.ui_player` when `net` is present (rule 9). With none passing, `ui` is `None` and `ui_player` is 0.
/// Returns the inputs to run and record, and the rejection of the first candidate if it was rejected.
/// `Session::step` is rewritten to clamp first and call it with `c.ui.map(|a| (c.ui_player(), a))`, where `c` is the
/// clamped inputs, as its zero or one candidate, so it is unchanged in behavior for local sessions and re-checks a recorded online tick exactly.
fn prepare_inputs<G: Game>(state: &G::State, inputs: &Inputs, candidates: &[(usize, UiAction)]) -> (Inputs, Option<Rejection>);
```

`Inputs::clamped` also canonicalizes `net`: `present &= 0b1111`; a `ui_player` of 4 or more becomes 0, and becomes 0 when `ui` is `None`; every pointer is rebased (`MouseInput::clamped`). Because the UI check runs after clamping, `prepare_inputs` clears `ui_player` again when the check drops the action, so the recorded inputs are canonical and a replay re-clamped by `verify` reads the same `ui_player()` as the live run. A game written for one player and one mouse keeps working online for slot 0 because `mouse` is slot 0's pointer (rule 9).

That is the whole game-facing surface: a game sets `NETPLAY` and reads its slots as it already does. `Inputs::connected` matters only to a game that wants to react to a disconnect or a drop-in. A local host never produces `net`; an agent or a hand-written replay may supply one, and it is then an ordinary recorded input like any other field.

### `netplay` (engine-facing)

```rust
/// One slot's input for one tick, as a peer produces it and the wire carries it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SlotInput {
    player: PlayerInput,            // clamped; lifecycle bits 14 and 15 are always clear (rule 9)
    aim: Option<[i16; 2]>,          // canonical, as Inputs::clamped makes it
    pointer: Option<MouseInput>,    // clamped
    ui: Option<UiAction>,
}

/// Builds tick `t`'s `Inputs` from each slot's input and the presence mask (rule 9), with `ui` left `None`, and the
/// UI candidates of the present slots in slot order, which `prepare_inputs` then checks against the pre-tick state.
/// Pure.
fn merge(slots: &[SlotInput; 4], present: u8) -> (Inputs, Vec<(usize, UiAction)>);
/// The input a slot is predicted to have on the tick after `last` (rule 10). Pure.
fn predict(last: &SlotInput) -> SlotInput;

/// Who owns which slot. Fixed at the start and changed only at agreed ticks (rules 14 to 16).
struct Roster {
    slots: [Option<PeerId>; 4],
    /// Per slot, its presence changes in tick order: `(tick, true)` for a start or join, `(tick, false)` for a drop.
    changes: [Vec<(u32, bool)>; 4],
    epoch: u32,                  // rule 16a
    host: PeerId,                // the match host, the only member that changes the roster (rule 15)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct PeerId(u16);              // assigned by the lobby, unique in a room, never reused within a match; 0xFFFD..=0xFFFF are reserved for relay groups (rule 31)

/// The rollback core for one game: confirmed history plus a speculative ring. Pure and I/O-free.
struct Timeline<G: Game> { /* see rules 5 to 8 */ }
impl<G: Game> Timeline<G> {
    fn new(start: &MatchStart, local: u8 /* slot bits played here */) -> Result<Timeline<G>, NetError>;
    /// A timeline whose confirmed history starts at `tick` from a transferred state (rule 39).
    fn resumed(start: &MatchStart, local: u8, tick: u32, state: G::State) -> Result<Timeline<G>, NetError>;
    /// Spectators and joiners before their join (rules 34, 39): a confirmed tick's merged `Inputs` and the hash the
    /// sender has for it, appended in tick order to a queue of ticks not yet run.
    /// `inputs` are the recorded (checked, `prepare_inputs`-applied) inputs of that tick; `hash` is present on checksum
    /// ticks only (rule 34).
    fn push_confirmed(&mut self, tick: u32, inputs: Inputs, hash: Option<StateHash>) -> Result<(), NetError>;
    /// Runs up to `max` queued confirmed ticks, never predicting and outside `advance_to`'s `P + 1` cap; a hash
    /// that differs from the pushed one is `NetError::Desync`. Returns the ticks run.
    fn catch_up(&mut self, max: u32) -> Result<u32, NetError>;
    /// The join of rule 16: from `tick` on, the slots in `local` are played here and the timeline predicts and
    /// rolls back like any player's. Every tick before `tick` must be confirmed and run.
    fn take_slots(&mut self, local: u8, tick: u32) -> Result<(), NetError>;
    /// Records slot `s`'s input for tick `t`. A different input for a tick whose input is already known is `Conflict`.
    fn add_input(&mut self, slot: usize, tick: u32, input: SlotInput) -> Result<(), NetError>;
    /// Records an agreed roster change (rules 14 to 16), which takes effect at `tick`.
    fn set_present(&mut self, slot: usize, tick: u32, present: bool) -> Result<(), NetError>;
    /// Runs or re-runs ticks toward `target`: first the re-run of rule 7, then at most `P + 1` new ticks, never past
    /// `confirmed + P` (rules 5 to 7). Before each new tick `t` it calls `sample` with the state before `t` and
    /// records the result as the local slots' input for `t + D` (rule 4). Returns what it did.
    fn advance_to(&mut self, target: u32, sample: &mut dyn FnMut(&G::State) -> Vec<SlotInput>) -> Advance;
    fn current_tick(&self) -> u32;               // ticks the shown state has run
    fn confirmed(&self) -> Option<u32>;          // the confirmed frontier C
    fn state(&self) -> &G::State;                // the shown (speculative) state
    fn confirmed_hash(&self, tick: u32) -> Option<StateHash>;
    /// Events of ticks run by the last `advance_to`, each tagged with its tick and whether that tick is confirmed.
    fn take_events(&mut self) -> Vec<TickEventsAt>;
    /// Events of every tick newly confirmed since the last call, in tick order, whether the tick was confirmed by a
    /// re-run or confirmed later without one (its events then come from the ring, rule 5). Each confirmed tick's
    /// events appear here exactly once; this is what `NetFrame::confirmed` is built from (rule 42).
    fn take_confirmed_events(&mut self) -> Vec<TickEventsAt>;
    /// The confirmed history as a standard replay (rule 22); `None` for a resumed timeline, whose history is read
    /// with `history`.
    fn record(&self) -> Option<GameReplay>;
    /// The first confirmed tick held (0, or the resume tick) and the confirmed inputs and hashes from it.
    fn history(&self) -> (u32, &[Inputs], &[StateHash]);
    /// A `Session` holding the confirmed history, for bug reports and tools (re-simulates from tick 0).
    fn to_session(&self, snapshot_every: u32) -> Result<Session<G>, SessionError>;
    fn stats(&self) -> TimelineStats;            // ticks run, re-run, rollbacks, deepest rollback, stalls
}
struct Advance { ran: u32, reran: u32, rolled_back_from: Option<u32>, stalled: bool }

/// Runs `G` with forced rollbacks and checks every hash against a straight run (rule 8).
fn sync_test<G: Game>(config: serde_json::Value, seed: u32, ticks: u32, depth: u32, script: &InputScript) -> Result<(), SyncFailure>;

/// Routes each member's datagrams to the transport chosen for its link (rule 28). Transports are held once each
/// (several members may share the relay) with a map from `PeerId` to the transport's index and the member's role.
struct Links { /* transports: Vec<Box<dyn Transport>>, route: map PeerId -> (index, Role) */ }
impl Links {
    fn add(&mut self, peer: PeerId, role: Role, transport: LinkVia /* a new transport, or the index of one held */);
    fn set_role(&mut self, peer: PeerId, role: Role);   // a joiner becomes a player, a dropped player a watcher
    fn send(&mut self, to: PeerId, bytes: &[u8]);
    /// Each transport gets one `send_group` or, if it refuses, one `send` per member of the group it carries.
    fn send_group(&mut self, group: Group, bytes: &[u8]);
}

/// Unreliable, unordered datagrams to the other members of one match (rules 25 to 28). Non-blocking; polled.
/// The `PeerId` a transport reports for a datagram is authenticated by the transport (rule 36a).
trait Transport {
    /// At most `MAX_DATAGRAM` (1200) bytes. Never blocks; may drop. A larger datagram is not sent and is counted.
    fn send(&mut self, to: PeerId, bytes: &[u8]);
    /// Datagrams refused by `send` or `send_group` for being over `MAX_DATAGRAM`, since the transport opened.
    fn oversize_refused(&self) -> u64;
    /// One datagram to a group of the room's members (rule 31). A transport that cannot address groups returns
    /// false and `Links` sends to each member of the group on it instead. The relay sends one frame.
    fn send_group(&mut self, group: Group, bytes: &[u8]) -> bool { false }
    /// Every datagram that arrived since the last call, in arrival order. `now_ms` is the caller's clock.
    fn poll(&mut self, now_ms: u64, out: &mut Vec<(PeerId, Vec<u8>)>);
    /// Link changes since the last call: a peer became reachable, unreachable, or the transport failed.
    fn take_link_events(&mut self) -> Vec<LinkEvent>;
    /// What this transport is, for the status overlay and the record (`"loopback"`, `"udp"`, `"relay"`, `"webrtc"`).
    fn kind(&self) -> &'static str;
}
enum LinkEvent { Up(PeerId), Down(PeerId), Failed(String) }
enum Group { Members, Players, Spectators }       // every other member; other slot owners; spectators

/// Rooms, join codes, membership, signaling and the start of a match (rules 29 to 33). Non-blocking; polled.
trait Lobby {
    /// `info` names the game, its `Netplay` declaration, the host's display name and how many slots the host wants
    /// (1 to 4). The answer arrives as `LobbyEvent::Joined { me, host, code, members, match_id }`. Later room
    /// changes arrive as `LobbyEvent::MemberJoined { peer, name, slots, links }`, `MemberLeft { peer }`, `JoinFailed { full: bool, reason }` (the room refused this connection's `join_room`: `full` when it has too few free slots), `Ready`,
    /// `Starting { match_id, members: Vec<RoomMember> /* peer, name, slots wanted (0 = spectator), links */ }` and
    /// `Signal { from, blob }`.
    fn create_room(&mut self, info: &RoomInfo) -> Ticket;
    /// `slots`: how many player slots this member wants (a couch pair asks for 2); 0 joins as a spectator.
    /// `links`: the direct links this build can open (`LinkCaps`: bit 0 WebRTC, bit 1 UDP on the LAN); the relay is
    /// always available. Every member's caps travel in `Joined`, `MemberJoined` and `Starting`, so a `Connector`
    /// answers `Unavailable` at once for a pair with no direct link in common. `create_room`'s `RoomInfo` carries the
    /// host's caps the same way.
    fn join_room(&mut self, code: &str, name: &str, slots: u8, links: LinkCaps) -> Ticket;
    fn set_ready(&mut self, ready: bool);
    /// Only the room's host. Every member gets `LobbyEvent::Starting { match_id }`, which is the match id every
    /// datagram carries from then on (rule 25); later joiners get the running match's id in `Joined`.
    fn start(&mut self, match_id: u64);
    fn signal(&mut self, to: PeerId, blob: &[u8]);                       // WebRTC offers, answers and candidates
    fn leave(&mut self);
    /// Only the room's host: removes a member from the room (its connection is closed and its slots are free), used
    /// when the match drops it (rule 15), so a rejoin is never refused as "room full" by a lingering connection. A
    /// removed member may connect again with `join_room` on a new lobby connection.
    fn remove_member(&mut self, peer: PeerId);
    fn poll(&mut self, now_ms: u64) -> Vec<LobbyEvent>;
    /// The lobby's relay as a `Transport` that shares the lobby's connection, when it offers one. Called once per
    /// connection: after a reconnect (`join_room` again) it returns the new connection's relay.
    fn take_relay(&mut self) -> Option<Box<dyn Transport>>;
    /// ICE servers (STUN and TURN with short-lived credentials) for WebRTC, when the provider offers them.
    fn ice_servers(&self) -> Vec<IceServer>;
}

/// The sans-IO protocol engine for one member of one match (rules 17 to 37).
struct Peer<G: Game> { /* timeline, roster, link state, reliable channels, clocks, counters */ }
impl<G: Game> Peer<G> {
    /// The match host: it answers `Hello`s, collects `Ready`s and sends `MatchStart` (rules 2, 18).
    /// `setup.random` is the host's source of unpredictable 64-bit values (rejoin tokens, rule 16); `netplay` never
    /// reads OS randomness itself. `NetSession` supplies it: `std::hash::RandomState` per call on native (seeded by the
    /// OS), `crypto.getRandomValues` in the browser; tests supply a seeded one.
    fn host(setup: HostSetup /* config, seed, launch, delay policy, P, checksum interval, netplay: Netplay /* the limits the host enforces: hosts pass G::NETPLAY, tests may pass another */, random: Box<dyn FnMut() -> u64> */, match_id: u64, me: PeerId,
            members: &[(PeerId, u8 /* slots wanted */)]) -> Result<Peer<G>, NetError>;
    /// Everyone else: it sends `Hello` to `host` and builds its timeline from `Welcome` and `MatchStart` (rule 18),
    /// or, for a spectator or a late joiner, from `Welcome` (which carries the match's `MatchStart` once the match
    /// has started) and the confirmed stream (rules 16, 18, 34).
    /// `members`: the room members from `Starting` (empty for a late joiner or spectator, which learns the roster from
    /// `Welcome` and `Seat`); the joiner pings the ones that want slots (rule 18).
    fn join(match_id: u64, host: PeerId, me: PeerId, role: JoinRole, members: &[RoomMember]) -> Peer<G>;
    /// State transfer (rule 39) for games that implement `SaveGame`; without it a joiner catches up by inputs.
    fn with_state_transfer(self, codec: StateTransfer<G>) -> Peer<G>;
    /// A datagram from `from` at `now_ms`. Malformed or unexpected datagrams are counted and dropped (rule 36).
    fn receive(&mut self, from: PeerId, bytes: &[u8], now_ms: u64);
    fn link(&mut self, event: LinkEvent, now_ms: u64);
    /// The room's current members (every `Joined`, `MemberJoined` and `MemberLeft` passes the whole list), so the match
    /// host can check a `SpectateRequest` against what the lobby says that peer asked for (rule 34).
    fn room_members(&mut self, members: &[RoomMember]);
    /// The host's lobby connection failed (rule 15, the match host losing the lobby); `NetSession` calls it, since a
    /// `LinkEvent::Failed` does not say which transport failed.
    fn lobby_lost(&mut self);
    /// Advances the timeline as far as the clock and rule 6 allow, sampling local input once per new tick through
    /// `sample` (rule 4), and queues outgoing datagrams.
    fn update(&mut self, due_ticks: u32, now_ms: u64, sample: &mut dyn FnMut(&G::State) -> Vec<SlotInput>) -> Update;
    /// Datagrams to send now, each to one peer or to a group (`Links::send` or `Links::send_group`).
    fn drain(&mut self, out: &mut Vec<(Dest, Vec<u8>)>);
    fn status(&self) -> NetStatus;            // per peer: RTT, advantage, last tick heard, waiting, dropped
    fn timeline(&self) -> &Timeline<G>;
    /// The timeline's `take_events` and `take_confirmed_events` since the last call, for the runner.
    fn take_events(&mut self) -> (Vec<TickEventsAt>, Vec<TickEventsAt>);
    fn leave(&mut self, now_ms: u64);
    fn outcome(&self) -> Option<&MatchEnd>;   // Desync, Ended, Left, Abandoned
}

enum JoinRole { Start, Spectate, Join { slots: u8, token: Option<u64> } }
enum Dest { Peer(PeerId), Group(Group) }
/// Serializes and restores a game's state through its `SaveGame` implementation; built by
/// `netplay::state_transfer::<G: SaveGame>()`, so `Peer<G: Game>` needs no `SaveGame` bound.
struct StateTransfer<G: Game> { save: fn(&G::State) -> Vec<u8>, load: fn(&[u8]) -> Result<G::State, NetError> }
/// What `Peer::update` asks its host to do outside the protocol.
/// `roles`: members whose role changed this update (a joiner became a player at its `JoinAt`, a dropped member a
/// watcher at its `DropAt`), which `NetSession` applies with `Links::set_role`.
struct Update { ticks_run: u32, reran: u32, remove_members: Vec<PeerId>, roles: Vec<(PeerId, Role)>, ended: Option<MatchEnd> }

/// Everything all members agree on before tick 0 (rule 2). Sent reliably by the match host in the start message.
struct MatchStart {
    match_id: u64, game: String, config: serde_json::Value, seed: u32,
    launch: Option<LaunchContext>, roster: Roster, input_delay: u8 /* the resolved D */, prediction: u8,
    checksum_every: u16, fingerprint: Fingerprint, protocol: u16,
}
```

How a host starts online play is plain data in `netplay::online`, so the facade, the `app` CLI and the web player share it: `Online { lobby: Box<dyn Lobby>, name: String, action: OnlineAction /* Host { slots } or Join { code, slots } or Spectate { code } or Rejoin { code, slots, token } */, reports: ReportTarget /* dir: Option<PathBuf>, sink: Option<Box<dyn ReportSink>> */, random: Box<dyn FnMut() -> u64>, direct: Option<Box<dyn Connector>>, auto_start: Option<u8> /* start when this many players are ready; for headless runs and tests */ }` and `validate_online(game: &str, netplay: Option<Netplay> /* None: the caller's registry does not know the game */, url: &str, name: &str, action: &OnlineAction) -> Result<(), String>`. `netplay_native` supplies `room(url) -> Box<dyn Lobby>` (a `RoomClient`) and `lan(port) -> Box<dyn Connector>` (UDP); the web crate supplies `WsRelay` and an RTC `Connector`; `runtime::netplay::start::<G>(online, config)` returns a `NetSession` in its room phase without a window, which `Play::online`, `linterna play --host/--join` and the tests all use.

```rust
/// Direct links (rule 28), polled each frame while the match is being set up. Native LAN play supplies one over UDP
/// (`netplay_native::lan(port)`), the browser one over WebRTC; without one, every link is the relay.
trait Connector {
    /// Tries to open a direct link to `peer` (signaling through the lobby); `Pending` until it opens or fails.
    /// `peer_caps` is the remote member's `LinkCaps` from the lobby; with no direct link in common the answer is
    /// `Unavailable` at once. `Open` is returned only after a datagram from the peer has arrived on the new link, so a
    /// link that works one way only (a multi-homed source address) never counts as open.
    fn connect(&mut self, peer: PeerId, peer_caps: LinkCaps, lobby: &mut dyn Lobby, now_ms: u64) -> Connect;
    /// The direct links this build can open; `NetSession` passes them to `join_room` and `RoomInfo`
    /// (`LinkCaps::RELAY_ONLY` when the `Online` has no `Connector`).
    fn caps(&self) -> LinkCaps;
    fn on_signal(&mut self, from: PeerId, blob: &[u8]);
}
enum Connect { Pending, Open(Box<dyn Transport>), Unavailable }
```

### `runtime::netplay` (host-facing)

```rust
/// The one session an online runner plays: the `LiveSession` of online play (rule 40).
/// It has three phases, all driven by `frame`: **room** (the lobby is joined; members come and go; the state shown is
/// the game's initial state from the match config on the room's host and once `Welcome` arrived, a "Waiting for the host" screen before that, not running), **linking** (after `Starting`: links to every room
/// member are opened through the `Connector`, falling back to the relay after 5 seconds, then the `Peer` is made
/// with `Peer::host` or `Peer::join` and the handshake runs), and **match**. It polls the lobby every frame in every
/// phase: a member leaving the room is a `LinkEvent::Down` for its relay route only (a direct link to it stays until it goes quiet, so a lobby blip never drops a player whose direct link works), every room change is passed on with `Peer::room_members`, `Update::roles` becomes `Links::set_role`, the lobby connection failing is a
/// `LinkEvent::Failed` for the relay, and a `MemberJoined` during the match adds that member to `Links` over the relay
/// (newcomers to a running match always use the relay in v1). `Update::remove_members` becomes `Lobby::remove_member`.
/// When the match ends the session stays in an **ended** phase: the last state stays shown, and `outcome`, `record`
/// and `last_report` stay available. v1 has no rematch in the same room (queued); a new match needs a new room.
struct NetSession<G: Game> { /* phase, Online, Peer once made, Links, NetClock, presented-event set, status */ }
impl<G: Game> NetSession<G> {
    /// The room host starts the match (`Lobby::start` with a fresh random match id); `Online::auto_start` does the same
    /// when enough players are ready. The room's code is in `status().room_code` for the host to share.
    fn start_match(&mut self) -> Result<(), NetError>;
    /// One display frame: polls every link, runs the due ticks (rule 6), calls `sample` once for each new tick
    /// it runs (never for a re-run or a stall) to schedule that tick's local input for `tick + D` (rule 4), sends,
    /// and returns what the runner presents. `sample` builds the local players' inputs from the resolver and the
    /// UI host against the state it is given, exactly as an offline runner builds one tick's inputs.
    fn frame(&mut self, elapsed_ns: u64, sample: &mut dyn FnMut(&G::State) -> Vec<SlotInput>) -> NetFrame;
    /// The local slots' inputs are idle while this is set (rule 44: host UI holds input).
    fn set_input_held(&mut self, held: bool);
    fn state(&self) -> &G::State;
    fn tick_index(&self) -> u32;
    fn status(&self) -> &NetStatus;
    fn backgrounded(&mut self); fn foregrounded(&mut self);   // rule 46
    /// After any `Abandoned` except a lost match host (the drop's `DropAt` may never have arrived): reconnects to the
    /// lobby when its connection was closed, returns to the room phase
    /// and asks the host to rejoin with the `Seat` token it holds (rule 16). The token is also in `status().seat`, so a
    /// host that restarted its process can pass it in `OnlineAction::Rejoin`.
    fn rejoin(&mut self) -> Result<(), NetError>;
    /// The newest desync report when `Online::reports.dir` is `None` (the browser): the bundle's files in memory, which
    /// the web player offers as a download.
    fn last_report(&self) -> Option<&BugReportBundle>;
    fn leave(&mut self);
    /// The replay is `None` for a member that joined by state transfer (rule 39).
    fn record(&self) -> (Option<GameReplay>, NetplayRecord);
}
struct NetFrame {
    ticks_run: u32, reran: u32, interpolate: f32,
    /// Events to present now: each at most once per (tick, kind, id, value, ordinal) (rule 41).
    present: Vec<Event>,
    /// Events of newly confirmed ticks, in tick order: what progress, END_SESSION and reports read (rule 42).
    confirmed: Vec<Event>,
    ended: Option<MatchEnd>,
}
```

## Fixed rules

### Declaring and starting

1. **Opt in per game.** Hosts offer online play only for a game whose `NETPLAY.is_on()`. A game with `NETPLAY` off behaves exactly as today in every host, and no `Inputs::net` ever appears in its sessions or replays. `Shell<G>` keeps `NETPLAY` at `OFF` whatever `G` declares (decision 9).
2. **Everything per match is agreed at the start.** The room's host, which becomes the **match host** (rule 15), sends `MatchStart` reliably; every member builds its timeline from it and from nothing else: `G::NAME`, the config JSON, the seed, the launch context (rule 3), the roster, the input delay policy, the prediction window `P` (default 8, 0 to 16, with `D + P >= 1`, else `NetError::Config`: with both 0 no peer could ever run a tick), the checksum interval (default 30 ticks, 1 to 600), the fingerprint (rule 18) and the protocol version. The config is `G::online_config` of the room host's config. Peers never read their own config file, saved profile or seed for an online match.
3. **Launch contexts online.** For a game with `LAUNCH_CONTEXT`, the host builds the context as E4 does but with `profile: None`, `capabilities: Capabilities::none()` and `entry: 0`, so peers with different devices and profiles start the same state; the date is the host's. Online, hosts never write a profile (`PROFILE` is ignored), never cycle sessions, and treat `END_SESSION` as the end of the match for every member at that confirmed tick (rule 42). A game that wants per-player profiles online is outside this contract.
4. **Input delay, one input per tick.** Local input is scheduled per tick, not per frame: immediately before the timeline runs a tick `t` for the first time (never before a re-run, never during a stall), it calls the runner's sampler with the state before `t` (the state the player sees) and schedules the result as the local slots' input for tick `t + D`; then it runs `t`. So every tick from `D` on gets exactly one local input per slot, a frame that runs several ticks samples several times (the UI resolver's queue yields one action per sample, as offline), and a stalled frame schedules nothing (pointer, navigation and text wait in the resolver's queue, UI contract rule 12). A scheduled input never changes. `DelayPolicy::Fixed(d)` with `d` in 0 to 8 (default 2), or `Auto`: before tick 0 every member measures its round trip to every other member over at least 10 pings (rule 21) and reports the medians in `Ready` (rule 18); the match host takes the largest over all pairs, `max_rtt_ms`, and sets `D = clamp(ceil(max_rtt_ms * TICK_RATE / 2000) - P / 2, 1, 4)` in integer arithmetic, sent in the start message. `D` never changes during a match. Ticks `0` to `D - 1` of every slot are the idle input (`SlotInput::default()`), known to every member without being sent. A joiner (rule 16) never schedules a tick before its join tick `j`; its input for the ticks from `j` up to its first scheduled tick is idle, sent explicitly.

### The timeline

5. **Two states, one history.** The timeline keeps the confirmed history (every confirmed tick's merged `Inputs`, hash and events, from which `record()` is a standard `GameReplay`) and a speculative ring: for each tick `t` from `C + 1` to the current tick, the state before `t`, the slot inputs and presence it was run with (predicted or known), and the hash and events that run produced, which move into the confirmed history unchanged when the tick is confirmed without a re-run. The state before `C + 1` is the newest confirmed state. Saving a state is `G::State::clone`; restoring is assigning a clone back. No other state is kept between ticks.
6. **Advancing.** Each frame the host asks for `target = current + due` (rule 19 decides `due`). The timeline first does any re-run of rule 7, then runs new ticks one at a time from the current tick, at most `P + 1` of them per call whatever `target` says, each with merged inputs from known inputs and predictions, and stops early when the next tick would be more than `P` ticks past the confirmed frontier (`tick > C + P`, with `C = None` counted as `-1`; `C` counts ticks whose inputs and presence are known whether or not they have run yet, and ticks 0 to `D - 1` are known from the start, so with `P = 0` and `D >= 1` tick 0 runs at once); that is a **stall**, the frame shows the same state, and the host shows "Waiting for <player>" once a stall has lasted 30 ticks of wall time. So a frame never runs more than `P + 1` ticks of new simulation plus the re-run of rule 7 (at most `P` ticks), except in catch-up (rule 39), and this bound is enforced by `advance_to` itself, not by its callers.
7. **Rollback.** When inputs arrive for a tick `t <= current` that differ from what the ring ran `t` with (any slot's `SlotInput` or the presence mask; the UI arbitration of rule 9 is a function of these and the pre-tick state, so it needs no separate comparison), the timeline restores the state before `t` and re-runs `t` to `current` with the new inputs before running new ticks in the same `advance_to`. Several corrections in one frame cause one rollback from the earliest. A prediction that turns out right causes no re-run. A tick moves from the ring into the confirmed history once it has run, every slot's input and presence for it are known and every earlier tick is confirmed; its recorded inputs, hash and events are then those of the run that used exactly those inputs.
8. **Determinism under rollback (the sync test).** For every game with `NETPLAY` on, running any input sequence through the timeline with forced rollbacks (restore `depth` ticks back and re-run, every tick) gives the same hash at every tick as a plain `Session` on the merged inputs, and the same events per confirmed tick. `sync_test` checks this; a failure names the first tick and whether the hash or the events differed. It catches state that `Clone` does not copy, iteration order that is not a function of the state, and reads of anything outside the state, inputs and `TickCtx`.

### Inputs online

9. **The merge.** Tick `t`'s `Inputs` is built from each slot's `SlotInput` (idle for a slot that is absent on `t`, rule 14) and the presence mask: `players[s]` and `aim[s]` from slot `s`; `net = Some(NetInputs { present, ui_player, pointers })` with `pointers[s]` from slot `s`; `mouse = pointers[0]` (slot 0's pointer, so a single-mouse game reads slot 0's player). `merge` leaves `ui` empty and returns every present slot's UI action as a candidate, in slot order. `prepare_inputs` (run by the timeline on the pre-tick state, exactly as `Session::step` runs it) clamps, then checks the candidates in that order against the pre-tick `UiTree` (UI contract rule 3) and keeps the first that passes as `ui`, with its slot as `ui_player`; the others are dropped (one UI action per tick, UI contract rule 12; shared menus, decision 5). With no candidate passing, `ui` is `None` and `ui_player` is 0. A UI action resolved against a predicted state that rollback changed is therefore checked deterministically on every peer, and a rejected lowest-slot action does not hide a valid higher-slot one. The ring stores, per tick, the four `SlotInput`s and the presence mask it ran with (what rule 7 compares), and the confirmed history stores the `Inputs` `prepare_inputs` returned (rule 12). The lifecycle bits 14 and 15 are cleared from every slot's buttons before sending (rule 46 says what replaces them).
10. **Prediction.** A slot's input for an unknown tick is `predict(last)` of its newest known input before that tick: the same axis, buttons, aim and pointer position and buttons; `ui` is `None`; the pointer's `wheel` is 0. A slot with no known input yet predicts idle. Prediction is a pure function of known inputs, so peers with the same known inputs predict the same.
11. **Local slots.** A peer's local player `i` (its resolver's `players[i]`, `aim[i]`) maps to its `i`-th owned slot in ascending order. The local UI action and mouse belong to the peer's lowest owned slot. A peer never sends inputs for a slot it does not own.
12. **What is recorded.** The confirmed history records, for each confirmed tick, the `Inputs` that `prepare_inputs` returned (clamped and checked, as `Session::step` records), so the match replay verifies with the existing `verify::<G>` on any host, and every member's replay of the same match has identical `inputs` and `hashes` over the ticks both hold (rule 22).

### Membership

13. **Slots.** A match has 1 to 4 slots taken at the start (at least `min_players`, at most `max_players`); a peer owns 1 to 4 of them; the room host assigns them in join order, lowest free slot first. Spectators own none.
14. **Presence.** A slot's presence is an ordered list of changes: `(tick, true)` when it is assigned at the start (tick 0) or joins (rule 16), `(tick, false)` when it is dropped (rule 15). Changes are kept in tick order; a later-epoch change at the same tick as an earlier one replaces it (a joiner dropped at its own join tick never played). Slot `s` is present on tick `t` when its latest change at or before `t` is a `true` one; with no change at or before `t` it is absent. An absent slot's input is idle and its `present` bit is clear. Presence changes only at agreed ticks, so it is part of the merged inputs and every replay, and a slot may be dropped, rejoin and be dropped again.
15. **The match host decides every roster change.** The member that sent `MatchStart` is the **match host** for the whole match. It owns at least one slot, it is the only member that ever issues `DropAt` or `JoinAt`, and it handles one roster change at a time in the order requests reach it, so there is exactly one change per epoch (rule 16a). There is no host migration in v1 (decision 14). Drops follow these rules, safe against any order of arrival:
    - **Suspicion.** A member that hears nothing from a peer for `DROP_AFTER_MS` (default 5000; 20000 while that peer announced a suspend, rule 46) suspects it and sends `DropSuspect { epoch, peer }` reliably to the match host. The host suspects peers by the same timeout itself, and treats a `Leave` (rule 45) as an immediate suspicion.
    - **Freeze and query.** On suspecting a set of peers `S` the host freezes their slots (it ignores their inputs past the newest contiguous tick `h` it holds for each of those slots, where every tick before a slot's latest join tick `j` counts as held, so `h >= j - 1` and `d >= j`, so its confirmed frontier cannot pass `h`) and sends `DropQuery { epoch, query, peers: S }` reliably to every member outside `S`, where `query` numbers the host's queries within the epoch. A member receiving `DropQuery` freezes the slots of every peer in `S` and answers `DropReply { epoch, query, held: [h per frozen slot] }`. The freeze lasts until the matching `DropAt` arrives. A reply counts only for the query whose number it carries.
    - **No reply.** A member that does not reply within `AGREE_TIMEOUT_MS` (2000; 20000 for a member that announced a suspend, which answers when it resumes) joins `S`, and the host sends a new query (the next `query` number) with the larger set; earlier replies do not count, every member outside the new `S` must reply again, covering every frozen slot. Each restart adds a member to `S`, so the queries end.
    - **A pair that cannot talk.** On a `DropSuspect` naming `C`, the host first waits for its own verdict, until a deadline fixed when the `DropSuspect` arrives: `DROP_AFTER_MS` after its last receipt from `C` at that moment, plus `AGREE_TIMEOUT_MS`. If `C` went silent to the host too in that time, the host drops `C` by the ordinary path. Only if the host received from `C` within the last `DROP_AFTER_MS / 2` at the end of that wait does it **still hear** `C`: then the two cannot exchange inputs although both reach the host, and the host puts the one of the pair whose lowest slot is higher into `S` (never itself: if the pair includes the host, the other member goes into `S`) and runs the query.
    - **Decision.** When every member outside `S` has replied to the current query, the host sets, per frozen slot, `d` to one past the largest `h` reported (its own included). If it lacks inputs below `d` for a frozen slot, it first fetches them with `InputRequest` from a member that reported that `h` (answered with `InputReply`; if that member is lost meanwhile it joins `S` and a new query runs). Then it sends `DropAt { epoch: e, slots, tick: d per slot }` reliably to every member outside `S`, to `S` itself and to every watcher. No member outside `S` can have confirmed a tick at or past `d` with the slot present, because each one froze at its reported `h < d` before it replied.
    - **Completion.** A member applies `DropAt` at epoch `e + 1` (rule 16a), asks the host with `InputRequest` for any inputs it lacks below `d`, which the host answers with `InputReply` (rule 17), and until it has them stays stalled. From `d` on the slots are absent. The host is the only member that forwards inputs, and losing it already ends the match, so a gap below `d` can always be filled.
    - **After a drop.** Ticks at or past `d` of a dropped slot are absent, not known inputs: inputs a dropped member still sends for them, and its `Checksum`, `Desync` and `RecordDigest`, are ignored without being counted (rule 36), so a dropped member that is still running cannot end or disturb the match. This covers what a member already holds: on applying `DropAt` it discards every held `Checksum`, `RecordDigest` block and `Desync` from any member that `DropAt` drops for ticks at or past the smallest `d` in it, and ignores such messages from then on (a member added to `S` for not replying may have confirmed past another dropped slot's `d` with that slot present), and a held checksum is compared only if its sender owned a present slot on that tick under the roster in force when it is compared.
    - **Being dropped.** After sending a `DropAt` the host asks its runner to remove each dropped member from the room (`Update::remove_members`, which `NetSession` turns into `Lobby::remove_member`) once the dropped member has acknowledged the `DropAt` or `AGREE_TIMEOUT_MS` has passed, so a member reachable only through the relay still receives it; a refused joiner (rule 16) is removed the same way after its `JoinRefused`. A member that receives a `DropAt` naming its slots ends its match as `MatchEnd::Abandoned { reason: "the other players lost contact with you" }`, keeps its record, and may rejoin (rule 16).
    - **The match host losing the lobby.** If the match host's lobby connection fails during the match, the match goes on over the links that still work (members reached only through the relay lose it and are dropped by the rules above), but joins, rejoins and new spectators are off for the rest of the match: the host refuses or never hears them, a rejoin gives up with "The host can no longer accept players", and every member's status shows it (rule 47). Reconnecting the match host to its room is queued (it needs the lobby to keep the match host's `PeerId` across connections). The lobby never hands the room host role to another member while the match host's room is in a match.
    - **Losing the host.** A member that hears nothing from the match host for `DROP_AFTER_MS` (20000 while the host announced a suspend) ends its match as `MatchEnd::Abandoned { reason: "lost contact with the host" }` and keeps its record. A host's `Leave` ends the match for every member as `MatchEnd::Ended` at the frontier the `Leave` reports (rule 45). So a partition never produces two matches: the side without the host ends, the side with it continues.
16. **Joins are decided by the match host.** A peer rejoining its own slots, or a new player taking free slots when `drop_in` is on, first receives the confirmed stream (rule 34) and catches up to the confirmed frontier (rule 39), then sends `JoinRequest { slots, token }` reliably to the match host: with a token, `slots` is the mask of the slots it held; without one, it is how many free slots it wants (a couch pair asks for two), and the host picks the lowest free ones, so two tokenless joiners never race for the same slot. **Rejoin tokens**: when a member gets slots (at the start or by `JoinAt`), the host sends it alone a reliable `Seat { slots, token }` with a 64-bit token drawn from `HostSetup::random` (never from the game seed, which every member and spectator receives); a `JoinRequest` for slots whose token it carries is a rejoin, allowed whatever `drop_in` says, and any other request for dropped or free slots needs `drop_in`. A token-holding request for slots that are still present (the old identity's lobby connection closed, freeing its room slots, but the match has not dropped it yet) makes the host drop the old identity at once by rule 15 and then handle the request. While the old lobby connection still lingers (a restarted process), the room has no free slots for the rejoiner: its `join_room` fails with `JoinFailed { full: true }`, and `NetSession::rejoin` (and `OnlineAction::Rejoin`) tries again every 2 seconds, showing "Waiting for your old connection to time out", until the match has dropped the old identity and the host has removed it from the room (rule 15), giving up after 60 seconds. The host refuses with `JoinRefused { reason }` (no `drop_in`, a wrong token, slots taken by someone else) and removes a refused joiner from the room (`Update::remove_members`), or, once no other roster change is pending, sets the join tick `j` to the larger of one past the newest tick it has scheduled its own local input for and one past the largest drop tick `d` of any `DropAt` so far (so each slot's presence changes stay in tick order, a drop at the join tick itself replacing that join (rule 14), and every dropped slot's inputs before its `d` lie before `j`, where the joiner receives them in the confirmed stream), sends `JoinAt { epoch, slots, peer, tick: j }` reliably to every member and watcher, and to the joiner a `Seat` carrying its token and the whole `Roster` after the join (owners, every slot's presence changes, epoch), so it never depends on which earlier roster changes it saw. No member can have confirmed `j`, because confirming it needs the host's input for `j`, which did not exist when `j` was chosen. From `j` the slots are present with the joiner's inputs; their ticks before `j` are absent. **The hand-over at `j`**: ticks before `j` reach the joiner only as confirmed ticks: the host keeps sending it `Confirmed` until its `ConfirmedAck` reaches `j - 1`, and the joiner calls `Timeline::take_slots(local, j)` once it has run every tick before `j`. Members take the joiner's acknowledgement of every slot to be `j - 1` and send it runs from `j`; ticks from `j` on reach it as `Inputs` like any member's. The joiner drops the spectator lag from the moment it sends `JoinRequest`. A peer that rejoins keeps its slot numbers and its `PeerId` is replaced by the new one in the roster; every member updates `Links` (the joiner becomes a slot owner, a dropped member stops being one).
16a. **Roster epochs.** Every roster change (a `DropAt` or a `JoinAt`) increments the roster epoch, and every input datagram carries its sender's epoch. A member never confirms a tick from an input run whose epoch is newer than its own roster: it keeps the run (at most 256 ticks per sender, without counting it under rule 36, and with ownership checked once its roster reaches that epoch) and waits for the reliable `DropAt` or `JoinAt` that brings its roster up to that epoch. A member that receives two different changes for the same epoch ends the match as `MatchEnd::Desync` (an honest host never sends them). So no member confirms a tick under a roster another member does not have, whatever order the unreliable inputs and the reliable control messages arrive in.

### Protocol

17. **Input exchange.** A peer that owns slots sends at most one `Inputs` datagram per frame and at most 60 per second, the same bytes to every other slot owner (`Links::send_group(Group::Players)`; through the relay, one frame, rule 31): for each slot it owns, the run of inputs starting at the oldest tick some slot owner has not acknowledged (the tick after its acknowledgement), at most 64 ticks, plus, for every member and every slot that member owns, the newest contiguous tick it has received (each receiver reads its own acknowledgements). If the datagram would exceed `MAX_DATAGRAM`, runs are trimmed from their **newest** end until it fits, so the oldest tick any member still needs is always in it and its acknowledgement can advance; the newer ticks follow in later datagrams once acknowledgements advance, so the worst case moves one datagram's worth of ticks per round trip (with every part present on every tick, 58 bytes per slot and tick by rule 26: about 19 ticks for a one-slot peer, about 5 for four slots; typical play fits the whole window, RN-8's done criterion). Whatever is acknowledged, it sends one at least every 100 ms, so acknowledgements, ping stamps and liveness keep flowing during stalls and pauses of other members. **Sending budget** per peer, fixed whatever the tick rate: at most 200 datagrams per second to all destinations together (counting a group send once, and counting `Ping`, `Pong` and `ConfirmedAck`), served in this order: `Inputs` (at most 60 per second), reliable segments of control messages to members, the spectator stream (at most 40 per second in total across all watchers, the match host only, rule 34), then bulk chunks (`HistoryChunk`, `StateChunk`, `ReplayChunk`) with what remains (at most 60 reliable segments per second to any one destination), so a watcher pulling history can never delay a drop query or its reply; this stays under the relay's 240 frames per second per member (rule 31) whatever runs at once. **Forwarding** is the one exception to ownership: only the match host forwards, answering `InputRequest` for a dropped slot's inputs below its `d` with a reliable `InputReply` (rule 15), and members accept inputs for a slot whose owner is not the sender only in an `InputReply` from the host. The host in turn accepts an `InputReply` from a current or leaving slot owner only in answer to its own outstanding `InputRequest` (rules 15, 22). Inputs for the same slot and a tick on which the slot is present that differ from an input already known for it end the match as `MatchEnd::Desync` (a conflict is never resolved by choosing one).
18. **Handshake and fingerprint.** A joiner sends `Hello { protocol, engine_version, game }`; the host refuses a different protocol or game name, else answers `Welcome { config, seed, launch, roster so far, start: Option<MatchStart> }` (the match's agreed config, which the room's host fixed when it made the room; `start` is the match's `MatchStart` once the match has started, so a spectator or late joiner learns `D`, `P`, `checksum_every` and the host's fingerprint from it, and the current roster from its `Seat` or the confirmed stream). The host sends `MatchStart` to every room member that sent `Hello` before the start; one not in its roster (left out by the `Ready` timeout below) becomes a watcher of the confirmed stream and may join later by rule 16. The joiner builds the game from it (a config that fails `init` or `init_launched` is `NetError::Config` and it leaves) and computes the **fingerprint**: the `StateHash` after running `G` for 120 ticks from that config and seed and context on a fixed input script that exercises all four slots, buttons, axes, aim and a pointer, merged with all four slots present (`present = 0b1111`) whatever the room's size (defined in `netplay::fingerprint`, never changed within a protocol version). It pings every member listed in `LobbyEvent::Starting` that wants slots (rule 21; spectators present at the start are neither pinged for `Ready` nor waited for, and attach by rule 34 after `MatchStart`) and, after 10 round trips to each or 3 seconds, sends `Ready { fingerprint, rtt_ms: [(PeerId, median)] }`, counting a member it measured no round trip to as 300 ms; the host compares it with its own and refuses a different one ("this copy of <game> plays differently from the host's: update both to the same version"). The host sends `MatchStart` once every member has sent `Ready`, or 10 seconds after its linking phase ends (rule 40; linking itself takes at most 5 seconds): a member without `Ready` by then is left out of the match and may join later as a late joiner by rule 16 (it has no token, so this needs `drop_in`); if fewer than `min_players` are ready then, the start fails, the room stays open and the host shows "Not enough players ready". Engine versions may differ when everything else matches. `MatchStart` carries the host's fingerprint so a spectator or a later joiner checks it the same way.
19. **Time sync and the clock.** Each input datagram carries the sender's current tick, its ping stamp, and for every other member the last stamp it received from that member with how long ago it arrived, so round trips are measured without separate pongs during a match. Each peer estimates its **advantage** over each other peer, `a = local_tick - (remote_tick + rtt_ms * TICK_RATE / 2000)`, averaged (integer) over the last 32 samples, and sends it. Its slowdown signal is the largest, over remotes, of its own advantage minus that remote's reported advantage; when it exceeds 1 tick it runs one tick fewer in its next frame (`due - 1`, the skipped tick discarded from the owed count, not kept), at most once every 20 ticks, so the peers ahead slow down until they agree within a tick. The owed-tick count is `netplay::clock::OwedTicks`, pure integer arithmetic on elapsed nanoseconds (so `SimNet` tests drive it), and `NetClock` in `runtime` wraps it the way `TickClock` is driven today. It differs from `TickClock`'s cap: it never drops due ticks while the match runs normally, and never lets owed ticks build up past `P + 1`: while the timeline is stalled, while the host is backgrounded or suspended, and after any frame, owed ticks above `P + 1` are discarded. A peer that fell behind therefore catches up by at most `P + 1` ticks per frame and by time sync, never by a burst of maximum-depth rollbacks. With `P = 0` the cap is one tick per frame, so a display slower than the tick rate plays the match slower than real time; the default `P` is never 0, and a game that sets it accepts that.
20. **Checksums.** Every `checksum_every` confirmed ticks each peer sends `Checksum { tick, hash }` of its confirmed state after that tick, reliably, to every other member. A receiver compares it with its own confirmed hash for that tick when it has it, and keeps it until then (discarding it if the sender is dropped before that tick, rule 15). A mismatch is a desync (rule 23). Spectators send none and check what they receive.
21. **Pings.** Before tick 0 each member sends `Ping` datagrams to each other member every 100 ms and answers each with `Pong`; during the match the stamps of rule 19 replace them (spectators keep `Ping` and `Pong` every 250 ms). RTT is the median of the last 16 round trips, in integer milliseconds.
22. **The match record.** Each member keeps the confirmed history as a `GameReplay` (version 1, or 2 with a launch context, as `Session::record` writes), plus a `NetplayRecord` sidecar JSON: protocol, match id, transport kinds, the roster with each slot's presence changes, `D`, `P`, the checksum interval, the record's start tick (0, or the transfer tick of rule 39), timeline stats, per-link RTT and advantage summaries, and the outcome. No personal data beyond the display names players typed for the room. **The agreed end** `E` is the `END_SESSION` tick when the game ended the match, else the confirmed frontier reported in the `Leave` that ended it (the host's, or the last other player's). After `E` is known, members keep exchanging and acknowledging inputs (the leaver too, answering `InputRequest`) until every remaining member has acknowledged every slot through `E`, or 5 seconds pass; then each sends `RecordDigest { blocks: [(start, digest)] }`: for every complete block of `checksum_every` ticks inside its covered range (its record start to the lower of `E` and its own frontier), blocks aligned to multiples of `checksum_every`, the FNV-1a 64 digest over that block of each tick's recorded inputs in rule 26's wire form (the merged-inputs encoding) followed by its hash as `u64` little-endian. A receiver compares the blocks both hold and reports a difference as a desync of the record; members with different record starts or frontiers simply share fewer blocks, and no shared block compares nothing. A member that ended `Abandoned` sends and compares no digest, and its record says so.

### Desync

23. **What a desync is.** A checksum mismatch (rule 20), conflicting inputs (rule 17), or a replay digest mismatch (rule 22). The first slot owner to see it sends `Desync { tick, reason }` reliably to all (a spectator that sees a mismatch stops and reports it locally, and sends nothing); every member that receives or detects one stops presenting new ticks (the shown state freezes) but still confirms ticks up to the desync tick from the inputs it receives, so its hash window in the report is complete (one still incomplete when it leaves is marked partial in `DesyncReport`), shows "The game went out of sync. A report was saved.", writes a desync bug report (rule 24), and leaves the match after the exchange of rule 24 completes or 10 seconds pass. Where the report goes is the `Online`'s `ReportTarget`: a folder when `dir` is set (native), else the bundle stays in memory (`NetSession::last_report`, the browser, which offers it as a download); a `ReportSink`, when given, receives it as well. No automatic resync in v1 (decision 6).
24. **The desync report holds both sides.** Confirmed inputs are identical on every member by construction (a conflict is itself a desync), so only hashes differ. On desync, members exchange their confirmed hashes from the last checksum tick they agreed on to the desync tick plus 1 (at most `checksum_every + 1` hashes, a few kilobytes), over the reliable channel, in `ReplayChunk`s. Each member writes a bug report (the existing `runtime::bug_report` folder) containing its own replay, for every other member a replay made of the shared inputs and that member's hashes where it sent them (its hashes before the window are the agreed ones), its `NetplayRecord`, and a `desync.json` naming the first tick where the hash lists differ and whether its own replay verifies locally with `verify::<G>`. A replay that does not verify against itself points at non-determinism on that machine (rule 8); a replay that verifies while the hashes still differ between machines points at cross-platform non-determinism. With three or more members, the hash agreed by most is named. A report sink (`ReportSink`, rule 33, defined in RN-19) may upload the report when the game provides one; nothing is uploaded by default.

### Transport and wire

25. **Datagrams.** Every datagram is at most 1200 bytes (`MAX_DATAGRAM`): it fits a WebRTC data channel message and an IPv6 minimum MTU after headers. Every datagram starts with a 12-byte header: magic `b"LN"`, protocol version `u16` little-endian, kind `u8`, flags `u8`, match id low 32 bits `u32`, sender `PeerId` `u16`. The match id is the one the room host chose at `Lobby::start` and the lobby gave every member in `LobbyEvent::Starting` (or `Joined`, for a later joiner), so it is known before the first datagram, `Hello` included. A datagram with the wrong magic, version or match id is dropped and counted, never answered.
26. **Encoding.** Little-endian, hand-written in `netplay::wire`, no serde on the fast path. `SlotInput`: a presence byte (bit 0 axis non-zero, 1 buttons non-zero, 2 aim, 3 pointer, 4 ui), then only the present parts (axis 2 bytes, buttons 2, aim 4, pointer 8 for its `WorldPos` chunk pair plus 8 for its local pair plus 1 buttons plus 2 wheel, ui as a tagged form of at most 30 bytes). A run of identical consecutive inputs is written once with a repeat count (`u8`). Ticks are `u32`; a run carries its first tick. **Merged inputs** (the recorded `Inputs` of a tick, carried by `Confirmed` and `HistoryChunk`), field by field: `net.present` (1 byte), `net.ui_player` (1 byte), then for each present slot in slot order its axis, buttons, aim and pointer (`net.pointers[slot]`) behind one presence byte as in `SlotInput` (no ui there), then `mouse` behind a presence byte in the pointer form, then the recorded `ui` (absent or one action) behind a presence byte in the tagged form; decoding gives back exactly the recorded `Inputs`; runs of identical merged inputs use the same repeat count. `Confirmed` and `HistoryChunk` carry a hash only for checksum ticks (`checksum_every`). A decoder never panics, never allocates more than the datagram's length, and refuses trailing bytes.
27. **Reliable channel.** Control messages (the reliable half of rule 27a's table) are carried over a per-link reliable ordered channel inside datagrams: sequence numbers, cumulative acknowledgement, retransmission after `max(2 * rtt, 50 ms)` doubling to 1 s, fragmentation into datagram-sized pieces, at most 64 KiB in flight per link and 8 MiB per message. Each message is one tag byte then its body: JSON for every control message, except the three bulk kinds `HistoryChunk`, `ReplayChunk` and `StateChunk`, whose bodies are binary (`HistoryChunk` carries merged `Inputs` in rule 26's run encoding with repeat counts, so a long match's history is compact). A link whose reliable channel cannot deliver for `DROP_AFTER_MS` is treated as silent (rule 15). A relay group send also reaches members that hold a direct link; the duplicates are harmless (input runs are idempotent and reliable segments are deduplicated by sequence number).
27a. **The message set.** These are all the messages; a kind not listed is refused (rule 36). The step that defines each message's encoding and the step that gives it behavior are named.

    | Message | Carried as | Encoded in | Behavior in |
    | --- | --- | --- | --- |
    | `Inputs` (per-slot runs, acknowledgements, epoch, current tick, ping stamp and echoes, advantage) | datagram | RN-8 | RN-12a, RN-13 |
    | `Ping`, `Pong` | datagram | RN-8 | RN-11 |
    | `Confirmed` (confirmed merged inputs for spectators and joiners, with checksums), `ConfirmedAck` | datagram | RN-8 | RN-16a |
    | `Segment` (a piece of the reliable channel) | datagram | RN-10a | RN-10a |
    | `Hello`, `Welcome`, `Ready`, `Refused`, `MatchStart` | reliable JSON | RN-10b | RN-11 |
    | `Checksum`, `Desync`, `ReplayChunk` (binary), `RecordDigest` | reliable | RN-10b | RN-14 |
    | `DropSuspect`, `DropQuery`, `DropReply`, `DropAt`, `InputRequest`, `InputReply` | reliable JSON | RN-10b | RN-15a |
    | `Leave`, `Suspend`, `Resume`, `Ended` | reliable JSON | RN-10b | RN-15b |
    | `SpectateRequest { joining: u8 /* slots it will ask for; 0 = spectator */ }`, `SpectateAccept`, `HistoryRequest`, `HistoryChunk` (binary) | reliable | RN-10b | RN-16a |
    | `JoinRequest`, `JoinRefused`, `JoinAt`, `StateChunk` (binary) | reliable | RN-10b | RN-16b |
    | `Seat` | reliable JSON | RN-10b | RN-11 (start), RN-16b (rejoin) |

28. **Transports.** Every `Transport` adapter passes `netplay::conformance::transport` (rule 50). The adapters: `Loopback` (in-memory, any number of peers, perfect or impaired through `SimNet`); `UdpTransport` (native, `std::net::UdpSocket` non-blocking, peer addresses from the lobby; LAN and open networks; no NAT traversal in v1); `RoomClient`'s relay (native, the lobby's WebSocket); `WsRelay` (browser, the lobby's WebSocket); `RtcTransport` (browser, one `RTCDataChannel` per peer with `ordered: false, maxRetransmits: 0`, ICE servers from `Lobby::ice_servers`, offers and answers through `Lobby::signal`). A link is chosen per pair of room members in the linking phase (the `NetSession` seam): the `Online`'s `Connector` tries a direct link (`RtcTransport` when both are browsers, `UdpTransport` when both are native and `netplay_native::lan` was chosen) and the relay is used when it reports `Unavailable` or has not opened within 5 seconds. Newcomers to a running match use the relay. `Links` routes each member's outgoing datagrams to one chosen transport, and the two ends of a pair may choose differently (each runs its own 5-second timer), so **every transport that opened stays polled for the whole match and an authenticated datagram (rule 36a) is accepted from whichever transport delivers it**; a direct link that opens late is used for receiving only. A link's sending transport does not change during a match in v1.

### Lobby

29. **One protocol, many providers.** `docs/netplay-protocol.md` specifies the lobby and relay protocol: one WebSocket per member to `<base>/v1/rooms/...` carrying JSON control frames and binary relay frames. Any server that speaks it works with `RoomClient` and `WsRelay`. The in-repo development server (`netplay_native::devserver`, `linterna netplay-server`) and the Cloudflare adapter (a Worker plus one Durable Object per room, in `linterna-cloud`) both pass `netplay::conformance::lobby` (rule 50). `MemoryLobby` is the in-process provider for tests.
30. **Rooms and codes.** Creating a room returns a join code: 6 characters from `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (no `I`, `L`, `O`, `0`, `1`), compared without regard to case, spaces or dashes. A room belongs to one game name and holds at most 4 slots' worth of players and 16 spectators. A room expires 10 minutes after it empties or 6 hours after it was made. Rooms are not listed publicly in v1 (codes only; decision 8).
31. **Signaling and relay.** The lobby forwards `signal` blobs between members of a room (at most 16 KiB each) and relays binary frames to a named member or to all, without reading them. A client's relay frame is a 2-byte little-endian destination: a `PeerId`, or a group (`0xFFFF` every other member, `0xFFFE` every other member that joined as a player, `0xFFFD` every spectator; the lobby knows each member's role from `join_room`), followed by one datagram of at most 1200 bytes; the server delivers it as a 2-byte sender `PeerId`, stamped from the sending connection, followed by the same datagram. The relay accepts at most 240 frames per second from each member (a frame to a group counts once) and drops the excess. The relay is unreliable in effect: a server under load may drop frames, and the protocol above it tolerates that.
32. **Trust.** The lobby assigns `PeerId`s and the host role, and authenticates nothing else; it sees only codes, display names, signaling blobs and relayed bytes. It stores nothing after a room expires. Display names are 1 to 24 characters, not unique, and shown only to the room.
33. **Provider traits only.** The engine depends on `Lobby`, `Transport` and `ReportSink` (`fn submit(&mut self, report: &BugReportBundle) -> Result<(), String>`, optional; `ReportSink` and `BugReportBundle`, a report's file names and bytes, live in `netplay::report` so `netplay::online` can name them, and `runtime` re-exports them), never on a provider. TURN credentials, when a provider has them (Cloudflare Realtime TURN), are minted by the provider's server and reach the client through `ice_servers`; no secret is ever in a game build.

### Spectators, catch-up, late join

34. **Spectating.** A spectator, and a joiner before its join (rule 16, whatever the game's `spectators` flag and outside the 16-spectator limit), receives from the match host the confirmed merged inputs of every tick, never predictions, with checksums, in `Confirmed` datagrams: from the oldest tick a receiver has not acknowledged (in `ConfirmedAck`), at most 64 ticks and trimmed from the newest end to fit `MAX_DATAGRAM` as in rule 17 (a receiver more than 64 ticks behind the frontier uses `HistoryRequest` instead and is not counted for the window's start), sent to each receiver at most 30 times per second and at least every 250 ms, within rule 17's total of 40 per second (the host serves at most 4 direct spectators, the spectator group and 3 joiners at once, 8 receivers at 4 per second; a fourth joiner waits for its `SpectateAccept`), to `Group::Spectators` for spectators and addressed to each joiner by its `PeerId` (a joiner joined the room as a player, so it is not in the relay's spectator group). One that needs ticks older than that window (a joiner from tick 0, a spectator that fell behind) asks with `HistoryRequest { from }` and gets reliable `HistoryChunk`s within the reliable budget of rule 17. It feeds them to `Timeline::push_confirmed` and runs the plain confirmed history with no rollback, a spectator `SPECTATOR_LAG` ticks (default 60) behind the newest confirmed tick it has, so it plays smoothly; it shows "Watching" and the delay. Over direct links the host serves at most 4 spectators; more watch through the relay's spectator group, which fans out. Players never receive `Confirmed`, except a joiner until its hand-over (rule 16). A `SpectateRequest` with `joining > 0` is served as a joiner (outside the spectator limit, whatever `spectators` says) only when the lobby lists that peer as wanting that many slots; a joiner that sends no `JoinRequest` within 60 seconds of catching up is removed from the room like a refused one. Watchers learn that the match ended from the host's reliable `Ended { tick, reason }` (any `MatchEnd` the host reaches, a desync included).
35. **No hidden information is hidden.** Every member, spectators included, simulates the whole state. Spectators see what players see, and more (rule 37).
36. **Untrusted bytes.** Everything from the network is untrusted: every decoder bounds lengths before allocating, refuses unknown kinds and trailing bytes, and never panics (fuzzed by proptest in RN-8 and RN-10b). A datagram whose header sender differs from the `PeerId` the transport reports is dropped and counted against the transport's `PeerId` (which the transport authenticates), never the header's, so a spoofer cannot make an innocent member silent. A member that owns no slot (a spectator, a joiner before its join) ignores `Inputs` datagrams without counting them, since the relay's player group may deliver them to a joiner. Inputs for a slot the sender does not own (outside rule 17's forwarding and rule 16a's held newer-epoch runs), from a spectator, or for a tick more than `P + 64` past the receiver's current tick are dropped and counted. A member whose dropped-and-counted datagrams exceed 100 in 10 seconds is treated as silent (rule 15). Control messages are checked against the sender's role: only the match host may send `Welcome`, `Refused`, `MatchStart`, `Seat`, `DropQuery`, `DropAt`, `JoinAt`, `JoinRefused`, `SpectateAccept`, `HistoryChunk`, `StateChunk`, `Confirmed` and `Ended`, and `InputReply` to members; any peer of the match (a member or a watcher) may send `Leave`, `Hello`, `Ready`, `Ping`, `Pong`, `Segment` (whose contents are checked as the message they carry), `ConfirmedAck`, `SpectateRequest`, `HistoryRequest`, `JoinRequest`, `Suspend` and `Resume`; the match host or a member may send `InputRequest`; only a slot owner may send `ReplayChunk`; only a current slot owner may send `Inputs`, `Checksum`, `Desync`, `RecordDigest`, `DropSuspect` and `DropReply`, and `InputReply` to the host in answer to its request (a leaving owner too); anything else from the wrong role is dropped and counted, except traffic from a dropped member, which rule 15 ignores without counting.
36a. **Who sent it.** Every transport reports an authenticated sender: `UdpTransport` accepts datagrams only from the socket address each member announced for itself in a `signal` blob (the lobby stamps every blob with its sender's `PeerId`, so a member can announce only its own address; `netplay_native::lan` exchanges `ip:port` this way); the relay stamps every relayed frame with the sending connection's `PeerId` (the server never trusts a sender field from the client, `docs/netplay-protocol.md`); `RtcTransport` knows the peer from the data channel the datagram arrived on. A party outside the room cannot reach a member through the relay or WebRTC, and through UDP only by spoofing a source address, which rule 36's ownership and conflict checks then catch.
37. **Cheating, stated honestly.** Peer-to-peer lockstep gives: no peer can change another peer's simulation or invent a state, because every peer simulates from inputs and checksums expose a modified simulation (as a desync, without proof of who changed it in a two-player match); a member flooding another with garbage can make the victim treat it as silent, and the host's pair rule may then drop the victim rather than the flooder when the flooder holds the lower slot (the hostile datagram counts are in both records, so it is visible afterwards, not prevented); each peer controls only its own slots' inputs; replays let anyone review a match afterwards. It does not prevent: reading the whole state (wall hacks, seeing an opponent's hand or fog of war); input automation (aim assistance, macros, bots); **input lookahead**, where a modified client holds back its own input for a tick until it has seen the opponents' inputs for that tick, which they send up to `D` ticks ahead plus whatever the cheater's lag lets it wait before the opponents stall at `C + P`, so it reacts to their moves before committing its own (it shows as a lopsided advantage and frequent rollbacks on the honest side, which the record keeps, but is not detected); the match host, or the member it fetches a gap from, forwarding a dropped player's inputs (rule 15) that differ from what the dropped player sent, which only that player's own record could expose; the match host choosing the config and the seed, and deciding drops, so a modified host can pick a favorable seed or drop a player it reaches fine; any player ending the match by claiming a desync, or getting a higher-slot player dropped by falsely suspecting it (rule 15's pair rule); a party able to spoof a member's UDP source address can inject conflicting inputs that end the match as a desync, or flood it until it is treated as silent (rule 36), which the relay and WebRTC prevent (rule 36a); deliberate lag within the drop timeout (others roll back or stall); and quitting to avoid a loss (the game sees the drop through `connected` and decides). Games that need secrets or authority need a server and are outside this contract.

### Catch-up and joining

38. **Joining a running match.** A late joiner or a rejoiner joins the room as a player, gets the confirmed stream as rule 34 describes (it is not counted as a spectator), then follows rule 16.
39. **Catch-up.** A member behind the confirmed frontier by more than `P` ticks (a spectator: more than `SPECTATOR_LAG + P`, so one at its normal lag shows "Watching") (a joiner, a rejoiner after a drop, a spectator that fell behind) runs confirmed ticks with `Timeline::catch_up`: up to `CATCHUP_TICKS_PER_FRAME` (default 4 * (P + 1)) per frame, never predicting, with "Catching up" and a progress bar. For a game that implements `SaveGame`, the joiner may instead ask the match host for a `SaveFile` of its newest confirmed state (state transfer, `StateChunk`s), which it loads into `Timeline::resumed` and checks against the next checksum; if that check fails it falls back to input catch-up from tick 0. A member that joined by state transfer holds the confirmed history only from the transfer tick: its record is a resumed one (its `NetplayRecord` names the start tick, `NetSession::record` gives no replay), and the full replay is on the other members. **The joiner decides before catching up**: `SpectateAccept` tells it the confirmed frontier and the history's encoded size; it estimates the transfer time at the reliable budget of rule 17 plus the simulation time at its own measured tick rate, and when the sum exceeds 60 seconds and the game has no `SaveGame` it does not join, showing "This match has run too long to join". The host never refuses a join for this reason.

### Hosts

40. **One stepping type.** An online runner steps only through `NetSession` (as offline runners step only through `LiveSession`). It reads the state to draw from `NetSession::state()` (the speculative state), never from a `Session`. `NetSession` owns its `Peer`, its transport and its `NetClock`.
41. **Presentation under rollback.** Events from ticks the player sees for the first time (speculative or confirmed) go to presentation (audio cues, rumble, captions, toasts from game events, particles drawn from events) at once. Each event is keyed by `(tick, kind, id, value, ordinal among equal events of that tick)`; a re-run never presents a key again; a key first produced by a re-run is presented when produced (late rather than never). A presented event that a rollback removes is not taken back in v1 (a sound that should not have played finishes); `NetStatus` counts such removals so their frequency is measured (decision 7).
42. **Consequences only on confirmation.** Achievements and scores (the progress keeper), `END_SESSION`, report captures and every other consumer whose effect persists read `NetFrame::confirmed`, the events of newly confirmed ticks. Save and load requests (SV) are ignored online with one toast "Saves are off in online play"; quick-save keys do nothing. Each peer records progress events for its own device; a game that wants per-player achievements reports them per slot itself.
43. **Drawing.** The runner draws the speculative state of the current tick and interpolates its draw list with the previous frame's by draw id as today; after a rollback the previous list may come from another timeline, which is accepted. A game draws every player's view online as it does locally (a split-screen game stays split); a per-device view is queued (decision 12).
44. **No host pause online.** Nothing a host does locally stops the simulation of an online match: the controls panel, the debug overlay, the lobby panel and system dialogs draw over the running game, and while any of them holds input the runner calls `NetSession::set_input_held(true)` and the peer schedules idle inputs for its slots. A game may implement a shared pause in its own state from recorded inputs (any player's Start, for example), which is deterministic like any game rule. `Game::tick_scale` above 1 runs that many ticks per tick slot; online it is read from the newest confirmed state (the speculative state differs between peers) and capped at `P + 1` so rule 6's bound holds.
45. **Leaving.** `leave()` sends `Leave { frontier }` (its confirmed frontier) reliably, keeps sending and answering `InputRequest` until every remaining member has acknowledged its inputs through `frontier` or 5 seconds pass (rule 22), then closes the transport. When a player leaves, the match host drops its slots at once by rule 15 (query and decision, no timeout). When the match host leaves, the match ends for every member as `MatchEnd::Ended` (decision 14). When the last player other than the host leaves (also when several leave at once and one `DropAt` drops the last of them), the match ends as `MatchEnd::Ended` at the agreed end `E` of rule 22 (the leaver's frontier); no drop query runs, so no epoch change happens. `E` for `END_SESSION` is the tick index whose step returned it (its hash is the one after that step). A slot dropped for silence (not left) keeps the match running so its player can rejoin; the game sees the drop through `connected`. Either way each member keeps its record.
46. **Background.** Only suspension stops a peer: when the operating system suspends the app (E4 rule 12's suspension triggers on iOS and Android) or the web document becomes hidden, `NetSession::backgrounded` queues `Suspend` and sends it at once from inside the call (a hidden tab gets no further frames), then stops running ticks; others show "<player> left the app", extend that peer's drop timeout to 20 seconds and stall at `C + P` as for any silent peer. Losing focus alone (another window in front, a blurred browser tab that stays visible) does not suspend: the match keeps running, and while the window does not have focus the runner holds input (rule 44), so the peer sends idle inputs. The online web player therefore does not stop time on blur, unlike an offline attended game (`crates/web/src/lib.rs:113`). The lifecycle bits are never sent (rule 9); online they are not recorded. On `foregrounded` (and on the first update after any gap in which the peer ran no frames) the peer first resets every other peer's last-receipt time, its host-loss timer and its reliable channels' delivery timers to `now_ms`, so its own suspension never makes it suspect anyone or abandon the match; then it sends `Resume`: if it was dropped it rejoins (rule 16), otherwise it catches up (rule 39) and continues.
47. **Status for players.** Hosts show: waiting for a player (rule 6), catching up with progress (rule 39), a player suspended or dropped (rules 15 and 46), a desync (rule 23), "Joining is off: the host lost the lobby" (rule 15), and in the F3 overlay per link RTT, advantage, `D`, the last rollback depth, re-run ticks per second, stalls and removed presented events.

### Performance

48. **The frame budget.** On a frame with a rollback, the work is at most: restoring one state, re-running up to `P` ticks, running up to `P + 1` new ticks (in practice 1 or 2), cloning one state per tick run, one hash per confirmed tick, and encoding one datagram per link. A game is **netplay-ready** on a platform when `linterna netplay-bench <game>` (rule 49) reports a 99th-percentile worst-case frame (a rollback of `P` ticks plus 2 new ticks) under half a frame at the game's tick rate (8.3 ms at 60 Hz), release build, on the platform's reference machine: for macOS and the web the development Mac the LOG names (the web in Chrome there), for Linux the Hetzner gate server. iOS and Android have no bench in v1 (no headless way to run one there); their figures come from the F3 overlay during the manual checks of test 40, and a device bench is queued. The engine's own overhead per frame outside the game's ticks and clones (merge, prediction, codec, bookkeeping) is under 0.2 ms at four slots, measured the same way.
49. **How it is measured.** `netplay-bench` runs headless on native: the game from its default config through `sync_test`-style forced rollbacks of depth `P` every frame on a fixed input script for 3600 ticks, timing each frame with `std::time::Instant`, and reports p50, p99 and maximum frame time, state clone time and bytes (serialized JSON length as a proxy), ticks per second and the engine overhead separately. The browser figure comes from the web player's `netplay_bench(game)` export, timed with `web_time::Instant` (std's `Instant` panics on wasm), run by hand in Chrome and recorded in the LOG with the machine. Timings are reported, never gated (the gate's machines differ); what the gate checks is deterministic: a frame never runs more than `P + 1` new ticks plus `P` re-run ticks (rule 6), counted by `TimelineStats`.

### Conformance

50. **Suites any implementation runs.** `netplay::conformance` is library code with three entry points: `transport(&mut impl TransportHarness)` for every `Transport` adapter, `lobby(&mut impl LobbyHarness)` for every `Lobby` provider (`LobbyHarness::advance_clock` is optional: a provider that cannot move its server's clock, such as `wrangler dev`, skips the expiry cases and the report says so), and `game::<G>(config, seed)` for every game that turns `NETPLAY` on (the sync test of rule 8 and a two-peer match over `SimNet` with jitter, loss and reordering whose replays match a plain session). A game's own tests call `conformance::game::<G>`; RN-31 adds it for Pong and RN-33 for Tag.
51. **Deterministic network simulator.** `SimNet` is part of the `netplay` crate: a virtual microsecond clock (millisecond values in the protocol are derived from it), any number of endpoints, and per directed link a seeded `LinkModel { latency_ms, jitter_ms, loss_per_mille, duplicate_per_mille, reorder_per_mille, bandwidth_bytes_per_ms, mtu }` plus scripted events (a link down from `t1` to `t2`, a peer frozen as if backgrounded, a partition). Its random numbers come from its own seeded generator (the same xorshift family as `TickCtx`, never the OS), so a given seed and script produce the same delivery schedule on every machine, and a failing case reproduces exactly from its seed. Each peer's frames run at a scripted frame time (16667 microseconds by default, or a jittered schedule) on the virtual clock. Nothing in the gate reads a real clock or a real socket except the adapter tests of `UdpTransport` and the WebSocket relay on `127.0.0.1`, test 39, RN-30a's `online_room` test over the development server on `127.0.0.1`, and RN-32's bench test (which asserts only counts, never times).

## Error behavior

- `Netplay::players` with `min > max`, `min == 0` or `max > 4` panics. Used for `Game::NETPLAY`, an associated constant, the panic happens in const evaluation, so a game with bad bounds fails to compile once anything uses its `NETPLAY` (every host does); an unused constant is not evaluated.
- `Timeline::add_input` returns `NetError::Conflict { slot, tick }` for a different input on a tick whose input is already known, `NetError::TooFarAhead` past `current + P + 64`, and ignores an identical repeat.
- `Peer::host` returns `NetError::Config` when `init` (or `init_launched`) fails on the agreed config or `D + P` is 0. A `Peer::join` meets those failures only after `Welcome`: it then leaves, and `outcome()` is `MatchEnd::Abandoned { reason }` naming the `NetError::Config` or the refusal (rule 18).
- Decoders return `WireError` with the offset and what was wrong; `Peer::receive` counts and drops (rule 36).
- `NetSession::frame` never fails: everything becomes a `NetStatus` change or a `MatchEnd`.
- `MatchEnd` is `Ended { reason }` (the game's `END_SESSION`, the match host left, or the last other player left), `Left` (this peer left), `Abandoned { reason }` (this peer was dropped, lost the match host, its transport failed, its handshake failed or its join was refused), or `Desync { tick, reason }`.

## Conformance tests

All run headless in the gate on `SimNet` unless marked. Test files are new files in each crate's `tests/` (merged harnesses where the crate has one, PROCESS 6.1i). Each test names the rule it checks. "Pong" is `pong::Pong` with both sides `Human`; "Tag" is `samples::tag::Tag`; "Counter" is `netplay::conformance::Counter`, a test game whose state is a running hash of its inputs, the tick and `connected` for every slot, which emits one event per non-idle slot input and implements `SaveGame`; `PlainCounter` is the same game without `SaveGame`, and `CounterDrift` is the same game under the same name that adds 1 to its state at a drift tick given in its config (default 500; test 24 sets it per case).

### `game` (RN-1, RN-2)

1. `net_inputs_are_absent_locally`: every file in the repository that holds recorded `Inputs`, listed by name (the test fails if one is missing): the `inputs` arrays of the replay- and shell-shaped `fixtures/input-contract/lantern-replay.json`, `lantern-short-replay.json`, `pong-replay.json`, `pong-short-replay.json`, `lantern-shell.json`, `pong-shell.json`, `crates/app/tests/data/physics-baseline-lantern.json`, `physics-baseline-pong.json`, `crates/lantern/tests/data/shift_run.json` and `crates/teatime/replays/tour.json`, and the whole of the list-shaped `fixtures/input-contract/catch-up.json`, `named-bindings.json`, `pad-slots.json`, `quantization.json`, `recording-aim.json`, `same-batches.json` and `tap.json` (each an array of `Inputs`; `legacy-bindings.json` holds bindings, not `Inputs`, and is not read). Each parses, re-serializes with no `net` key anywhere, and re-parses to an equal value; `Inputs::default().net` is `None` (rule 1). (Byte equality with the files is not asserted: some were written by older writers, pretty-printed or with fewer than four players.)
2. `net_inputs_round_trip_and_clamp`: `net` with each field set round-trips through JSON; `clamped` masks `present`, zeroes an out-of-range `ui_player` and a `ui_player` without `ui`, and rebases pointers; an unknown field inside `net` is a parse error.
3. `connected_pointer_and_ui_player_read_local_and_online`: locally `connected(s)` is true for 0 to 3, `pointer(0) == mouse`, `pointer(1..)` is `None`, `ui_player()` is 0; online they read `net`.
4. `netplay_declaration_defaults_off`: `Game::NETPLAY` defaults to `OFF`; `Shell<G>::NETPLAY` is `OFF` for a `G` that turns it on; `players(2, 4).drop_in(true)` reads back.
4a. `prepare_inputs_checks_candidates_in_slot_order`: with a tree where slot 0's candidate is disabled and slot 2's is valid, the result has slot 2's action and `ui_player` 2; with none valid, `ui` is `None` and `ui_player` 0; `inputs.ui` itself is ignored; for a local session (`Session::step`'s zero or one candidate, no `net`) the result equals what `Session::step` recorded before this step, a recorded online tick re-checked through `Session::step` gives the same `ui` and `ui_player`, and a re-clamp of the result is a no-op.

### Merge, prediction and the timeline (RN-3 to RN-6)

5. `merge_follows_rule_9`: tables of slot inputs and masks give the exact `Inputs` and candidate list: absent slots idle and offering no candidate, `mouse == pointers[0]`, `ui` left `None`, every present slot's UI action returned as a candidate in slot order, lifecycle bits cleared; and through `prepare_inputs` on a test tree, the first passing candidate wins.
6. `prediction_repeats_and_never_repeats_ui`: rule 10 for each field; a slot never heard predicts idle.
7. `timeline_without_latency_never_rolls_back`: inputs arriving before they are due give zero re-run ticks and hashes equal to a plain `Session` on the merged inputs.
8. `timeline_rolls_back_from_the_earliest_wrong_tick`: two late corrections in one frame give one rollback from the earlier tick; a correct prediction confirmed late re-runs nothing; the final hashes equal a plain session.
9. `timeline_stalls_at_the_prediction_window`: with one slot silent, exactly `P` ticks run past the frontier and the next `advance_to` stalls; an `advance_to` asked for 100 ticks runs at most `P + 1`; `ran + reran` per call never exceeds `2P + 1` (rule 6, rule 49's counted bound); the sampler is called once per new tick with the state before it, and with `D = 0, P = 0` the timeline refuses to start, and with `D = 1, P = 0` it runs tick 0 at once and one tick per call as inputs arrive.
10. `confirmed_history_is_a_standard_replay`: `record()` verifies with `verify::<G>`, `to_session()` steps to the same hashes, and a conflicting input for a confirmed tick is `Conflict`.
11. `sync_test_passes_for_engine_games`: `sync_test` at depths 1, 2, `P` and `P + 1` for Counter, Pong, Tag and the physics fixture game.
12. `sync_test_catches_a_state_clone_bug`: a test game whose `Clone` drops a field, and one that reads a `static` counter, both fail `sync_test` naming the first differing tick (rule 8).

### Wire and reliable channel (RN-8, RN-10a, RN-10b)

13. `wire_round_trips_every_message`: proptest over every datagram kind and `SlotInput` shape; encoded size of 64 identical ticks for 4 slots is at most 40 bytes per slot.
14. `wire_refuses_garbage_without_panicking`: proptest of random bytes, truncations and length fields past the end: every decode is `Err`, none panics, no length field can make a decoder reserve more than the bytes left in the datagram (a length past the remaining bytes is `WireError::TooLong` before any allocation, checked by datagrams whose length fields claim up to `u32::MAX`).
15. `reliable_channel_delivers_in_order`: over `SimNet` with 30 percent loss, duplication and reordering, 1000 messages from 1 byte to 256 KiB arrive once, in order, intact; with the link down past `DROP_AFTER_MS` the channel reports the link silent.

### Simulator and transports (RN-9, RN-24, RN-26, RN-27)

16. `simnet_is_deterministic`: the same seed and script give the same delivery schedule (every datagram's send and receive time) twice; another seed gives another.
17. `simnet_models_each_impairment`: measured over 10000 datagrams, loss, duplication and reordering rates fall within 1 percentage point of the model, latency within its jitter range, and bandwidth caps queue.
18. `transport_conformance_loopback` (and per adapter `transport_conformance_udp`, `transport_conformance_relay`): datagrams up to 1200 bytes arrive intact or not at all, never merged or split; oversize sends are not delivered and `oversize_refused` counts them; `LinkEvent::Up` precedes the first delivery and `Down` follows a closed peer; each delivery names the true sender, and a datagram sent from an endpoint not given for that `PeerId` is not delivered as that peer (rule 36a); `poll` never blocks (the socket adapters run in non-blocking mode, asserted by 1000 `poll` calls on an idle link finishing in under 2 seconds in total).

### Protocol (RN-11 to RN-16)

19. `two_peers_match_a_plain_session`: Pong between two peers over `SimNet` with 40 ms latency, 15 ms jitter, 2 percent loss and 1 percent reordering, scripted inputs for 3600 ticks: over the ticks both members have confirmed, their records' `inputs` and `hashes` are identical, both verify with `verify::<Pong>`, and each equals a plain session run on the same inputs (RN-12a); played to an agreed end, their `RecordDigest`s agree (RN-15b's test re-runs this match to its end).
20. `four_peers_and_a_couch_pair`: Counter with three peers owning slots {0}, {1, 2} and {3}: rule 11 mapping, identical records, presence bits all set; with an oversize script (every slot's input changing every tick with UI actions) each input datagram stays within `MAX_DATAGRAM` by trimming and the records still match (rule 17).
20a. `four_peers_over_the_relay_stay_under_its_rate` (RN-17): four Counter peers and two spectators whose transport is `MemoryLobby`'s relay, at 120 frames per second for 600 ticks, with a third spectator joining at tick 300 and pulling the history from tick 0 while play goes on: no member exceeds 240 relay frames in any second, nothing is dropped by the rate limit, and the records match (rules 17, 31).
21. `handshake_refuses_mismatches`: a different protocol version, game name or fingerprint (a Counter variant with a different rule) is refused with the rule 18 message; an engine version difference alone is accepted.
22. `input_delay_auto_follows_rtt`: `Auto` picks the rule 4 value for RTTs of 20, 80, 160 and 300 ms, and ticks before `D` are idle (RN-11); RN-12a's test adds that no input datagram carries a tick before `D`.
23. `time_sync_converges`: with `P = 8`, a peer started 4 ticks ahead converges to within 1 tick of advantage in at most 1200 ticks without running extra ticks, and neither peer drops a due tick other than the slowdown's skipped ticks; a peer started 20 ticks ahead converges too, discarding owed ticks only while stalled (rule 19).
24. `checksums_detect_a_desync`: `MatchHarness` takes each peer's game type separately; one peer runs `Counter` and the other `conformance::CounterDrift`, which has the same name and the same rules for 120 ticks (so the same fingerprint) and adds 1 to its state at tick 500. Both peers end with `Desync` at the first checksum at or after 500, both `DesyncReport`s hold both hash lists over the window from the last agreed checksum, and the first differing tick named is 500; a match of 216000 ticks (an hour at 60 Hz) desyncing at its end exchanges its report within 10 seconds of virtual time (rules 20, 23, 24).
25. `conflicting_inputs_end_the_match`: a datagram from the slot's owner carrying a different input for a tick already known ends the match as a desync; inputs for a slot the sender does not own, outside forwarding, and a datagram whose header names another sender, are dropped and counted, and 101 of them in 10 seconds make the sender silent (rules 17, 36, 36a).
26. `a_silent_peer_is_dropped_at_an_agreed_tick`: three peers, match host A and members B and C; C goes silent after its inputs reached B but not A. A queries B, sets the drop tick from B's reply, fetches the gap from B with `InputRequest`, sends `DropAt`, and both survivors' records match, with C's slot absent and idle from the drop tick (rule 15). Variants, each ending with matching records for the members that continue: (a) the match host goes silent: B and C end `Abandoned` ("lost contact with the host") after `DROP_AFTER_MS`, their records agree over the ticks both confirmed and no digest is compared; (b) the A to C link is cut while B reaches both: A suspects C and queries B only, drops C, and C ends `Abandoned` on losing the host while A and B continue; (c) the B to C link is cut while A reaches both: B's `DropSuspect` names C, A puts C (the higher slot of the pair) into `S`, queries B, drops C, and while the `DropAt` to C is delayed C keeps running and sending inputs and checksums for ticks past its drop tick, which disturb nothing, until the `DropAt` reaches it and it ends `Abandoned`; (d) B's `DropReply` is delayed past `AGREE_TIMEOUT_MS`: a second query runs with B in `S`, B's late reply to the first query is ignored, B is dropped and ends `Abandoned` on the `DropAt`, and B's checksums after its drop are ignored, including one for a checksum tick between C's `d` and B's own `d` that B confirmed with C present (the same case is checked in (j)); (e) C's late inputs for ticks past the freeze arrive after the replies and are ignored; (f) a four-peer match loses two members at once, the second detected during the first's query (a restart that needs fresh replies covering both), and one `DropAt` drops both; (g) a `DropAt` that arrives after input datagrams of the newer epoch: nothing is confirmed under the new epoch before it; (h) a `JoinRequest` that reaches the host during a drop query is answered after the `DropAt`, with the next epoch (RN-16b); (i) a forged `DropAt` from a non-host member is dropped and counted; (k) C's `Checksum` for a tick at or past its `d`, sent after its upload recovers, reaches B before the `DropAt` does and is discarded when B applies the `DropAt`, not compared; (j) B, the member that held C's inputs, is lost while A fetches the gap: B joins `S`, a new query runs, and A and the rest still agree.
27. `a_dropped_peer_rejoins_its_slot`: the peer comes back after 8 seconds, catches up, and is present from its agreed join tick with its inputs, also for a game with `spectators(false)` and over the relay, and with a couch peer rejoining two slots; its rejoin token lets it in although the game has no `drop_in`, and a stranger with the room code but no token is refused; the room is not "full" because the host removed the dropped member (this case and the relay case run through `NetSession` and `MemoryLobby` in RN-18b; the rest through `MatchHarness` in RN-16b); the hand-over works when tick `j - 1` is not yet confirmed as `JoinAt` arrives, and when a drop happened between the joiner's `Welcome` and its `JoinAt`, and when a joiner crashes after its `JoinAt` before sending any input and is dropped with `d = j`, its join replaced (rule 14), and when the dropped old identity was ahead of the host (its `d` past the host's newest scheduled tick), where `j` lands after `d` and the joiner of a different free slot still gets the dropped slot's inputs below `d` in the confirmed stream; a rejoin whose old lobby connection still lingers gets `JoinFailed { full: true }`, retries, and gets in once the host removes the old identity (RN-18b); its first inputs, sent before its `JoinAt` arrived at a member, are held, not counted as hostile, and the players' `Inputs` it received while catching up were ignored without counting; all three records match (rules 16, 16a, 36).
28. `late_join_takes_a_free_slot_only_with_drop_in`: refused for a game without `drop_in`; accepted with it; `conformance::Counter` (which implements `SaveGame`) joins by state transfer and its first checksum matches, and its record starts at the transfer tick; `conformance::PlainCounter` (the same rules without `SaveGame`) catches up from tick 0 and its record is a full replay; the joiner's decision is a pure function `join_estimate(frontier, history_bytes, measured_ticks_per_second) -> Duration` tested directly at the 60-second boundary, and a joiner whose `SpectateAccept` reports a history over that limit for a `PlainCounter` does not join (the frontier is reported, not played, so the test stays short); two hosts with the same game seed and different `random` sources issue different tokens; a joiner's inputs from its join tick to its first scheduled tick are idle; the joiner's and the full members' `RecordDigest`s agree on their shared blocks (rules 4, 16, 22, 39).
29. `spectators_watch_confirmed_ticks`: a spectator 60 ticks behind sees only confirmed inputs, never rolls back, checks checksums, recovers from 20 percent loss of `Confirmed` datagrams through acknowledgements and `HistoryRequest`, and its record equals the players' up to its tick; a forged `Desync` from it is dropped and counted and ends nothing (rules 34, 36).
30. `suspend_extends_the_timeout`: a peer that sends `Suspend` and is silent for 12 seconds is not dropped; silent for 25 it is; in a three-peer match where the suspended peer had acknowledged everything, the other two keep hearing each other through the 100 ms keep-alive and neither is dropped (rules 17, 46).
31. `leave_drops_at_once`: a player that leaves is dropped without waiting for the timeout; the match host leaving ends the match for everyone as `Ended` at the frontier it reported, with every member's record reaching that frontier and digests compared; the last other player leaving ends it; a game's `END_SESSION` ends it for every member at the same tick with digests agreeing (rules 22, 45).
32. `hostile_traffic_cannot_crash_a_peer`: a third endpoint on the same `SimNet` sends random datagrams with the right header, inputs far ahead, and unknown kinds at 1000 per second: the match completes with identical records, every hostile datagram is counted and the hostile endpoint is reported silent (rule 36); when the hostile endpoint is a slot owner, its drop by rule 15 is checked in RN-15a.
33. `stall_shows_waiting_after_30_ticks`: `NetStatus` reports waiting for the silent slot after 30 stalled ticks, not before (rule 6).

### Host (RN-18, RN-19)

34. `net_session_presents_each_event_once`: Counter over `SimNet` with heavy reordering: across every frame, `present` contains each event key at most once; every confirmed event appears in `confirmed` exactly once, in tick order; removed presented events are counted (rules 41, 42).
35. `online_ignores_saves_profiles_and_cycling`: a launch game with `SaveGame` online: save and load requests produce the toast and no write, `PROFILE` writes nothing, `END_SESSION` ends the match for both peers at the same confirmed tick (rules 3, 42).
36. `background_suspends_and_resumes`: `backgrounded` sends `Suspend`; `foregrounded` after a drop rejoins; `set_input_held(true)` keeps the match running with idle local inputs; lifecycle bits never appear in the record (rules 44, 46).
37. `desync_writes_a_bug_report_with_both_replays`: through `NetSession` and a temporary report folder: the folder holds both replays, the `NetplayRecord` and `desync.json` with the rule 24 fields; a `ReportSink` given to the session receives the bundle once.

### Lobby (RN-23, RN-25, RN-26, RN-29)

38. `lobby_conformance_memory` (and `lobby_conformance_devserver` over `127.0.0.1`; the Cloudflare adapter runs the same suite against `wrangler dev` in its own repository): create returns a valid code and the room records the game's `Netplay` limits, a member asking for more slots than are free is refused with `JoinFailed { full: true }`, `remove_member` by the host closes that member's connection and frees its slots, `start` gives every member the match id and a later joiner gets it in `Joined`, join is case- and dash-insensitive, the fifth player is refused when four slots are taken, spectators up to 16, host assignment and hand-over when the host leaves (never while the room is in a match: the role stays with the match host), `signal` reaches only its addressee, relay frames reach the named member or the named group (members, players, spectators), stamped with the sender's `PeerId` whatever the client wrote, over-size frames are refused, the 241st frame in a second is dropped, an empty room expires (with an injectable clock), and nothing from one room reaches another.

### End to end (RN-31; not in the gate except the first)

39. `pong_online_over_the_devserver` (gate, `127.0.0.1`): two `NetSession`s of Pong through `RoomClient` and the development server's relay for 600 ticks with scripted inputs: identical records that verify.
40. Manual, recorded in the LOG with screenshots: two browsers on two machines through the Cloudflare lobby (WebRTC), a browser and the native window through the relay, and two native windows over UDP on a LAN, each for a full Pong match; the F3 overlay's figures are written down.

## Steps and landing order

The plan (`docs/superpowers/plans/2026-12-14-rollback-netcode.md`) splits this into gate-sized steps numbered RN-1 to RN-34, some in parts, 46 gated steps in this repository, with parallel lanes, plus one external lane (RN-29) in `linterna-cloud`. Dependency approvals land as their own steps before any crate uses them (PROCESS 6.1h).

## Decisions (2026-12-14, my calls)

1. **Our own rollback core, not GGRS.** GGRS is a good GGPO port, but Linterna already owns the hard parts (exact state clones, recorded inputs, replays that verify by hash) and needs things GGRS does not have: the merge of four-slot `Inputs` with UI actions and pointers, standard replays of the confirmed history, fixed-point-only time sync, a sans-IO peer driven by a deterministic network simulator in the gate, and a provider-agnostic lobby. Adapting GGRS's config, its bincode input encoding and its own sockets would cost more than the core it saves.
2. **Peer-to-peer rollback, not a server.** It is the only model that gives online play to every deterministic game with no server code and no per-game logic, which is the feature's promise. Its limits are stated in rule 37.
3. **A confirmed history plus a speculative ring, not `Session`.** `Session`'s snapshot thinning and truncation are right for record and seek and wrong for a per-tick ring; the confirmed history still produces `Session`'s replay format exactly, so nothing downstream (verify, the agent, bug reports, the web verifier) needs to know about netplay.
4. **The relay is the cross-play path.** A WebSocket relay works from every browser and native build, through every NAT, with one new crate (`tungstenite`) on native. WebRTC gives browser-to-browser direct links with no new crate. Native WebRTC (str0m, sans-IO) would give native-to-browser direct links but is a large dependency; it is queued (RN-F) behind measurements of relay latency.
5. **Shared UI, slot 0 owns `mouse`, per-slot pointers in `net`.** The UI toolkit is one focus and one queue; per-player menus are out of its scope. Lowest-slot arbitration is deterministic and collisions need two actions on the same tick; the losing action is dropped like any rejected one and not re-queued, so two players typing into shared text fields at once can lose characters, which v1 accepts. Keeping `mouse` as slot 0's pointer makes every single-mouse game work online unchanged, and `pointer(s)` serves games that want every player's pointer.
6. **Desync ends the match with a full report, no resync.** Resync would need state transfer for every game (only `SaveGame` games can deserialize state) and would hide the very bugs determinism must not have. The report with every side's replay is what fixes them.
7. **Presented events are not taken back.** Cancelling sounds needs per-voice handles across the audio backends; GGPO-style games accept the rare wrong cue. The count in `NetStatus` tells us whether that is true for our games.
8. **Join codes, no public room list.** A public list needs moderation and abuse handling the owner has not asked for; codes cover playing with friends. Public matchmaking is a later provider feature behind the same `Lobby` trait.
9. **No netplay under `Shell<G>`.** The shell's title, pause and saves are single-player structures (its pause would stop every peer, its saves are off online); a game that plays online draws its own menus, as launch games do (E4 decision 9).
10. **Fingerprint by running the game.** Comparing a build hash would need every game to version itself; running 120 ticks of a fixed script catches any rule change that matters, costs a few milliseconds, and needs nothing from the game developer.
11. **Integer everything.** Time sync, RTT and the simulator use integer milliseconds and ticks, so the protocol's decisions reproduce exactly under `SimNet`, and the `netplay` crate can join the float-free list (RN-7 adds it to `FLOAT_FREE_CRATES`).
12. **One view per device is queued.** Choosing cameras per device needs the local slots in `Game::render`, which today gets only the state; adding a presentation context there is a separate change to the render seam. Online, a split-screen game stays split in v1.
13. **The fingerprint uses the match's config.** The host sends the agreed config in `Welcome` before the fingerprint is compared, so no game needs a default config or a version string.
14. **One match host decides membership, with no migration.** Agreement among equals on who dropped, under partitions and lost messages, needs a consensus protocol; a single author of roster changes needs none, and every member already trusts the host for the config and seed. The cost: when the host leaves or is lost, the match ends for the other members (with records kept). Host migration is a later feature if matches of three or four players show it is needed.

## Review notes

Review rounds are recorded at the end of the plan.
