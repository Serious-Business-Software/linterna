---
title: "Game Boy cartridges"
weight: 58
description: "Build a four-shade 160 by 144 Linterna game for the original Game Boy and Game Boy Color, test it on a computer, and compile it to a standalone .gb cartridge image."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers games built for the Nintendo Game Boy (DMG) and Game Boy Color compatibility mode: a 160 by 144 four-shade screen, an eight-button controller, four chiptune sound channels, and battery-backed cartridge RAM for saves.

`cargo xtask release <game> --platform gameboy` compiles a `#![no_std]` game crate into a self-contained `.gb` MBC5 cartridge image with no external C assembler or third-party SDK required. `crates/pocket_coin` is a complete example that plays identically in a desktop window (`cargo run -p pocket_coin`), in headless `Session` tests, and as native Sharp SM83 machine code inside a `.gb` file.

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

`gameboy::project_draw_list_with_screen` projects standard `DrawList` items onto DMG hardware each VBlank:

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

Games that implement `SaveGame` persist their slots through `gameboy::SramStore` into battery-backed MBC5 SRAM (`$A000..$BFFF`) with magic-header and FNV-1a checksum verification. When `Runner::suspend` delivers a `buttons::BACKGROUNDED` tick, call `ctx.save_to(0)` to flush the active session cleanly.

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
- `gameboy_cgb`: `"dmg"` for monochrome-only or `"compatible"` (the default, header `$0143 = 0x80`).
- `gameboy_seed`: deterministic initial simulation seed (`u32`, default `1`).

## Hardware verification without a physical console

`build_gameboy` verifies every exported `.gb` binary without requiring physical hardware:

1. Header and boot-ROM gate verification checks the 48-byte Nintendo logo at `$0104..$0133`, the MBC5+RAM+BATTERY cartridge type (`$1B`), power-of-two ROM bank sizing, the `$014D` boot-ROM header checksum, and the `$014E..$014F` global checksum.
2. Differential WebAssembly-to-SM83 tests run fixed-point Q16.16 `i64` arithmetic, `i32` ALU and division operations, `br_table` jump tables, `call_indirect`, and multi-bank SRAM boundary loads and stores on both `wasmi` and the Sharp SM83 emulator, asserting bit-for-bit equality.
3. End-to-end cartridge emulation boots the generated `.gb` file in `build_gameboy::emu::GameboyEmulator`, steps real SM83 instructions and VBlank OAM DMA interrupts, injects joypad button presses on `$FF00`, and verifies hardware sprite movement, VRAM background tilemap updates, and APU register triggers. You can also open the produced `.gb` file directly in desktop reference emulators such as SameBoy or mGBA.
