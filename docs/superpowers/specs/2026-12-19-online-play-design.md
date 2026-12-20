# Online play you can try (OP): design

Status: lane approved by the owner on 2026-12-19. This document is the lane's design and plan; it went through adversarial review (rounds at the end) and needs no owner approval (PROCESS rule on plans).

## Goal

Two people play Pong against each other with rollback netplay, from two browsers (the web build) or two native desktop builds or one of each. One of them presses Host and reads out a six-character code; the other types it and presses Join. Both connect to a relay that forwards bytes between them. Nothing about the game's state depends on the relay.

Across the internet this needs a relay both can reach. OP builds two: the development server (`linterna netplay-server`, plain `ws://`, for a LAN or a machine with an open port) and the Cloudflare adapter (`wss://`), which is written and tested but not deployed: deploying it is the owner's decision (see "What deploying would need"). Until then, internet play works through a development server on a reachable host.

Done means:

1. `netplay::conformance::transport` (contract test 18) passes over the new relay transport, both through an in-process relay and through a localhost WebSocket relay server.
2. A headless test plays two Pong peers through the localhost relay to the same confirmed state hash, and a second through the in-process relay.
3. The web Pong page has Host and Join (with a code field) controls that play an online match.
4. The native app has `linterna online <game> --relay URL (--host | --join CODE)` (a window; there is no default relay for native builds until one is deployed) and `linterna netplay-server [--bind ADDR] [--port N]` (the development relay), with a `--headless` mode agents and tests use.
5. `docs/GUIDE.md` has an "Online play" section.
6. A Cloudflare adapter (a Worker in TypeScript with Hono and one Durable Object per room) exists with its own tests, and nothing is deployed.

## What exists (checked on `fbda403e`)

- `netplay` (RN-3 to RN-14): the sans-IO `Peer<G>` with handshake (`Hello`, `Welcome`, `Ready`, `MatchStart`), input exchange with rollback (`Timeline`), time sync, checksums and desync reports; the `Transport` trait, `Loopback`, `Links` (per-peer routing with group fan-out), `OwedTicks` (the frame clock of rule 19), `SimNet`, `MatchHarness` and the transport conformance suite. `Peer` is driven by `receive(from, bytes, now_ms)`, `update(due, now_ms, sample)`, `drain(out)` and `link(event)`. Drops, leaving, spectators and joins (RN-15, RN-16) are not built: a match runs until a desync, the end of the program, or a `LinkEvent::Failed`.
- RN-22 approved `tungstenite` and `rustls` in the gate's `APPROVED` list; no crate uses them yet and `netplay_native` does not exist.
- There is no lobby, no relay, no `NetSession` (RN-18), no online runner for desktop (RN-20) or web (RN-21), and Pong does not declare `NETPLAY`.
- The rollback plan (`docs/superpowers/plans/2026-12-14-rollback-netcode.md`) schedules all of that as RN-15 to RN-34, 30-odd steps behind drops, joins and runner refactors.

## Approach: a thin slice through the planned design

OP builds the smallest path that makes two people play, without waiting for the rest of the RN plan and without contradicting it:

- **The relay protocol is the contract's protocol (rules 29 to 32), minus what two players do not need.** One WebSocket per member, JSON text frames for room control, binary frames for relayed datagrams with a 2-byte destination that the server replaces with a 2-byte sender it stamps itself, join codes from rule 30, the 240-frames-per-second limit of rule 31. OP writes `docs/netplay-protocol.md` (the document RN-23a was to create) with only the frames OP uses; signaling, readiness, `remove_member` and ICE are listed there as reserved for RN-23 to RN-28, which add frames without changing these.
- **`OnlineMatch<G>` is a stand-in for `NetSession`, not a replacement for it.** It owns one room client, one `Peer<G>`, `Links` with the relay transport, and `OwedTicks`, and exposes one `frame` call. It does only what a two-player match with no drops needs. When RN-18 lands, `NetSession` takes over and `OnlineMatch` either becomes a thin wrapper or is removed; the runners call it through a handful of methods so the swap is local.
- **Runners are thin.** The native window and the browser page each get a small online loop (input sampling, drawing the speculative state, a status line) that calls `OnlineMatch::frame`. They do not touch `LiveSession`, `GameRunner` or the web `Player`, so OP does not collide with RN-20 and RN-21's refactors.

### Why not follow the RN plan's order

RN-23 to RN-31 assume `NetSession`, drops and joins, which are about twenty gated steps away. The owner asked for something people can try now. OP stays in the crates the contract assigns (`netplay` for pure code, `netplay_native` for sockets, `web` for the browser, `app` for commands) and speaks the contract's wire protocol. Where OP's types differ from the contract's, they take different names, so no later step finds a frozen test using a contract name for something else. "Changes to the RN plan and contract" below lists every difference and the RN step it changes.

## Changes to the RN plan and contract

OP's tests become immutable when they merge, so the RN steps that come later build on OP's names rather than reusing them. Each row is a decision recorded here and in OP-0's LOG entry; the RN plan gets a note pointing at this section in OP-0.

| OP item | Contract or plan | Decision |
|---|---|---|
| `docs/netplay-protocol.md` (version 1: connect, `hello`, `joined`, `member_joined`, `member_left`, `start`, `starting`, `error`, relay frames) | RN-23a creates it | OP creates it. RN-23a extends it with signaling, readiness, `remove_member` and ICE frames; version 1 frames do not change. Only examples marked `<!-- frame -->` are parsed by OP-1's test, so RN-23a may add other JSON (the `/v1/ice` answer) freely. `hello` gains `max_slots` now (the game's `Netplay` maximum) so RN-23a need not change it. |
| `netplay::lobby::rooms::Rooms` | RN-23a's `netplay::lobby::rooms` (the pure room logic) | Same module and purpose. RN-23a adds signaling routing, spectators, host hand-over and `remove_member` to it. OP's tests are `relay_*.rs`, so RN-23a's planned `lobby_rooms.rs` and `lobby_memory.rs` names stay free. |
| `netplay::lobby::{LobbySocket, LobbyProvider}` and `RoomConnection` (the sans-IO client over one socket) | The contract's `Lobby` trait, `LobbyEvent`, `Ticket`, RN-23b's `RoomProtocol` | Different names on purpose: OP's client is not the `Lobby` trait. RN-23b implements `Lobby` (with `RoomProtocol`) over the same `LobbySocket` and `LobbyProvider`, and `RoomConnection` becomes a thin user of it or is removed with its tests left in place as a compatibility check. |
| `netplay::lobby::MemoryRelay` | RN-23b's `MemoryLobby` | Different name: `MemoryRelay` is a provider of sockets; `MemoryLobby` is a `Lobby`. RN-23b may build `MemoryLobby` on it. |
| `netplay::lobby::RelayTransport` | The relay `Transport` of `RoomClient` (RN-26) and `WsRelay` (RN-27) | OP's is socket-agnostic, so RN-26 and RN-27 reuse it instead of writing two. |
| `netplay::online::OnlineMatch` | `NetSession` (RN-18) in `runtime::netplay`; `netplay::online` holds `Online`, `OnlineAction`, `validate_online` (RN-18b, RN-20c) | `OnlineMatch` lives in `netplay::online` beside the types RN-18b adds there (no name overlaps). When `NetSession` lands, the runners switch to it and `OnlineMatch` stays as the headless driver or is retired by a `--refactor` step. |
| `netplay_native::{WsSocket, UrlLobby, devserver}` | RN-25 `devserver`, RN-26 `RoomClient` | OP does RN-25's development server (on `Rooms`, as planned) and the socket half of RN-26. RN-26 shrinks to the `Lobby` implementation over `WsSocket` and `lobby_check`. OP's example is `relay_check`, so `lobby_check` stays free. |
| `linterna online <game> --host / --join CODE` | RN-30a `linterna play <game> --host/--join` | A separate subcommand, because `play`'s arguments travel through `GameCommand::Play`, which game repositories build too; changing it would break them. RN-30a may add `play --host/--join` as aliases. |
| `linterna netplay-server` | RN-25 | Same name and purpose. |
| `web::start_online(canvas, game, lobby_url, name, action, code)` | RN-30b, same signature | Same name and signature; OP's version uses the relay only. RN-30b adds WebRTC (RN-28) inside it. |
| `cloud/netplay-relay/` in this repository | Contract rule 29 and RN-29: in `linterna-cloud` | This lane may not touch other repositories. The adapter is self-contained (its own `package.json`) so moving it to `linterna-cloud` later is a copy; RN-29 then adds `/v1/ice` and TURN there. Rule 29's location is amended to "in `linterna-cloud`, or `cloud/netplay-relay/` until moved". |
| Pong `NETPLAY = players(2, 2)` and `online_config` | RN-31 | Done early; RN-31 keeps its manual checks and bench figures. Its planned first failing test (red because `NETPLAY` is `OFF`) is no longer red after OP-4, so RN-31 picks a new one (an online runner check). |
| The `netplay_native` crate | RN-24 creates it with `--allow-new-member` | OP-6a creates it. RN-24 adds its WebRTC half to the existing crate (no new-member flag). |
| `netplay::conformance::lobby` (rule 50) run against the development server and the Cloudflare adapter (rule 29) | RN-23b writes the suite | OP builds both providers without that suite; its own tests cover the same cases. RN-23b runs its suite against OP's `devserver` and, through `relay_check`-style tooling, against `wrangler dev`, and fixes either provider if a case fails. |

## Design

### Crates and files

| Crate | Adds | Notes |
|---|---|---|
| `netplay` | `lobby` module: protocol constants, join codes, frame codecs (`lobby::frames`), the pure room server (`lobby::rooms::Rooms`), the provider traits (`LobbyProvider`, `LobbySocket`), the client (`lobby::client::RoomConnection`), the relay `Transport` (`lobby::RelayTransport`), the in-process provider (`lobby::memory::MemoryRelay`); `online` module: `OnlineMatch<G>` | Stays pure: no sockets, no clocks, compiles for wasm32. `serde_json` is already a dependency. |
| `pong` | `NETPLAY = Netplay::players(2, 2)` and `online_config` that makes both paddles human | Game crate. Offline behavior and every existing hash are unchanged (rule 1: `NETPLAY` is read only by netplay hosts). |
| `netplay_native` (new) | `WsSocket` (a `LobbySocket` over a `tungstenite` client, `ws://` and `wss://`), `UrlLobby` (the `LobbyProvider` for a URL), `devserver` (the protocol over `tungstenite` on a `TcpListener`, one thread per connection, `Rooms` behind a `Mutex`), example `relay_check` | `--allow-new-member netplay_native`. Uses only approved crates. |
| `app` | `linterna netplay-server [--bind ADDR] [--port N]`, `linterna online <game> --relay URL (--host \| --join CODE) [--name N] [--headless --ticks N --script SEED]`; the windowed online runner `app::online` | `crates/app/Cargo.toml` gains `netplay`, `netplay_native` (protected edit). |
| `web` | `BrowserSocket` (`web_sys::WebSocket`), `start_online(canvas, game, lobby_url, name, action, code)`, `online_status()`, the browser online loop | `crates/web/Cargo.toml` gains `netplay` and five `web-sys` features (protected edit). `js_sys` comes through `web_sys::js_sys`, as the crate already does. |
| `xtask` | Host and Join controls in `xtask/assets/pong.html` | Additive; every string the existing page tests look for stays. |
| none (TypeScript) | `cloud/netplay-relay/`: Worker, Durable Object, vitest tests, `wrangler.jsonc` | Not a Cargo member; not run by the gate. |

### The protocol (written in full in `docs/netplay-protocol.md`, OP-0)

- **Connect.** `GET <base>/v1/rooms/new` creates a room; `GET <base>/v1/rooms/<CODE>` joins one. Both are WebSocket upgrades. The code in the path is normalized (rule 30: case, spaces and dashes ignored) before lookup.
- **First client frame** (text, within 5 seconds of opening, else the server closes): `{"type":"hello","protocol":1,"game":"pong","name":"Ada","slots":1,"max_slots":2,"links":0}`. `slots` is 1 to 4 (0, a spectator, is refused in OP with `reason: "spectators_unsupported"` until RN-16a); `max_slots` is the game's `Netplay` maximum, and the room keeps its creator's value and refuses joins past it; `name` is 1 to 24 Unicode scalar values with no control characters; `game` is 1 to 32 bytes of `[a-z0-9_-]`.
- **Server answers** (text):
  - `{"type":"joined","me":1,"host":1,"code":"K7MQ2X","members":[{"peer":1,"name":"Ada","slots":1,"links":0}],"match_id":null}` to the connecting member. `me` is assigned by the server, starting at 1, never reused within a room, never `0xFFFD` or above (a room that would need one answers `room_full`). The creator is the host. `match_id` is the running match's id if one started (OP refuses joins after a start, see below, so it is always `null` in OP).
  - `{"type":"member_joined","member":{...}}` and `{"type":"member_left","peer":2}` to every other member.
  - `{"type":"starting","match_id":"12345678901234567890","members":[...]}` to every member when the host sends `{"type":"start","match_id":"..."}`. The match id is a `u64` written as a canonical decimal string (1 to 20 digits, no leading zeros), because JavaScript numbers lose precision above 2^53.
  - `{"type":"error","reason":"...","fatal":true}` then a close, for: `no_such_room`, `room_full` (more than 4 slots of players), `wrong_game`, `already_started`, `bad_hello`, `protocol` (a different protocol number), `hello_timeout`, `room_full` past `max_slots`, `expired` (the 6-hour lifetime), `busy` (no free code), `not_host` and `already_starting` (not fatal). Unknown frame types are refused with `bad_frame` (fatal), as rule 36 refuses unknown kinds.
- **Relay frames** (binary): client to server is `dest: u16 LE` then one datagram of 1 to 1200 bytes; `dest` is a member's `PeerId` or a group (`0xFFFF` every other member, `0xFFFE` every other member with slots, `0xFFFD` spectators, none in OP). The server delivers `sender: u16 LE` (the sending connection's id, never read from the client) then the same bytes. A frame to an unknown or departed member is dropped silently. Frames over 1202 bytes, under 3 bytes, or sent before `joined` close the connection with `bad_frame`. Each member may send at most 240 frames per rolling second, text and binary together (a group frame counts once); the excess is dropped and counted, never answered, so spamming `start` earns no replies. Every connection's frames are delivered in the order the server produced them, text and binary together (so `starting` always precedes the other members' first datagrams).
- **Starting closes the door.** After `starting`, new connections to the room get `already_started` (late joins need RN-16). If a member leaves during a match, the others get `member_left`, which `OnlineMatch` turns into `LinkEvent::Down`; with no drop protocol (RN-15) the match then stalls, and `OnlineMatch` ends it after 10 seconds of a peer being down with `MatchEnd::Abandoned { reason: "opponent left" }` reported to the player.
- **Expiry** (rule 30): a room is removed 10 minutes after its last member leaves or 6 hours after creation, whichever is first; its code may be reused after that. Codes are drawn from rule 30's alphabet by the server's own randomness; on a collision with a live room the server draws again (at most 8 tries, then `error: busy`).
- **Limits.** 16 KiB per text frame and per WebSocket message (`tungstenite`'s `max_message_size` and `max_frame_size` set to 16 KiB on both the development server and `WsSocket`; the Durable Object checks lengths before parsing); members per room at most 4 (at least one slot each). The relay never parses datagram contents.
- **Clients distrust the server too** (rule 36). `RoomConnection` checks every server frame: `me` and `host` are in `members`, ids are unique, never 0 and never group ids, at most 4 members, `member_joined` names someone new. A frame that fails ends the connection. `RelayTransport` drops a datagram whose stamped sender is a group id, itself, or not a current member, and counts it.
- **Races.** If the host leaves before `start`, the others' `OnlineMatch` ends with "the host left before the match started" (host hand-over is RN-23a). If a member leaves between `start` and `starting`, `starting` lists only those present; `Peer::host` then refuses too few slots and the match ends with that reason. A third player who joins a two-player room before the host's `start` is refused `room_full` by `max_slots`.

### `netplay::lobby`

```rust
/// One member's connection to a lobby provider. Adapters: `MemoryRelay`'s in-process socket, `netplay_native::WsSocket`,
/// `web::BrowserSocket`. Non-blocking; polled.
pub trait LobbySocket {
    fn send_text(&mut self, text: &str);
    fn send_binary(&mut self, bytes: &[u8]);
    /// Everything that happened since the last call, in order.
    fn poll(&mut self, out: &mut Vec<SocketEvent>);
    fn close(&mut self);
}
pub enum SocketEvent { Open, Text(String), Binary(Vec<u8>), Closed(String) }

/// Where rooms come from: the provider-agnostic seam. `MemoryRelay` (tests, in-process), `netplay_native::UrlLobby`
/// (any URL: the development server, `wrangler dev`, a deployed Worker), the web crate's browser provider.
pub trait LobbyProvider {
    fn connect(&mut self, target: &RoomTarget) -> Result<Box<dyn LobbySocket>, String>;
}
pub enum RoomTarget { Create, Join(String /* code as typed */) }
```

- `frames`: `ClientFrame` and `ServerFrame` as serde enums tagged by `type`, `deny_unknown_fields`, parsed only after a length check (16 KiB); `encode_relay(dest, datagram)`, `decode_relay(bytes) -> Result<(u16, &[u8]), WireError>`; `normalize_code(&str) -> Option<String>`; `code_from_random(u64) -> String`.
- `rooms::Rooms`: the pure server every provider follows. Connections are opaque `ConnId(u64)`; inputs are `open(conn, target, now_ms)`, `text(conn, &str, now_ms)`, `binary(conn, &[u8], now_ms)`, `closed(conn, now_ms)`, `tick(now_ms)`; outputs are queued `(ConnId, Out)` with `Out::Text(String)`, `Out::Binary(Vec<u8>)`, `Out::Close` (after an `error` frame naming the reason), taken with `drain`. Randomness for codes is an injected `FnMut() -> u64`. `MemoryRelay` and the development server wrap it (the development server runs `tick` every 100 ms from a ticker thread); the Cloudflare Durable Object is a TypeScript port of the same rules, checked by the same cases (below).
- **Room server rules beyond the protocol text.** A join to a room whose host has left is refused with `host_left` (the client would otherwise see a `joined` naming an absent host). `rooms.rs` holds rooms, joins and starts (OP-2a); `rooms/upkeep.rs` holds relay delivery, the rate limit, hello timeouts and expiry (OP-2b).
- **Who polls.** `RoomConnection` and every `RelayTransport` made from it share one `Rc<RefCell<..>>` holding the socket. Whichever is polled first reads the socket: text frames become room events and link events, binary frames go to the transport's queue (at most 1024 held; more are dropped). So the transport suite, which polls only transports, still sees `Up` and `Down`. `MemoryRelay` has an explicit clock, `set_now(ms)`, which runs `Rooms::tick`; the harness's `advance_ms` drives it.
- `client::RoomConnection`: the sans-IO client over one socket. It sends `hello` on `Open`, parses server frames into `RoomEvent`s (`Joined { me, host, code, members }`, `MemberJoined`, `MemberLeft`, `Starting { match_id, members }`, `Error { reason, fatal }`, `Closed`), and hands binary frames to the relay transport through a shared queue. `start(match_id)` sends the host's `start`. Server frames are untrusted (rule 36): `joined` comes once and names `me` and `host` among its members; `member_joined` needs a valid new member (`frames::member_ok`: a real id, 1 to 4 slots, a valid name), at most 4 members and no start yet; `member_left` names a known member other than `me`; `starting` comes once and lists exactly the members the client knows, the host among them; every roster passes `frames::roster_ok`. The first bad frame closes the socket and nothing read after it is believed (the pump stops).
- `RelayTransport`: the `Transport` over the room client's socket (`kind() == "relay"`). `send` writes `encode_relay(to, bytes)`; `send_group` returns `true` and writes the group id once (rule 31: the server fans out); `poll` returns the queued `(PeerId(sender), bytes)`; link events: `Up(peer)` for every other member on `Joined` and `MemberJoined`; on `Starting` the pending link events are replaced by `Up` for each other starting member, so the match's link history begins there and a `member_left` later in the same socket batch still reaches it as `Down`; `Down(peer)` on `MemberLeft`; `Failed(reason)` on a socket close or fatal error. It lives in `lobby/relay.rs` (OP-3b), apart from the client (OP-3a). The transport is authenticated by construction (rule 36a): the sender comes from the server's stamp.

### `netplay::online::OnlineMatch<G>`

```rust
pub struct OnlineOptions { pub name: String, pub config: serde_json::Value, pub seed: u32, pub delay: DelayPolicy,
                           pub random: Box<dyn FnMut() -> u64> }
impl<G: Game> OnlineMatch<G> {
    pub fn host(provider: &mut dyn LobbyProvider, opts: OnlineOptions) -> Result<Self, String>;
    pub fn join(provider: &mut dyn LobbyProvider, code: &str, opts: OnlineOptions) -> Result<Self, String>;
    /// One frame: poll the socket, feed the peer, advance the clock by `elapsed_ns`, run `Peer::update`, send.
    pub fn frame(&mut self, now_ms: u64, elapsed_ns: u64, sample: &mut dyn FnMut(&G::State) -> Vec<SlotInput>) -> Update;
    pub fn phase(&self) -> &OnlinePhase;  // Connecting, Waiting { code }, Playing, Ended(String)
    pub fn status(&self) -> Option<NetStatus>;
    pub fn state(&self) -> Option<&G::State>;   // the speculative state to draw
    pub fn record(&self) -> Option<GameReplay>; // the confirmed history
    pub fn confirmed_hash(&self, tick: u32) -> Option<StateHash>;
    pub fn leave(&mut self);
}
```

- **Host.** Connects with `RoomTarget::Create`, waits in `Waiting { code }`. When the room holds `G::NETPLAY.min_players()` slots of players (Pong: 2), it draws `match_id` from `random` and sends `start` (OP's auto start; a Start button is RN-30c). On `Starting` it builds `Peer::host(HostSetup { config, seed, delay, netplay: G::NETPLAY, prediction: DEFAULT_PREDICTION, checksum_every: DEFAULT_CHECKSUM_EVERY, launch: None, random }, match_id, me, &members)`. A game with `NETPLAY` off is refused at `host` and `join`.
- **Joiner.** Connects with `RoomTarget::Join(code)`; on `Starting` builds `Peer::join(match_id, host, me, JoinRole::Start, &members)` (`Start` is what makes the joiner ping and send `Ready`). The host's config and seed reach it in `Welcome` (rule 2); the joiner's own `config` and `seed` are not used.
- **Links.** At `Starting`, one `RelayTransport` is added with `LinkVia::New` for the first other member and `LinkVia::Shared` for the rest; the transport's link history restarts at `starting` (above), so the peer learns `Up` for each starting member through the normal link path. The host checks that `joined` names it as host and a joiner that it does not; otherwise the match ends. A non-fatal `error` (`not_host`, `already_starting`) also ends the match, since the start can no longer happen as planned. The room half (`online.rs`: options, phases, room events, ending) is OP-5a; the match half (`online/play.rs`: `begin`, `frame`'s peer driving, accessors) is OP-5b. Each frame handles room events first, then `Links::poll` into `Peer::receive` (datagrams that arrived before the peer existed wait in the transport's bounded queue), then `Links::take_link_events` into `Peer::link`, then `Peer::update`, then `Update::roles` into `Links::set_role`, then every `(Dest, bytes)` from `Peer::drain` into `Links::send_dest`.
- **Clock.** `OwedTicks::new(G::TICK_RATE, DEFAULT_PREDICTION)`, and `set_prediction(match_start.prediction)` exactly once, when `MatchStart` is first known (the joiner learns `P` only then); due ticks are `advance(elapsed_ns, stalled)` once playing (0 before `MatchStart`, as `MatchHarness` does), then `consume(ran, slowed, stalled)` with the `Update`.
- **Hash at a tick.** `confirmed_hash(t)` is the confirmed state's hash after `t` ticks (`Timeline::confirmed_hash`). Tests compare `confirmed_hash(N)` across peers once both report `confirmed() >= Some(N)`.
- **Desync.** A desync ends the match (`Ended("desync at tick T: ...")`); `OnlineMatch::desync_report()` returns the `DesyncReport`, which the headless command writes as `desync.json` next to `--record` and the native window writes to the working directory (rule 24's full folder is RN-19).
- **Sound.** Off online in OP: presenting events under rollback (rule 41) is `NetSession`'s job, so the runners play no game sounds until RN-18.
- **Ending.** `Update::ended` or a socket failure moves to `Ended(reason)`; a peer down for 10 seconds of `now_ms` ends it (see the protocol). `leave` closes the socket.

Determinism holds because `OnlineMatch` adds no simulation input of its own: every tick's inputs come from `Peer`'s confirmed and predicted slot inputs, the same as under `MatchHarness`, and the relay forwards bytes it never reads. The tests compare confirmed hashes across peers and verify each peer's recorded replay with `game::replay::verify`.

### Native

- `WsSocket::connect(url) -> Result<WsSocket, String>`: a blocking TCP connect and WebSocket handshake with a 5-second timeout (rustls for `wss://`, the `aws-lc-rs` provider already locked), then `set_nonblocking(true)`; `poll` reads until `WouldBlock`; `send_*` queue frames (at most 256 queued; more are dropped and counted) and flush. Message and frame size limits are 16 KiB. `UrlLobby { base }` normalizes and validates the typed code on the client (`normalize_code`) before it builds `/v1/rooms/<CODE>`, so nothing a player types reaches the path unchecked; a bad code is an error at once.
- `devserver::DevServer::bind(addr) -> Result<DevServer, io::Error>` with `local_addr()` and `spawn()`: accepts connections, upgrades the paths above (percent-decoding the code; other paths get 404, a request that is not an upgrade gets tungstenite's 400), routes everything into `Rooms` under a `Mutex`, one thread per connection with a 5 ms read timeout so each thread also drains its outbox in order, and a ticker thread calling `Rooms::tick` every 100 ms. Each outbox is bounded at 1024 frames: past that relayed frames are dropped (the relay is unreliable anyway) and a connection too far behind to take a text frame is disconnected; every write has a 5-second timeout; at most 256 connections are open at once (more are closed on accept). Plain `ws://` only (the guide says so). `linterna netplay-server --bind 0.0.0.0 --port 9300` runs it; the default bind is `127.0.0.1`.
- Only Pong is wired in `app` and `web` in OP (a `match` on the name). Wiring a game is one line in each; a generic path through `app::Catalog` for game repositories comes with RN-30a.
- `relay_check <url | local>`: an example that plays a 240-tick Pong match between two members in one process through any provider URL (or an in-process development server for `local`), checks that both agree on the confirmed hash and that both records verify, and prints one JSON line, so the Cloudflare adapter is checked against `wrangler dev` without a deploy (an ignored test is not allowed by the attribute rules).
- `app::online`: `linterna online pong --relay ws://127.0.0.1:9300 --host` opens a window; local player 1's keys (W and S, or the arrows; the window's ordinary bindings for player 1) drive the peer's own slot (rule 11). The title shows the phase: the code while waiting, then ticks, round trip and rollbacks. Drawing is `G::draw_with` of `OnlineMatch::state()` through `runtime::gfx::Gfx::present_game`, interpolated between the last two frames' draw lists as the offline runner does. `--headless --ticks N --script SEED` runs without a window: inputs from `InputScript::new(SEED)`. The host prints `{"code": "K7MQ2X"}` on its own line as soon as it is waiting, so a script or test can hand the code to the joiner. When the confirmed frontier reaches `N`, the peer keeps running frames until every other player has acknowledged this peer's slots through tick `N` (OP-7 exposes the minimum acked tick per link as `PeerLinkStatus::acked_tick`, from the peer's existing `peer_acked` bookkeeping), a `member_left` arrives, or 2 seconds pass, and only then leaves (so the first peer to finish does not starve the other of its last inputs). `last_tick_heard` is not used for this: it is what this peer heard, not what the other received. It prints `{"tick": N, "hash": "..."}` (the confirmed hash after `N` ticks) and writes the replay if `--record PATH` is given.

### Web

- `BrowserSocket` wraps `web_sys::WebSocket` with `binary_type = arraybuffer`; its `onopen`, `onmessage`, `onclose` and `onerror` callbacks push `SocketEvent`s into an `Rc<RefCell<VecDeque<_>>>` that `poll` drains (the browser is single-threaded, as the web input queue already assumes).
- `start_online(canvas_id, game, lobby_url, name, action, code)` (RN-30b's signature; `action` is `"host"` or `"join"`). It refuses a second start on the page (the same guard as `start`: one winit event loop per page). The match id comes from `crypto.getRandomValues` (`web-sys` feature `Crypto`). It starts a small winit loop on the canvas like `player::run` but holding an `OnlineMatch<G>` instead of a `LiveSession`: keyboard input through the existing `WebInput` and `LiveInput` mapping for player 1, drawing as the offline player does, `online_status()` returning JSON `{phase, code, tick, confirmed, rtt_ms, rollbacks, ended}` for the page. Only Pong is wired in OP (a `match` on the name, as `start` does).
- The page (`xtask/assets/pong.html`) gains a third picker button, "Play online", shown only when the page has `?relay=<url>` or is served from `localhost`/`127.0.0.1` (default relay there: `ws://127.0.0.1:9300`). It reveals the relay's host (shown, since `?relay=` arrives in links), a name field, a Host button, a code field and a Join button, and a status line fed by `online_status()`. An `https` page refuses a `ws://` relay with a message (browsers block mixed content) and expects `wss://`. The hosting player sees the code in large letters until the match starts.
- The browser socket's queue holds at most 4096 events; a hidden tab that stops frames drops past that, and the match then ends by the 10-second rule or a desync, never silently.
- A hidden tab stops `requestAnimationFrame`, so a backgrounded browser stalls the match (rule 46's suspension is RN-21c); the page says so.

### Cloudflare adapter (`cloud/netplay-relay/`)

- `src/index.ts`: a Hono app. `GET /v1/rooms/new` draws a code (rule 30's alphabet, `crypto.getRandomValues`), gets the Durable Object `idFromName(code)` and forwards the upgrade with `x-relay-intent: create`; the object answers 409 when the code is live, and the Worker draws again (at most 8 tries). "Live" includes a pending creator: an object that has accepted a create socket but not yet its `hello` holds an in-memory reservation and answers 409 to a second create, so two creates drawing the same code cannot both pass. After 8 409s the Worker itself accepts the upgrade with a `WebSocketPair`, sends `{"type":"error","reason":"busy","fatal":true}` and closes it. `GET /v1/rooms/:code` normalizes the code (a malformed code gets `no_such_room` without touching any object) and forwards with `x-relay-intent: join`. The Worker always sets `x-relay-intent` itself, replacing any header of that name from the client. Anything else is 404; a non-upgrade request is 426.
- `src/room.ts`: `RelayRoom`, a Durable Object using the WebSocket Hibernation API (`ctx.acceptWebSocket`, `webSocketMessage`, `webSocketClose`), each socket's member record (id, name, slots, links, opened time, joined or not) kept with `serializeAttachment` so a hibernated room wakes with its members. Room metadata (game, `max_slots`, created time, next id, match id) lives in Durable Object storage and is read before any message is handled after a wake. A join to an object with no room metadata answers `no_such_room` and writes nothing. A create writes the metadata only when the creator's valid `hello` arrives, so a creator who never says hello does not hold the code. One alarm serves every timer: it is set to the earliest of the pending hello deadlines (5 seconds), the 10-minute empty expiry and the 6-hour lifetime; when it fires it closes late sockets with `hello_timeout`, and on expiry closes any attached sockets with `expired`, then deletes storage. The 240-per-second limit is kept in memory per socket (a woken room starts a fresh window: it can only allow more frames, never fewer, which is acceptable for a limit meant to stop floods). Names are counted in Unicode scalar values (`[...name].length`) and match ids checked as canonical decimal strings, exactly as the Rust code does.
- `src/protocol.ts`: frame types, the code alphabet and normalization, relay framing, the same validation as `frames`.
- Tests (`vitest` with `@cloudflare/vitest-plugin`, versions as `linterna-cloud` uses): create and join, member events, `start` and `starting`, relay delivery with the stamped sender and group fan-out, a forged sender is replaced, refusals (`no_such_room`, `wrong_game`, `room_full`, `already_started`, `bad_frame`, `not_host`), the rate limit, alarm expiry. The cases are the same list as `relay_rooms.rs` and are named alike so a reader can match them.
- `README.md` lists what deploying needs (below). `wrangler.jsonc` declares the Durable Object binding and a `new_sqlite_classes` migration; no routes, no account id, no secrets.

## Steps

Each step follows PROCESS 6.1: a LOG entry with the plan and the first failing test, the test seen to fail on the parent, at most 300 changed lines of non-test source (600 for `pong`), committed on `step/OP-online-play` in order. Every new test file uses only the allowed attributes, keeps its helpers inside itself (no imports from other test modules: the gate builds each new test file alone), is registered in its crate's `tests/suite/main.rs` (an additive harness edit, which needs no flag), fails fast on its parent (it does not compile there, or its loops are bounded), and makes temporary paths unique per call (process id plus an atomic counter). Tests with real sockets bind `127.0.0.1:0`, use 180 to 240 ticks, give every network wait a deadline of 45 seconds, and never assert timing; the localhost transport harness's `advance_ms` sleeps longer than its argument (the suite's 20-millisecond steps become 50 ms) because a real close takes real time.

| Step | What | First failing test | Gate flags |
|---|---|---|---|
| OP-0 | This spec and `docs/netplay-protocol.md`; a pointer from the RN plan to "Changes to the RN plan and contract" | none (docs) | `--no-test-reason` |
| OP-1 | `netplay::lobby::frames`: constants, codes, JSON frames, relay framing, `hello` checks | `crates/netplay/tests/relay_frames.rs` (also parses every marked frame in the protocol document, read with `std::fs::read_to_string`) | none |
| OP-2a | `netplay::lobby::rooms::Rooms`: open, hello, join refusals (`host_left` included), start, closed | `crates/netplay/tests/relay_rooms.rs` | none |
| OP-2b | `rooms/upkeep.rs`: relay delivery with the stamped sender, the rate limit, hello timeouts, expiry | `crates/netplay/tests/relay_traffic.rs` | none |
| OP-3a | `LobbySocket`, `LobbyProvider`, `RoomConnection` with its server-frame checks | `crates/netplay/tests/relay_client.rs` (a fake socket written in the test feeds consistent and inconsistent server frames) | none |
| OP-3b | `RelayTransport` and `MemoryRelay` | `crates/netplay/tests/relay_memory.rs` (transport suite over `MemoryRelay`, with a spoof from another member of the same room; room events; a leave in the same batch as `starting` still reaches the match) | none |
| OP-4 | Pong declares `NETPLAY` and an `online_config` | `crates/pong/tests/pong_netplay.rs` | none |
| OP-5a | `OnlineMatch` in the room | `crates/netplay/tests/online_lobby.rs` (a wrong code ends in `no_such_room`; a game with `NETPLAY` off is refused; the host leaving before the start ends the joiner) | none |
| OP-5b | `OnlineMatch` plays | `crates/netplay/tests/online_match.rs` (two Pong peers through `MemoryRelay` with a virtual clock: same confirmed hash at tick 600, both replays verify) | none |
| OP-6a | `netplay_native` crate with `devserver` (its `Cargo.toml` already lists the dev-dependencies OP-6b uses) | `crates/netplay_native/tests/relay_devserver.rs` (a minimal `tungstenite` client in the test: create, join, relay, refusals, the 16 KiB limit) | `--allow-new-member netplay_native` |
| OP-6b | `WsSocket` (`ws://`) and `UrlLobby` | `crates/netplay_native/tests/relay_localhost.rs` (transport suite over the localhost server; two Pong peers through it to the same confirmed hash at tick 240) | none |
| OP-6c | `wss://` through rustls (`tungstenite` feature `rustls-tls-webpki-roots`, `rustls` with `aws-lc-rs`; adds `webpki-roots` to the lock); example `relay_check` | `crates/netplay_native/tests/relay_wss.rs` (`wss://` to a plain TCP listener fails with a TLS handshake error; on the parent it fails with "unsupported scheme"), plus `relay_check` built by the test run as an example | `--allow-protected-edits crates/netplay_native/Cargo.toml` |
| OP-7 | `linterna netplay-server` and `linterna online ... --headless`; `PeerLinkStatus::acked_tick` for the end-of-match grace | `crates/app/tests/online_cli.rs` (parses; headless host and joiner through an in-process dev server reach the same hash at tick 180) | `--allow-protected-edits crates/app/Cargo.toml` |
| OP-8a | The windowed native online runner's pure parts: keys to the owned slot, title text, the end-of-match grace | `crates/app/tests/online_runner.rs` | none |
| OP-8b | The window itself (winit, `Gfx::present_game`), launched by `linterna online` without `--headless` | `crates/app/tests/online_window_args.rs` (the window entry refuses a game with `NETPLAY` off and a malformed code before opening anything) | none |
| OP-9a | Web: `BrowserSocket` and the browser `LobbyProvider` | `crates/web/tests/online_socket.rs` (on native: the event queue the callbacks feed, through a fake, keeps order and its 4096 cap) | `--allow-protected-edits crates/web/Cargo.toml` |
| OP-9b | Web: `start_online`, `online_status`, the online loop | `crates/web/tests/online_status.rs` (on native: `online_status` is `{"phase":"idle"}` before a start; `start_online` refuses an unknown game, a bad action and a malformed code) | none |
| OP-10 | The Pong page's online controls | `xtask/tests/web_pong_online_page.rs` | none |
| OP-11 | The Cloudflare adapter | none in the gate (TypeScript); `npm test` output and a `relay_check` run against `wrangler dev` in the LOG | `--no-test-reason` |
| OP-12 | `docs/GUIDE.md` "Online play", the agent interface note for `linterna online --headless`, manual check results | none (docs) | `--no-test-reason` |

Steps that still grow past 300 lines are split into lettered parts before they are written, each with its own failing test and LOG entry.

**Manual checks** (recorded in OP-12's LOG entry, since no gate test drives a browser or a window): two browser tabs through `linterna netplay-server` for a full match; a browser and the native window (cross-play); two native windows on two machines on a LAN. Each records the confirmed hash both sides print at the end and that they match.

## What deploying the Cloudflare adapter would need (owner question)

A Cloudflare account with Workers Paid (Durable Objects with SQLite storage are available on the free plan too, within its limits); `wrangler deploy` from `cloud/netplay-relay/` with an API token scoped to Workers Scripts and Durable Objects; optionally a route or custom domain (for example `relay.<domain>`), else the `workers.dev` URL; the Pong page then gets `?relay=wss://<host>` or the default is changed. No secrets: OP uses no TURN. Costs: Durable Object requests and duration (WebSocket hibernation keeps idle rooms near zero) and Worker requests; a Pong match sends about 60 to 120 small frames per second per player through the object.

## Risks and limits

- **Relay latency.** Everything goes through one Durable Object or one dev server; round trips add to input delay. `DelayPolicy::Auto` picks the delay from measured round trips (RN-11). WebRTC (RN-28) is the later fix.
- **No drops or rejoin.** A player who leaves ends the match after 10 seconds. RN-15 and RN-16 add drops and rejoin.
- **Background tabs stall.** Until RN-21c.
- **One game.** Only Pong is wired in the runners; the core is generic and adding a game is a registration line each in `app` and `web`.

## Review rounds

**Round 1: reject.** Blockers: OP's names collided with the contract's lobby names (fixed by the "Changes to the RN plan and contract" table and the renames to `lobby`, `RoomConnection`, `LobbyProvider`, `LobbySocket`, and `start_online` taking RN-30b's signature); OP-7's first test was not red (re-split into OP-6a, 6b and 6c); the headless code hand-off and end-of-match starvation (the code line and the grace drain). Majors, all taken: `max_slots` in `hello`, reserved ids, who polls, real-time test budgets, marked frame blocks, host-leaves races, text floods counted in the rate limit, size limits, client-side server-frame checks and sender filtering, Cloudflare details (hibernation, alarms, intent header), step splits, LAN versus internet wording.

**Round 2: accept with fixes.** Blockers: three steps over 300 lines (OP-2, OP-3, OP-5, now split into lettered parts); a harness entry for a test file not yet written (each step's harness edit now adds only its own files). Majors: joining after the host left gave a misleading error (`host_left`); a leave in the same batch as `starting` was lost (link history now restarts inside the client at `starting`); the headless grace waited on `last_tick_heard` (now the other player's ack, exposed in OP-7); server-frame checks incomplete and untested (completed, the pump stops after a failure, and `relay_client.rs` tests them with a fake socket); the dev server's outbox unbounded (bounded, write timeout, connection cap); the Durable Object's code reservation race and the `busy` path (pending creators count as live; the Worker answers `busy` itself). Minors taken: protocol document path and duplicate bullet, the spec's internal inconsistencies, three plan-table rows (RN-24, rule 50's suite, RN-31's red test), `set_prediction` once, the host check against `joined.host`, non-fatal errors end the match, the transport suite's spoof now comes from a member of the same room, an empty relay datagram is reported as truncated, server-supplied names and slot counts are checked. Not taken: none.

**Round 3: accept with fixes.** Round 2's fixes were confirmed in the code and tests. The one required change: each lettered "a" step must compile and pass clippy on its own, so OP-2a, OP-3a and OP-5a commit cut-down versions of `rooms.rs`, `client.rs` and `online.rs` without the fields and calls their "b" steps add. Minors taken: a host whose `starting` arrives with too few players (the guest left at once) ends with "the other player left before the start"; `WsSocket::poll` reads at most 4096 frames per call; the room server holds at most 4096 rooms (`busy` past that) and the development server backs off after an accept error; "control characters" in names is defined as general category Cc in the protocol document, with a U+0085 test; `relay_wss.rs` checks that the first byte on the wire is a TLS handshake record. Not taken: a `protocol` number above 65535 is still `bad_frame` rather than `protocol` (it cannot be a real version).

