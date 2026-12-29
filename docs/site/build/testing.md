---
title: "Test it"
weight: 10
description: "Test a game headlessly with Session: step it with chosen inputs, read and edit its state, check hashes and events, seek, and record and verify a replay."
engine_version: "%%ENGINE_VERSION%%"
---

This page shows how to test a game with `Session`, which runs the game with no window, no GPU and no sound device. A new game made with `cargo xtask new` starts with `tests/coin_rush.rs`, four checks that hold for any game (the same inputs give the same hash, the config survives JSON, the default matches `coin_rush.json`, a loaded save plays on like the original); the starter's own coin tests are not copied, so nothing turns false as your gameplay changes. Add your gameplay tests in new files and run them with `LINTERNA_NO_DEVICES=1 cargo test -p coin_rush --no-default-features` (faster, because it leaves out the window code; a test that uses `linterna::play` needs the default features, so drop the flag for it) (the variable keeps any audio or gamepad code from opening a device). The pattern:

```rust,fragment
use linterna::prelude::*;
use coin_rush::{Config, CoinRush};

#[test]
fn the_same_inputs_give_the_same_game() {
    let mut right = Inputs::default();
    right.players[0].axis = [1, 0];
    let play = || {
        let mut session = Session::<CoinRush>::new(Config::default(), 7, 60).unwrap();
        for _ in 0..300 {
            session.step(&right);
        }
        session.hash()
    };
    assert_eq!(play(), play());
}
```

A `Session<G>` (in the prelude) is everything a test needs:

| Method | What it does |
|---|---|
| `Session::new(config: G::Config, seed: u32, snapshot_every: u32) -> Result<Session<G>, ConfigError>` | Starts at tick 0, keeping a snapshot every `snapshot_every` ticks (at least 1) for `seek`; 60 is a good default. It keeps up to 64 automatic snapshots. As they fill, it drops every other automatic snapshot and doubles the interval, so a long `seek` back replays more ticks. |
| `Session::from_json(config: serde_json::Value, seed, snapshot_every) -> Result<Session<G>, SessionError>` | The same from config JSON, such as a config file's text parsed. |
| `step(&mut self, inputs: &Inputs) -> StateHash` | Runs one tick and returns the new hash. Each axis is clamped to `-1..=1` first, and the clamped inputs are what is recorded. |
| `state(&self) -> &G::State` | The state now. `state_json()` gives it as JSON. |
| `with_state<R>(&mut self, edit: impl FnOnce(&mut G::State) -> R) -> R` | Changes the state directly to set up a situation, and returns what `edit` returns. A recorded session keeps one checkpoint in memory per edited tick, and those checkpoints survive snapshot thinning. Replacing the recorded future discards any edits in it. |
| `edited_at(&self) -> Option<u32>` | The first tick `with_state` changed, if any. |
| `tick_index(&self) -> u32` | Ticks run so far. |
| `hash(&self) -> StateHash` | The hash of the state now. |
| `events(&self) -> &[Event]` | What `ctx.emit` sent during the last tick. |
| `seek(&mut self, tick: u32) -> Result<StateHash, SessionError>` | Goes back (or forward again) to any tick already run. Stepping after seeking back replaces the future. |
| `record(&self) -> GameReplay` | The run as a replay (see [Replays](../concepts/replays.md)). `linterna::game::replay::verify::<G>(&replay)` re-runs one from tick 0 and returns `Ok(None)` when every hash and event matches, or the first tick that differs. |
| `Session::from_replay(&replay, snapshot_every) -> Result<Session<G>, SessionError>` | A new session at tick 0 from a replay's game, config and seed, for stepping through its recorded `inputs`. |
| `try_record(&self) -> Result<GameReplay, SessionError>` | Like `record`, but an error for a session made with `Session::resume` from a saved state, which holds no replay from tick 0, or for an unrecorded session. |
| `Session::unrecorded(config: G::Config, seed: u32) -> Result<Session<G>, SessionError>` | A session that keeps only the current state, tick, hash and the last tick's events: no logs and no snapshots, so a very long run costs no memory for its length. Its states, hashes and events equal a recorded session's. It cannot `seek` or `try_record` (both give `SessionError::Unrecorded`), and `record` panics. `stop_recording()` turns an existing session into one. |
| `step_profiled(&mut self, inputs: &Inputs, recorder: &mut ScopeRecorder) -> StateHash` | Like `step`, with a recorder attached so `ctx.scope` sections are timed (see [Profiling and the developer console](profiling-and-console.md)). The state, hash and replay are the same as `step` gives. |
| `step_probed(&mut self, inputs: &Inputs, log: &mut ProbeLog) -> StateHash` | Like `step`, offering the game's `ctx.probe` calls to a log (see [Replay queries](replay-queries.md)). |
| `recorded_inputs(&self) -> &[Inputs]` | The inputs recorded so far, from the session's start tick on. |

A session that runs with content packs (see [Mods and content packs](mods-and-content-packs.md)) is made with `Session::with_content`, and its replay (version 3) opens with `Session::from_replay_in(&replay, &library, snapshot_every)` and verifies with `linterna::game::replay::verify_in`; plain `from_replay` and `verify` refuse it with `SessionError::Content`.

`Inputs::default()` is every player idle. Set an axis with `inputs.players[0].axis = [1, 0]` and hold a button with `inputs.players[0].buttons = buttons::ACTION`. Inputs say what is held on that tick, so for a single press of a game that reacts to presses (with `ButtonEdges`), step once with the button and once without. `with_state` puts the game in a situation without playing up to it; with the starter's state:

```rust,fragment
#[test]
fn touching_the_coin_collects_it() {
    let mut session = Session::<CoinRush>::new(Config::default(), 1, 60).unwrap();
    let coin = session.with_state(|state| {
        state.coin = state.player; // put the coin under the player
        state.coin
    });
    session.step(&Inputs::default());
    assert_eq!(session.state().coins, 1);
    assert_ne!(session.state().coin, coin, "a new coin appears elsewhere");
    assert_eq!(session.edited_at(), Some(0));
}
```

An edit drops the recorded ticks after it, and a replay saved afterwards verifies only up to the edited tick, because replays start from the config.

To check that a run can be replayed, record it and verify it:

```rust,fragment
let replay = session.record();
assert_eq!(linterna::game::replay::verify::<CoinRush>(&replay).unwrap(), None);
```

Set `Game::VERSION` to `env!("CARGO_PKG_VERSION")` in your `Game` impl so a bug report says which build of the game made it; sessions, hashes and replays never read it.

A bug report from F9 can become a test too: `cargo xtask repro <report folder> --package <your package>` checks that it reproduces bit for bit and writes a regression test, and generated tests call `linterna::repro::{state_at, hash_at, expect}`. See [From bug report to failing test](bug-report-to-test.md). To ask a saved replay questions without writing a test, see [Replay queries](replay-queries.md), and to link a recorded run to an exact tick in the browser, [Moments and rewind](moments-and-rewind.md).

A `Session` never draws, so these tests do not cover how the game looks. To check that, take a [screenshot without a window](screenshots.md), which needs a GPU.

When a test does something you did not expect, see [Debug a run](debug-a-run.md).
