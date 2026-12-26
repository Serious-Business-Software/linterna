---
title: "Black and white handhelds"
weight: 55
description: "Make a game for a small handheld with a one-bit screen and a crank, such as the Playdate: how to set one up, play and test it on a computer, what the portable runner does, and what has not run on a device."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers games for a handheld with a small black and white screen, two buttons, a direction pad and a crank. The Playdate is the one they were designed around, but nothing in the engine names it: a game asks for a one-bit screen and a crank, and a device is one adapter.

**You can make, play and test such a game on a computer today. It has not run on a device.** `cargo xtask release <game> --platform playdate` packages a game for the Playdate and its simulator, with a project that is not public yet: see [Release on every platform](releasing.md#what-each-platform-needs). Its games have been played only on an emulated processor, so nothing here says how fast one runs on the device. See [What is missing](#what-is-missing).

`crates/dropline` is a complete example, a fishing game whose reel is the crank. Run it with `cargo run -p dropline`.

## Ask for the screen and the crank

```rust,fragment
impl Game for DropLine {
    const TICK_RATE: u32 = 30;
    const CRANK: bool = true;
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    const SCREEN: Screen = Screen { size: [400, 240], ..Screen::LANDSCAPE };
    // The rest is like any other game.
}
```

With `ONE_BIT` set, the game is drawn by a renderer that makes only black and white pixels, `SCREEN` in size, on the desktop as on a device. `OneBit::PATTERN` turns greys into a fixed pattern of dots that stays still while things move over it. `OneBit::THRESHOLD` makes each pixel black or white, whichever is nearer, and `Tone::Threshold` takes a brightness of your own.

The tick rate has to suit a display that refreshes 50 or 30 times a second: 100, 50, 25 or 10 ticks, or 60, 30 or 15, and other whole fractions of 50 and 30.

## The crank

`Inputs::crank` is `None` where there is no crank. Otherwise it has the `angle` in hundredths of a degree (0 is straight up, clockwise from there), the `change` since the last tick, and whether the handle is `docked`. It is part of the recorded input, so replays, tests and rewind work with it.

```rust,fragment
// Smooth: a full turn lets out sixty pixels of line.
let turned = inputs.crank.map_or(Fx::ZERO, |crank| crank.turned());
state.line += turned * Fx::ratio(60, 360);
// In clicks: twelve to a turn. `Notches` lives in the state and keeps what is left over.
let clicks = state.notches.step(inputs.crank);
```

Let the game be played without it too, with up and down for example. On a computer the mouse wheel turns the crank, and `[` and `]` turn it steadily.

## Draw for black and white

Draw with sprites, shapes, text and meshes as usual. One unit of `Space::Screen` is one pixel.

- Give a sprite a white edge when it is black, or a black edge when it is white, so it reads on any pattern.
- Text is sharpest at 12, 16, 20 and 24 pixels and at the larger sizes the default font is packed at. Other sizes work and look rougher.
- Sprites whose pixels are all pure black, pure white or fully clear are the smallest in memory and the fastest to draw.
- `cargo xtask assets` writes an atlas page of nothing but such pixels as `packed/page-N.bits`, two bits a pixel, when the game depends on `handheld`. The renderer draws from it where it is in the program, so nothing is unpacked and it takes no working memory. One grey pixel makes the whole page a PNG, which a small processor takes seconds to unpack, so draw the patterns into the art. A game with its own packer makes the same file with `game::one_bit::BitPage::pack`, and puts it in `Atlas::pages` where the PNG was.
- Art that is turned, or that has greys, is worked out pixel by pixel, about twenty times slower than a copy. Any tint, alpha and blend is a copy, and so is exactly twice the size.
- A PNG page is unpacked when an image on it is first drawn. Say what comes next with `list.prepare(sprites::HERO)` in `draw`, and it is unpacked a little with each picture before. Pages of `.bits` need no preparing.
- Lights, materials and shaders, render targets, video, 3D and widgets are not drawn. The window prints a line the first time a game uses one, and a capture says so too. The engine's `Shell` menus are made for the landscape screen, so draw your own title and pause.

## Look at it and test it

`cargo run` opens the game in the normal window, enlarged by a whole number so every pixel stays a sharp square. Screenshots, clips, bug reports and the agent's `capture` show the same pixels. In code, without a window or a graphics card:

```rust,fragment
linterna::one_bit::save_png(&session, Path::new("shot.png"))?;
```

## Set the crate up for a device

A device has no standard library, so the game crate has none either. The window goes behind a feature of its own:

```toml
[features]
default = ["desktop"]
desktop = ["std", "dep:linterna"]
std = ["handheld/std", "serde/std", "schemars/std"]

[dependencies]
handheld = { path = "../handheld", default-features = false }
linterna = { path = "../linterna", optional = true }
serde = { version = "1", default-features = false, features = ["alloc", "derive"] }
schemars = { version = "1", default-features = false, features = ["derive"] }
```

Start `lib.rs` with `#![no_std]` and `#[macro_use] extern crate alloc;`, and use `handheld::prelude::*` in place of `linterna::prelude::*`. It has the same names. `cargo xtask assets` writes a sprite table that imports through `handheld`. `cargo check --lib --no-default-features` shows whether the game still builds without the window. On a computer that does not catch every use of the standard library inside another crate.

Then give the device one function to call:

```rust,fragment
pub fn runner(seed: u32) -> Result<Runner<DropLine>, StartError> {
    let sounds = Bank::new(include_str!("../audio.json"), SOUND_FILES).map_err(StartError::Config)?;
    Ok(Runner::new(Config::default(), seed)?.with_saves().with_sounds(sounds))
}
```

`handheld::Runner` reads the buttons and the crank, runs the ticks that are due, draws, and hands the device only the rows that changed. When the system puts the game away, the game gets one tick with `buttons::BACKGROUNDED`, which is the moment to save. It is tested with `handheld::pretend::Pretend`, a device in memory whose buttons, crank, clock and files a test controls:

```rust,fragment
let mut device = Pretend::default();
let mut runner = dropline::runner(1).unwrap();
device.buttons.held = handheld::keys::A;
runner.frame(&mut device);
assert!(device.shows_all_of(runner.picture()));
```

**Buttons.** A is `ACTION` and B is `SECONDARY`. Many handhelds keep their menu button, so do not depend on `START`.

**Saves** are the ones in [Saves](../build/saves.md): `save_to`, `load_from` and `delete_save`, in the same files as on a computer. A large save is made over about five frames while the game plays on, and until the last of them a loss of power leaves the save before. Each of those frames has more to do, so still save at a quiet moment.

**Sound** uses the same `audio.json`, with 8 or 16-bit WAV files built into the program. Ogg Vorbis, falloff, panning and fades are not carried. `Bank::lacks()` lists what your file asks for beyond that, and `Bank::bytes()` how much memory the sounds take. Prefer 11,025 or 22,050 samples a second.

## What is missing

- The adapter for the Playdate is in a project of its own, which is not public yet. It holds code that the engine does not allow, and it needs the device's own development kit. What an adapter for another device has to do is listed in `docs/superpowers/specs/2026-12-26-one-bit-handheld-contract.md` in the engine's repository.
- Nothing has run on a real device. Speed and memory are known only from an emulated processor, which counts instructions and not time.
- Tile maps from `world` need the standard library. Draw tiles as sprites.
- Launch contexts, profiles, achievements, scores, purchases, haptics and widgets are not carried by the runner. It logs a line for each kind a game asks for.
- The web player draws a one-bit game in colour, blended and at any size, and has no stand-in for the crank.
- Online play leaves the crank out.
