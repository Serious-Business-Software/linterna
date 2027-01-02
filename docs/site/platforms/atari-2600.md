---
title: "Atari 2600"
weight: 56
description: "Make a game for the Atari 2600: TIA projection and two-channel sound, CX40 joystick and console switch inputs, Wasm-to-6507 cartridge compilation, and testing on the built-in 6507 emulator."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers `#![no_std]` games exported as Atari 2600 `.a26` cartridge ROMs (`160 x 192` NTSC TIA video, two-channel polynomial audio, CX40 joysticks and front-panel switches).

`cargo xtask release <game> --platform atari2600` compiles a `#![no_std]` Linterna game to an integer WebAssembly module and ahead-of-time translates its functions into native MOS 6507 machine code inside a standard `3E` banked `.a26` cartridge with a 262-scanline NTSC TIA display kernel. See [Release on every platform](releasing.md#what-each-platform-needs).

`crates/star_vault` is a complete playable example that runs in a desktop window with `cargo run -p star_vault` and compiles without the standard library into an `.a26` ROM.

## Screen, tick rate and TIA projection

Set the game's logical screen to the NTSC TIA visible frame (`160 x 192`) and pick a `TICK_RATE` that divides cleanly into 60 Hz (`60`, `30`, `20`, `15`, `12`, `10`, `6`, `5`, `4`, `3`, `2` or `1`):

```rust,fragment
impl Game for StarVault {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "star_vault";
    const TICK_RATE: u32 = 30;
    const SCREEN: Screen = Screen {
        size: [160, 192],
        ..Screen::PORTRAIT
    };
}
```

`atari2600::Projector` maps a game's `DrawList` onto real TIA registers every tick using pure integer math:

- **128-color NTSC palette (`COLUBK`, `COLUPF`, `COLUP0`, `COLUP1`).** Named `Color` variants map directly to crisp NTSC TIA luminance-and-hue bytes, and arbitrary sRGB colors quantize to the closest perceptual NTSC TIA entry.
- **Moveable hardware objects (`P0`, `P1`, `M0`, `M1`, `BL`).** Compact foreground shapes and one-bit sprites allocate Player 0 (`GRP0` with `NUSIZ0` width scaling and `REFP0` horizontal flip), Player 1 (`GRP1` with `NUSIZ1` and `REFP1`), Missile 0 (`ENAM0`, sharing `COLUP0`), Missile 1 (`ENAM1`, sharing `COLUP1`), and the Ball (`ENABL`, sharing `COLUPF`).
- **40 x 48 asymmetric playfield (`PF0`, `PF1`, `PF2`).** Arena borders, wide platforms, excess shapes, `DrawItem::Number` and `DrawItem::Text` (rendered with a built-in 3x5 playfield font) stamp into the left and right playfield halves with authentic silicon bit ordering (`PF0` upper nibble LSB-first, `PF1` MSB-first, `PF2` LSB-first).
- **Two-channel polynomial audio (`AUDC0/1`, `AUDF0/1`, `AUDV0/1`).** `atari2600::TiaSynth` turns events emitted with `TickCtx::emit` (such as `"fire"`, `"coin"`, `"boom"`, `"hit"` and `"over"`, or custom `TiaPatch` definitions) into decaying 60 Hz TIA sound envelopes.

`atari2600::tia::render_rgba` rasterizes any `TiaFrame` into a `160 x 192` RGBA8 buffer implementing TIA priority (`P0/M0` over `P1/M1` over `PF/BL` over `BK`, plus `CTRLPF` playfield-priority and score-mode flags) for headless tests and tools.

## Joysticks and front-panel switches

`atari2600::Atari2600Pad` (also re-exported from `atari2600::prelude::*`) gives games a typed view of both CX40 joystick ports and the four Atari 2600 console switches without adding platform branches to `Game::tick`:

```rust,fragment
let pad = Atari2600Pad::of(inputs, 0);
let [dx, dy] = pad.axis();
if pad.fire && state.edges.pressed(0, buttons::ACTION) {
    ctx.emit("fire", 0, 0);
}
if pad.game_select && state.edges.pressed(0, buttons::SECONDARY) {
    state.sector = (state.sector + 1) % 3;
}
state.expert_mode = pad.left_difficulty_a;
```

- `up`, `down`, `left` and `right` read `PlayerInput::axis` (`SWCHA` upper nibble for player 0, lower nibble for player 1).
- `fire` reads `buttons::ACTION` (`INPT4` for player 0, `INPT5` for player 1).
- `game_reset` and `game_select` read `SWCHB` bits 0 and 1 (also bridged to `buttons::START` and `buttons::SECONDARY` on player 0 so desktop keyboard play works automatically).
- `left_difficulty_a` and `right_difficulty_a` read `SWCHB` bits 6 and 7 (`true` in position `A` / expert, `false` in position `B` / novice), carried in `atari2600::console_buttons` so deterministic replays preserve switch positions.

## Set the crate up for `#![no_std]` and desktop

Like [black and white handhelds](one-bit-handhelds.md), an Atari 2600 game keeps the desktop window behind a default `desktop` feature so `--no-default-features` compiles pure `#![no_std]` integer code:

```toml
[features]
default = ["desktop"]
desktop = ["std", "dep:anyhow", "dep:linterna"]
std = ["atari2600/std", "serde/std", "schemars/std"]

[dependencies]
anyhow = { version = "1", optional = true }
atari2600 = { path = "../atari2600", default-features = false }
linterna = { path = "../linterna", optional = true }
serde = { version = "1", default-features = false, features = ["alloc", "derive"] }
schemars = { version = "1", default-features = false, features = ["derive"] }
```

Start `src/lib.rs` with `#![no_std]` and `#![forbid(unsafe_code)]`, import `atari2600::prelude::*`, and avoid floating-point types (`f32`, `f64`) and `std::collections::HashMap`. Verify with `cargo check -p <game> --no-default-features` and `cargo run -p xtask -- check-determinism crates/<game>`.

Optional keys under `[package.metadata.linterna]` configure the cartridge build:

- `atari2600_game`: the Rust type implementing `Game` (defaults to PascalCase of the package name, such as `"StarVault"` for `star_vault`).
- `atari2600_features`: list of `#![no_std]`-compatible Cargo features to enable when compiling the cartridge (`default-features` are disabled).
- `atari2600_tv`: television standard; currently `"ntsc"` (the default, 262 scanlines at 60 Hz).

## Test with `Pretend` and the cycle-accurate 6507 emulator

For fast unit tests, `atari2600::Pretend` is an in-memory `Device` whose joystick bits, switch bits and microsecond clock your test controls directly:

```rust,fragment
let mut device = Pretend::new();
let mut runner = Runner::<StarVault>::new(Config::default(), 7).unwrap();
device.controls = atari2600::keys::FIRE | atari2600::keys::LEFT_DIFF_A;
device.advance_millis(34);
runner.frame(&mut device);
```

For full hardware verification, `build_atari2600::emulator::Console` emulates the MOS 6507 CPU, 6532 RIOT (128-byte zero-page/stack RAM, `SWCHA`/`SWCHB`, `TIM1T..T1024T`/`INTIM`/`TIMINT`), NTSC TIA (`VSYNC`, `VBLANK`, `WSYNC`, `RESP*`/`HMOVE` horizontal positioning, asymmetric `PF0..2`, `GRP0..1`, `ENAM0..1`, `ENABL`, colors and audio) and `3E` ROM/RAM cartridge banking, booting the exact `.a26` file from the `$1FFC` hardware reset vector and rasterizing live 262-scanline frames.
