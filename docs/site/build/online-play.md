---
title: "Online play"
weight: 320
description: "Two to four players over the internet with rollback netplay: the Netplay declaration and online_config, linterna online and linterna netplay-server, browser play, headless matches, relays, trust and limits."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers online play. Two to four people play one game over the internet with rollback netplay: every member simulates every tick itself from the same inputs, guesses the others' inputs until they arrive, and rolls back and re-simulates when a guess was wrong. Members find each other with a six-character code through a relay, a small server that only forwards bytes. The relay never decides anything about the game, and checksums that every member exchanges catch any difference between simulations.

At %%ENGINE_VERSION%% online play is a first slice. The engine's own Pong plays online from the command line and in the browser, and any other game needs a line added to the engine's runners (see [What works and what does not](#what-works-and-what-does-not)). A game that does not opt in behaves exactly as before in every host, with no change to its replays or hashes.

## What a game declares

A game opts in with the `NETPLAY` constant on `Game`, and can change the config an online match uses with `online_config`. `Netplay` is `linterna::game::Netplay`; it is not in the prelude. Pong declares exactly two players and makes both paddles human, because offline its second paddle is a bot:

```rust,fragment
use linterna::game::Netplay;

impl Game for Pong {
    // ...
    const NETPLAY: Netplay = Netplay::players(2, 2); // at least 2, at most 2 players

    fn online_config(config: PongConfig) -> PongConfig {
        PongConfig { p1: Controller::Human, p2: Controller::Human, ..config }
    }
}
```

`Netplay::players(min, max)` takes bounds from 1 to 4 with `min <= max` and panics otherwise. The default is `Netplay::OFF`, which hosts never offer. `online_config` receives the room host's config and returns the config every member runs; it is the identity by default. Peers never read their own config file, saved profile or seed for an online match: the host sends the config, the seed and the other agreed settings to everyone before tick 0, and every member builds its game from that alone.

`.drop_in(bool)` and `.spectators(bool)` also exist on `Netplay`, but the online runner at %%ENGINE_VERSION%% does not use them: the relay refuses spectators and a match accepts no new player after it starts.

## What the game must be

Rollback needs three things from a game, and a game that already follows the engine's determinism rules has them:

- `State` is `Clone`. The engine saves a state by cloning it and restores one by assigning the clone back, so everything that decides a tick must be inside the state.
- `tick` is a pure function of the state, the inputs and `TickCtx` (fixed-point numbers, `ctx.rand`, no clocks, no hash-map order). The re-simulation after a rollback must give the same hashes and events as the first run.
- Inputs arrive per slot. Online, `Inputs::net` is `Some(NetInputs)` with `present` (a bit per slot that is taken), `ui_player` and `pointers`; offline it is `None`. Each member owns one or more slots and only its own keyboard, pad or pointer feeds them.

The check for the second point is `netplay::sync_test`. It runs the game through the rollback timeline with a forced rollback on every tick and compares every confirmed hash and event with a plain session on the same inputs. A failure names the first tick and whether the hash or the events differed:

```rust,fragment
use netplay::InputScript;

#[test]
fn rollback_matches_a_plain_session() {
    let config = serde_json::to_value(MyConfig::default()).unwrap();
    // 600 ticks, rolling back 4 ticks every tick, with seeded random inputs for four slots.
    netplay::sync_test::<MyGame>(config, 7, 600, 4, &InputScript::new(1)).unwrap();
}
```

`netplay` and `netplay_native` are engine crates that the `linterna` facade does not re-export, so a game outside the engine checkout names them as extra dependencies from the same engine commit, the way [A game in its own repository](own-repository.md) does for `app`. The depth passed to `sync_test` may not exceed 16, the largest prediction window.

## Try it with Pong

Start a relay, then host in one terminal and join in another with the code the host's window shows:

```sh
linterna netplay-server
```

```sh
linterna online pong --relay ws://127.0.0.1:9300 --host
```

```sh
linterna online pong --relay ws://127.0.0.1:9300 --join K7M-Q2X
```

Either player's keys (W and S, A and D, Space, Shift, or the arrows and Enter) drive your own paddle, because each member owns one slot. The window title shows the code while the host waits, then the tick, the round trip to the other player and the input delay. Codes ignore case, spaces and dashes. The match starts by itself as soon as the room holds the game's `min_players` players, which for Pong is when the second player joins. Both players see the game at the same speed: a member that runs ahead slows down, and one that is too far ahead of the confirmed inputs stalls until they arrive.

`linterna online` takes these options:

| Option | Meaning |
|---|---|
| `GAME` | The game to play. Only `pong` plays online in this build. |
| `--relay URL` | The relay's base URL, `ws://127.0.0.1:9300` for the development server or a `wss://` URL for a deployed one. Required. |
| `--host` | Create a room and show its code. Exactly one of `--host` and `--join` is required. |
| `--join CODE` | Join the room with this code. |
| `--name NAME` | The name the room shows, `Player` by default. 1 to 24 characters with no control characters. |
| `--seed N` | The match seed. Only the host's is used; random when omitted. |
| `--headless` | Play without a window, with scripted inputs (below). |
| `--ticks N` | With `--headless`: stop once this many ticks are confirmed. 600 by default. |
| `--script N` | With `--headless`: the seed of the input script. 1 by default. |
| `--record FILE` | With `--headless`: write the confirmed replay here. |

`linterna netplay-server` takes `--bind ADDRESS` (default `127.0.0.1`; `0.0.0.0` lets other machines on the network reach it, and then they use the host machine's address in `--relay`) and `--port N` (default 9300). It prints `{"listening": "ws://..."}` on its first line and serves until it is stopped. It speaks plain `ws://` only. For play across the internet use a relay with `wss://` (see [The relay protocol and the Cloudflare adapter](../cloud/netplay-relay.md)).

The window connects before it opens: a bad code, a full room or an unreachable relay is an error on the command line and no window appears. After a desync the window writes `desync.json` in the current folder (the first tick that differs, and each member's hashes around it) and says so on stderr.

## In the browser

`cargo xtask web pong` builds the page into `dist/web/pong`. Served from `localhost` or `127.0.0.1`, it shows a Play online button that uses the development relay at `ws://127.0.0.1:9300`. Anywhere else, give the page a relay in the address: `index.html?relay=wss://relay.example.com`. A page served over `https` can only use a `wss://` relay, and the page says so rather than trying a `ws://` one. A browser and a desktop member can share a room. Keep the tab in front: a hidden tab stops drawing, which stops its ticks and pauses the match for everyone.

## Without a window

For scripts, tests and agents, `--headless` plays scripted inputs for this member's slot and prints JSON lines. With the relay running, start the host in one shell and the joiner in another:

```sh
linterna online pong --relay ws://127.0.0.1:9300 --host --headless --ticks 600 --script 1 --record host.json
```

```sh
linterna online pong --relay ws://127.0.0.1:9300 --join K7MQ2X --headless --ticks 600 --script 2 --record join.json
```

The host prints `{"code":"K7MQ2X"}` once its room waits, and each member prints `{"hash":"...","tick":600}` when tick 600 is confirmed on this member and the other player has acknowledged its inputs through it. Two members that agree print the same hash, even with different `--script` seeds. `--record` writes the confirmed replay, which `linterna game-verify host.json` re-runs. A headless member gives up after 120 seconds without the tick confirmed, and exits with an error if the match ends first. If the members disagree, it writes `desync.json` next to the `--record` file (or in the current folder without one).

## In code: OnlineMatch

`netplay::online::OnlineMatch` is one member of a match behind one call a frame. The runners in the engine are thin loops around it, and a test can drive two of them through an in-process relay, `netplay::lobby::MemoryRelay`:

```rust,fragment
use netplay::online::{OnlineMatch, OnlineOptions, OnlinePhase};
use netplay::start::DelayPolicy;
use netplay_native::UrlLobby;

let opts = OnlineOptions { name: "Ada".into(), config, seed, delay: DelayPolicy::Auto, random };
let mut m = OnlineMatch::<Pong>::host(&mut UrlLobby::new("ws://127.0.0.1:9300"), opts)?;
loop {
    m.frame(now_ms, elapsed_ns, &mut |_state| my_slot_inputs(m.owned_mask()));
    if let Some(state) = m.state() { /* draw it */ }
    if let OnlinePhase::Ended(why) = m.phase() { break; }
}
```

`OnlineMatch::host` creates a room and `OnlineMatch::join(provider, code, opts)` joins one. `random` gives unpredictable 64-bit values for the match id (`netplay_native::os_random` draws them from the operating system). `m.phase()` says where the member is (`Connecting`, `Waiting` with the code, `Playing`, or `Ended` with the reason). `m.status()` has the round trips and the input delay, `m.confirmed_hash(tick)` and `m.record()` give what a test compares, and `m.desync_report()` is the report after a mismatch. The sampling closure is called once per new tick with the state the player sees, and returns one input per slot this member owns. The settings every member agrees on are a prediction window of 8 ticks (at most 16), a checksum exchange every 30 confirmed ticks and an input delay chosen from the measured round trip (`DelayPolicy::Auto`, or `DelayPolicy::Fixed(n)` for 0 to 8 ticks).

## Relays

Any server that speaks the lobby and relay protocol works, through one seam: `netplay::lobby::LobbyProvider`, which opens a socket for a `RoomTarget::Create` or a `RoomTarget::Join(code)`. The engine has three providers:

- `netplay::lobby::MemoryRelay`, in the process, for tests.
- The development server, `linterna netplay-server` (`netplay_native::DevServer`), for one machine or a trusted network.
- A Cloudflare adapter in `cloud/netplay-relay/`, a Worker with one Durable Object per room. The engine does not deploy it: [the relay page](../cloud/netplay-relay.md) says what that takes.

`netplay_native::UrlLobby` connects to any of them by URL (`ws://` or `wss://`), and the web build's `BrowserLobby` does the same in a page. To check a relay, run `cargo run -p netplay_native --example relay_check -- wss://relay.example.com` in the engine checkout. It plays 240 ticks of Pong between two members through that relay, prints one JSON line, and exits 0 only if both agree on the confirmed hash. `relay_check local` starts a development server in the process first.

## Trust

Players do not authenticate each other, and the relay is trusted to forward bytes faithfully. Whoever runs the relay, or anyone on the network path of a plain `ws://` connection, can read every input and change or forge any player's inputs. Checksums catch members whose simulations differ, not inputs that were changed for everyone. So play over `wss://` and only through relays you trust (your own deployment, or the development server on your own network), and treat `ws://` as for one machine or a trusted LAN.

A join code is the only key to a room: anyone with it can join until the match starts. The relay assigns each member's id itself and stamps every forwarded datagram with the sender's real id, so one member cannot send as another. Every client drops messages over 16 KiB. The development server allows 16 open connections per address, 256 in all, 8 live rooms per address and a 5-second handshake deadline; the Cloudflare adapter adds per-address rate limits (see the relay page). A game should still validate anything that is not an input, such as a name shown to other players.

## What works and what does not

- Only Pong is wired into `linterna online` and the web page. Another game needs one line in each: the match in `crates/app/src/online.rs` and the one in `crates/web/src/online/play.rs` in the engine checkout. Trying another game gives `<game> does not play online in this build (try: pong)`.
- Matches go through the relay only. There are no direct links (WebRTC or LAN UDP) yet.
- A match ends when another member's link has been down for 10 seconds, so a player who leaves ends it for the others. There is no drop-in, rejoin or spectator.
- Online Pong plays game sounds on desktop and in the browser once the inputs for a tick are confirmed. Sound can trail the picture by the confirmation delay. The rollback design also describes immediate speculative cues, which are a separate step. In the browser, click or press a key on the game canvas to enable audio.
- Online play does not carry content packs: a match runs without them.
- Online play does not carry a phone's motion, fingers or face, or a crank: `Inputs::motion`, `Inputs::face` and `Inputs::crank` are `None` and `Inputs::fingers` is empty in a match.
- The relay carries no game state and keeps nothing after a room expires, but its host machine sees every join code, display name, game name and relayed byte.

Next, [The relay protocol and the Cloudflare adapter](../cloud/netplay-relay.md) describes the protocol a relay speaks, and [Testing](testing.md) covers the determinism tests that `sync_test` belongs beside.
