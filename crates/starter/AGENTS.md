# Notes for AI agents working on this game

- Build, test and play: `cargo test`, `cargo run`. Tests run headless; never open a window to check behavior.
- The game is deterministic: the same config, seed and inputs always give the same state hash. Randomness only through `TickCtx::rand`.
- The session API is `Session<G>` in the engine's `crates/game/src/session.rs` (re-exported as `linterna::prelude::Session`): `new`, `from_json`, `step`, `state`, `state_json`, `events`, `hash`, `seek`, `with_state`, `record`.
- Debugging a run: do not copy a test and add prints. Use `linterna::game::trace` (`Trace`, `diff_runs`, `compare_runs`, `session_with`, the `Bot` trait). Run the two variants side by side with `compare_runs`: it stops at the first tick the hash or events differ and prints the exact fields that changed. The recipe is the engine guide's "Debug a run".
- Emit an event with `ctx.emit("destroy", id, value)` for everything you might later ask "did it happen, and when" about (`spawn`, `destroy`, `hit`, `pickup`). `Trace::first_event` finds the tick.
- Put your autopilot in `src/bot.rs` as a struct with `impl Bot<Game>` (or a `FnMut(&State) -> Inputs`), so tests and A/B runs share it.
- To vary a config or a level for an A/B run, pass patches to `session_with` (`"/speed=3"`, `"+/crates/-={...}"`, `"-/crates/0"`) instead of editing files.
