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

With `LINTERNA_SPEED_TEST` set to a file, the same binary opens no window. It draws every section offscreen at 2622 by 1206 pixels (an iPhone 17 Pro held sideways) as fast as the computer can and writes the report there. Use it to compare scenes and settings with each other. The numbers are the computer's, never a phone's. It stops with an error if the game named no sections, or has not called `speed_done` after two minutes of play for each section.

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

Run the optimized build on a phone: a debug build measures the compiler. The screen stays on until the last section ends, whatever the phone's Auto-Lock setting. Start with the phone cool, off its charger, and with Low Power Mode off, unless that is what you are measuring. Read the report back from an iPhone with:

```sh
xcrun devicectl device copy from --device <name or id> --domain-type appDataContainer --domain-identifier dev.seriousbusiness.PhoneSpeed --source "Library/Application Support/phone_speed/speed.json" --destination speed.json
```

## Measured so far

**On an iPhone 17 Pro** (iOS 27.2.1, optimized build, at 60 frames a second, 2622 by 1206 pixels, 2026-12-25), one run before the levels and heat limits (PS-5) and one after (PS-13). Low Power Mode was off and the phone stayed cool in both; the owner said it was unplugged. Milliseconds on a frame, before / after:

| Section | GPU, median | GPU, 99th percentile | Processor, median | Dropped |
|---|---|---|---|---|
| small | 5.6 / 5.9 | 7.7 / 7.9 | 2.2 / 2.2 | 0 / 0 |
| courtyard | 7.9 / 7.9 | 10.4 / 10.5 | 2.9 / 2.9 | 0 / 0 |
| no shadows | 7.7 / 10.7 | 9.9 / 11.0 | 2.6 / 2.5 | 0 / 0 |
| no glow | 6.8 / 6.6 | 7.8 / 7.8 | 2.8 / 2.8 | 0 / 0 |
| size 75% | 5.8 / 5.7 | 7.9 / 8.0 | 3.1 / 3.0 | 0 / 0 |
| size 50% | 4.9 / 4.9 | 5.2 / 5.3 | 3.0 / 3.0 | 0 / 0 |
| seven lamps | 7.9 / 7.9 | 13.8 / 13.8 | 2.9 / 2.9 | 0 / 0 |
| crowd | 11.3 / 10.8 | 15.1 / 14.7 | 5.0 / 5.0 | 0 / 0 |
| one minute | 11.0 / 9.9 | 11.2 / 11.4 | 3.1 / 3.0 | 0 / 14 |

`Full` holds 60 in every scene. The GPU picks its own clock, which moves the median of the same scene by up to 3 ms from one time to the next (courtyard and one minute draw the same thing), so smaller differences say nothing. The 14 dropped frames are one pause of 251 ms: the link to the screen went quiet once, and the engine waited a quarter of a second before drawing by the clock. Why it went quiet is not known. The wait is now three frames (PS-15). The run below has that change and no such pause, but it was at 120, and the pause came only once before, so this does not show that it is gone.

**The same iPhone at 120 frames a second** (PS-16, `LINTERNA_FRAME_RATE=120`, `Full`, the same day). Low Power Mode was off and the phone stayed cool; whether it was charging was not checked. A frame has 8.3 ms:

| Section | Frames a second | GPU, median | GPU, 99th percentile | Processor, median | Dropped |
|---|---|---|---|---|---|
| small | 120.0 | 6.4 | 7.3 | 1.8 | 0 |
| courtyard | 119.9 | 6.9 | 7.6 | 2.1 | 1 |
| no shadows | 120.0 | 6.8 | 7.6 | 2.1 | 0 |
| no glow | 120.0 | 6.9 | 7.7 | 2.1 | 0 |
| size 75% | 120.0 | 6.7 | 7.7 | 2.2 | 0 |
| size 50% | 120.0 | 4.9 | 5.1 | 2.7 | 0 |
| seven lamps | 120.0 | 6.9 | 7.5 | 2.2 | 0 |
| crowd | 120.0 | 7.4 | 7.7 | 1.9 | 0 |
| one minute | 120.0 | 6.9 | 7.6 | 2.6 | 0 |

iOS gives 120 when asked, and `Full` holds it. The GPU's times are lower than at 60 because it runs at a faster clock when it has more to do. In the courtyard it is busy for about 83% of the time, against 47% at 60, and that at the faster clock, so 60 stays the default for the battery's sake. The battery itself was not measured, and 2 minutes 20 seconds is too short to say whether a long game gets the phone hot.

**3D particles on the same iPhone** (2026-12-27, engine `56ba29cf5`, iOS 27.2.1, optimized build, 60 frames a second, `Full`, 2622 by 1206 pixels), one run of a speed test that is not in the repository, 10 seconds a scene. Low Power Mode was off and the phone stayed cool; whether it was charging was not checked. Milliseconds on a whole frame, scenery included. Every scene ran at 60.0 with none dropped:

| Section | GPU, median | GPU, 99th percentile | Processor, median | Processor, 99th percentile |
|---|---|---|---|---|
| fire | 7.8 | 9.8 | 3.0 | 3.4 |
| rocket | 6.6 | 9.9 | 2.7 | 3.3 |
| portal | 7.5 | 9.6 | 3.6 | 4.0 |
| sparks | 7.4 | 10.5 | 2.7 | 3.1 |
| rain | 7.7 | 11.2 | 3.4 | 3.9 |
| rain, no particles | 8.9 | 9.7 | 2.4 | 2.8 |
| snow | 10.4 | 10.8 | 4.9 | 6.1 |
| explosions | 8.5 | 11.0 | 2.8 | 3.4 |
| about 60 big puffs | 8.0 | 13.8 | 3.1 | 3.5 |
| 60,000 particles | 7.2 | 9.7 | 6.5 | 11.8 |
| 60,000 again | 7.2 | 9.7 | 6.5 | 7.0 |

Rain with no particles took more of the GPU's time than rain with them, because the GPU picks its own clock, so its column does not say what particles cost. The same scenes in Chrome 159 without a window, on an M4 Pro Mac at 1916 by 1078, ran at 60 frames a second, and at about 54 with 60,000 particles.

**Not measured:** what each level saves on a phone, how fast a phone heats and cools, older iPhones, iPads, and everything on Android. The levels are in `crates/render/src/d3/detail.rs` and the times and limits are constants at the top of `crates/runtime/src/drawing.rs`, so a measurement can change them in one place each.

**On a Mac**, only to compare the levels with each other: Apple M4 Pro, optimized build, no window, 2622 by 1206 pixels, 2026-12-25, with one other compiler running. The GPU's median milliseconds on a frame, the middle of three runs:

| Section | Before the levels | `Full` | `High` | `Medium` | `Low` |
|---|---|---|---|---|---|
| small | 0.54 | 0.55 | 0.44 | 0.34 | 0.26 |
| courtyard | 0.77 | 0.78 | 0.62 | 0.37 | 0.37 |
| seven lamps | 1.05 | 1.07 | 0.83 | 0.51 | 0.33 |
| crowd | 0.95 to 1.01 | 0.96 | 1.08 | 1.05 | 1.03 |

`Full` costs what it did before there were levels. In the courtyard `High` saves about a fifth and `Medium` about half. `Low` shows no more than `Medium` there because the GPU slows its clock when it has this little to do. The levels save nothing in the crowd, whose cost is its 600 blocks and not its pixels: a game with that many separate things has to draw fewer of them.
