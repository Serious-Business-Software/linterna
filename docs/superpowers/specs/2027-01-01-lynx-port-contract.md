# Atari Lynx port contract (LYNX)

Written before the code and kept true at every stage. `port_check.py` of the linterna-port-system skill reads the lists and the evidence table, so keep their shape.

## Facts

- Slug: lynx
- Route: translator
- Output file: `<name>-<version>-<build>.lnx` (64-byte Handy LNX header + raw cartridge blocks with our original 65SC02 boot block signed with the published 408-bit RSA key; owner approved 2027-01-02)
- Screen refresh: 59.90 Hz (Mikey Timer 0 backup = 158, Timer 2 backup = 104, 16 MHz master clock)
- Target frame rate: 30 fps (half of the 59.90 Hz screen refresh; 2 display refreshes per game tick)
- Estimated frame rate: 30 fps (VSync-locked 29.95 fps peak at 57.7% to 66.4% of 2-refresh budget; 45.1 to 51.9 fps compute-equivalent peak, 59.9 fps steady; full `game::Game` with `DrawList`+`alloc` misses at 6.8 to 11.7 fps)
- Measured frame rate: TBD
- Boot limit in seconds: 2.0 s

The target is the screen refresh, or an even part of it, and at least half of it. A lower one needs a line here starting "Owner approved:" with the date and the owner's words.

## Limits

Each with its source (a link or a manual's page) and where a game that goes over it is stopped.

| Limit | Value | Source | Enforced by |
| --- | --- | --- | --- |
| Processor and clock | GTE/CMD 65SC02 (inside Mikey) at up to 4 MHz (16 MHz master clock; 4 master ticks sequential DRAM, 5 ticks non-sequential; omits WDC/Rockwell `RMB`/`SMB`/`BBR`/`BBS`/`WAI`/`STP`, using Mikey `CPUSLEEP` `$FD91` instead) + Suzy 16 MHz sprite blitter and 16x16 math coprocessor | Epyx Atari Lynx Hardware Reference (Section 2, System Timing & Mikey/Suzy); Handy spec (K. Wilkins) | `crates/build_lynx/src/emu/` cycle-accurate master-tick counter |
| Cycles in one frame | 267,120 master ticks at 59.90 Hz (105 lines x 2,544 ticks/line); ~34,680 ticks used by Display DMA (plus interleaved DRAM refresh and I/O wait states modeled in Stage 1), leaving ~232,440 master ticks (~46,488 worst-case 5-tick 65SC02 cycles) per refresh, or ~464,880 available ticks per 30 fps game frame (534,240 total minus 69,360 for two DMA refreshes) | Epyx Lynx Hardware Reference (Mikey Timer 0 = 158, Timer 2 = 104, LCD DMA 80 B/line) | `crates/build_lynx/src/emu/` frame budget and `speed` test |
| Cycles and bytes in one blank period | 3 VBlank scanlines = 7,632 master ticks (~1,526 worst-case 65SC02 cycles) with Display DMA idle. Double-buffered DRAM lets Suzy render to the back buffer during active display; VBlank updates `DISPADR` (`$FD94-$FD95`, 2 B, hardware-latched at VBlank end) and palette (`$FDA0-$FDBF`, 32 B, mid-frame writes are hardware-legal for raster splits). Hardware faults: active-display front-buffer writes tear, and writes to Suzy registers while `SPRSYS` busy fail | Epyx Lynx Hardware Reference (Display DMA & Double Buffering) | `crates/build_lynx/src/emu/` enforces hardware faults (front-buffer/busy-Suzy writes) plus optional VBlank discipline check on `DISPADR`/palette |
| RAM, and what is left for the game | 64 KB (`$0000-$FFFF`) shared DRAM. Fixed layout: `$0000-$00FF` zero page (256 B), `$0100-$01FF` stack (256 B), `$C000-$DFDF` framebuffer 0 (8,160 B), `$E000-$FFDF` framebuffer 1 (8,160 B, under I/O `$FC00-$FDFF` and boot ROM `$FE00-$FFF7`; CPU never writes Framebuffer 1 directly while I/O is mapped, because only Suzy and Mikey DMA bypass `MAPCTL` `$FFF9` to access physical DRAM). Remaining 48,640 B (47.5 KB, `$0200-$BFFF`) holds code + native runtime (`$0200-$5FFF`, max 24,064 B / 23.5 KB: ~3,800 B native runtime + helpers, leaving ~20,264 B for translated game code), Wasm linear memory (`$6000-$9FFF`, max 16,384 B / 16 KB), and SCBs + resident sprites (`$A000-$BFFF`, max 8,192 B / 8 KB) | Epyx Lynx Hardware Reference (Memory Map & MAPCTL `$FFF9`) | `crates/build_lynx/src/fit.rs` rejects builds exceeding any RAM region with exact byte counts |
| Program size and banking | `.lnx` cartridge up to 512 KB standard (256 blocks x 2,048 B in Bank 0; up to 1 MB with 4,096 B blocks). CPU cannot execute from ROM directly; blocks stream through `RCART0` (`$FCB2`) via `SYSCTL1`/`IODAT`. Block 0 holds our original 65SC02 boot loader (1-byte block-count prefix `256 - n` + 51-byte RSA-encrypted blocks, 50 plaintext bytes each loaded at `$0200`, signed with the published 408-bit key approved 2027-01-02; zero Atari ROM code; whether the Mikey boot ROM checks more than the `$15` byte after decryption is unknown and unverified on the original boot ROM); resident code + data must fit in the 47.5 KB (48,640 B) RAM window, with extra sprite/level blocks streamed on demand | Handy `.lnx` specification (K. Wilkins); Epyx Lynx Hardware Reference (Cartridge I/O & Boot ROM) | `crates/build_lynx/src/fit.rs` enforces resident RAM and 512 KB ROM limits |
| Save memory | 128 B via 93C46 serial EEPROM (64 x 16-bit words, `.lnx` header byte `0x3C = 0x01`, bit-banged via `IODIR` `$FD8A`, `IODAT` `$FD8B`, `SYSCTL1` `$FD87`, and `RCART0` `$FCB2`). Double-buffered into two 64 B slots with magic, generation, and CRC-16 (max 56 B game save payload) | Atmel 93C46 datasheet; Lynx homebrew EEPROM convention (cc65 / Handy / Mednafen `.lnx` header) | `crates/build_lynx/src/fit.rs` and `crates/lynx/src/save.rs` reject payloads over 56 B |
| Screen size, tiles and layers | 160 x 102 pixels, 4 bpp linear framebuffer (80 B/line, 8,160 B/buffer). No hardware tilemap or scrolling layers; backgrounds and tiles are drawn as Suzy SCBs | Epyx Lynx Hardware Reference (LCD Display Format) | `crates/build_lynx/src/fit.rs` checks `Game::SCREEN` is 160 x 102 |
| Sprites, in all and on one line | No hardware sprite or per-scanline limit (Suzy blits a linked SCB chain to DRAM). Runtime cap: 64 active SCBs per frame (32 recommended for 60 fps, 64 within 30 fps budget) | Epyx Lynx Hardware Reference (Suzy Sprite Engine) | `crates/lynx/src/video.rs` caps at 64 SCBs and counts dropped sprites in report |
| Colours and palettes | 16 simultaneous colors from a 4,096-color 12-bit RGB444 palette (`$FDA0-$FDBF`); color index 0 is sprite transparency | Epyx Lynx Hardware Reference (Mikey Palette Registers `$FDA0-$FDBF`) | `crates/build_lynx/src/fit.rs` rejects art using more than 16 colors (15 opaque + transparent) |
| Sound channels | 4 independent Mikey channels (`$FD20-$FD3F`), each with 8-bit timer, 12-bit LFSR (square, integrate triangle, or noise), 8-bit signed volume/DAC, and Lynx II stereo panning (`$FD40-$FD44`, `$FD50`) | Epyx Lynx Hardware Reference (Mikey Audio Channels) | `crates/lynx/src/sound.rs` mixes to 4 channels and counts dropped voices |
| Players | 1 local player on the handheld (ComLynx serial UART `$FD8C-$FD8D` links 2 to 8 units over cable; local single-unit play only in v1) | Epyx Lynx Hardware Reference (Controls & ComLynx UART) | `crates/lynx/src/pad.rs` exposes player 0 only |

## Controls

Only what the machine has. One row for each button and for the direction pad or stick. All hardware bits are active high (`1` = pressed).

| Button | Hardware bit | `game::buttons` | Keyboard | Gamepad |
| --- | --- | --- | --- | --- |
| D-Pad Up | `JOYSTICK` (`$FCB0`) bit 7 (`$80`) | `axis[1] = +1` | `KeyW` | `DPadUp` |
| D-Pad Down | `JOYSTICK` (`$FCB0`) bit 6 (`$40`) | `axis[1] = -1` | `KeyS` | `DPadDown` |
| D-Pad Left | `JOYSTICK` (`$FCB0`) bit 5 (`$20`) | `axis[0] = -1` | `KeyA` | `DPadLeft` |
| D-Pad Right | `JOYSTICK` (`$FCB0`) bit 4 (`$10`) | `axis[0] = +1` | `KeyD` | `DPadRight` |
| A (Outer) | `JOYSTICK` (`$FCB0`) bit 0 (`$01`) | `buttons::ACTION` | `KeyJ` | `South` |
| B (Inner) | `JOYSTICK` (`$FCB0`) bit 1 (`$02`) | `buttons::SECONDARY` | `mouse:Right` | `West` |
| Option 1 | `JOYSTICK` (`$FCB0`) bit 3 (`$08`) | `buttons::INTERACT` | `KeyE` | `East` |
| Option 2 | `JOYSTICK` (`$FCB0`) bit 2 (`$04`) | `buttons::BACK` | `Backspace` | `Select` |
| Pause | `SWITCHES` (`$FCB1`) bit 0 (`$01`) | `buttons::START` | `Space` | `Start` |

Opposite D-pad directions held simultaneously cancel to `0` on that axis. Left-handed screen flip (Option 2 + Pause) is not triggered by the runtime in v1 so both buttons remain independently usable by games.

## What a game cannot do here

- Floating-point math (`f32`/`f64`): reachable float Wasm instructions fail the build and name the offending function.
- Per-frame heap allocation (`DrawList`, `String`, `Vec`, `serde_json` on the hot path): on a 4 MHz 65SC02 with 24,064 B code RAM, full `game::Game` + `DrawList` + `alloc` compiles to 121 KB of 65SC02 code and runs at 6.8 to 11.7 fps (see Speed estimate). Games targeting this machine use the shared zero-alloc small-game interface (shared with the NES port, added in its own step before Stage 2; desktop adapter bridges it to `game::Game` for captures and replays).
- Code larger than ~20,264 B of 65SC02 machine code (~1,300 Wasm operations of game logic after the ~3,800 B native runtime and math helpers in the 24,064 B code RAM window; for comparison, the compiled coin game uses 383 Wasm operations).
- More than 16 simultaneous colors (15 opaque + transparent index 0), alpha blending, lighting, shaders, render targets, 3D meshes, video playback, or `Game::ui` widgets.
- Unbounded RAM or heap allocation: resident code + native runtime (24,064 B / 23.5 KB), Wasm linear memory (16,384 B / 16 KB), and SCBs + resident sprites (8,192 B / 8 KB) must fit in the 48,640 B (47.5 KB) window at `$0200-$BFFF`.
- Saves larger than 56 bytes (the double-buffered payload capacity of a 128-byte 93C46 EEPROM).
- PCM WAV or Ogg Vorbis audio streaming (all audio uses Mikey's 4 LFSR synth channels).
- Local multiplayer (1 player per console; ComLynx cable networking is out of scope for v1).
- Unbounded recursion (fixed Wasm call/value stack depth limit enforced at runtime via trap vector).

## Speed estimate

### 1. Per-operation 65SC02 cost table (coalesced 3-address zero-page IR, including `i64` for `Fx` multiplication)

The AOT translator lowers Wasm stack operations into a **coalesced 3-address register IR** over zero-page static virtual registers (`$00-$7F` holds up to 32 x 32-bit or 16 x 64-bit slots), folding `local.get`, `local.set`, `local.tee`, and immediate `const` operands directly into ALU, branch, and memory emitters (matching `wasmi_ir`'s register-machine fuel model 1-to-1). Multiplication uses Suzy's unsigned 16x16 hardware multiplier (`$FC52-$FC55`) with a software sign wrapper (avoiding Suzy's signed-multiply `$8000` hardware quirk), and division uses Suzy's unsigned 32/16 divider when the divisor fits 16 bits, falling back to software restoring division for full 32-bit and 64-bit divisors (with explicit divide-by-zero traps, since Suzy hardware returns `$FFFFFFFF` + `MATH_WARNING` on zero). Master ticks use worst-case 5 ticks per 65SC02 CPU cycle (non-sequential DRAM).

| Coalesced 3-address IR operation | 65SC02 bytes | CPU cycles | Master ticks (x5) | Implementation |
| --- | --- | --- | --- | --- |
| `i32.const` (standalone move) | 12 | 16 | 80 | Immediate zero-page stores (0 when folded as ALU/cmp operand) |
| `local` copy (only on phi/move) | 12 | 24 | 120 | 4-byte zero-page copy (0 when folded into 3-address op) |
| `global.get` / `global.set` | 16 | 32 | 160 | 4-byte absolute load/store |
| `i32.add` / `i32.sub` (3-addr) | 25 | 38 | 190 | 4-byte zero-page `ADC`/`SBC` (src1, src2 -> dst directly) |
| `i32.and` / `i32.or` / `i32.xor` | 24 | 36 | 180 | 4-byte zero-page bitwise |
| `i32.cmp` / `i32.eqz` | 22 | 40 | 200 | 4-byte compare + flag store or fused branch |
| `i32.shift` / `i32.rot` | 16 | 48 | 240 | Inline byte/bit shift or `JSR` helper |
| `i32.mul` | 12 | 180 | 900 | `JSR` helper using unsigned Suzy 16x16 multiplier |
| `i32.div` / `i32.rem` (16-bit divisor) | 12 | 340 | 1,700 | `JSR` helper: explicit zero trap + unsigned Suzy 32/16 + sign |
| `i32.div` / `i32.rem` (32-bit divisor) | 12 | 2,240 | 11,200 | `JSR` 32-pass software restoring division (~70 cycles/pass) + zero trap |
| `i32.load` / `i32.store` | 24 | 56 / 60 | 280 / 300 | 16-bit address calc + `(zp),Y` transfer |
| `i64.const` (standalone move) | 24 | 32 | 160 | 8-byte zero-page immediate stores |
| `i64.load` / `i64.store` | 42 | 108 / 114 | 540 / 570 | 16-bit address calc + 8-byte `(zp),Y` transfer |
| `i64.add` / `i64.sub` | 49 | 74 | 370 | 8-byte zero-page `ADC`/`SBC` |
| `i64.and` / `i64.or` / `i64.xor` | 48 | 72 | 360 | 8-byte zero-page bitwise |
| `i64.cmp` / `i64.eqz` | 40 | 76 | 380 | 8-byte compare + flag store |
| `i64.shift` / `i64.rot` | 12 | 130 | 650 | `JSR` helper (used by `Fx` `>> 16` after `i64.mul`) |
| `i64.mul` (`Fx * Fx` 32x32->64 fast path) | 12 | 420 | 2,100 | `JSR` helper: 4 unsigned Suzy 16x16 products + sign wrapper when inputs are sign-extended `i32` |
| `i64.mul` (general 64x64->64) | 12 | 800 | 4,000 | `JSR` helper: 10 unsigned Suzy 16x16 partial products |
| `i64.div` / `i64.rem` | 12 | 8,640 | 43,200 | `JSR` 64-pass software restoring division (~135 cycles/pass: 16-byte shift + 8-byte trial sub) + zero trap |
| `i64.extend_i32_*` / `i32.wrap_i64` | 16 | 36 | 180 | Sign/zero extend high 4 bytes or truncate |
| `br` / `br_if` / `if` / `return` | 9 | 16 | 80 | Zero-page test + relative/absolute branch |
| `call` / `call_indirect` | 9 / 24 | 24 / 52 | 120 / 260 | `JSR` / table-indexed `JMP (abs,X)` |
| `memory.copy` / `memory.fill` | 12 | 180 | 900 | `JSR` page-loop helper (cost varies with length) |

### 2. Compiled-Wasm measurement and architecture comparison

Two real Rust games (same `pocket_coin`-sized gameplay: 160x102 arena, player with `Fx` Q16.16 `i64` fixed-point movement, coin pickup + PRNG respawn, patrolling hazard + stun, HUD score + countdown timer, sound events, and saves) were compiled to `wasm32-unknown-unknown` (`opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `--cfg=linterna_no_default_font`) in a throwaway spike (not committed) and measured with `wasmparser` (static code size) and register-based `wasmi_ir` fuel metering over 120 steady frames:

1. **Full `game::Game` + `DrawList` + `TickCtx` + `alloc` (`lynx_coin_wasm.wasm`)**:
   - Static: 79 functions, **7,930 non-meta Wasm ops** (plus 282,924 B static data). For reference, `pocket_coin` (PR 101, `opt-level = 3`) has 25,674 Wasm ops and ~26,000 fuel/frame.
   - Dynamic (120 frames): **6,121 avg / 10,996 max** coalesced `wasmi_ir` fuel/frame (**1,170 avg / 2,905 max** in `tick`; **4,951 avg** in `draw` + `DrawList -> SCB` due to per-frame `DrawList` and `String` heap allocations).
2. **Smaller zero-alloc game model (`lynx_coin_small_wasm.wasm`)** using `fixed::Fx` (`i64` multiply) and native host imports (`host_draw_sprite`, `host_draw_hud`, `host_play_sfx`, `host_save`, `host_load`):
   - Static: 3 functions, **383 non-meta Wasm ops**, 20 B static data, 1,321 B `.wasm`. Static uncoalesced upper bound is 5,939 B (~3,800 B after operand coalescing).
   - Dynamic (120 frames): **123 boot fuel**; **364 avg / 361 min / 757 max** coalesced `wasmi_ir` ops/frame (weighted cost ~205 master ticks/coalesced op including `Fx * Fx` 32x32->64 fast path and 16-bit-divisor `i32.divrem`; with an extra 1.3x safety margin for non-folded register moves: **473 avg / 984 max** ops/frame). The coin game uses no 32-bit-divisor or 64-bit divisions on the hot path, so the revised division costs do not change the verdict.

Comparison against Atari Lynx's **24,064 B (23.5 KB)** code+runtime RAM and **534,240 master ticks** per 30 fps frame (**464,880** available after 2x 34,680 Display DMA):

| Design option | Code + runtime size (vs 23.5 KB RAM) | Frame ticks (30 fps budget: 534,240) | Projected FPS | Verdict |
| --- | --- | --- | --- | --- |
| 1. Full `Game` + Resident 65SC02 AOT | 121.0 KB (`lynx_coin_wasm`) to ~398 KB (`pocket_coin`) | 1.37M avg / 2.34M max (`pocket_coin`: ~5.3M) | 6.8 to 11.7 fps (`pocket_coin`: ~3.0 fps) | **Fails RAM (5.1x over) and 30 fps** |
| 2. Full `Game` + Cartridge block overlays (2 KB `RCART0` paging) | Fits 512 KB ROM; 16 to 24 KB RAM cache | Same 1.37M to 2.34M + 153,600 ticks per 2 KB block load | 5.9 to 9.6 fps (`pocket_coin`: ~2.7 fps) | **Fails 30 fps (overlays add 33% frame/block)** |
| 3. Full `Game` + Compact bytecode VM (~2.2 B/op + 2.4 KB VM) | 19.4 KB (`lynx_coin_wasm`, fits); ~58.9 KB (`pocket_coin`, overflows) | 2.44M avg / 4.27M max (~375 ticks/op dispatch+exec) | 3.7 to 6.5 fps (`pocket_coin`: ~1.6 fps) | **Fails 30 fps by 4.6x to 18x** |
| 4a. **Smaller zero-alloc game model + Coalesced Resident 65SC02 AOT + Native runtime (Recommended)** | **9.5 KB** upper bound (5,939 B uncoalesced translated + 3,800 B native runtime & helpers; 14.0 KB free) | **192,940 to 215,285 avg** (1 refresh) / **308,185 to 354,720 max** (2 refreshes, 1.0x to 1.3x margin) | **30 fps VSync-locked** (57.7% to 66.4% of 2-refresh peak budget; 45.1 to 51.9 fps compute-equivalent peak, 59.9 fps steady) | **Passes RAM and 30 fps with 33.6% to 42.3% peak headroom** |
| 4b. Smaller zero-alloc game model + Compact bytecode VM + Native runtime | **5.8 KB** (842 B bytecode + 2.4 KB VM + 2.6 KB native runtime) | 289,500 avg / 436,875 max (1.0x); 521,700 max (1.3x) | 30 fps peak (81.8% to 97.7% of 2-refresh budget) | Tight on peak frames; only needed if a game exceeds ~1,300 Wasm ops |

### 3. Native vs translated work split (Option 4a)

- **Native 65SC02 (~3,800 B in cartridge kernel: ~2,600 B runtime + ~1,200 B math/memory helpers)**:
  - Input polling (`$FCB0`/`$FCB1`, opposite-direction cancel): ~60 CPU cycles (300 ticks).
  - SCB chain builder (160x102 background clear + 12 HUD glyphs + active sprites) and Suzy trigger: ~1,400 CPU cycles (7,000 ticks).
  - 4-channel Mikey LFSR audio engine (`$FD20-$FD50`): ~300 CPU cycles (1,500 ticks).
  - VBlank `DISPADR` (`$FD94-$FD95`) and palette (`$FDA0-$FDBF`) flip: ~120 CPU cycles (600 ticks).
  - 93C46 serial EEPROM double-buffered save driver (only on save/load).
  - Shared `i32`/`i64` mul/div/shift helpers (using unsigned Suzy 16x16 multiplier + software sign wrapper) and `memory.copy`/`fill`.
  - Total native runtime per frame: **~1,880 CPU cycles = 9,400 master ticks**.
- **Suzy 16 MHz hardware blit**: 160x102 clear (65,480 ticks) + 15x 8x8 sprites/HUD glyphs (8,760 ticks) = **74,240 master ticks** (20x 16x16 sprites: 100,200 ticks).
- **Mikey Display DMA**: **34,680 master ticks** per 59.90 Hz refresh (**69,360 ticks** per 30 fps frame). Interleaved DRAM refresh (~1 to 2% bus bandwidth) and I/O wait states will be counted directly in the Stage 1 emulator.
- **Translated from Wasm (Coalesced 3-address AOT 65SC02)**: game `init`, `tick`, and `draw` logic calling native host imports (`host_draw_sprite`, `host_draw_hud`, `host_play_sfx`, `host_save`, `host_load`). On `lynx_coin_small_wasm`, that is **364 avg / 757 max coalesced `wasmi_ir` ops** = **74,620 avg / 155,185 max master ticks** (96,965 avg / 201,720 max with 1.3x non-folded move margin).

## Shared code

- **Reused as-is**: `builders` (`Builder` trait, `GameInfo`, `Release`, `Need`, `Artifact`, `conformance`), `fixed` (`#![no_std]`), `game` (`#![no_std]`, `Game`, `Inputs`, `DrawList`, `buttons` for the desktop bridge), `wasmparser` (`=0.228.0`, already approved in the workspace gate), `wasmi` and `wat` (already approved dev-dependencies for Stage 3 oracle tests).
- **Shared small-game interface**: Do not create a Lynx-only game trait. The NES port (#138) requires the same zero-alloc small-game interface, so it will be designed and added once as a shared, console-neutral trait in its own step before Stage 2 of either port.
- **No external dependencies added**: no third-party BIOS ROM (`lynxboot.img`) or Atari boot code bytes are committed.
- **No other 65SC02 or Suzy/Mikey port exists** in `crates/` or open PRs (SNES uses 65C816, Game Boy uses SM83, SMS uses Z80, Intellivision uses CP1610). If a future 6502/65C02 port (such as NES or C64) lands after Stage 1, the 65SC02 core and Wasm-to-6502 emitter can be extracted into a shared crate in its own step.

## Decisions

### Decided

1. **Atari Lynx 408-bit RSA boot signing key (decided 2027-01-02, owner approved option (a))**: Embed the published 51-byte public modulus `N` (`e = 3`) and factored private exponent `d` in one small module of `crates/build_lynx` (with a comment explaining what they are and naming the public source) to sign our own original 65SC02 boot block by default.
   - Approval covers the key constants only: never add Atari's boot ROM (`lynxboot.img`) or any other Atari code.
   - Stage 1 tests verify that a signed boot block decrypts with the public key back to the original plaintext and that flipping any single byte fails verification.
   - **Unknown (boot ROM post-decryption check)**: Whether Atari's Mikey boot ROM tests more than the `$15` magic byte after RSA decryption (such as a second encrypted frame or accumulator value) is unknown; no primary source confirmed additional checks. Before docs claim cartridges boot on a real Lynx, a signed `.lnx` must be booted in an outside emulator running the original boot ROM; until then, docs must state it has not been tried on the original boot ROM.

### Open (before Stage 2)

2. **Shared zero-alloc small-game interface (shared with NES #138)**: Added in its own step before Stage 2 of either port, with a desktop adapter bridging to `game::Game` so desktop play, captures, and replays work unchanged.

## Steps

Stage 1 (`feat/lynx-s1`, Honest machine: `crates/build_lynx` emulator):

- **LYNX-s1-1**: Create `crates/build_lynx` skeleton with `Memory` bus (`$0000-$FFFF`, dirty-memory init with `FF`/`55`/seeded PRNG, separate physical-DRAM access for Suzy/DMA vs `MAPCTL` `$FFF9`-routed CPU register/ROM visibility). (~160 lines; first failing test: `crates/build_lynx/tests/dirty_memory.rs`; gate flag: `--allow-new-member build_lynx`)
- **LYNX-s1-2**: GTE/CMD 65SC02 CPU state, registers, flags, reset/IRQ/NMI/BRK vectors, and load/store/transfer/stack instructions with exact 65SC02 cycle counts and 4/5-tick DRAM timing. (~240 lines; first failing test: `crates/build_lynx/tests/cpu_load_store.rs`)
- **LYNX-s1-3**: GTE/CMD 65SC02 ALU, logic, shift, compare, inc/dec, and CMOS-specific instructions (`STZ`, `BRA`, `PHX`/`PLX`, `PHY`/`PLY`, `TRB`/`TSB`, `INA`/`DEA`, `JMP (abs,X)`, explicitly excluding WDC/Rockwell `RMB`/`SMB`/`BBR`/`BBS`/`WAI`/`STP`). (~260 lines; first failing test: `crates/build_lynx/tests/cpu_alu_cmos.rs`)
- **LYNX-s1-4**: GTE/CMD 65SC02 branches, jumps, subroutines, traps (`BRK`/IRQ/NMI following `$FFFE`/`$FFFA` vectors), and 65SC02 reference vector suite (WDC/GTE manual and Bruce Clark 65C02 BCD/CMOS fix vectors for the GTE/CMD 65SC02 opcode subset). (~220 lines; first failing test: `crates/build_lynx/tests/cpu_reference.rs`)
- **LYNX-s1-5**: Mikey timers (Timers 0-7, linked HCOUNT/VCOUNT), interrupt controller (`INTRST`/`INTSET`), DRAM refresh / I/O wait states, and master-tick timing verification. (~220 lines; first failing test: `crates/build_lynx/tests/mikey_timing.rs`)
- **LYNX-s1-6**: Mikey LCD Display DMA (160x102 4bpp framebuffer + 12-bit RGB444 palette `$FDA0-$FDBF`) and video-timing checks (hardware faults on active-display front-buffer writes + optional VBlank discipline check on `DISPADR`/palette). (~230 lines; first failing test: `crates/build_lynx/tests/video_timing.rs`)
- **LYNX-s1-7**: Suzy math coprocessor (unsigned 16x16 multiply, unsigned 32/16 divide with `$FFFFFFFF` + `MATH_WARNING` on zero, signed `$8000` quirk) and sprite engine (SCB chain traversal, literal/packed 4bpp blitting, scaling, transparency, CPU bus stall, busy-write error). (~270 lines; first failing test: `crates/build_lynx/tests/suzy_sprites.rs`)
- **LYNX-s1-8**: Suzy inputs (`JOYSTICK` `$FCB0`, `SWITCHES` `$FCB1`), cartridge block reader (`RCART0` `$FCB2`), RSA signing/verification key module (approved 2027-01-02) + clean-room Mikey boot loader HLE, Mikey 4-channel LFSR audio registers, and 93C46 serial EEPROM (`IODIR`/`IODAT`/`SYSCTL1`/`RCART0`), plus Stage 1 evidence updates. (~260 lines; first failing test: `crates/build_lynx/tests/cart_and_io.rs`)

Stage 1b (`feat/lynx-s1b`, stacked on `feat/lynx-s1`, hardware review fixes):

- **LYNX-s1-11**: Stop one-shot Mikey timers after underflow until `ctrl_a` bit 6 resets `timer_done`. (first failing test: `crates/build_lynx/tests/mikey_oneshot.rs`)
- **LYNX-s1-12**: Clear high byte on Suzy low-byte writes, wrap `hpos`/`vpos` subtraction, block/count math reads while busy, and charge `176 + 14 * divisor.leading_zeros()` ticks for division. (first failing test: `crates/build_lynx/tests/suzy_math_and_bounds.rs`)
- **LYNX-s1-13**: Track beam position across Suzy blits for mid-blit VBlank spillover tearing, count unsupported SCB features, and stop SCB chain on high-byte zero. (first failing test: `crates/build_lynx/tests/suzy_tearing_and_scb.rs`)
- **LYNX-s1-14**: Wire `SUZYBUSEN`/`SDONEACK`, yield bus on `CPUSLEEP` instead of auto-stalling on `SPRGO`, count `SPRGO` without `CPUSLEEP`, and advance Mikey timers by DRAM refresh ticks. (first failing test: `crates/build_lynx/tests/machine_sleep_and_timing.rs`)
- **LYNX-s1-15**: Wire 93C46 EEPROM `CS`/`CLK` to cartridge ripple counter `A7`/`A1` (`SYSCTL1` reset + `RCART0` read/write increment) per cc65 `libsrc/lynx/eeprom46.s`, and update `cart_and_io.rs`. (first failing test: `crates/build_lynx/tests/eeprom_cc65.rs`)
- **LYNX-s1-16**: Re-run `timing` and `video-timing` evidence checks, update port sheet measurements, and record the boot ROM post-decryption check as unknown. (documents only; `--no-test-reason "docs only"`)

## Evidence

| Id | Status | Test | Measured |
| --- | --- | --- | --- |
| `cpu-reference` | pass | `crates/build_lynx/tests/cpu_reference.rs::gte_65sc02_reference_vectors_and_cmos_fixes` | GTE/CMD 65SC02 verified against WDC/GTE manual & Bruce Clark 65C02 vectors (STZ abs, EOR/AND/ORA/STA, BCD $79+$01 V=1 / $99+$01 / $00-$01, JMP page fix, BRA, JSR/RTS) |
| `timing` | pass | `crates/build_lynx/tests/cart_and_io.rs::lynx_machine_full_frame_timing_and_suzy_blit_preserve_scanlines` | Re-run after Stage 1b fixes: 16-iter DEX/BNE loop takes 81 CPU cycles, 267,120 ticks/frame (59.90 Hz), 34,680 Display DMA ticks across 102 lines with Suzy blit, >4,000 DRAM refresh ticks; `cpu.master_ticks == mikey.total_ticks` verified in `machine_sleep_and_timing::refresh_takes_time_from_the_program` |
| `video-timing` | pass | `crates/build_lynx/tests/cart_and_io.rs::lynx_machine_video_timing_vblank_irq_and_cpusleep` | Re-run after Stage 1b fixes: active front-buffer write flagged (1 fault), back-buffer write clean, CPUSLEEP wakes on VBlank IRQ with 0 mid-frame DISPADR writes and VBlank-end latch; mid-VBlank Suzy spillover tearing verified in `suzy_tearing_and_scb::blit_that_starts_in_vblank_and_runs_past_it_tears` and `review_stage1b_fixes::blit_starting_late_in_vblank_flags_tearing` |
| `dirty-memory` | pass | `crates/build_lynx/tests/dirty_memory.rs::dirty_memory_patterns_initialize_all_64kb` | All 65,536 DRAM bytes verified initialized with 0xFF, 0x55, and SplitMix64 seeded PRNG (>60,000 nonzero bytes) |
| `trap-vector` | pass | `crates/build_lynx/tests/cpu_reference.rs::brk_irq_and_nmi_follow_program_vectors_and_clear_decimal` | BRK (7 cyc, B=1), hardware IRQ (7 cyc, B=0) via $FFFE-$FFFF and NMI (7 cyc) via $FFFA-$FFFB clear D, set I, and return via RTI (6 cyc); also verified end-to-end on LynxMachine |
| `thin-slice` | later |  |  |
| `speed` | later |  |  |
| `boot-time` | later |  |  |
| `same-answers` | later |  |  |
| `bank-edges` | later |  |  |
| `traps-stop` | later |  |  |
| `floats-refused` | later |  |  |
| `stack-limit` | later |  |  |
| `memory-limit` | later |  |  |
| `clean-start` | later |  |  |
| `video-budget` | later |  |  |
| `sprite-limits` | later |  |  |
| `controls` | later |  |  |
| `sound` | later |  |  |
| `saves` | later |  |  |
| `sample-game` | later |  |  |
| `release` | later |  |  |
| `outside-check` | later |  |  |
