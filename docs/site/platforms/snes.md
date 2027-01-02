---
title: "Super NES and Super Famicom"
weight: 58
description: "Build a deterministic no_std Linterna game into a bootable Super NES and Super Famicom LoROM .sfc cartridge with Mode 1 graphics, 12-button joypads, SPC700 BRR audio, and battery-backed SRAM."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers releasing a deterministic `#![no_std]` Linterna game as a standalone Super NES and Super Famicom LoROM `.sfc` cartridge image (`256 x 224` NTSC Mode 1 display, two 12-button controllers, Sony SPC700 BRR synthesizer audio, and battery-backed SRAM).

`cargo xtask release <game> --platform snes` compiles the game crate without the standard library to WebAssembly, lowers the module ahead of time into native 16-bit WDC 65C816 FastROM machine code across 32 KiB LoROM banks, embeds a genuine Sony SPC700 sound driver and BRR sample bank uploaded over `$2140..$2143` through the Nintendo IPL boot protocol, and writes `<Name>-<version>-<build>.sfc` with a verified 64-byte SNES internal cartridge header at `$00:FFB0..$00:FFFF`. See [Release on every platform](releasing.md#what-each-platform-needs).

`crates/star_knight` is a complete playable example. Run it in a desktop window with `cargo run -p star_knight`, or package it as a `.sfc` cartridge with `cargo xtask release star_knight --platform snes --unsigned`.

## Screen, tick rate, and Mode 1 projection

```rust,fragment
impl Game for StarKnight {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "star_knight";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen { size: [256, 224], ..Screen::LANDSCAPE };
    // init, tick, hash, and draw as in any deterministic game.
}
```

The NTSC Super NES refreshes 60 times a second, so `Game::TICK_RATE` must divide 60 evenly: `60`, `30`, `20`, `15`, `12`, `10`, `6`, `5`, `4`, `3`, `2`, or `1`.

`snes::Projector` projects a game's `DrawList` onto authentic Super NES S-PPU Mode 1 (`BGMODE = $09`) hardware tables staged for VBlank General DMA (`$4300..$4306`, `MDMAEN = $01`):

- **15-bit BGR555 CGRAM (`[u16; 256]`)**: converts Linterna `Color` and sRGB values into exact 15-bit `0bbbbbgggggrrrrr` words across 8 background palettes and 8 sprite palettes.
- **4bpp Planar `BG1` (`32 x 32` tilemap + 32-byte tiles)**: packs background rectangles, playfield bands, and large fills into deduplicated 4bpp planar character tiles (`[bp0, bp1]` + `[bp2, bp3]`) with `BG1HOFS` and `BG1VOFS` scroll registers.
- **2bpp Planar `BG3` High-Priority HUD (`32 x 32` tilemap + 16-byte ASCII font)**: renders `DrawItem::Text` and `DrawItem::Number` on `BG3` with the tile priority bit set so score and status text never consume hardware sprite slots or flicker.
- **128 Hardware `OAM` Sprites (`544` bytes)**: packs sprites and small shapes into the 512-byte low OAM table (`[x_low, y, tile, vhoopppc]`) and 32-byte packed high OAM table (signed 9th X bit for smooth left-edge clipping and `8x8` / `16x16` size selection).

For headless tests on any machine, `snes::render_rgba(runner.ppu_frame())` decodes the 4bpp and 2bpp planar tiles, BGR555 CGRAM, `BG1` and `BG3` tilemaps, and 544-byte OAM buffer into a `256 x 224` RGBA image.

## The 12-button Super NES controller (`SnesPad`)

`snes::SnesPad` (re-exported in `snes::prelude::*`) gives games a typed view of all 12 buttons on a Super NES controller (`up`, `down`, `left`, `right`, `b`, `a`, `y`, `x`, `l`, `r`, `select`, `start`) for players `0` and `1`, matching the hardware `$4218/$4219` Auto-Joypad bit layout while round-tripping cleanly through `Inputs` so replays, deterministic tests, and desktop keyboard or gamepad play all work unchanged:

```rust,fragment
let pad = SnesPad::of(inputs, 0);
let just = pad.pressed_since(state.prev_pad);
state.prev_pad = pad;

let [ax, ay] = pad.dpad_axis();
if just.a {
    ctx.emit("laser", 0, 0);
}
if just.l || just.r {
    // Shoulder buttons map to buttons::SHOULDER_L (U / Left Bumper) and buttons::SHOULDER_R (O / Right Bumper).
}
```

Button mapping between hardware `$4218/$4219` and `game::buttons`:

- Direction pad (`Up`, `Down`, `Left`, `Right`): `PlayerInput::axis` and raw direction bits so opposite directions never hide an intentional press.
- `A` (`$0080`): `buttons::ACTION`.
- `B` (`$8000`): `buttons::SECONDARY`.
- `X` (`$0040`): `buttons::ABILITY_1`.
- `Y` (`$4000`): `buttons::ABILITY_2`.
- `L` (`$0020`): `buttons::SHOULDER_L` (`U` key or gamepad left bumper on desktop).
- `R` (`$0010`): `buttons::SHOULDER_R` (`O` key or gamepad right bumper on desktop).
- `Start` (`$1000`): `buttons::START`.
- `Select` (`$2000`): `buttons::BACK`.

## Set up a crate for both desktop and Super NES

Like `crates/handheld`, a Super NES game compiles without `std` on hardware and puts its desktop window behind a default `desktop` feature:

```toml
[features]
default = ["desktop"]
desktop = ["std", "dep:anyhow", "dep:linterna"]
std = ["snes/std", "serde/std", "schemars/std"]

[dependencies]
anyhow = { version = "1", optional = true }
linterna = { path = "../linterna", optional = true }
snes = { path = "../snes", default-features = false }
serde = { version = "1", default-features = false, features = ["alloc", "derive"] }
schemars = { version = "1", default-features = false, features = ["derive"] }
```

Start `src/lib.rs` with `#![no_std]`, `#![forbid(unsafe_code)]`, and `#[macro_use] extern crate alloc;`, and import `snes::prelude::*`. Check the bare-metal configuration at any time with `cargo check -p <game> --no-default-features` and `cargo run -p xtask -- check-determinism crates/<game>`.

Test the game in memory without compiling a ROM by driving `snes::Runner` with `snes::Pretend`:

```rust,fragment
let mut device = Pretend::default();
let mut runner = star_knight::runner(1).unwrap();
device.pads[0].held = snes::keys::RIGHT | snes::keys::A;
device.advance_frames(1);
runner.frame(&mut device);
```

## SPC700 audio and battery-backed SRAM saves

- **SPC700 / S-DSP audio**: events emitted through `ctx.emit("laser", id, value)` are converted by `snes::SoundTable` into 4-byte command packets (`[seq, 0x80 | (wave << 4) | voice, pitch, volume]`) sent over `$2140..$2143` during VBlank NMI to the uploaded Sony SPC700 driver, which programs S-DSP voice volume, 14-bit pitch, ADSR envelope, and BRR sample directory index (square, triangle, sawtooth, and noise waveforms) and triggers `KON`.
- **Battery-backed SRAM**: games implementing `SaveGame` save and load slots with `ctx.save_to(0)` and `ctx.load_from(0)` backed by checksummed cartridge SRAM (`snes::Sram` and `snes::SramStore`).

## Release settings

`cargo xtask release <game> --platform snes` needs only the `wasm32-unknown-unknown` Rust target (`rustup target add wasm32-unknown-unknown`); no external 65C816 assembler or C toolchain is required. Optional keys under `[package.metadata.linterna]` configure the cartridge header and build:

| Key | Default | Meaning |
|---|---|---|
| `snes_title` | Uppercase `display_name` (up to 21 ASCII chars) | 21-byte internal cartridge header title at `$00:FFC0..$00:FFD4` |
| `snes_region` | `"ntsc"` | Destination region code at `$00:FFD9`: `"ntsc"` (`$01` North America), `"jp"` (`$00` Super Famicom Japan), or `"pal"` (`$02` Europe) |
| `snes_game` | CamelCase of `<package>` | Rust path inside the game crate to the type implementing `Game` |
| `snes_features` | `[]` | Crate features to enable alongside `--no-default-features` |

## Current limits

- Cartridge builds must be float-free `#![no_std]` crates (`f32` and `f64` math, 3D scenes, shaders, lights, video playback, networking, and store services are not available on 16-bit 65C816 hardware).
- Wasm linear memory is mapped across SNES 128 KiB WRAM (`$7E:2000..$7F:FFFF`) plus banked LoROM Cartridge RAM (`$70..$7D:$0000..$7FFF`), giving up to 512 KiB of combined static data, stack, and arena heap.
- Every `.sfc` build can be verified cold from the `$00:FFFC` emulation-mode reset vector on the in-tree `build_snes::emulator::SnesEmulator` (WDC 65C816 CPU, General DMA, Mode 1 S-PPU, Auto-Joypad, and Sony SPC700 IPL/S-DSP). Physical console timing depends on scene complexity because compiled WebAssembly functions execute through stack-machine 65C816 intrinsics.
