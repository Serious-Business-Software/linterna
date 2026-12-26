# Speed tests

A speed test is a game that goes through sections by itself while the engine measures what each one costs to draw. It is for measuring on the device that matters: a phone.

The game says where it is, from its tick:

```rust
if state.tick % 600 == 0 {
    ctx.speed_section(state.tick / 600); // starts section 0, 1, 2, ...
}
// and after the last one:
ctx.speed_done();
```

and its `main` names the sections:

```rust
linterna::play::<MyTest>(config).speed_test(&["plain", "many lights"]).run()
```

The tick never learns a time, so a speed test is as deterministic as any other game.

## What it reports

For each section, leaving out its first second: frames a second, the median, 99th percentile and longest time from one frame to the next, the processor's work on a frame (without the wait for the screen), the GPU's work on a frame, the refreshes that showed an old frame again (`dropped`), the rate the engine aimed for, the device's heat at the start and the end, whether the player was saving power, and the [level of 3D detail](superpowers/plans/2026-12-25-phone-speed.md#detail-levels) (`drawn`). The report also names the device's GPU, the screen's size in pixels, the screen's fastest refresh rate where the system says, and whether the build was optimized.

The GPU's time is missing on a device whose driver cannot time a frame. A frame's GPU time runs from the start of its first pass to the end of its last, less any part in which the frame before it was still being drawn. The GPU slows itself down when it has little to do, so a light scene can take longer than it would at full speed. Compare heavy scenes, or the same scene with one thing changed.

The numbers are in three places: on the screen while it runs, with every section at the end; on standard output (the log on Android), as one line of JSON after each section; and in `speed.json` in the game's data folder, written again after each section.

## Without a window

With `LINTERNA_SPEED_TEST` set to a file, the same binary opens no window. It draws every section offscreen at 2622 by 1206 pixels (an iPhone 17 Pro held sideways) as fast as the computer can and writes the report there. Use it to compare scenes and settings with each other. The numbers are the computer's, never a phone's.

Two more settings fix what the engine otherwise decides, in a window and offscreen, on a computer and a phone: `LINTERNA_DETAIL` (`full`, `high`, `medium` or `low`) and, in a window on a phone, `LINTERNA_FRAME_RATE` (`30`, `60` or `120`). `LINTERNA_HEAT` (`cool`, `warm`, `hot` or `critical`) and `LINTERNA_LOW_POWER=1` pretend a state in a window, to see what the engine does about it.

## The phone speed test

`crates/phone_speed` is the engine's own speed test: a walled court with stone blocks, props and running figures under one sun, in nine sections that take 2 minutes and 20 seconds together.

| Section | What it draws |
|---|---|
| small | 12 blocks, 2 props, 1 figure, the sun with shadows |
| courtyard | 60 blocks, 12 props, 6 figures, the sun with shadows and 3 lamps: about what a 3D phone game draws |
| no shadows | the courtyard with nothing casting a shadow |
| no glow | the courtyard without tone mapping, glow or edge smoothing |
| size 75%, size 50% | the courtyard drawn at a share of an iPhone 17 Pro's pixels along each side, then enlarged |
| seven lamps | the courtyard with 7 lamps, the most lights a frame can have |
| crowd | 600 blocks and 24 figures |
| one minute | the courtyard for a minute, to see whether the phone gets warm |

```sh
cargo run --release -p phone_speed                                              # in a window
LINTERNA_SPEED_TEST=target/speed.json cargo run --release -p phone_speed        # offscreen
cargo xtask ios phone_speed --xcode --out target/phone-speed-xcode              # an Xcode project, for an iPhone
```

Run the optimized build on a phone: a debug build measures the compiler. Start with the phone cool, off its charger, and with Low Power Mode off, unless that is what you are measuring. Read the report back from an iPhone with:

```sh
xcrun devicectl device copy from --device <name or id> --domain-type appDataContainer --domain-identifier dev.seriousbusiness.PhoneSpeed --source "Library/Application Support/phone_speed/speed.json" --destination speed.json
```

## Measured so far

**On a phone: nothing yet.** Whether an iPhone 17 Pro holds 60 at `Full`, what each level saves there, how fast a phone heats and cools, whether iOS gives 120 when asked, and everything on Android are unmeasured. The levels are in `crates/render/src/d3/detail.rs` and the times and limits are constants at the top of `crates/runtime/src/drawing.rs`, so a measurement can change them in one place each.

**On a Mac**, only to compare the levels with each other: Apple M4 Pro, optimized build, no window, 2622 by 1206 pixels, 2026-12-25, with one other compiler running. The GPU's median milliseconds on a frame, the middle of three runs:

| Section | Before the levels | `Full` | `High` | `Medium` | `Low` |
|---|---|---|---|---|---|
| small | 0.54 | 0.55 | 0.44 | 0.34 | 0.26 |
| courtyard | 0.77 | 0.78 | 0.62 | 0.37 | 0.37 |
| seven lamps | 1.05 | 1.07 | 0.83 | 0.51 | 0.33 |
| crowd | 0.95 to 1.01 | 0.96 | 1.08 | 1.05 | 1.03 |

`Full` costs what it did before there were levels. In the courtyard `High` saves about a fifth and `Medium` about half. `Low` shows no more than `Medium` there because the GPU slows its clock when it has this little to do. The levels save nothing in the crowd, whose cost is its 600 blocks and not its pixels: a game with that many separate things has to draw fewer of them.
