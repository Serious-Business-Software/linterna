---
title: "Game Boy cartridges"
weight: 58
description: "Build a four-shade 160 by 144 Linterna game for the original Game Boy, test it on a computer, and compile it to a standalone .gb cartridge image. Experimental: cartridges do not run at full speed yet."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers games for the Nintendo Game Boy (DMG): a 160 by 144 four-shade screen, an eight-button controller, four chiptune sound channels, and battery-backed cartridge RAM for saves.

`cargo xtask release <game> --platform gameboy` compiles a `#![no_std]` game crate into a self-contained `.gb` MBC5 cartridge image. It needs no external assembler or third-party SDK. `crates/pocket_coin` is a complete example. It runs in a desktop window (`cargo run -p pocket_coin`), in headless `Session` tests, and as Sharp SM83 machine code in a `.gb` file.

## What works and what does not yet

**Cartridges are not playable yet.** A game runs at its full 60 frames a second in the desktop window and far below that on a cartridge. Measured in the builder's own emulator, Pocket Coin starts in 3.4 seconds and then runs about 2.4 game frames a second: 1.76 million cycles for each, where the console has 70,224. Game time slows down with it, as each game frame is one tick. Use the exporter to try things out, and the desktop window to play.

**No cartridge has run on a real console**, nor in a reference emulator such as SameBoy or mGBA. All that this page says about cartridges is from the tests in [How cartridges are tested](#how-cartridges-are-tested).

| | Limit on a cartridge |
|---|---|
| Memory | 128 KiB for the game's data, stack and heap, which is the most that an MBC5 cartridge has. The build fails when the data and stack alone need more. Memory that the game asks for while it runs is refused past that, and the game stops. |
| Code | Integers only. A game that uses floating point does not build. |
| Screen changes | 48 background cells or 8 new tiles in each VBlank. A larger change shows over several. |
| Tiles | 128 for the game's own sprites at one time. |
| Color | None. See `gameboy_cgb` below. |

## Screen and drawing

Set `Game::SCREEN` to `Screen::new(160, 144)` and `Game::TICK_RATE` to `60` (or an exact divisor of 60 such as `30`, `20`, `15`, or `12`):

```rust,fragment
impl Game for PocketCoin {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "pocket_coin";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen::new(160, 144);
    // ...
}
```

`gameboy::project_draw_list_with_screen` projects standard `DrawList` items onto what the console can show, once for each game frame:

- Straight-alpha sRGB colors and `Color` variants quantize deterministically by BT.601 luminance into the four DMG shades (`Shade::Lightest`, `Shade::Light`, `Shade::Dark`, and `Shade::Darkest`).
- Large background fills, arena rectangles, and `DrawItem::Text` / `DrawItem::Number` stamp onto the 32 by 32 background tilemap at `$9800` using a built-in 8 by 8 2bpp ASCII font whose ink automatically contrasts with the backdrop.
- Small `Rect`, `Circle`, `Fill`, and `Sprite` items (up to 16 by 16 pixels) project onto the 40 hardware OAM sprite slots (`$FE00..$FE9F`), converting bit-packed `BitPage` sprite cels into 16-byte planar 2bpp VRAM tiles at `$8000..$8FFF`.

## The Game Boy controller

`gameboy::GameboyPad` gives a game a typed view of the physical eight-button layout (`up`, `down`, `left`, `right`, `a`, `b`, `select`, and `start`) directly from `game::Inputs`:

```rust,fragment
let gb = GameboyPad::of(inputs);
let [dx, dy] = gb.axis();
if gb.a {
    // Dash or primary action (`buttons::ACTION`).
}
if gb.b {
    // Secondary action (`buttons::SECONDARY`).
}
```

Because `GameboyPad` reads and writes `PlayerInput::axis` and `game::buttons` (`ACTION`, `SECONDARY`, `SELECT`, `START`), the same controller code works in the desktop window (keyboard and gamepad), in recorded replays, in headless `Session` tests, and when reading the hardware `P1` (`$FF00`) joypad matrix on a `.gb` cartridge.

## Sound and battery-backed saves

Game events emitted with `ctx.emit(kind, id, value)` map automatically onto the four DMG APU sound channels (`Pulse 1` with frequency sweep for pickups, `Pulse 2` for starts and alerts, `Wave` for chimes, and `Noise` LFSR bursts for hits and bounces).

A game that implements `SaveGame` and sets `gameboy_saves = true` keeps its slots on the cartridge while the console is off. `ctx.save_to`, `ctx.load_from` and `ctx.delete_save` work as on other platforms. Pocket Coin saves with START and loads with SELECT.

- The slots share one 8 KiB bank of cartridge RAM, which holds two copies. All slots of a game together can take up to 4,080 bytes, with 3 bytes for each. A save that does not fit leaves the older one as it was.
- A save goes to the older copy and has a checksum, so the last good one is still there if the power goes off in between.
- The state is stored in a compact form (`gameboy::codec`) and not as the JSON of other platforms, so a save cannot move between a cartridge and a computer. A field that serde skips or flattens does not work.
- A save from another `STATE_VERSION` is not loaded.
- The console says nothing before it is switched off, so a cartridge never sends `buttons::BACKGROUNDED`. Save when the player asks for it, or at the end of a level.
- The data and stack of a game with saves have to fit in 56 KiB, and the build says so when they do not.

## Crate setup and manifest keys

Like `handheld`, a Game Boy crate is `#![no_std]` at its core and puts the desktop window behind an optional `desktop` feature:

```toml
[features]
default = ["desktop"]
desktop = ["std", "dep:linterna"]
std = ["gameboy/std", "serde/std", "schemars/std"]

[dependencies]
gameboy = { path = "../gameboy", default-features = false }
linterna = { path = "../linterna", optional = true }
serde = { version = "1", default-features = false, features = ["alloc", "derive"] }
schemars = { version = "1", default-features = false, features = ["derive"] }
```

Optional keys under `[package.metadata.linterna]` configure the cartridge build:

- `gameboy_title`: ASCII cartridge header title, up to 15 uppercase characters (defaults to an uppercase form of the package name).
- `gameboy_game`: Rust type implementing `Game` (defaults to the PascalCase package name, such as `"PocketCoin"` for `pocket_coin`).
- `gameboy_features`: Cargo features enabled when compiling the `#![no_std]` cartridge target (`default-features` are turned off).
- `gameboy_saves`: `true` keeps the slots of a game that implements `SaveGame` on the cartridge (default `false`).
- `gameboy_cgb`: leave it at `"dmg"`, the default, with which a Game Boy Color picks shades by itself. `"compatible"` and `"only"` mark the cartridge as one with color, and the kernel does not set color palettes yet.
- `gameboy_seed`: deterministic initial simulation seed (`u32`, default `1`).

## How cartridges are tested

The tests of `build_gameboy` run cartridges in `build_gameboy::emu::GameboyEmulator`, an emulator written for this purpose. It is not a reference, and its timing of the console is close but not exact.

- **Header**: the logo, cartridge type, sizes and both checksums are as the console's boot code expects them.
- **Translation**: every integer operator, load, store and block operation gives the same result as the `wasmi` interpreter, for values and addresses at the edges. Jump tables are moved across the end of a ROM bank in steps.
- **Screen**: the emulator drops what is written to video memory while the console draws, as real video memory does, and the tests fail when a cartridge does that.
- **Memory**: the emulator has as much cartridge RAM as the header says, and more than one bank only through bank switching.
- **Saves**: Pocket Coin saves, is switched off and on with everything but the cartridge RAM lost, and loads.
- **Speed**: a test fails when Pocket Coin needs more cycles for a game frame than it does now.

Sound is only tested as far as which registers are written. To measure a cartridge, run `cargo run --release -p build_gameboy --example measure <package>`.
