---
title: "Sega Master System"
weight: 56
description: "Build a deterministic 256 by 192 Linterna game for the Sega Master System with two-player SmsPad input, Mode 4 VDP tiles and hardware sprites, SN76489 PSG sound and a bootable .sms cartridge ROM."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers making and packaging a 2D Linterna game for the Sega Master System: a 256 by 192 screen, two two-button control pads, a console Pause button, the Mode 4 Video Display Processor (VDP), and the four-channel SN76489 Programmable Sound Generator (PSG).

`cargo xtask release <game> --platform sms` stages the game to WebAssembly, compiles its functions ahead of time into native Zilog Z80 machine code across 16 KiB Sega Mapper ROM banks, links the Mode 4 VDP and SN76489 hardware kernel with a `"TMR SEGA"` BIOS header and checksum, and writes `<Name>-<version>-<build>.sms`: see [Release on every platform](releasing.md#what-each-platform-needs).

`crates/emerald_run` is a complete `#![no_std]` example. Play it in a desktop window with `cargo run -p emerald_run`, or export its `.sms` cartridge with `cargo xtask release emerald_run --platform sms --unsigned`.

## Screen and tick rate

Set a 256 by 192 virtual screen with integer scaling and a tick rate that divides the 60 Hz NTSC vertical blank (`60`, `30`, `20`, `15` or `10` ticks a second):

```rust,fragment
impl Game for EmeraldRun {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "emerald_run";
    const TICK_RATE: u32 = 30;
    const SCREEN: Screen = Screen::new(256, 192).fit(ScreenFit::Whole);
    // init, tick, hash and draw as in any deterministic Linterna game.
}
```

Keep simulation and rendering crates free of floating-point numbers and `HashMap` or `HashSet` (`cargo xtask check-determinism` checks both), since the Z80 has no floating-point hardware.

## Two-player `SmsPad` and console buttons

`sms::SmsPad` and `sms::SmsPadEdges` give typed access to both Master System control pads (`0xDC` and `0xDD` active-low hardware ports) and the console's physical `PAUSE` and `RESET` buttons, mapped onto Linterna's recorded `Inputs` so desktop windows, headless `Session` tests, replays and exported `.sms` cartridges see the exact same inputs:

- `up`, `down`, `left`, `right`: D-pad axes (`PlayerInput::axis`).
- `button_1` (`Start / 1` on the pad): `buttons::SMS_BUTTON_1` (`buttons::ACTION`).
- `button_2` (`2` on the pad): `buttons::SMS_BUTTON_2` (`buttons::SECONDARY`).
- `pause` (the console's physical `PAUSE` button, which triggers a Z80 non-maskable interrupt at `0x0066` on hardware): `buttons::SMS_PAUSE` (`buttons::START` on player one).
- `reset` (the console's `RESET` button on port `0xDD` bit 4): `buttons::SMS_RESET` (`buttons::BACK` on player one).

```rust,fragment
state.edges.update(inputs);
let p1 = SmsPad::of(inputs, 0);
let p2 = SmsPad::of(inputs, 1);
let just = state.edges.pressed(0);

if just.pause {
    state.paused = !state.paused;
    ctx.emit("pause", 0, 0);
}
if !state.paused && just.button_1 {
    ctx.emit("shoot", 0, 0);
}
```

## Mode 4 VDP and SN76489 PSG projection

`sms::Runner` and `sms::Projector` turn a game's `DrawList` and `TickCtx::emit` events into Master System hardware frames:

- **6-bit CRAM palette (`32` bytes).** Sixteen background colours and sixteen sprite colours in `--BBGGRR` two-bits-per-channel format (64 colours in all, channel steps `0`, `85`, `170` and `255`).
- **4bpp planar `8 x 8` tiles and `32 x 28` Name Table.** Background banners, floors, `DrawItem::Text` and `DrawItem::Number` HUD readouts deduplicate into 32-byte interleaved planar tiles in VRAM `0x0000..0x1FFF` and populate the Name Table at VRAM `0x3800..0x3EFF`, with horizontal and vertical scroll registers (`R8` and `R9`).
- **64 hardware sprites (SAT at VRAM `0x3F00..0x3FFF`).** Compact actors and sprites (`16 x 16` pixels or smaller) are placed in the hardware Sprite Attribute Table for smooth pixel-level motion, automatically writing the `0xD0` terminator after the last active sprite and shifting `Y = 208` (`0xD0`) by one pixel so a live sprite never cuts the table short.
- **SN76489 four-channel PSG (`0x7F`).** Events emitted through `TickCtx::emit` synthesize deterministic multi-frame envelopes across the three 10-bit square-wave tone channels and the white/periodic noise channel, returning each channel to silent attenuation (`0x0F`) when its envelope ends.

## Crate layout and metadata

Set up a `#![no_std]` game crate with an optional `desktop` feature for playing in a computer window, mirroring `crates/emerald_run`:

```toml
[package.metadata.linterna]
sms_title = "Emerald Run"
sms_region = "export"

[features]
default = ["desktop"]
desktop = ["std", "dep:anyhow", "dep:linterna"]
std = ["sms/std", "serde/std", "schemars/std"]

[dependencies]
sms = { path = "../sms", default-features = false }
serde = { version = "1", default-features = false, features = ["alloc", "derive"] }
schemars = { version = "1", default-features = false, features = ["derive"] }
anyhow = { version = "1", optional = true }
linterna = { path = "../linterna", default-features = false, features = ["window"], optional = true }
```

Optional keys under `[package.metadata.linterna]` configure the cartridge build: `sms_title` (default is the display name), `sms_region` (`"export"` for region code `4`, the default, or `"japan"` for region code `3`), `sms_game` (the `Game` type path inside the crate, default `EmeraldRun` for `emerald_run`), and `sms_features` (features enabled when staging the `#![no_std]` build).

## Verification in tests

Test gameplay headlessly with `sms::Pretend`, and test the exported `.sms` cartridge image end to end on `build_sms::emu::SmsMachine`, an in-tree Zilog Z80, Sega Mapper (`0xFFFC..0xFFFF` with up to 512 KiB of banked Cartridge RAM), Mode 4 VDP and SN76489 PSG emulator that verifies the `"TMR SEGA"` BIOS header and checksum before booting at `0x0000`, firing `0x0038` VBlank interrupts and `0x0066` Pause NMIs.
