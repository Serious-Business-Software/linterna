---
title: "Profiling and the developer console"
weight: 360
description: "Find a slow part of tick or draw with ctx.scope and out.scope, read it in the F4 profiler view or a Chrome trace, and inspect a running game from the Backquote developer console."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers two development tools that every game gets for free in the desktop window and the web player: a profiler that times the named sections of `tick` and `draw`, and a developer console for reading the running game. Both are presentation only. They read the session and never change a state, a hash, a recorded input, a replay or a capture, so using them cannot make a run differ. See [The debug overlay](debug-overlay.md) for the F3 panel they build on.

## Mark the sections

Wrap a section of `tick` in `ctx.scope(name, |ctx| ...)` and a section of `draw` in `out.scope(name, |out| ...)`. Names are `&'static str`, scopes nest to any depth, and the closure gets the context back so the section can keep using it:

```rust,fragment
fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
    ctx.scope("physics", |ctx| {
        ctx.scope("broadphase", |_| update_grid(state));
        step_bodies(state, inputs, ctx);
    });
    ctx.scope("ai", |ctx| step_ai(state, ctx));
}

fn draw(state: &State, out: &mut DrawList) {
    out.scope("world", |out| draw_world(state, out));
    out.scope("hud", |out| draw_hud(state, out));
}
```

The game crate never reads a clock. The desktop window and the web player supply one from outside, and wrap each tick in a scope named `"tick"` and each draw in one named `"draw"`. Everywhere else (a `Session` in a test, a replay, a headless run, the agent tools) no recorder is attached, so a `scope` call is a single pointer check and records nothing. A scope is closed even if the closure panics.

One recorder holds at most `linterna::game::profile::MAX_SCOPES_PER_TICK` (256) scopes for a tick and its draw together. After the two wrappers that leaves 254 for your scopes, shared between `tick` and `draw`, not 254 each. Scopes past the limit are counted as dropped (`TickProfile::dropped`, shown in the profiler header) and not stored, so name sections, not every call in a loop.

## Read it in the window

Show the overlay with F3, then press F4 to switch between the stats panel and the profiler view. The profiler view lists the slowest scopes as a tree, with each scope's median time, its 99th percentile and its share of the tick, over the last 600 ticks. Scopes with the same name under the same parent are added up within a tick, and at most 20 rows are drawn (a last row says how many more there are). F4 only works while the overlay is shown and only when the game leaves `DEBUG_OVERLAY_KEY` on; the console command `profile` does the same without the keys.

The same numbers are there without a window. `linterna::runtime::profiler::Profiler` keeps the recent ticks, and its `summary()` gives a `ProfilerSummary` whose `lines()` and `describe()` read like `OverlayStats` does. A test or a tool that wants real timings attaches its own recorder to a session with `Session::step_profiled(&inputs, &mut recorder)`, where the recorder is a `ScopeRecorder::new(clock)` over any `ProfileClock` (a type with `now_ns()`; `MonotonicClock` is the real one). Feed each tick's scopes to `Profiler::record_from(tick, total_ns, &mut recorder)`:

```rust,fragment
use linterna::game::profile::ScopeRecorder;
use linterna::runtime::profiler::{MonotonicClock, Profiler};
use std::sync::Arc;

let mut recorder = ScopeRecorder::new(Arc::new(MonotonicClock::new()));
let mut profiler = Profiler::new();
for _ in 0..300 {
    session.step_profiled(&Inputs::default(), &mut recorder);
    profiler.record_from(session.tick_index(), 0, &mut recorder);
}
println!("{}", profiler.summary().describe());
```

`total_ns` is the wall time of the whole tick, which the shares are measured against. When it is 0 for every tick, as here, the shares are taken against the scopes' own total instead.

## Export a timeline

To look at a timeline instead of a summary, export the last N recorded ticks as Chrome Trace Event JSON and open it in `chrome://tracing` or Perfetto. The file holds one complete event (`ph: "X"`) per scope, with times in microseconds relative to the earliest sample, and the tick and depth in each event's `args`. From code, `linterna::runtime::trace::write_chrome_trace(&profiler, 120, path)` writes the file (creating missing folders) and returns how many ticks and events it wrote, and `to_chrome_json` gives the text. From the window, use the console command `trace <ticks> <path>`.

## The developer console

Press Backquote (the key left of 1 on a US keyboard) in the desktop window or the web player to open the console at the bottom of the screen, and press Backquote or Escape to close it. While it is open, the keyboard goes to the console, and the game's keys, pointer buttons and wheel, and gamepad buttons and sticks are held back, so typing a command does not move the player. A game that needs Backquote itself turns the key off in its `Game` impl:

```rust,fragment
impl Game for CoinRush {
    // ...
    const DEV_CONSOLE_KEY: bool = false;
}
```

Type a command and press Enter. Up and Down step through the last 32 commands, and the last 10 output lines show above the input line (up to 64 are kept, and a line over 512 characters is cut with `...`). An input line holds up to 256 characters. Put an argument that contains spaces in double quotes, as in `save-replay "my replay.json"`.

| Command | What it does |
|---|---|
| `help` | Lists the commands. |
| `overlay [on\|off]` | Shows or hides the debug overlay (without an argument, switches it). |
| `profile [on\|off]` | Shows the profiler view (turning the overlay on if it is hidden), or goes back to the stats view. |
| `hash` | The current tick and the full 16 hex digit state hash. |
| `state <json-pointer>` | The value at an RFC 6901 pointer in the state's JSON, for example `state /player/pos`. `state ""` gives a one line summary of the root: its top-level keys, or the length of an array. |
| `trace <ticks> <path>` | Writes the Chrome trace of the last `<ticks>` ticks to `<path>`. |
| `save-replay <path>` | Writes the session's replay JSON to `<path>`. It fails with the reason for a session that was loaded from a save, which holds no replay from tick 0. |

Every command only reads, so none of them can make a replay stop verifying. There is no command that changes the state, pauses, steps or changes the speed. In the web player `trace` and `save-replay` print that they are not available, since the page has no folder to write to; the other commands work. An unknown command prints "unknown command" and suggests `help`.

To check a command without a window, `linterna::runtime::console::DevConsole` runs one with `execute(line, &session, &mut overlay, &profiler, ConsoleTarget::Desktop)` and keeps the output lines for you to read.

## Related pages

- [The debug overlay](debug-overlay.md) is the F3 panel and its numbers.
- [Test it](testing.md) covers `Session` and the other headless tools.
- [Watching and replaying a run](../concepts/replays.md) covers F9 bug reports and `save-replay` files.
