---
title: "Debug a run"
weight: 11
description: "Find out why a headless run did something unexpected: record a run per tick with Trace, compare two runs in lockstep with compare_runs, and A/B a config change with session_with, without copying a test or editing a source file."
engine_version: "%%ENGINE_VERSION%%"
---

This page shows how to answer "why did my test or bot do that?" in %%ENGINE_VERSION%%. Do not copy the test and add `println!`. Record the runs and let the engine name the first difference. Everything is in `linterna::game::trace` and works on any `Session` (see [Test it](testing.md)).

```rust,fragment
use linterna::game::trace::{Bot, Trace, compare_runs, diff_runs, session_with};
use linterna::prelude::*;

// A bot is any `FnMut(&State) -> Inputs`, or a struct with `impl Bot<MyGame>`. Keep one per game in `src/bot.rs`.
let mut bot = |s: &State| walk_towards(s.coin);

// 1. Record a run: the state hash, the fields you name (JSON pointers) and the events of every tick.
let mut session = Session::<MyGame>::new(Config::default(), 11, 120).unwrap();
let mut trace = Trace::new(&["/score", "/player/x"]);
trace.run(&mut session, &mut bot, 3000);
trace.first_event("destroy", None); // the tick a `ctx.emit("destroy", ..)` first happened, or None

// 2. A/B without editing a source file: patch the config as JSON.
let base = Config::default();
let mut a = session_with::<MyGame>(&base, &[], 11).unwrap();
let mut b = session_with::<MyGame>(&base, &["+/crates/-={\"x\":160}".into()], 11).unwrap();

// 3. Run both in lockstep. It stops at the first tick the hash or events differ and returns the whole-state diff there.
if let Some(d) = compare_runs(&mut a, &mut bot, &mut b, &mut bot, 3000).unwrap() {
    println!("{}", serde_json::to_string_pretty(&d).unwrap()); // tick, both hashes, changed pointers, events
}
```

## What to use when

- **`compare_runs` first.** It needs no watches. Its `state` lists every field that differs at the first divergent tick, and both sides' events.
- **`diff_runs(&trace_a, &trace_b)`** compares two traces you recorded earlier, or in different processes. `.summary()` is one line for an assert message. A hash that differs while `fields` is empty means the difference is in a field you did not watch.
- **`Trace::first_event(kind, id)`** answers "did this ever happen, and when". Emit an event with `ctx.emit(kind, id, value)` for each thing you would ask about (`spawn`, `destroy`, `hit`, `pickup`).

## Patches for an A/B run

`session_with` takes the game's config as JSON and applies patches before the session starts:

- `"/n=2"` sets a value.
- `"+/list/-=<json>"` appends to a list. An index inserts, and an object path adds a field.
- `"-/list/3"` removes an item.

Patches edit the config JSON, so they reach what the config holds. For level data held in the state, set up each session with `session.with_state(|s| ...)` before comparing.

Two runs of the same game, seed and inputs always match, so a difference is always a real difference in config, state edit or bot.

## Games in their own repository

To step, hash, `seek` and `fork` a game that lives in its own crate from an agent, use its catalog server: the game repository's own xtask serves the engine's `mcp` command, and it offers `open`, `step`, `state`, `hash`, `seek`, `fork`, `capture` and `verify` for every game the repository registers. A game opens there only if its repository's `catalog()` registers it with `Catalog::game`. See [The agent interface](../agent/overview.md).
