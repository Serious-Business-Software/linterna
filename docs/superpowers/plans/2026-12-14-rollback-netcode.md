# Rollback netcode (RN): plan

Implements `docs/superpowers/specs/2026-12-14-rollback-netcode-contract.md` ("the contract"; "rule N" and "test N" below are its fixed rules and conformance tests). Every step follows `docs/PROCESS.md`: one branch `step/RN-<n>-<slug>` from the tip of `develop`, at most 300 changed lines of non-test source (600 for a game crate that depends on the facade), the failing test written first and seen to fail on the parent, a `## [RN-n] ...` LOG entry with the plan, the first failing test and the results, the gate on the step's commit, fast-forward on `GATE: PASS`.

**Online play lane (OP), 2026-12-19.** `docs/superpowers/specs/2026-12-19-online-play-design.md` builds a thin relay-only slice of RN-23 to RN-31 ahead of the order below (lobby frames and rooms, the room client and relay transport, the development server, `linterna online`, the web page's online controls and a Cloudflare adapter in `cloud/netplay-relay/`). Its section "Changes to the RN plan and contract" lists every name it takes and how the later RN steps build on them; read it before starting RN-23 or later.

## Shape

- **`game`** gains the only game-facing surface: `Game::NETPLAY`, `Netplay`, the additive `Inputs::net` field with three helpers, and `prepare_inputs`, which `Session::step` and the timeline share. Nothing changes for a game that leaves `NETPLAY` off, and every existing replay, save and agent input stays byte-identical.
- **`netplay`** (new) holds everything pure: the merge, prediction, the rollback `Timeline`, the sync test, the wire codec, the reliable channel, the sans-IO `Peer`, the `Transport` and `Lobby` traits, the lobby protocol's client state machine (`RoomProtocol`), `Loopback`, `MemoryLobby`, `SimNet` and the conformance suites. Time is an input; it compiles for `wasm32-unknown-unknown`; it reads no clock and opens no socket.
- **`netplay_native`** (new) holds the native sockets: `UdpTransport`, `RoomClient` (the lobby protocol over a `tungstenite` WebSocket, with the relay as a `Transport`) and `devserver` (an in-process lobby and relay server for tests and local play).
- **`runtime`** gains `NetSession`, the one stepping type of an online runner, and the host lobby panel; **`web`** gains `FrameStep` (the player's stepping moved where native tests reach it), the browser transports and `start_online`; **`linterna`** gains `Play::online`; **`app`** gains `linterna netplay-server` and `linterna netplay-bench`.
- **`linterna-cloud`** (private, outside this repository) gains the Cloudflare adapter of the lobby protocol.

## Milestones

| Milestone | Steps | What it proves |
| --- | --- | --- |
| M1 Game surface | RN-1, RN-2 | Games can declare online play; local sessions unchanged byte for byte |
| M2 Rollback core | RN-3 to RN-7 | The timeline rolls back exactly; every netplay game passes the sync test |
| M3 Wire and simulator | RN-8, RN-9, RN-10a/b | A safe codec, a reliable channel, and a deterministic network simulator for the gate |
| M4 Protocol | RN-11, RN-12a/b, RN-13, RN-14, RN-15a/b, RN-16a/b, RN-17 | Two to four peers over a hostile simulated network produce identical, verifiable replays, through drops, joins, spectators and desyncs |
| M5 Hosts | RN-18a/b/c, RN-19, RN-20a/b/c, RN-21a/b/c | Desktop, iOS and web runners play online through `NetSession` |
| M6 Lobby and transports | RN-22, RN-23a/b, RN-24 to RN-29 | Rooms and codes on any provider; UDP, relay and WebRTC transports; the Cloudflare adapter |
| M7 Players' UI | RN-30a/b/c | A player can host, join by code, see who is waiting, and leave, natively and in the browser |
| M8 Proof and docs | RN-31 to RN-34 | Pong online in the web player and natively, cross-play, the bench, the guide |

Total: 34 step numbers. RN-10, RN-12, RN-15, RN-16 and RN-23 have two parts and RN-18, RN-20, RN-21 and RN-30 three, so this repository has 46 gated steps (the 34 numbers less the external RN-29, plus 13 extra parts), and `linterna-cloud` has one external lane (RN-29).

## New dependencies and gate changes

- **`tungstenite`** (MIT OR Apache-2.0) for native WebSocket client and the development server, with the `rustls-tls-webpki-roots` feature so it reuses the rustls and `webpki-roots` already locked for `ureq` (SV-12's `deny.toml` exception covers `webpki-roots`). Approved in **RN-22**, its own step, merged before RN-25 and RN-26 (the first users). RN-22 checks `cargo deny check` on the workspace with a scratch dependent, that the lock gains no second rustls, and lists every new transitive crate and its license in its LOG entry; any license `deny.toml` does not allow stops the step and is reported, never added silently.
- **Features in the workspace test run.** The `tests` row first runs a plain `cargo test --workspace`, and a new test file may not gate itself with `#![cfg(feature)]`, so a test that needs a default-off feature compiles only if some member turns the feature on. As `crates/cloud_http/Cargo.toml` does for `linterna/cloud-http`, `crates/netplay/Cargo.toml` gains dev-dependencies `runtime` with `netplay` (RN-18a) and `linterna` with `netplay` (RN-20c); cargo allows the dev-dependency cycle.
- **No other new crate.** Browser WebSocket and WebRTC use new `web-sys` features of the approved `web-sys` (the gate checks crate names, not features). Native UDP is `std::net`. Native WebRTC (`str0m`) is RN-F, queued and needing its own approval.
- **Gate changes.** RN-7 adds `netplay` to `FLOAT_FREE_CRATES` in `xtask/src/gate/checks/static_checks.rs` (a tightening; it merges as its own step, after RN-3 and before RN-8, so every later `netplay` step is checked float-free). RN-22 adds `tungstenite` to `APPROVED`. No new gate row and no tier change. RN-7 hardens a rule, so PROCESS 6.1h's `GATE_EPOCH` update follows it: a one-line commit setting `GATE_EPOCH` to RN-7's merged commit, made by the reviewer when RN-7 merges and counted as part of RN-7, not as a separate step; RN-22 only adds an approval and leaves it. **Protected manifest edits** (feature and target tables) need the reviewer's `--allow-protected-edits` with the manifest's path: RN-18a (`crates/runtime/Cargo.toml`), RN-20c and RN-30a (`crates/linterna/Cargo.toml`), RN-21c (`crates/web/Cargo.toml`), RN-30a (`crates/app/Cargo.toml`), and RN-31 if it changes `linterna`'s default features. New members need the reviewer's `--allow-new-member netplay` (RN-3) and `--allow-new-member netplay_native` (RN-24). RN-1 needs `--allow-protected-edits crates/runtime/tests/input_coordinator_contract.rs`. RN-20a, RN-21a and RN-21b are `--refactor` steps. RN-24, RN-25, RN-26, RN-30a and RN-31 (test 39) tests bind `127.0.0.1` sockets, as `cloud_http`'s tests already do; if the gate's sandbox refused that, those tests would move behind the manual checks of test 40 and the step says so.

## Parallel lanes

```
Lane A (core)        RN-1 -> RN-2 -> RN-3 -> RN-4 -> RN-5 -> RN-6
Lane G (gate)        after RN-3: RN-7 ;  RN-22 any time (before RN-25)
Lane B (wire, sim)   after RN-7: RN-8 and RN-9 (in parallel) ;  after both: RN-10a ;  after RN-10a and RN-4: RN-10b
Lane D (protocol)    after RN-6 and RN-10b: RN-11 -> RN-12a -> RN-12b -> RN-13 -> RN-14 -> RN-15a -> RN-15b -> RN-16a -> RN-16b ;
                     after RN-16b and RN-23b: RN-17
Lane C (lobby)       after RN-10b and RN-11: RN-23a -> RN-23b ;  after RN-9: RN-24 ;  after RN-22, RN-23b, RN-24: RN-25 -> RN-26
Lane X (external)    after RN-23a: RN-29 in linterna-cloud (its end-to-end check after RN-26)
Lane E (hosts)       after RN-17: RN-18a -> RN-18b -> RN-18c -> RN-19 -> RN-20a -> RN-20b -> RN-20c ;
                     after RN-20a: RN-21a -> RN-21b ;  after RN-21b and RN-20b: RN-21c
Lane W (browser)     after RN-21c and RN-23b: RN-27 -> RN-28
Lane U (players' UI) after RN-20c, RN-26 and RN-32: RN-30a ;  after RN-20c, RN-21c and RN-28: RN-30b ;  after RN-30a and RN-30b: RN-30c
Lane S (proof)       after RN-6 and RN-25: RN-32 ;  after RN-17, RN-30c and RN-32: RN-31 -> RN-33 -> RN-34
```

Steps in different lanes touch different crates or different files, so they can run in separate worktrees at once; within a lane each step starts from the merged tip of the step before it (PROCESS 6.1 item 4: never stack on an unmerged step). The busiest stretch is after RN-10b: lanes D, C and X run together, then E and W. Steps that edit `crates/app/src/cli.rs` and `crates/app/Cargo.toml` (RN-25, RN-32, RN-30a) are ordered one after another. RN-20a and RN-21a both use `runtime::stepping` but in different crates' runners; RN-21a starts after RN-20a merges, since it uses the type RN-20a adds. RN-21c and RN-27 both add files under `crates/web/src/netplay/`, so RN-27 starts after RN-21c merges. Lanes B and A meet in `netplay` but in different modules (`wire`, `sim`, `reliable` against `timeline`, `merge`, `sync_test`); the only shared lines are module lines in `netplay/src/lib.rs` and `src/conformance/mod.rs`; both are appends and rebase trivially.

## Steps

Each step lists: goal; files; the first failing test (new test files, so red on the parent by missing items unless stated); done when; depends on.

**Size.** The gate refuses a step over 300 changed lines of engine source (`xtask/src/gate/checks/size.rs`: added plus removed lines in every `.rs` or `.wgsl` file outside `crates/<name>/tests/` and `xtask/tests/`; library code such as `netplay::conformance` counts; a moved file counts only its edits; 600 only when the lines past 300 are game code in a crate that depends on the facade). Every step here is sized to fit. An implementer who finds a step will not fit splits it into lettered parts, each with its own failing test and LOG entry, before writing it, and never compresses code to squeeze under the limit. **Existing test files are immutable**: every step adds new test files, and the only authorized edits to old ones are named in their steps (RN-1). New workspace crates (RN-3, RN-24) and manifest edits are named in each step's files so the reviewer can authorize them.

### M1 Game surface

**RN-1 `Inputs::net` and its helpers.**
- Goal: rule 9's carrier and the helpers of the contract seam, with local play unchanged (rule 1).
- Files: `crates/game/src/net.rs` (new: `NetInputs`, `no_pointers`), `crates/game/src/input.rs` (`net` field, `connected`, `pointer`, `ui_player`, `clamped` canonicalization, and its own exhaustive literal at line 198), `crates/game/src/lib.rs` (module and re-exports), `crates/runtime/src/input/live.rs` (the exhaustive literal at line 132 gains `net: None`). The frozen `crates/runtime/tests/input_coordinator_contract.rs` builds an exhaustive `Inputs` (line 119) and gains `net: None`: the step needs `--allow-protected-edits crates/runtime/tests/input_coordinator_contract.rs`, as U0-1 did for `ui`. The LOG entry records the scan for exhaustive literals (a literal of `Inputs` with no top-level `..`) and its three results.
- First failing test: `crates/game/tests/net_inputs.rs` (tests 1, 2, 3).
- Done: tests 1 to 3 pass; `cargo test -p game -p runtime -p ui -p app -p web` passes.
- Depends on: nothing.

**RN-2 `Game::NETPLAY` and `prepare_inputs`.**
- Goal: the declaration of the contract seam, with `Shell<G>` keeping it `OFF` (decision 9); `game::session::prepare_inputs` (rule 9's clamp, candidate check in the given order and `ui_player` canonicalization; `inputs.ui` ignored), with `Session::step` rewritten to clamp first and call it with the clamped inputs' `ui.map(|a| (c.ui_player(), a))` as its zero or one candidate, unchanged in behavior for local sessions; `Game::online_config` with its identity default.
- Files: `crates/game/src/net.rs` (`Netplay`), `crates/game/src/lib.rs` (the const), `crates/game/src/shell.rs` (explicit `OFF`), `crates/game/src/session.rs` (`prepare_inputs`, `step` through it).
- First failing test: `crates/game/tests/netplay_declaration.rs` (tests 4 and 4a). Every existing `game` and `ui` test keeps passing, which is the evidence that `Session::step` is unchanged locally.
- Done: tests pass; a scratch game whose `const NETPLAY` is `Netplay::players(0, 2)` or `players(3, 2)` fails to compile once a host uses its `NETPLAY` (the panic happens in const evaluation of the associated constant), shown in the LOG with the compiler output, since a compile-fail test is not possible under the test attribute rules.
- Depends on: RN-1.

### M2 Rollback core

**RN-3 The `netplay` crate: slot inputs, merge, prediction, roster.**
- Goal: rules 9, 10, 11, 13 and 14 as pure functions (`merge` returns the `Inputs` with `ui` empty and the present slots' UI candidates in slot order); the crate skeleton (`forbid(unsafe_code)`, `[lints] workspace = true`, dependencies `game`, `fixed`, `serde`, `serde_json`, `thiserror`; `proptest` dev-only).
- Files: `crates/netplay/Cargo.toml` (no harness keys: the gate refuses `autotests` and `[[test]]` in a new member's manifest and no flag overrides that, `xtask/src/gate/checks/targets.rs:200-209`, so `netplay`'s test files build as separate binaries; moving them into one merged harness, PROCESS 6.1i, is a later refactor outside this plan), `src/lib.rs`, `src/conformance/mod.rs` (an empty module that later steps add files to, so RN-6 and RN-9 do not both create it), `src/input.rs` (`SlotInput`, conversions from a resolver's `Inputs` by rule 11), `src/merge.rs` (`merge`, `predict`), `src/roster.rs` (`PeerId`, `Roster`, presence at a tick), `src/error.rs` (`NetError`).
- First failing test: `crates/netplay/tests/merge.rs` (tests 5 and 6, and rule 11's mapping for a peer owning slots {1, 2}); test 5's last case runs the candidates through `game::session::prepare_inputs` on a test tree.
- Done: tests pass; the crate builds for `wasm32-unknown-unknown` (`cargo check -p netplay --target wasm32-unknown-unknown`, output in the LOG). Gate flag: `--allow-new-member netplay`.
- Depends on: RN-2.

**RN-4 `Timeline`: confirmed history, ring, advancing and stalls.**
- Goal: the match types every later step uses, owned here: `MatchStart`, `DelayPolicy`, `HostSetup` (with `netplay` and `random`) and `Fingerprint` (a newtype over `StateHash`; RN-6 adds the function that computes it); rules 4, 5 and 6 without corrections: the sampler called before each new tick with the state before it and its result scheduled for `t + D`, `D + P >= 1` checked at creation, the ring of four `SlotInput`s and the presence mask per tick, inputs that arrive in time, prediction for missing slots, the stall at `C + P`, at most `P + 1` new ticks per `advance_to`, `TimelineStats`.
- Files: `crates/netplay/src/timeline.rs`, `src/start.rs` (new: `MatchStart`, `DelayPolicy`, `HostSetup`, `Fingerprint`), `src/lib.rs`.
- First failing test: `crates/netplay/tests/timeline_advance.rs` (tests 7 and 9) with a small test game defined in the test file.
- Done: tests pass; `advance_to` never runs more than `P + 1` new ticks or `2P + 1` ticks in all in one call (asserted in test 9).
- Depends on: RN-3.

**RN-5 `Timeline`: rollback, confirmation, record.**
- Goal: rule 7 (restore from the earliest wrong tick, one rollback per frame), rule 12 (the confirmed history is the merged inputs), `record()`, `history()`, `Timeline::resumed` and `to_session()`, `NetError::Conflict`, `TickEventsAt` with the confirmed flag, `take_confirmed_events` (each confirmed tick's events exactly once, whether confirmed by a re-run or later without one).
- Files: `crates/netplay/src/timeline.rs`, `src/timeline/history.rs` (new, if the 300-line budget needs the split).
- First failing test: `crates/netplay/tests/timeline_rollback.rs` (tests 8 and 10).
- Done: tests pass; `record()` of a timeline driven with late inputs is byte-identical to `Session::record` of a plain session on the same merged inputs.
- Depends on: RN-4.

**RN-6 The sync test, the test games, the input script and the fingerprint.**
- Goal: rule 8 (`sync_test`), rule 18's fingerprint (`netplay::fingerprint`: the fixed 120-tick script over four slots, buttons, axes, aim and a pointer, run on a given config, seed and context), and the contract's test games `netplay::conformance::Counter` (with `SaveGame`), `PlainCounter` and `CounterDrift`. `InputScript` is a seeded generator of `SlotInput`s (xorshift from a `u64` seed, no OS randomness).
- Files: `crates/netplay/src/sync_test.rs`, `src/fingerprint.rs`, `src/script.rs`, `src/conformance/mod.rs` (from RN-3), `src/conformance/counter.rs` (new).
- First failing test: `crates/netplay/tests/sync_test.rs` (tests 11 and 12). Dev-dependencies: `pong`, `samples` (for `Tag`), `physics` (its fixture game, behind whatever feature exposes it).
- Done: tests pass; the fingerprint of `Counter`'s default config is pinned in the test, so a change to the fingerprint script is visible; Pong's is printed in the LOG only (pinning another crate's game here would turn every later Pong rule change into a protected edit of this test); `Counter` and `CounterDrift` have equal fingerprints (asserted).
- Depends on: RN-5.

**RN-7 `netplay` joins the float-free crates (gate change).**
- Goal: decision 11; `netplay` is scanned like `fixed` and `sim`.
- Files: `xtask/src/gate/checks/static_checks.rs` (`FLOAT_FREE_CRATES` gains `"netplay"`); the `GATE_EPOCH` update follows on merge (see "Gate changes").
- First failing test: `xtask/tests/gate_netplay_is_float_free.rs`: a scratch workspace with an `f32` in `crates/netplay/src/lib.rs` fails the float check; on the parent it passes it, so the test fails by assertion.
- Done: the test passes and the real workspace still passes the static row.
- Depends on: RN-3. Lands before RN-8 and RN-9 so the codec and the simulator are written under it.

### M3 Wire and simulator

**RN-8 The wire codec.**
- Goal: rules 25, 26 and 36's decoder bounds and the datagram rows of rule 27a: the header, `SlotInput` encoding, runs with repeat counts, the `Inputs` datagram (per-slot runs, acknowledgements per member and slot, roster epoch, current tick, ping stamp and per-member echoes, advantage) with an encoder that trims runs from their newest end to fit `MAX_DATAGRAM` (rule 17), `Ping`, `Pong`, `Confirmed` (the spectator stream of confirmed merged inputs and checksums, trimmed from the newest end like `Inputs`) and `ConfirmedAck`, `WireError`. `Segment` is RN-10a's.
- Files: `crates/netplay/src/wire.rs`, `src/wire/input.rs`, `src/wire/datagram.rs` (new).
- First failing test: `crates/netplay/tests/wire.rs` (tests 13 and 14, proptest).
- Done: tests pass; a datagram of 4 slots with 64 unacknowledged ticks each of typical play (the Pong script) fits in 1200 bytes untrimmed, and a worst-case script is trimmed from the newest end to fit, so the oldest unacknowledged tick of every slot is always in the datagram, asserted.
- Depends on: RN-7.

**RN-9 `SimNet`, the virtual clock, `Transport`, `Loopback` and the transport suite.**
- Goal: rule 51, the `Transport` trait and `LinkEvent` (rule 28), `Loopback` over `SimNet`, and `netplay::conformance::transport` with its `TransportHarness` trait (open N endpoints, close one, advance time).
- Files: `crates/netplay/src/sim.rs`, `src/sim/link.rs`, `src/transport.rs`, `src/conformance/transport.rs` (new).
- First failing test: `crates/netplay/tests/simnet.rs` (tests 16 and 17) and `crates/netplay/tests/transport_loopback.rs` (test 18 for `Loopback`).
- Done: tests pass; the same seed gives the same schedule across two runs in one process and the schedule's digest is pinned in the test, so a change to the generator is visible.
- Depends on: RN-7 (so it is written under the float scan).

**RN-10a The reliable channel.**
- Goal: rule 27: per-link sequence numbers, cumulative acks, retransmission with backoff, fragmentation, the in-flight and message limits, the 60 segments per second per destination of rule 17, the `Segment` datagram; messages are opaque byte strings here.
- Files: `crates/netplay/src/reliable.rs` (new), `src/lib.rs`.
- First failing test: `crates/netplay/tests/reliable.rs` (test 15, over `SimNet`).
- Done: test passes.
- Depends on: RN-8, RN-9.

**RN-10b The control messages.**
- Goal: every reliable message of rule 27a's table as one enum (JSON bodies with `deny_unknown_fields`, binary bodies for `HistoryChunk`, `ReplayChunk` and `StateChunk`, behind the tag byte of rule 27) (`Hello`, `Welcome`, `Ready`, `Refused`, `MatchStart`, `Seat`, `Checksum`, `Desync`, `ReplayChunk`, `RecordDigest`, `DropSuspect`, `DropQuery`, `DropReply`, `DropAt`, `InputRequest`, `InputReply`, `Leave`, `Suspend`, `Resume`, `Ended`, `SpectateRequest`, `SpectateAccept`, `HistoryRequest`, `HistoryChunk`, `JoinRequest`, `JoinRefused`, `JoinAt`, `StateChunk`), and the role table of rule 36 as data; later steps give them behavior and never add a kind without amending rule 27a.
- Files: `crates/netplay/src/control.rs` (new), `src/lib.rs`.
- First failing test: `crates/netplay/tests/control.rs`: a round trip of one example of every control message (the test lists all 28 kinds by name, so a kind added without the table fails), the role table for each kind, and a proptest that a random byte string never decodes into a control message without an error or panics.
- Done: tests pass.
- Depends on: RN-10a, RN-4 (`MatchStart` and its parts).

### M4 Protocol

All M4 tests drive `Peer`s through `netplay::conformance::MatchHarness` (added in RN-11, extended in RN-12a): N peers of one game on one `SimNet`, each with a scripted local input per tick and a scripted frame schedule, run for a number of ticks, then compared.

**RN-11 `Peer`: handshake, start and pings.**
- Goal: rules 2 (with `G::online_config`), 4 (`Auto` delay over the largest RTT of all pairs, reported in `Ready`), 18, 21 and 25's match id known before `Hello`: `Hello`, `Welcome`, `Ready` with RTT medians, `Refused`, `JoinRole::Start`, the resolved `D` in `MatchStart`, a first `NetStatus` (link state and RTT; RN-13 adds the rest), `MatchStart` once every member is ready or after the 10-second `Ready` timeout, each member's `Seat` with its rejoin token, the fingerprint computed on the agreed config with all four slots present, `Ping` and `Pong` before the start, `Peer::host`, `Peer::join`, `receive`, `link`, `drain`, `status`, role checks of rule 36 for the handshake messages. Also the first `MatchHarness` (N peers on one `SimNet`, the host's seeded `random`, the `Starting` member list passed to `Peer::join`, a scripted frame schedule; no inputs yet), `RoomMember` and the `LinkCaps` it holds (both owned here), `MatchEnd`, `Update` and `Peer::outcome` (owned here; later steps fill `Update`'s lists, and tests read its fields by name, never by exhaustive destructuring), RN-4's `HostSetup::random` used for tokens and `HostSetup::netplay` for the limits (the harness sets it, so M4 tests run Pong before `Pong::NETPLAY` is on), `Role`, `Dest` and `drain`'s final signature (owned here; RN-12a adds group destinations' use), `Welcome`'s `start` field, spectators at the start neither pinged nor waited for, and `Seat` tokens drawn from `random`. Likely over 300 lines: split before writing into parts named RN-11-1 (handshake, `Welcome`, fingerprint check, the harness) and RN-11-2 (pings, `Ready`, `Auto` delay, `MatchStart`, `Seat`) if so.
- Files: `crates/netplay/src/peer.rs`, `src/peer/handshake.rs`, `src/peer/ping.rs`, `src/conformance/harness.rs` (new), `src/lib.rs`.
- First failing test: `crates/netplay/tests/peer_handshake.rs` (tests 21 and 22 as tagged for RN-11, and two hosts with the same game seed issuing different tokens).
- Done: tests pass.
- Depends on: RN-6, RN-10b.

**RN-12a `Peer`: input exchange and the match harness.**
- Goal: RN-11's `Peer::drain` now also yielding group destinations, rule 4's per-tick scheduling through `update`'s sampler, rule 17's exchange (one datagram per frame to `Group::Players`, at most 60 per second, runs from the oldest unacknowledged tick, acknowledgements per member, resend until acknowledged, the 100 ms keep-alive, conflicts on present ticks end the match), rule 11 (local slots), `Links` with `send_group`; `MatchHarness` extended with scripted local inputs and each peer's game type taken separately (`add::<G>()`, peers held as trait objects).
- Files: `crates/netplay/src/peer/inputs.rs`, `src/links.rs` (new), `src/conformance/harness.rs`, `src/peer.rs`, `src/lib.rs`.
- First failing test: `crates/netplay/tests/peer_match.rs` (test 19's RN-12a part, without its digest clause; test 20 without its oversize case; test 22's RN-12a clause that no input datagram carries a tick before `D`).
- Done: tests pass at the network model of test 19 and also at 0 ms and at 150 ms with 10 percent loss; a frame that runs three ticks samples three times (asserted through the harness).
- Depends on: RN-11.

**RN-12b `Peer`: hostile traffic, trimming and send limits.**
- Goal: rules 36 and 36a (header sender equals the transport's sender, ownership, roles of rule 36, far-ahead and malformed-flood limits), rule 17's trimming and fixed send limits.
- Files: `crates/netplay/src/peer/guard.rs` (new), `src/peer/inputs.rs`, `src/peer.rs`.
- First failing test: `crates/netplay/tests/peer_hostile.rs` (tests 25, 32 and test 20's oversize case; no peer sends more than 60 input datagrams in any second, asserted).
- Done: tests pass.
- Depends on: RN-12a.

**RN-13 Time sync and waiting.**
- Goal: rule 19 (advantage, one-tick slowdowns that discard the skipped tick, no dropped ticks, `netplay::clock::OwedTicks` with its `P + 1` cap so test 23 runs in `netplay`), rule 6's waiting status after 30 stalled ticks, `NetStatus`.
- Files: `crates/netplay/src/peer/sync.rs`, `src/clock.rs` (new), `src/peer.rs`.
- First failing test: `crates/netplay/tests/peer_time_sync.rs` (tests 23 and 33).
- Done: tests pass.
- Depends on: RN-12b.

**RN-14 Checksums and desync.**
- Goal: rules 20, 22's `RecordDigest` over each member's own covered range, 23 (only slot owners send `Desync`) and 24's exchange (hashes from the last agreed checksum tick to the desync tick, in `ReplayChunk`s), `MatchEnd::Desync`, `DesyncReport` (the data `desync.json` is written from; writing files is RN-19).
- Files: `crates/netplay/src/peer/checksum.rs`, `src/desync.rs` (new).
- First failing test: `crates/netplay/tests/peer_desync.rs` (test 24 at the protocol level: both peers end with a `DesyncReport` holding both hash lists and the first differing tick).
- Done: tests pass.
- Depends on: RN-13.

**RN-15a Drops decided by the match host.**
- Goal: rule 15's suspicion (`DropSuspect` to the host), the host's freeze and numbered `DropQuery`, members' freeze and `DropReply`, restarts that need fresh replies, the pair that cannot talk, the host fetching the gap before `DropAt` and forwarding it on request (`InputRequest`, `InputReply`), traffic from a dropped member ignored without counting, rule 16a's epochs and the two-changes-per-epoch desync, being dropped (`Abandoned`), held checksums and digests of a dropped member discarded at `DropAt`, `d >= j` for a joined slot, the role checks of rule 36 for these messages. Likely over 300 lines: split before writing into parts named RN-15a-1 (suspicion, freeze, numbered queries, restarts, decision, `DropAt`, epochs) and RN-15a-2 (the pair rule, the gap fetch and forwarding, completion, discarded checksums) if so.
- Files: `crates/netplay/src/peer/membership.rs` (new), `src/peer.rs`, `src/roster.rs`, `src/timeline.rs` (`set_present` past the frontier).
- First failing test: `crates/netplay/tests/peer_drops.rs` (test 26's base case and variants (c), (d), (e), (g), (i), (j) and (k); a crashed slot-1 peer suspected by slot 2 while the host's own silence on it is just under `DROP_AFTER_MS`, which drops only slot 1, by the host waiting for its own verdict; and a slot owner sending test 32's hostile traffic being dropped by rule 15).
- Done: tests pass.
- Depends on: RN-14.

**RN-15b Losing the host, leaving, suspending and the end of a match.**
- Goal: rule 15's losing the host (`Abandoned` after `DROP_AFTER_MS`) and several suspects in one query; rule 45 (`Leave` with its frontier; a player leaving is dropped at once; the host leaving ends the match; the last other player leaving ends it); rule 22's agreed end (exchange until every member acknowledged through `E`, then digests over covered ranges), also for `END_SESSION`; the match host losing the lobby (joins off, status), rule 46's protocol half (`Suspend`, `Resume`, the longer timeout for players, for the host and for drop-query replies); `Ended` to watchers.
- Files: `crates/netplay/src/peer/membership.rs`, `src/peer/leave.rs` (new).
- First failing test: `crates/netplay/tests/peer_drops_partitions.rs` (test 26's variants (a), (b) and (f), tests 30 and 31, and test 19's match played to an agreed end with its `RecordDigest`s agreeing).
- Done: tests pass.
- Depends on: RN-15a.

**RN-16 Spectators, catch-up and joins.**
- Goal: rules 16, 34, 38 and 39: the `Confirmed` stream with `ConfirmedAck`, `HistoryRequest` and `HistoryChunk`, `SPECTATOR_LAG` (`SpectateRequest`, `SpectateAccept`), the spectator group and fan-out limits, catch-up at `CATCHUP_TICKS_PER_FRAME`, `Timeline::push_confirmed` and `catch_up`, the stream addressed to joiners directly, `Inputs` ignored without counting by members that own no slot, `Peer::room_members` for the host's joiner check; rejoin and late join through `JoinRequest { slots, token }` to the match host, `Seat` tokens, `JoinAt`, `JoinRefused` and `Timeline::take_slots`, `Update::remove_members` for dropped members and refused joiners (the lobby call itself is `NetSession`'s, RN-18b), `Update::roles`, the join tick after every earlier drop tick, `JoinRole`, `StateTransfer` and `netplay::state_transfer::<G: SaveGame>()`, the `Seat` with the whole roster, the hand-over at `j` (confirmed stream until `j - 1`, members' runs from `j`), a token-holding request for present slots dropping the old identity first, roster changes sent to watchers, `drop_in`, the joiner's stream whatever the `spectators` flag, newer-epoch inputs held without counting, state transfer for `SaveGame` games (`StateChunk`, `Timeline::resumed`), the joiner's own 60-second decision. Split into RN-16a (spectators, the stream and catch-up: test 29) and RN-16b (rejoin, late join, couch rejoin, state transfer, the joiner's idle inputs, a join request during a drop query: tests 27, 28 and test 26's variant (h)). Likely over 300 lines together; RN-16b in particular splits before writing into parts named RN-16b-1 (rejoin and late join by inputs, the hand-over) and RN-16b-2 (state transfer and the joiner's estimate) if it would not fit.
- Files: `crates/netplay/src/peer/spectate.rs`, `src/peer/join.rs`, `src/state_transfer.rs` (new), `src/peer.rs`, `src/timeline.rs` (`push_confirmed`, `catch_up`, `take_slots`).
- First failing tests: `crates/netplay/tests/peer_spectate.rs` (test 29, RN-16a) and `crates/netplay/tests/peer_joins.rs` (tests 27, 28 and 26 (h), RN-16b).
- Done: tests pass.
- Depends on: RN-15b (RN-16b on RN-16a).

**RN-17 The game suite and the match record.**
- Goal: rule 50's `conformance::game::<G>` (the sync test plus a two-peer match over `SimNet` at test 19's model whose records match a plain session), rule 22's `NetplayRecord` (serde JSON, `deny_unknown_fields`, versioned `"format": "linterna-netplay-record", "version": 1`), and test 20a over `MemoryLobby`'s relay.
- Files: `crates/netplay/src/conformance/game.rs`, `src/record.rs` (new).
- First failing test: `crates/netplay/tests/game_conformance.rs`: `conformance::game::<Counter>` and `::<Pong>` pass (Pong gets `NETPLAY` in RN-31; until then the suite takes the declaration as a parameter, `conformance::game_with::<G>(Netplay::players(2, 2), ..)`), and a `NetplayRecord` round-trips; plus `crates/netplay/tests/relay_rate.rs` (test 20a).
- Done: tests pass.
- Depends on: RN-16b, RN-23b (`MemoryLobby`).

### M5 Hosts

**RN-18a `NetSession`: the match phase, the clock and events.**
- Goal: rules 40, 41 and 42's event split in the match phase, `NetClock` (a wrapper over RN-13's `OwedTicks` fed with elapsed nanoseconds), `NetFrame`, `Links` from RN-12a fed from `Peer::drain`'s destinations, `NetFrame::confirmed` built from `Peer::take_events`'s confirmed list, the per-tick sampler passed through to the peer (rule 4), the presented-event key set (bounded: keys older than the confirmed frontier minus `P` are forgotten). For this step a `NetSession` is built from a made `Peer` and `Links` by a crate-internal constructor that RN-18b's phases call.
- Files: `crates/runtime/src/netplay/mod.rs`, `session.rs`, `clock.rs`, `present.rs` (new); `crates/runtime/src/lib.rs`; `crates/runtime/Cargo.toml` (`netplay` under a new default-off feature `netplay`, so the minimal build stays minimal; the gate tests all features, modular-build rule); `crates/netplay/Cargo.toml` (dev-dependency `runtime` with `netplay`, so the workspace test run compiles the new test, see "Features in the workspace test run").
- First failing test: `crates/runtime/tests/net_session.rs` (test 34, and a case that 30 seconds of stall leaves at most `P + 1` owed ticks) over `Loopback` and `SimNet`, through `runtime::netplay::testing::from_peer`, a public test helper module of the `netplay` feature.
- Done: tests pass with `--features netplay`; `cargo check -p runtime --no-default-features` still passes.
- Depends on: RN-17.

**RN-18b `NetSession`: the room and linking phases.**
- Goal: the phases of the `NetSession` seam: the room phase over the `Online`'s lobby (`MemberJoined`, `MemberLeft`, `Ready`, the room code in `NetStatus`), `start_match` and `auto_start`, the linking phase (the `Connector` tried per room member, the relay after `Unavailable` or 5 seconds, then `Peer::host` or `Peer::join` with the role from `OnlineAction`), lobby polling during the match (`MemberJoined` adds a newcomer over the relay with `Links::add`, `MemberLeft` is a `LinkEvent::Down`), and `Update::remove_members` turned into `Lobby::remove_member`, `Peer::room_members` fed from every room change, `Update::roles` turned into `Links::set_role`, `Connector::caps` passed to `join_room` and each member's caps to `connect`, the rejoin's retry on `JoinFailed { full: true }`, and the ended phase. This step owns the seam types it uses: `netplay::online`'s `Online`, `OnlineAction` (with `Rejoin`), `ReportTarget`, `Connector` and `Connect`, `netplay::report`'s `ReportSink` and `BugReportBundle` types (RN-19 fills the report), and the public `runtime::netplay::start::<G>(online, config)`. Also `NetSession::rejoin` (reconnecting the lobby when it was closed), `status().seat`, the match id from `Online::random`, every opened transport polled for receiving. Likely over 300 lines: split before writing into parts named RN-18b-1 (seam types, `start`, room and `start_match`) and RN-18b-2 (linking, newcomers and rejoin) if so.
- Files: `crates/netplay/src/online.rs`, `crates/netplay/src/report.rs` (new), `crates/netplay/src/lib.rs`, `crates/runtime/src/netplay/phase.rs`, `crates/runtime/src/netplay/start.rs` (new), `crates/runtime/src/netplay/session.rs`.
- First failing test: `crates/runtime/tests/net_session_phases.rs`: two sessions over one `MemoryLobby` (one hosting with `auto_start: Some(2)`, one joining by the host's code) pass through room and linking to a running match with identical confirmed hashes; a `Connector` that never opens falls back to the relay after 5 seconds of injected time; a spectator arriving mid-match is linked over the relay; a `Connector` asked for a pair with no common `LinkCaps` answers `Unavailable` at once; a dropped session's `rejoin()` returns it to its slots with its `Seat` token, and so does a fresh session with `OnlineAction::Rejoin`; a direct link that opens at 4.9 seconds on one end and 5.1 seconds on the other (one end sends direct, the other through the relay) still carries the match; a member reachable only through the relay receives its `DropAt` before the host removes it, and its `rejoin()` reconnects to the lobby; test 27's room cases (a dropped member removed from the room so the rejoin is not refused as full, the rejoin over the relay).
- Done: tests pass.
- Depends on: RN-18a.

**RN-18c `NetSession`: online rules for hosts.**
- Goal: rule 3's and rule 42's online handling (save and load requests toasted and ignored, `PROFILE` ignored, `END_SESSION` ends the match at its confirmed tick: the `Peer` detects it and runs the agreed end (RN-15b), and this step turns that outcome into the runner's end), rule 44's `set_input_held`, rule 46's host half (`backgrounded`, `foregrounded`, rejoin after a drop), `tick_scale` read from the confirmed state and capped at `P + 1`.
- Files: `crates/runtime/src/netplay/session.rs`, `crates/runtime/src/netplay/online_rules.rs` (new).
- First failing test: `crates/runtime/tests/net_session_rules.rs` (tests 35 and 36).
- Done: tests pass.
- Depends on: RN-18b.

**RN-19 The desync bug report.**
- Goal: rule 24's files and rule 33's `ReportSink` (`fn submit(&mut self, report: &BugReportBundle) -> Result<(), String>`, with `BugReportBundle` the report folder's files in memory), with the types from RN-18b in `netplay::report`, written here in `runtime::netplay::report`: the bug report folder gains the other members' replays, `netplay.json` (the `NetplayRecord`) and `desync.json`; each replay's local `verify` runs on a background thread on native and in slices of ticks per frame in the web player (no threads there), the frozen match making the frame time free.
- Files: `crates/runtime/src/bug_report.rs`, `crates/runtime/src/netplay/report.rs` (new).
- First failing test: `crates/runtime/tests/net_desync_report.rs` (test 37). Also the `Online::reports` target: a folder when `dir` is set, else the bundle in memory (`NetSession::last_report`), with an in-memory `BugReportBundle` path that builds on `wasm32-unknown-unknown` (no `std::fs` in it).
- Done: test passes; the folder opens with the existing bug report tools (`linterna play --replay` and `linterna game-verify` take each replay); `cargo check -p runtime --features netplay --target wasm32-unknown-unknown` passes.
- Depends on: RN-18c.

**RN-20a The desktop and iOS runner steps through one `Stepping` value (refactor).**
- Goal: `GameRunner` holds `Stepping`, an enum with only the `Live(LiveSession)` variant for now, and every one of its uses of `self.live` (34 today) goes through `Stepping`'s methods (`state`, `tick_index`, `hash`, `events`, `session` for the offline-only paths, `step`, `begin_tick`, `take_cycled`, `backgrounded`, `foregrounded`, `load`, `replace_config`, `take_warnings`, and any other `LiveSession` method the runner calls, found by compiling with `live` private to `Stepping`). Behavior is unchanged: a `--refactor` step.
- Files: `crates/runtime/src/stepping.rs` (new), `crates/runtime/src/game_runner.rs`.
- First failing test: `crates/runtime/tests/stepping_live.rs`: a `Stepping::Live` over a `LiveSession` of `conformance::Counter` from the launch suite steps to the same hashes and events as the bare `LiveSession` (passes on the parent's equivalent through `LiveSession`, fails to compile there only for `Stepping`, which the `--refactor` rule allows).
- Done: test passes; the runner's diff only renames calls.
- Depends on: RN-19 (for the order of the runtime lane; it touches no netplay code).

**RN-20b The desktop and iOS runner steps `NetSession`.**
- Goal: `Stepping::Net(NetSession)`; `runtime::netplay::runner`, the online pieces every runner shares: the per-tick sampler that builds `SlotInput`s from the resolver and the UI host against the state it is given, routing of `present` and `confirmed` events (rules 41, 42), input held while host UI or lost focus holds it (rules 44, 46), rule 47's status lines in the toast area and the F3 overlay.
- Files: `crates/runtime/src/stepping.rs`, `crates/runtime/src/netplay/runner.rs` (new), `crates/runtime/src/game_runner.rs`.
- First failing test: `crates/runtime/tests/stepping_net.rs`: two `Stepping::Net` values over `Loopback` with the shared sampler step to identical confirmed hashes; with input held, the recorded local inputs are idle; the status lines for waiting and a dropped player are produced.
- Done: the test passes. Host glue that the gate cannot drive (the event loop) is checked by reading the diff: the runner never steps or replaces a session outside `Stepping`.
- Depends on: RN-20a. Parallel with RN-21a.

**RN-20c `Play::online` with an injected lobby.**
- Goal: `netplay::online::validate_online`, `G::online_config` applied by `start` to the play's config, and `linterna::Play::online(Online)`, which runs RN-18b's `start` in the window; the refusal for a game with `NETPLAY` off; feature `netplay` in `linterna` (default off until RN-31 measures its size) re-exporting `netplay::online`. URL-based lobbies come in RN-30a. `validate_online` takes the game's `Netplay` declaration (or `None` for a name the caller's registry does not know), so it needs no registry of its own.
- Files: `crates/netplay/src/online.rs` (`validate_online`), `crates/runtime/src/netplay/start.rs`, `crates/linterna/src/lib.rs`, `crates/linterna/Cargo.toml`, `crates/netplay/Cargo.toml` (dev-dependency `linterna` with `netplay`).
- First failing test: `crates/linterna/tests/play_online.rs`: two `runtime::netplay::start` sessions over one `MemoryLobby` (one hosting, one joining by code) reach a running match and step to identical confirmed hashes, headless; `Play::online` with a game whose `NETPLAY` is off is refused with "this game does not play online (Game::NETPLAY)" before any window opens; `validate_online` refuses an unknown game, a game with netplay off, a bad code, an empty or 25-character name and a non-`ws`/`wss` URL, each with its message.
- Done: the test passes.
- Depends on: RN-20b, RN-23b (`MemoryLobby`).

**RN-21a The web player's stepping starts moving into `FrameStep` (refactor).**
- Goal: `web::Player` is compiled only for `wasm32`, so native tests cannot reach it. Its stepping moves, unchanged, into `crates/web/src/frame_step.rs`, compiled on every target, in two refactor steps because the moved code (`Player::frame`, `crates/web/src/player.rs:324-530`, plus `begin_tick` and `background`) is more than 300 changed lines once counted on both sides. This first part adds `FrameStep` holding a `Stepping` (RN-20a) and moves `begin_tick`, `background` and the tick-advance core of `frame` (the clock, stepping and event collection); `Player` calls it. `--refactor`.
- Files: `crates/web/src/frame_step.rs` (new), `crates/web/src/player.rs`, `crates/web/src/lib.rs`.
- First failing test: `crates/web/tests/stepping_web.rs` (native build): `FrameStep` over `Stepping::Live` reproduces a recorded web replay's hashes and its blur behavior for an attended game (time stops on blur, `crates/web/src/lib.rs:113`).
- Done: test passes; the wasm builds (`cargo xtask web pong`); the step's counted lines are under 300.
- Depends on: RN-20a (it uses `Stepping`).

**RN-21b The web player's stepping finishes moving into `FrameStep` (refactor).**
- Goal: the rest of `Player::frame` that is not browser glue (input sampling, event routing to audio, captions, toasts and progress) moves into `FrameStep`; `Player::frame` keeps reading the browser and drawing. `--refactor`.
- Files: `crates/web/src/frame_step.rs`, `crates/web/src/player.rs`.
- First failing test: `crates/web/tests/frame_step_routing.rs` (native build): `FrameStep` routes a recorded run's events to the sinks it is given (cues, captions, toasts, progress) exactly as the player did, compared with a recorded list.
- Done: test passes; the wasm builds; the step's counted lines are under 300.
- Depends on: RN-21a.

**RN-21c The web player online with an injected lobby.**
- Goal: `FrameStep` with `Stepping::Net` and the shared `runtime::netplay::runner` pieces; online, a blur holds input instead of stopping time and a hidden document suspends (rule 46); `start_online_with(canvas, game, lobby, links)` for an injected provider; the browser's `random` from `crypto.getRandomValues` (`web-sys` feature `Crypto`); a desync report kept in memory and offered as a download (a `Blob` and an anchor, `web-sys` features `Blob`, `Url`, `HtmlAnchorElement`). The URL entry comes in RN-30b.
- Files: `crates/web/src/frame_step.rs`, `crates/web/src/netplay/mod.rs` (new), `crates/web/src/player.rs`, `crates/web/src/lib.rs`, `crates/web/Cargo.toml` (`runtime` with `netplay`, `netplay`).
- First failing test: `crates/web/tests/online_player.rs` (native build): two `FrameStep`s online over `Loopback` reach identical confirmed hashes for Counter; a blur keeps time running with idle local inputs; a hidden document sends `Suspend`.
- Done: test passes; the wasm builds.
- Depends on: RN-21b, RN-20b.

### M6 Lobby and transports

**RN-22 Approve `tungstenite` (gate change, lands first in lane C's second half).**
- Goal: `tungstenite` in `APPROVED`, with the checks listed under "New dependencies".
- Files: `xtask/src/gate/checks/static_checks.rs`.
- First failing test: `xtask/tests/gate_approves_tungstenite.rs` (as `gate_approves_ureq.rs`): on the parent a scratch member depending on `tungstenite` fails with "not approved".
- Done: test passes; `cargo deny check` on a scratch dependent passes (output in the LOG); `cargo tree -e features -i rustls` on that dependent shows a crypto provider enabled (`ring`, as `ureq` already uses), so `wss://` cannot panic for want of one; if none is, this step also approves `rustls` with its `ring` feature and RN-25 names it.
- Depends on: nothing. Must merge before RN-25.

**RN-23a The lobby protocol document, `Lobby` and the room logic.** It owns `IceServer`, `LobbyEvent` (with `JoinFailed`) and uses RN-11's `RoomMember` and `LinkCaps`.
- Goal: rules 29 to 33: `docs/netplay-protocol.md` (frames, codes, `LinkCaps` in join and member messages, the reserved group ids, limits, errors, signaling, relay framing with the server-stamped sender of rule 36a, the TURN credentials endpoint `GET /v1/ice` returning `{"ice_servers": [...]}`), the `Lobby` trait, and `netplay::lobby::rooms`: the pure room logic (codes, slots and spectators, host assignment and hand-over, `remove_member`, groups by role, signaling routing, relay routing and rate limits, expiry) driven by an injected clock, which `MemoryLobby`, the development server and the Cloudflare adapter's tests all follow.
- Files: `docs/netplay-protocol.md` (new; relay framing as rule 31 states it: a 2-byte destination, a `PeerId` or a group (`0xFFFF` members, `0xFFFE` players, `0xFFFD` spectators), then the datagram; delivered with a 2-byte server-stamped sender; `RoomInfo` with the game's `Netplay` limits; slots asked for at join; the match id at start), `crates/netplay/src/lobby.rs`, `src/lobby/rooms.rs` (new).
- First failing test: `crates/netplay/tests/lobby_rooms.rs`: the room cases of test 38 against `rooms` directly (the relay limit of 240 frames per second per member included), and every JSON block in the protocol document parses as a frame. The test reads the document at run time with `std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/netplay-protocol.md"))`, because a new test file may only `include_str!` data files (`.json`, `.txt`, `.png`, `.wgsl`, `.csv`; `xtask/src/gate/checks/freeze.rs`), not Markdown.
- Done: tests pass.
- Depends on: RN-10b (the frames reuse its JSON conventions and error type) and RN-11 (`RoomMember`, `LinkCaps`).

**RN-23b `RoomProtocol`, `MemoryLobby` and the lobby suite.**
- Goal: `RoomProtocol` (the sans-IO client state machine both socket clients wrap: frames in, frames out, `LobbyEvent`s), `MemoryLobby` (clones are members of one in-process `rooms` server), and `netplay::conformance::lobby` with its `LobbyHarness` (connect a member, advance an injectable clock, drop a connection).
- Files: `crates/netplay/src/lobby/protocol.rs`, `src/lobby/memory.rs`, `src/conformance/lobby.rs` (new).
- First failing test: `crates/netplay/tests/lobby_memory.rs` (test 38 for `MemoryLobby`).
- Done: test passes.
- Depends on: RN-23a.

**RN-24 `netplay_native` and `UdpTransport`.**
- Goal: the native crate (no `tungstenite` yet) and rule 28's UDP adapter: non-blocking `UdpSocket`, peer addresses given by the caller, `LinkEvent`s from first receipt and silence.
- Files: `crates/netplay_native/Cargo.toml`, `src/lib.rs`, `src/udp.rs` (new).
- First failing test: `crates/netplay_native/tests/transport_udp.rs` (test 18 over `127.0.0.1`).
- Done: test passes. Gate flag: `--allow-new-member netplay_native`.
- Depends on: RN-9. Parallel with RN-23a and RN-23b.

**RN-25 The development server.**
- Goal: `netplay_native::devserver`: the lobby protocol and relay over `tungstenite` on a `std::net::TcpListener`, one thread per connection, `netplay::lobby::rooms` in a `Mutex` (no room logic of its own), an injectable clock for expiry; `linterna netplay-server [--port N]` runs it. Plain `ws://` only (it is for local play and tests; the guide says so).
- Files: `crates/netplay_native/src/devserver.rs`, `src/devserver/room.rs` (new), `crates/netplay_native/Cargo.toml` (`tungstenite`), `crates/app/src/cli.rs` (the `NetplayServer` subcommand), `crates/app/Cargo.toml` (`netplay_native`).
- First failing test: `crates/netplay_native/tests/lobby_devserver.rs` (test 38 against the development server on `127.0.0.1`, through a minimal test client built on `RoomProtocol`).
- Done: test passes.
- Depends on: RN-22, RN-23b, RN-24.

**RN-26 `RoomClient`: the native lobby client and relay.**
- Goal: `RoomProtocol` over a `tungstenite` client socket (`ws://` and `wss://` with rustls), non-blocking reads, the relay exposed as a `Transport`; the example `lobby_check` that runs the lobby suite against any URL (used by RN-29).
- Files: `crates/netplay_native/src/room_client.rs`, `crates/netplay_native/examples/lobby_check.rs` (new).
- First failing test: `crates/netplay_native/tests/room_client.rs`: test 38 through `RoomClient` against the development server, and `transport_conformance_relay` (test 18 for the relay).
- Done: tests pass.
- Depends on: RN-25.

**RN-27 The browser relay `WsRelay`.**
- Goal: `RoomProtocol` over `web_sys::WebSocket` (binary type `arraybuffer`), the relay as a `Transport`, events queued from callbacks into the polled interface (the browser is single-threaded, so `Rc<RefCell<..>>` queues as the web input queue does). New `web-sys` features: `WebSocket`, `MessageEvent`, `BinaryType`, `CloseEvent`, `ErrorEvent`.
- Files: `crates/web/src/netplay/ws.rs`, `crates/web/src/netplay/socket.rs` (new: a small `Socket` trait the browser socket and a test fake implement), `crates/web/Cargo.toml`.
- First failing test: `crates/web/tests/online_ws_relay.rs` (native build): `WsRelay` over the fake socket passes the lobby suite's message cases and `transport_conformance` against `MemoryLobby` behind the fake.
- Done: test passes; manual: two browser tabs join a room on `linterna netplay-server` and exchange relay frames (LOG says so, with the console output).
- Depends on: RN-23b, RN-21c (both add files under `crates/web/src/netplay/`; RN-21c creates the module).

**RN-28 The browser WebRTC transport `RtcTransport`.**
- Goal: rule 28's WebRTC adapter as the browser's `Connector`: one `RTCPeerConnection` per peer, a data channel `{ordered: false, maxRetransmits: 0}`, offers, answers and ICE candidates through `Lobby::signal`, ICE servers from `Lobby::ice_servers`, the 5-second fallback to the relay, link events from channel open and close. The signaling state machine (`RtcSignaling`: who offers, which messages are valid when) is pure and lives in `netplay::lobby::rtc` so it is tested natively.
- Files: `crates/netplay/src/lobby/rtc.rs` (new), `crates/web/src/netplay/rtc.rs` (new), `crates/web/Cargo.toml` (`RtcPeerConnection`, `RtcDataChannel`, `RtcDataChannelInit`, `RtcSessionDescriptionInit`, `RtcIceCandidateInit`, `RtcPeerConnectionIceEvent`, `RtcDataChannelEvent`, `RtcConfiguration`, `RtcIceServer`, `RtcSdpType` features).
- First failing test: `crates/netplay/tests/rtc_signaling.rs`: the lower `PeerId` offers, glare cannot happen, candidates before the description are held, a peer whose channel does not open in 5 seconds of virtual time is moved to the relay, malformed blobs are refused.
- Done: test passes; manual check in two browsers on two machines through the development server (host candidates on a LAN) recorded in the LOG.
- Depends on: RN-27.

**RN-29 (external lane, `linterna-cloud`) The Cloudflare adapter.**
- Goal: the lobby protocol on Cloudflare: a Worker routes `/v1/rooms/...` to one Durable Object per room (named from the code), WebSocket hibernation so idle rooms cost nothing, rate limits per address, codes from rule 30, expiry by Durable Object alarm, relay fan-out inside the object, `GET /v1/ice` minting short-lived Cloudflare Realtime TURN credentials from a TURN key held as a Worker secret (never sent to clients except as minted credentials). Tests: vitest in workerd running the same cases as `netplay::conformance::lobby` (ported to TypeScript from the protocol document's frames), plus a run of the Rust suite against `wrangler dev` through `RoomClient` through the example `crates/netplay_native/examples/lobby_check.rs` (RN-26), which runs the suite against a URL and prints each check (an ignored test is not allowed by the attribute rules).
- Files: in `linterna-cloud`: `src/netplay/worker.ts`, `src/netplay/room.ts`, `test/netplay.test.ts`, `wrangler.jsonc` bindings. In this repository: nothing beyond RN-26's example.
- Done: the workerd tests pass, `lobby_check` passes against `wrangler dev`; not deployed (deploying, and who pays for TURN, is an owner question).
- Depends on: RN-23a (the protocol document and the room rules); its end-to-end check needs RN-26.

### M7 Players' UI

**RN-30a Online from a URL, natively: `netplay_native::room`, `netplay_native::lan`, `linterna play --host/--join`.**
- Goal: the native entry points that name a lobby by URL: `netplay_native::room(url)` (a `RoomClient` as the `Online`'s lobby, relay links), `netplay_native::lan(port)`, a `Connector` that opens `UdpTransport` links among native peers (addresses exchanged by `signal`, rule 36a), and `linterna play <game> --host <url>` and `--join <url> <code>` in `app`, which uses `netplay::online`, `netplay_native` and `runtime::netplay::start` directly (`app` does not depend on the `linterna` facade); `linterna` re-exports `netplay_native::room` under its `netplay` feature on native targets.
- Files: `crates/netplay_native/src/online.rs`, `crates/netplay_native/src/lan.rs` (new), `crates/linterna/src/lib.rs`, `crates/linterna/Cargo.toml` (`netplay_native` under the `netplay` feature, native targets only), `crates/app/src/game_cmd.rs`, `crates/app/src/cli.rs`, `crates/app/Cargo.toml` (`netplay`; `runtime` with `netplay`), `crates/netplay_native/Cargo.toml` (dev-dependency `runtime` with `netplay`).
- First failing test: `crates/netplay_native/tests/online_room.rs`: two `runtime::netplay::start` sessions whose lobbies are `netplay_native::room("ws://127.0.0.1:<devserver>")` host and join a room on a development server started in the test and reach a running match; with `direct: Some(netplay_native::lan(0))` they link over UDP on `127.0.0.1`; and `app`'s argument parsing for `--host` and `--join` refuses a missing code with its message (through `crates/app/tests/play_online_args.rs`).
- Done: tests pass.
- Depends on: RN-20c, RN-24, RN-26, RN-32 (both edit `crates/app/src/cli.rs`).

**RN-30b Online from a URL in the browser: `start_online`.**
- Goal: the web `start_online(canvas, game, lobby_url, name, action, code)`: `WsRelay` for the lobby, RTC links where both members are browsers, the relay otherwise; validation through `netplay::online::validate_online` (RN-20c).
- Files: `crates/web/src/netplay/entry.rs` (new), `crates/web/src/lib.rs`.
- First failing test: `crates/web/tests/online_entry.rs` (native build): `start_online`'s argument checking goes through `validate_online` (a bad code is refused with its message); the browser's `LinkCaps` (WebRTC only) and its `Connector` answering `Unavailable` at once for a native member, so that pair uses the relay without the 5-second wait.
- Done: tests pass; the wasm builds.
- Depends on: RN-20c, RN-21c, RN-28.

**RN-30c The host lobby panel.**
- Goal: a host-owned panel (like the controls panel, I-6) drawn through the UI toolkit over the game: Host, Join with a code field, the room's member list with ready marks, Start (room host), Spectate, Leave, and the rule 47 status lines; on the web the page may use the panel or its own HTML form calling `start_online` (the xtask web template gets a minimal form). The panel's model (`LobbyPanel`: state, actions, what it shows for each `LobbyEvent` and `NetStatus`) is plain data tested headless; drawing uses the existing UI host.
- Files: `crates/runtime/src/netplay/panel.rs`, `panel_view.rs` (new), the runner hooks in `crates/runtime/src/netplay/runner.rs` and `crates/web/src/frame_step.rs`, `devtools` web template.
- First failing test: `crates/runtime/tests/net_lobby_panel.rs`: the panel's model over `MemoryLobby` goes from Host to a code, shows a second member, enables Start only for the room host with `min_players` ready, refuses a bad code with the lobby's message, and its `UiTree` passes the UI contract's tree checks.
- Done: test passes; a capture of each panel state through the existing capture path is attached to the LOG.
- Depends on: RN-30a, RN-30b.

**RN-31 Pong online.**
- Goal: Pong declares `NETPLAY = Netplay::players(2, 2).spectators(true)` and overrides `Game::online_config` to set both sides `Human` (the default has `p2: Bot`, `crates/pong/src/lib.rs:55`); every online Pong match uses it (rule 2), so both paddles take their slot's inputs, and an absent slot's paddle gets the idle input like any other (rule 14; Pong adds no takeover); `conformance::game::<Pong>` in Pong's tests; the web player's Pong entry offers online play; test 39; the web player's `netplay_bench(game)` export (rule 49, `web_time::Instant`); the facade's `netplay` feature size measured (wasm bytes before and after, in the LOG).
- Files: `crates/pong/src/lib.rs`, `crates/pong/Cargo.toml` (dev-dependency `netplay`), `crates/web/src/lib.rs` (entry and the bench export), `crates/linterna/Cargo.toml`, `crates/netplay_native/Cargo.toml` (dev-dependencies `runtime` with `netplay`, `pong`).
- First failing test: `crates/pong/tests/online.rs`: `Pong::NETPLAY` is as declared (red on the parent by assertion: `NETPLAY` is `OFF`), `Pong::online_config` of the default config has both sides `Human`, `conformance::game::<Pong>` passes on it, and a two-peer match of 3600 ticks over `SimNet` at test 19's model with scripted inputs for both slots gives matching records in which both paddles moved. Plus `crates/netplay_native/tests/pong_online.rs` (test 39).
- Done: tests pass; the manual checks of test 40 are done and recorded in the LOG with screenshots: two browsers on two machines through the Cloudflare adapter once RN-29 has a deployment (otherwise through the development server on a LAN), a browser and the native window through the relay, and two native windows over UDP on a LAN, each for a full match, with the F3 figures and the browser bench figures written down.
- Depends on: RN-17, RN-30c, RN-32 (and RN-29 for the Cloudflare part of the manual check). Dev-dependencies of `netplay_native` for test 39: `runtime` with `netplay`, `pong`.

**RN-32 `linterna netplay-bench`.**
- Goal: rule 49's native bench (`std::time::Instant`) as the `linterna netplay-bench <game>` subcommand, for any game in the `app` registry: each registered entry gains a monomorphized bench function pointer (`crates/app/src/registry.rs:70-104`), so a game is benched by name; the LOG records native figures for Pong and Lantern on the reference machines of rule 48, and whether each meets its budget (Tag's figures come with RN-33, which registers it). The browser export is RN-31's.
- Files: `crates/app/src/netplay_bench.rs` (new), `crates/app/src/registry.rs`, `crates/app/src/cli.rs`, `crates/app/src/lib.rs`, `crates/app/Cargo.toml` (`netplay`).
- First failing test: `crates/app/tests/netplay_bench_reports.rs`: the bench on Counter for 300 ticks prints every rule 49 field and a deterministic count of ticks run and re-run that equals the expected `P`-deep rollbacks.
- Done: test passes; figures recorded.
- Depends on: RN-6, RN-25 (both edit `crates/app/src/cli.rs` and `crates/app/Cargo.toml`).

**RN-33 Tag online.**
- Goal: the second sample, a split-screen game: `Tag` declares `Netplay::players(2, 2)`, passes `conformance::game::<Tag>`, and plays online as split screen (decision 12); `linterna play tag --host/--join` works.
- Files: `crates/samples/src/tag.rs`, `crates/samples/tag.json` (new: Tag's default config, which the registry embeds like `dodge.json`), `crates/samples/Cargo.toml` (dev-dependency `netplay`), `crates/app/src/registry.rs` (Tag registered, with its bench entry, so `linterna play tag` and `linterna netplay-bench tag` find it, in a play-and-bench entry that `agent_registry_with_previews()` does not list: the frozen `crates/app/tests/fixture_games_build_unchanged.rs` asserts a default render plan for every listed game and Tag renders split screen; if the registry has no such place yet, this step adds one).
- First failing test: `crates/samples/tests/tag_online.rs`: `Tag::NETPLAY` is as declared (red on the parent by assertion) and `conformance::game::<Tag>` passes.
- Done: test passes; `linterna netplay-bench tag` figures and a manual two-window LAN match recorded in the LOG.
- Depends on: RN-31.

**RN-34 The guide and the agent interface.**
- Goal: `docs/GUIDE.md` gains "Online play": declaring `NETPLAY`, what `connected`, `pointer` and `ui_player` are for, the sync test and `conformance::game` in a game's tests, what rollback asks of a game (everything in the state, `Clone` copies all of it, no reads outside state, inputs and `TickCtx`), the budget and the bench, events under rollback (rule 41 and 42 in plain words), no host pause and how to write a shared pause, saves and profiles off online, the development server and the Cloudflare adapter, cheating limits (rule 37 in plain words), desync reports and how to read them; `docs/AGENT-INTERFACE.md` notes that online match replays are ordinary replays with `net` in their inputs and the sidecar; the "Known gaps" section lists RN-F and the out-of-scope items. The release notes for the next minor version name the additive `Inputs::net` field (a struct literal of `Inputs` without `..Default::default()` in a downstream game stops compiling).
- Files: `docs/GUIDE.md`, `docs/AGENT-INTERFACE.md`.
- First failing test: none (docs only). The reviewer gates it with `--no-test-reason "docs only"` (`xtask/src/gate/checks/red_green.rs` fails a step with no test file otherwise), as earlier docs steps were.
- Done: reviewed for the writing rules.
- Depends on: RN-33.

### Later (not in this plan's count)

- **RN-F** Native WebRTC with `str0m` (its own approval step), so a native build links directly to browsers; decided by RN-31's relay figures.
- A public room list and quick match behind `Lobby` (needs moderation; decision 8).
- An agent tool that opens two peers of a game over `SimNet` with a network model, for debugging netplay with the MCP server.
- Per-player profiles and achievements online, and resuming a saved online match.

## Risks

- **Games that are not rollback-clean.** The sync test (rule 8) is the defence; RN-6 runs it on every engine game, and RN-31 makes it part of a netplay game's tests. A failure is a game bug, reported with its first tick.
- **State clone cost.** A large state (thousands of agents, a big physics world) may not meet rule 48's budget. The bench (RN-32) says so per game before anyone ships; the guide says how to keep state compact.
- **Browser timing.** A hidden tab stops frames; mobile browsers throttle. Rules 15 and 46 bound the effect; the manual checks in RN-31 measure it.
- **Relay latency.** All cross-play goes through the relay in v1. RN-31 records relay round trips; RN-F is the fix if they are too high.
- **Step size.** `Peer` is the largest piece; RN-11 to RN-17 split it by concern (RN-12 and RN-15 already in two), and RN-16 or RN-20b may split again. A step that cannot fit 300 lines is split before it is written, never squeezed.

## Review rounds

1. **Round 1: rejected** (2 blockers, 11 majors, 6 minors). Fixed: local inputs are scheduled once per new tick through a sampler, not once per frame (rule 4); the drop agreement now freezes suspects' slots before replying, never decides about a connected member by timeout, makes the coordinator a function of the roster and the union of suspects, and has a successor re-send an existing `DropAt` unchanged (rule 15); presence is a list of changes so a slot can rejoin (rule 14); recorded inputs are the checked ones from a shared `prepare_inputs`, which also picks the lowest slot whose UI action passes (rules 9, 12); the fingerprint runs on the agreed config sent in `Welcome` (rule 18); owed ticks are capped at `P + 1` and the slowdown uses the largest advantage (rule 19); transports authenticate senders and forwarding is limited to a `DropAt`'s source (rules 17, 36, 36a); cheating limits now name input lookahead and forwarding (rule 37); the record digest compares an agreed range (rule 22); the per-device camera was dropped from v1 (decision 12); RN-20 and RN-21 split into a refactor and an injected-lobby step with URL entry points moved to RN-30a; RN-23 split with the room logic shared by every lobby; test 1 names the real fixture files; smaller fixes to the auto delay formula, test 18's timing, tests 24 and 28's games, `Links`, wasm timing and the lane diagram.
2. **Round 2: rejected** (1 blocker, 8 majors, 12 minors). Fixed: the drop agreement among equals was unsafe under partitions, so the match host is now the only author of roster changes, with suspicions sent to it, a freeze and query it runs, a rule for a pair that cannot talk, members that lose the host ending `Abandoned`, and no host migration (rules 15, 16, 16a, 45, decision 14; test 26 rewritten with explicit partition variants); `merge` returns UI candidates for `prepare_inputs` and the ring stores slot inputs and presence (rule 9, tests 4a and 5); `D + P >= 1` and the sampler runs before each new tick (rule 4, test 9); losing focus holds input instead of suspending, and only OS suspension or a hidden document suspends (rules 44, 46); one input datagram per frame to all slot owners with trimming, a send-rate bound and a relay limit of 240 frames per second with explicit relay framing (rules 17, 31, test 20a); an authoritative message table with each message's encoding and behavior step (rule 27a) and role checks (rule 36); Pong's online config has both sides human, with no bot takeover (RN-31); the web player's stepping moves into a native-testable `FrameStep` (RN-21a); dependency fixes (RN-20c on RN-23b, RN-23a on RN-10, RN-27 after RN-21b, the browser bench export in RN-31); `Auto` delay over every pair's RTT; `advance_to` enforces the `P + 1` cap and `tick_scale` is capped online; host and spoofing cheats named; iOS has no bench in v1; the netplay commands live in `app`; the protocol document is read at run time by its test; test 1 lists only replay- and shell-shaped files; the `Netplay::players` compile error wording; RN-18, RN-20 and RN-30 split further (42 gated steps).
3. **Round 3: rejected** (14 majors, 12 minors). Fixed: tests behind default-off features compile in the workspace test run through `netplay` dev-dependencies (RN-18a, RN-20c); an input datagram goes to every member every 100 ms whatever is acknowledged, so a suspended player cannot make live ones look silent (rule 17, test 30); a dropped member's later inputs, checksums and desync claims are ignored (rule 15); drop queries are numbered and a restart needs fresh replies (rule 15, test 26 (d), (f)); the host fetches the gap itself and is the only forwarder (rule 15, test 26 (j)); the match id comes from the lobby at `start`, before `Hello` (rule 25, `Lobby::start`); newer-epoch inputs are held without counting (rule 16a); joiners get the confirmed stream whatever the `spectators` flag (rules 16, 34, 38); spectators get a relay group, acknowledgements and history requests, and players never receive the stream (rules 31, 34); only slot owners may claim a desync (rules 23, 36, 37); the desync report exchanges only the hashes since the last agreed checksum (rule 24); the end of a match exchanges inputs until everyone holds the agreed end, and digests cover each member's own range (rules 22, 45); the seam gains `Transport::send_group`, `Links` sharing transports, `Lobby::take_relay` and `NetSession` polling the lobby; RN-4 owns `MatchStart` and RN-10b depends on it; RN-21 split into two moves and the online step. Minors: `Session::step` builds its candidate after clamping; `Timeline::resumed` and `history`; `Peer::host` and `Peer::join` no longer need a `Welcome` from outside; `ReportSink` defined in RN-19; fixed send limits; test 23 within `P`; test 26 (b) and (c) reworded; app edits ordered; manifests named; `Game::online_config`; false suspicion named in rule 37; `JoinRequest { slots }` and slots at room join; RN-10 and RN-12 pre-split (45 gated steps).
4. **Round 4: rejected** (1 blocker, 9 majors, 19 minors). Fixed: input runs were trimmed from the oldest end, which could deadlock acknowledgements; runs now always start at the oldest unacknowledged tick and are trimmed from the newest end (rule 17, RN-8); `InputReply` from an owner to the host is allowed in answer to the host's request (rules 17, 36); joiners get the confirmed stream addressed directly, and members without slots ignore `Inputs` without counting (rules 34, 36); `RecordDigest` compares aligned blocks (rule 22); rejoin tokens in `Seat` (rule 16); `Timeline::push_confirmed`, `catch_up` and `take_slots` and an optional replay from `NetSession::record`; history travels binary and the joiner decides about the 60-second limit itself (rules 27, 39); one per-member sending budget of 200 datagrams per second with inputs first (rule 17, test 20a with a joiner pulling history); `OwedTicks` in `netplay` for test 23 (RN-13); `app` reaches online play through `netplay::online` and `runtime::netplay::start` instead of the facade, and the bench and Tag are registered in `app`'s registry (RN-20c, RN-30a, RN-32, RN-33). Minors: the spectator window is the newest 64 ticks; drop messages restricted to slot owners; rule 37's forwarding wording; LAN addresses travel in `signal`; test 1 reads the seven list-shaped `Inputs` fixtures; test 20a moved to RN-17; RN-34 named `--no-test-reason`; `Stepping`'s full method list; `Links` only in RN-12a; RN-3 creates `conformance/mod.rs` and a merged test harness for `netplay`; `tick_scale` from the confirmed state; the slowdown discards its tick; headless `start` for tests; a `Ready` timeout; `Lobby::remove_member`; test 26 (c) wording; `oversize_refused`; text collisions stated in decision 5. A size and test-immutability paragraph was added to the steps' preamble at the main session's request.
5. **Round 5: rejected** (8 majors, 8 minor groups). Fixed: the joiner's hand-over at `j` (confirmed stream until `j - 1`, then runs from `j`) and a `Seat` carrying the whole roster, with members and watchers defined (rules 16, 34, glossary); `Peer::join` takes a `JoinRole` and state transfer comes through a `StateTransfer` codec, so `Peer` needs no `SaveGame` bound; `NetSession` has room, linking and match phases with `start_match`, `auto_start`, `MemberJoined` and `Links::add`, and direct links come from a `Connector` (UDP on native LAN, WebRTC in the browser) with the relay as fallback and for newcomers (RN-18 split in three); `Peer::drain` yields group destinations; dropped and refused members leave the room through `Update::remove_members`, so RN-16b needs no lobby; RN-30b depends on RN-20c; test 32's drop moved to RN-15a. Minors: the run start off-by-one; `Confirmed` trimmed like `Inputs`; the budget counts pings and puts control messages before bulk chunks; suspended members get the long timeout for drop-query replies; refused joiners are removed and a token holder replaces a lingering identity; `MatchStart` carries the resolved `D`; the host's slot count at room creation; the ring keeps hashes and events; file lists completed; test 23 and 20a wording; a microsecond simulator clock; Counter's fingerprint pinned instead of Pong's; shared harness and module lines noted; `Ended` for watchers; a start below `min_players` after the `Ready` timeout fails cleanly (46 gated steps).
6. **Round 6: rejected** (8 majors, minors). Fixed: `netplay` starts without a merged harness, because the gate refuses harness keys in a new member's manifest with no override (RN-3); test 19's digest clause moved to RN-15b and test 22's unsent-ticks clause to RN-12a, with `MatchHarness` first built in RN-11; `push_confirmed` takes a hash only on checksum ticks and the stream carries the recorded inputs in a defined merged-inputs encoding (rule 26); rejoin tokens and match ids come from a `random` source the host supplies, never the game seed; `NetSession::rejoin` and `OnlineAction::Rejoin`; `LinkCaps` in the lobby so a browser and a native member skip the 5-second wait; `Starting` lists the room members with their wanted slots and `Peer::join` takes them, spectators at the start are neither pinged nor waited for; desync reports go to a `ReportTarget` (a folder natively, memory and a download in the browser). Minors: protected manifest flags and `GATE_EPOCH` for RN-7 named; the host-only list gained `Refused`, `StateChunk` and `Ended`, and anyone may `Leave`; the flooding limit of the pair rule stated in rule 37; the digest's byte form defined; relay duplicates stated harmless; the spectator budget is a total; `start`'s signature; the replay commands named; the real-clock exceptions listed; reserved group ids; the 60-second estimate tested as a pure function; RN-11, RN-16b and RN-18b flagged to split before writing if they exceed 300 lines.
7. **Round 7: rejected** (7 majors, minors). Fixed: `ReportSink` and `BugReportBundle` live in `netplay::report`, so `netplay::online` names them without a cycle (rule 33); seam types move to the step that first uses them (`Online`, `Connector`, `ReportTarget` and `start` to RN-18b, `LinkCaps` and `IceServer` to RN-23a, which now follows RN-11 for `RoomMember`); the merged-inputs encoding is defined field by field including `ui_player` and per-slot pointers (rule 26); the host removes a dropped or refused member from the room only after its `DropAt` or `JoinRefused` is acknowledged or times out, `rejoin()` works after any `Abandoned` except a lost host and reconnects the lobby, and `take_relay` is once per connection; every opened transport stays polled for receiving, so ends that chose different links still talk (rule 28); on a `DropSuspect` the host waits for its own verdict before applying the pair rule (rule 15); `Timeline::take_confirmed_events` and `Peer::take_events` give each confirmed tick's events once (rule 42). Minors: `Peer::join`'s errors through `outcome()`; `validate_online` takes an optional declaration; `SpectateRequest` says whether it is a joiner, checked against the lobby; `CounterDrift`'s drift tick is a config value; rule 17's worst-case throughput stated; the last player leaving ends at `E` without a drop; `Suspend` sent inside `backgrounded`; an optional lobby clock for `wrangler dev`; a waiting screen before `Welcome`; test 39 added to the socket list; the `GATE_EPOCH` commit is part of RN-7; split parts get unambiguous names; continuation lines folded into their bullets.
8. **Round 8: rejected** (1 blocker, 3 majors, 13 minors). Fixed: the join tick is now after every earlier drop tick, so a rejoin can no longer land before its own drop or leave a joiner without a dropped slot's inputs (rule 16, test 27); a rejoin whose old lobby connection lingers gets `JoinFailed { full: true }` and retries until the host removes the old identity; the seam gains `Peer::room_members`, `Update::roles` and `Connector::caps` with the remote caps in `connect`; `LinkCaps` moves to RN-11 with `RoomMember`, and RN-23a depends on RN-11. Minors: rule 17's worst case corrected to about 12 ticks; every message kind has a role, and a sender mismatch counts against the transport's `PeerId`; `DropAt` goes to watchers; the spectator stream's total is 40 per second with at most 8 receivers; RN-22 checks the rustls crypto provider; RN-33 adds `tag.json`; a lobby blip never drops a member with a working direct link, and a direct link opens only once a datagram arrives on it; `P = 0` on a slow display is stated; the `Ready` timeout starts after linking; an ended phase; `MatchEnd`, `Update` and `Peer::outcome` owned by RN-11; desync windows are completed or marked partial; spectators at their normal lag are not catching up.
9. **Round 9: rejected** (6 majors, 10 minors). Fixed: a held `Checksum` or `RecordDigest` from a member dropped before that tick is discarded at `DropAt`, so a late one cannot fake a desync (rule 15, test 26 (k)); a joined slot counts ticks before its join as held, so `d >= j`, and a drop at the join tick replaces the join (rules 14, 15, test 27); `Welcome` carries the `MatchStart` once the match has started, for spectators and late joiners (rule 18); `HostSetup::netplay` gives the limits the host enforces, so M4 tests run Pong before its declaration is on; `C` counts known ticks whether or not they ran, so `P = 0` runs (rules 6, 7, test 9); the match host losing its lobby turns joins off with a status line, and the lobby keeps the room host role with the match host during a match. Minors: the pair rule's deadline is fixed when the suspicion arrives; members left out by the `Ready` timeout watch; tokenless join requests ask for a count; rule 17's worst case uses rule 26's sizes; `Conflict` and `outcome()` wording match the seam; `Role`, `Dest` and `drain` are owned by RN-11; RN-15a names its split; `END_SESSION` is detected in RN-15b and presented in RN-18c; rule 51 lists RN-30a's real-socket test.
10. **Round 10: rejected, final** (3 majors, 14 minors). The owner asked to stop iterating at good enough: round 9 already found no blocker, and round 10's majors were local, so they were fixed without another round. Fixed: a `DropAt` discards held checksums, digest blocks and desync claims from every member it drops at or past its smallest `d` (rule 15, test 26 (d) and (j)); a resumed peer resets its silence and delivery timers before evaluating any timeout (rule 46); RN-33 registers Tag outside the agent registry the frozen render-plan test walks. Minors fixed: `Peer::lobby_lost`, several leaves at once end the match like the last leave. **Known issues left to the owning steps** (each step's implementer fixes them in its own commit and notes it in the LOG; the gate and the step review catch the rest):
    - RN-10b: encode `Ended`'s reason as a string and keep its own sender-kind enum for the role table (RN-11 owns `MatchEnd` and `Role`); `SlotInput` and `Roster` need serde derives where they travel in JSON bodies; likely split as RN-10b-1 (JSON control kinds) and RN-10b-2 (binary bodies, role table).
    - RN-8: likely split as RN-8-1 (`SlotInput` and runs) and RN-8-2 (merged inputs and the other datagram kinds); test 13's 40-byte bound holds only for inputs without `ui`.
    - RN-11 or RN-20c: exactly one layer applies `G::online_config` (the `Peer::host` path, so every host gets it); the match seed comes from `Online::random` in `start`.
    - RN-12a: with every part changing every tick a four-slot couch peer moves about 5 ticks per round trip, so above about 84 ms RTT the match slows; test 20's oversize case uses a low latency.
    - RN-16b: a `Timeline` call that applies a `Seat`'s whole roster (presence changes before the joiner's confirmed history only).
    - RN-15b and RN-22 (rule 22): `Leave { frontier }`, `E` and the digest's own frontier mean confirmed and run, not merely known.
    - RN-18b: the room phase shows "Waiting for the host" on joiners until the match starts (the `Peer` and its `Welcome` come with linking).
    - RN-20a: `Stepping::Live` is generic over `LiveSession`'s profile and clock types.
    - RN-21a and RN-21b: keep `Player`'s construction and resolver in `player.rs`, since the frozen `input_cutover_web.rs` and `web_audio_unlock.rs` read that file's source.
    - RN-21c: `start_online_with` takes `direct: Option<Box<dyn Connector>>`. RN-23a names `RoomInfo` and `Ticket` as its own. RN-7: `FLOAT_FREE_CRATES` grows from 6 to 7 entries.
