---
title: "The debug overlay"
weight: 30
description: "Show the debug overlay with F3 (frame and tick times, draw items, tick and state hash), start it shown, turn the key off for a game, and read the same numbers without a window."
engine_version: "%%ENGINE_VERSION%%"
---

This page describes the debug overlay every game gets for free, and how to read its numbers in a test. Press F3 in the window or the web player to show a small panel in the top-left corner with the frame time (median and 99th percentile), the time one sim tick takes, ticks run per second, the number of items the game drew, the current tick and the first eight hex digits of the state hash. Press F3 again to hide it. `linterna::play::<CoinRush>(config).debug_overlay(true)` starts it shown.

The overlay is drawn on top of a copy of the frame's draw list and never touches the session, so it changes no state hash, recorded input, replay or capture. F3 itself never reaches the game. A game that wants F3 for itself turns the key off with one line in its `Game` impl:

```rust,fragment
impl Game for CoinRush {
    // ...
    const DEBUG_OVERLAY_KEY: bool = false;
}
```

The same numbers are there without a window: `linterna::runtime::overlay::OverlayStats` gives the panel's four lines with `lines()` or one line with `describe()`. The tick times and the frame times come from the runner, which keeps them in an `OverlayMeter`; a test can feed one by hand (`tick`, `draw`, `audio` and `frame`) and read `stats(tick, hash, draw_items)`.

A second line under the panel shows frames per second and where a frame's time goes: the sim ticks it ran, its drawing (the game's draw after each tick, then building and presenting the frame) and the audio player, each the median over recent frames. Headless, `OverlayMeter::times()` gives them as `linterna::runtime::overlay::FrameTimes`. The audio time shows 0.00 ms when the game was built without the runtime's `audio` feature. The web player always starts with the overlay hidden; F3 shows it there.

A game that sets [`Game::FRAME_COST`](../3d/drawing.md#drawing-less-on-a-slow-device) gets a third line in the window, such as `gpu 4.20 ms a frame`: the time the graphics card works on a frame. It is not there for other games, since measuring has to be asked for when the window opens and costs a little. It is also missing where the graphics card cannot be asked, for a game that draws only plain 2D, and in a replay.

With the overlay shown, F4 switches the panel to a profiler view of your own named `tick` and `draw` sections (while the game leaves `DEBUG_OVERLAY_KEY` on), and Backquote opens a developer console. Both are covered in [Profiling and the developer console](profiling-and-console.md).
