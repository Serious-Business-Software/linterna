---
title: "Super NES and Super Famicom"
weight: 58
description: "Build a deterministic no_std Linterna game into a bootable Super NES and Super Famicom LoROM .sfc cartridge with Mode 1 graphics, 12-button joypads, SPC700 BRR audio, and battery-backed SRAM."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers releasing a deterministic `#![no_std]` Linterna game as a standalone Super NES and Super Famicom LoROM `.sfc` cartridge image (`256 x 224` NTSC Mode 1 display, two 12-button controllers, Sony SPC700 BRR synthesizer audio, and battery-backed SRAM).

`cargo xtask release <game> --platform snes` compiles the game without the standard library to WebAssembly, turns that into 65C816 machine code, adds a sound driver for the SPC700 and the sounds, and writes `<Name>-<version>-<build>.sfc` with a cartridge header. See [Release on every platform](releasing.md#what-each-platform-needs).

**Not tried on a console.** Everything on this page was measured in the emulator that the tests use, `build_snes::emulator`, which counts the clocks of the processor, the memory and the DMA. `star_knight` was also played in one other emulator, SuperZSNES 0.400: the picture, the controls, the sound, saving and loading work there. Its pictures a second were not measured there. No console has run a cartridge yet. Try yours on one before you sell it.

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

`snes::Projector` turns a game's `DrawList` into what the picture chip shows in Mode 1:

- **Sprites** (`Sprite`, `SpriteRect`, `SpriteEx`, and filled shapes of up to 16 by 16 pixels) are hardware sprites of 8 by 8 or 16 by 16 pixels, up to 128 in a picture. Larger images are made of several. An image is turned into tiles when it is first shown, which takes some refreshes, and kept while there is room: 128 tiles of 8 by 8 pixels and 8 palettes of 15 colours for everything on the screen. What finds no room is not shown.
- **Large shapes** go to the first background. It is drawn again when one of them changes, so let them stand still.
- **Text and numbers** go to the third background, in front of everything, with one font of 8 by 8 pixels, aligned to those cells.
- Colours have 15 bits. Lines, turned sprites, 3D, lights and shaders are not shown.

The picture chip takes new data only in the pause between two pictures, which has time for about 5,600 bytes. The cartridge sends only what changed, and a picture that changes more than that over several pauses, with the sprites last.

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

## Speed and memory

The processor runs at 3.58 MHz at most, and takes 3 to 8 cycles for each 16-bit instruction. Star Knight, with a ship, four comets, shots and two lines of text, measures:

| What | Time |
|---|---|
| From power on to the first picture | 1.4 seconds |
| A picture with two ticks, flying | about 510,000 clocks, or 1.4 refreshes, so a picture every 2 refreshes: 30 a second |
| The same with the fire button held all the time | about 620,000 clocks; one picture in seven takes a third refresh |
| A save | 0.8 seconds, in which the game stands still |
| Loading a save | 0.9 seconds |

The simulation keeps its 60 ticks a second when a picture takes longer: up to 4 ticks run before each picture, and a game that needs more than that runs slower. A cartridge cannot draw 60 pictures a second yet. What costs the most is the work for each item that a game draws, so for speed:

- Draw few items, and push them in the order of their layers, so that nothing has to be sorted.
- Keep numbers that fit in 16 bits small: 32 bits take twice the time, 64 bits four times, and a division hundreds of cycles.
- Keep sprites and text the same from picture to picture where you can. A new image or a changed text costs more than one that only moves.

A game has 64 KiB of memory for its state, its art and everything that the runtime keeps, of which Star Knight's data and stack take 22 KiB. `snes_memory = 120` gives it 120 KiB, and every access to memory is slower then. The build fails when less than 32 KiB are left for what the game allocates. A game that runs out of memory while it plays stops.

When the game does what it must not, the cartridge stops for good and the screen turns to one colour: red for a panic or when memory runs out, orange for a division by zero, yellow for a stack overflow, magenta for an operation on floats, and blue for a call through a wrong function pointer. Code with floats that never runs, such as in `serde_json`, does no harm.

## Sounds

`ctx.emit("laser", id, value)` plays the sound that a `snes::SoundTable` has for the event: a wave (square, triangle, sawtooth or noise), a pitch, a volume and one of 8 voices. Up to 4 start with each picture. To use a table of your own on the cartridge, write a function that returns it and name it in `Cargo.toml`:

```toml
[package.metadata.linterna]
snes_sounds = "sounds"
```

Without that, the cartridge has the table of `SoundTable::new()`.

## Saves

A game that implements `SaveGame` saves with `ctx.save_to(0)` and loads with `ctx.load_from(0)`, and the cartridge keeps the saves in its battery-backed memory. Nothing has to be turned on, and other games build as they are. All saves together can have up to 4 KiB, and a save is JSON, so keep the state small. One that does not fit is not written, and the game is not told. Both need room in memory for the text and the state at once. Each save has a checksum, and one that was damaged is not loaded. The old save is overwritten in place, so a console that loses power in that moment can lose it.

## Release settings

`cargo xtask release <game> --platform snes` needs only the `wasm32-unknown-unknown` Rust target (`rustup target add wasm32-unknown-unknown`); no external 65C816 assembler or C toolchain is required. Optional keys under `[package.metadata.linterna]` configure the cartridge header and build:

| Key | Default | Meaning |
|---|---|---|
| `snes_title` | Uppercase `display_name` (up to 21 ASCII chars) | 21-byte internal cartridge header title at `$00:FFC0..$00:FFD4` |
| `snes_region` | `"ntsc"` | Destination region code at `$00:FFD9`: `"ntsc"` (`$01` North America), `"jp"` (`$00` Super Famicom Japan), or `"pal"` (`$02` Europe). Only the code changes: a PAL console has 50 refreshes a second, so a game runs at five sixths of its speed there |
| `snes_game` | CamelCase of `<package>` | Rust path inside the game crate to the type implementing `Game` |
| `snes_features` | `[]` | Crate features to enable alongside `--no-default-features` |
| `snes_sounds` | none | Rust path inside the game crate to a function that returns its `SoundTable` |
| `snes_memory` | `64` | KiB of memory for the game: `64`, or `120`, which is slower |

## Current limits

- A game is a `#![no_std]` crate without floats in what it runs. 3D, shaders, lights, video, networking and store services are not there.
- 30 pictures a second, as measured above, for a game of the size of Star Knight.
- The program has up to 4 MiB of ROM. Star Knight takes 1 MiB.
- An access to memory outside the game's own, which safe Rust never makes, is not caught.
