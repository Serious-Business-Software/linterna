---
title: "Screenshots without a window"
weight: 20
description: "Draw a session's state to a PNG with linterna::screenshot, or a replay to an animated GIF with linterna::clip or cargo xtask clip, all with no window but a GPU."
engine_version: "%%ENGINE_VERSION%%"
---

This page shows how to take screenshots and make clips of a game with no window: a PNG of any session from a test or example, and a GIF or a folder of PNGs from a replay. `linterna::screenshot` draws a session's current state through the composer the window uses, with the game's render plan and shaders, background and ambient light. It works for any game, from its own tests or examples, with no registration:

```rust,fragment
use linterna::screenshot::{SIZE, Screenshots, save_png};
use std::path::Path;

save_png(&session, SIZE, Path::new("shots/start.png"))?; // one shot, 1280x720

let mut shots = Screenshots::new()?; // keep one for several shots: it opens the GPU once
for n in 0..4 {
    for _ in 0..60 {
        session.step(&Inputs::default());
    }
    shots.save_png(&session, [640, 360], Path::new(&format!("shots/second-{n}.png")))?;
}
let pixel = shots.image(&session, [320, 180])?.pixel(10, 10); // or read the pixels: [r, g, b, a]
```

The world is framed by the game's `view` at the image's aspect, and screen-space items by the game's virtual screen (`Game::SCREEN`, 1280x720 for a landscape game) placed in the image, as in a window of that size. Widgets are drawn settled and with the default UI theme. It needs a GPU that wgpu can open (Metal on a Mac, Vulkan or DirectX elsewhere) and fails with "no GPU adapter available" when there is none, so a test that takes a screenshot cannot run on a machine without one. Pixels can differ a little from one GPU to another, so compare screenshots by eye or with a tolerance, never as exact bytes. An example file in your crate, run with `cargo run --example shots`, is a good home for it.

A replay becomes a clip the same way: `linterna::clip::save_gif::<MyGame>(&replay, &ClipSpec { from: 0, to: 600, every: 2, size: [640, 360] }, path)` draws the state after ticks 0, 2, 4, ... 600 into a looping animated GIF (`save_png_sequence` writes `tick-NNNNNN.png` files into a folder instead). It steps the replay from tick 0 and stops with an error naming the tick if a hash no longer matches, holds one frame at a time, and allows at most 600 frames and at most 1920 pixels a side. `to` must not be past the replay's last tick. GIF delays are in hundredths of a second with a floor of 2, so every tick at 60 Hz plays at 50 frames a second; `every: 2` keeps real time. It comes with the facade's `window` feature, on by default. From the command line, `cargo xtask clip <game> <replay.json> --to 600` runs the game's own binary headlessly (as `cargo xtask screenshots <game> --app-store` does) and writes `dist/clips/<replay>.gif`. `<game>` is the game's package, which needs a binary of the same name that plays with `Play::run`, as the starter's `src/main.rs` does. `--to` is required; `--from` (default 0), `--every` (default 2), `--size` (default 640x360), `--out` and `--png` change the rest. A replay comes from `Session::record`, an F9 bug report or `game-run --record` (see [Watching and replaying a run](../concepts/replays.md)).
