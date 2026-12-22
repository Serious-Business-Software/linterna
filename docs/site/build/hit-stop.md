---
title: "Hit stop and slow motion"
weight: 120
description: "Freeze or slow your game's update for a few ticks with TimeScale, for hit stop and slow motion that replays and seeks reproduce exactly."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers `TimeScale` (in the prelude), which freezes or slows your game's own update while the session keeps its fixed ticks, so a heavy hit can stop the action for a few frames, or a near miss can play at a third speed. It counts ticks, never time, so a replay or a seek freezes and slows on exactly the same ticks. Keep one in your state, hash it, and gate your update on it:

```rust,fragment
fn tick(state: &mut MyState, inputs: &Inputs, ctx: &mut TickCtx) {
    state.edges.update(inputs);
    state.camera.tick(u64::from(ctx.tick())); // outside the gate, so the shake keeps going during a hit stop
    if !state.time.tick() {
        return; // frozen or slowed this tick
    }
    // ... the rest of the update ...
    if heavy_hit {
        state.time.hit_stop(6); // the next 6 ticks are frozen
    }
    if near_miss {
        state.time.slow_every(3, 45); // for the next 45 ticks, update on every third
    }
}
```

`slow_motion(updates, per, ticks)` takes any ratio below one, such as `(2, 3)` for two thirds speed, spread evenly and starting with an update. The rules when calls overlap: a new hit stop extends rather than stacks (the freeze lasts the longer of what is left and the new length), a new slow motion replaces the current one, and a hit stop pauses slow motion, whose ticks do not count down while frozen. `resume()` ends both. `updates()` counts the ticks the update has run, a clock that stops and slows with the game, so animation clips and tweens timed by it freeze and slow too, while ones timed by `ctx.tick()` keep going. The window and the web player keep drawing during a hit stop: a frozen state draws the same frame again.
