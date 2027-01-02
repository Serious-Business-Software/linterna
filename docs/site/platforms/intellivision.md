---
title: "Mattel Intellivision"
weight: 58
description: "Build a no_std, float-free Linterna game as a Mattel Intellivision .rom and .bin/.cfg cartridge: STIC 16-color graphics, 8 hardware MOBs, 3-channel AY-3-8914 sound, IntellivisionPad controls, and CP1610 AOT compilation."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers exporting a `#![no_std]`, float-free Linterna game to a Mattel Intellivision cartridge (`.rom` and `.bin`/`.cfg`).

`cargo xtask release <game> --platform intellivision` compiles your Rust game ahead of time into native General Instrument CP1610 16-bit machine words, links a 60 Hz VBlank STIC and AY-3-8914 PSG kernel at `$5000`, and writes a self-contained Intellicart `.rom` alongside raw `.bin` and `.cfg` files. See [Release on every platform](releasing.md#what-each-platform-needs).

`crates/astro_disc` is a complete playable example tailored for the Intellivision's `160 x 96` screen, 16-direction Disc, side action buttons, and 12-key numeric keypad. Play it in a desktop window with `cargo run -p astro_disc`.

## Screen, palette, and STIC hardware projection

```rust,fragment
impl Game for AstroDisc {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "astro_disc";
    const TICK_RATE: u32 = 30;
    const SCREEN: Screen = Screen { size: [160, 96], ..Screen::LANDSCAPE };
}
```

The Mattel Intellivision STIC (AY-3-8900) displays `160 x 96` logical pixels arranged as `20 x 12` cards of `8 x 8` pixels, refreshed at 60 Hz NTSC (`TICK_RATE` may be `60`, `30`, `20`, `15`, `12`, or `10`).

- **16-color palette.** `intellivision` quantizes Linterna `Color` and `Rgba` values onto the exact 16 hardware colors of the STIC: 8 primary colors (`0..=7`) and 8 pastel colors (`8..=15`).
- **BACKTAB, GROM, and GRAM.** `DrawItem::Text`, `StyledText`, and `Number` map directly onto the Intellivision's built-in GROM ASCII cards (`0..=95`), so HUD scores and banners consume zero custom GRAM tiles. Background geometry and tiles deduplicate into the 64 custom `8 x 8` 1bpp GRAM cards (`$3800..=$39FF`) in Color Stack mode.
- **8 hardware MOBs.** Compact moving sprites and foreground shapes are assigned up to 8 hardware Movable Objects (`$0000..=$0017`) with sub-card pixel positioning (`X = screen_x + 8`, `Y = screen_y + 8`), `XSIZE` and `YSIZE` magnification, horizontal and vertical mirroring, and priority flags.
- **3-channel AY-3-8914 PSG sound.** Events emitted with `TickCtx::emit` drive the three 12-bit tone channels, 5-bit noise generator, mixer (`$01F8`), and 4-bit decay envelopes (`$01FB..=$01FD`).

## Read the 16-way Disc, side buttons, and 12-key keypad

Use `IntellivisionPad::of(inputs, player)` from `intellivision::prelude::*` to read the authentic Mattel Hand Controller on both players (`0` for the left controller at `$01FF`, `1` for the right controller at `$01FE`):

```rust,fragment
let pad = IntellivisionPad::of(inputs, 0);
let [vx, vy] = pad.screen_velocity(28);
if pad.top_action {
    ctx.emit("fire", 0, 0);
}
if let Some(KeypadKey::Digit(gear @ 1..=3)) = pad.keypad {
    state.gear = gear;
}
```

- `pad.disc_dir` (`Option<u8>` in `0..=15`, clockwise from North = `0`, East = `4`, South = `8`, West = `12`) and `pad.disc` (`Option<DiscDir>`) give all 16 Disc directions via `Inputs::aim`, falling back automatically to 8-way `PlayerInput::axis` on a desktop keyboard.
- `pad.top_action` maps to `buttons::ACTION`, `pad.left_action` maps to `buttons::SECONDARY`, and `pad.right_action` maps to `buttons::RUN`.
- `pad.keypad` decodes all 12 telephone-style keys (`KeypadKey::Digit(0..=9)`, `KeypadKey::Clear`, and `KeypadKey::Enter`) from bits `9..=12` of `PlayerInput::buttons`, while `Enter` and `Clear` also set `buttons::START` and `buttons::BACK`.

## Set up a crate for Intellivision export

Keep desktop window dependencies behind a default `desktop` feature so `--no-default-features` compiles pure `#![no_std]` code:

```toml
[package.metadata.linterna]
intellivision_title = "ASTRO DISC"
intellivision_year = 2026

[features]
default = ["desktop"]
desktop = ["std", "dep:anyhow", "dep:linterna"]
std = ["intellivision/std", "serde/std", "schemars/std"]

[dependencies]
intellivision = { path = "../intellivision", default-features = false }
serde = { version = "1", default-features = false, features = ["alloc", "derive"] }
schemars = { version = "1", default-features = false, features = ["derive"] }
anyhow = { version = "1", optional = true }
linterna = { path = "../linterna", default-features = false, features = ["audio", "window"], optional = true }
```

Optional keys under `[package.metadata.linterna]` configure the cartridge header and build:

- `intellivision_title`: uppercase ASCII title placed in the `$5000` Mattel EXEC header (default: uppercase display name, up to 40 characters).
- `intellivision_year`: copyright year from `1978` to `2155` (default `2026`).
- `intellivision_game`: path to the `Game` type inside the crate (default `<Name>`, such as `AstroDisc` for `astro_disc`).
- `intellivision_features`: extra cargo features to enable alongside `--no-default-features`.

Build the cartridge with:

```sh
cargo xtask release astro_disc --platform intellivision --unsigned
```

## Headless testing and CP1610 hardware emulation

Test game logic and STIC projection directly in memory with `intellivision::pretend::Pretend` and `intellivision::render::render_rgba`. In addition, `build_intellivision::emu::Emulator` provides an in-tree General Instrument CP1610 CPU, STIC (enforcing VBlank-only access to `$0000..=$003F` and GRAM `$3800..=$39FF` plus the `$0020` display-enable handshake), GROM, AY-3-8914 PSG, and dual Hand Controller emulator that boots and runs the emitted `.rom` cartridge directly in automated tests.
