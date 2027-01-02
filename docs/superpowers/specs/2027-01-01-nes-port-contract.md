# NES / Family Computer (Famicom) port contract (NES)

Written before the code and kept true at every stage. `port_check.py` of the linterna-port-system skill reads the lists and the evidence table, so keep their shape.

## Facts

- Slug: nes
- Route: translator
- Output file: `<name>-<version>-<build>.nes` (iNES 2.0 header, Mapper 4 / Nintendo MMC3 TxROM with 8 KiB battery-backed PRG-RAM, PRG-ROM + CHR-ROM)
- Screen refresh: 60.10 Hz (NTSC Ricoh 2C02 PPU: 1,789,772.5 Hz CPU clock / 29,780.5 CPU cycles per frame, 60.0988 Hz)
- Target frame rate: 30.05 fps (half refresh, 1 game tick every 2 PPU frames, 59,561 CPU cycles)
- Estimated frame rate: 30.05 fps avg (15,461 to 16,528 CPU cycles, 72.3% to 74.0% headroom vs 59,561-cycle target) and 30.05 fps peak event frame (28,844 to 31,532 CPU cycles, 47.1% to 51.6% headroom) on a compiled zero-alloc `pocket_coin`-scale `NesGame` bridged to `game::Game` on desktop
- Measured frame rate: TBD
- Boot limit in seconds: 2.0 s

The target is the screen refresh, or an even part of it, and at least half of it. A lower one needs a line here starting "Owner approved:" with the date and the owner's words.

## Limits

Each with its source (a link or a manual's page) and where a game that goes over it is stopped.

| Limit | Value | Source | Enforced by |
| --- | --- | --- | --- |
| Processor and clock | Ricoh 2A03 (NTSC): NMOS 6502 core without BCD (`ADC`/`SBC` ignore the `D` flag; `SED`/`CLD` still toggle bit 3 of `P`) at 1.7897725 MHz (21.477272 MHz master clock / 12; PPU runs at 5.369318 MHz, 3 PPU dots per CPU cycle) | NESdev Wiki: CPU (`https://www.nesdev.org/wiki/CPU`), Clock rate (`https://www.nesdev.org/wiki/Cycle_reference_chart`) | `crates/build_nes/src/emu/` cycle-accurate 2A03 CPU + PPU dot scheduler |
| Cycles in one frame | 29,780.5 CPU cycles per NTSC PPU frame (262 scanlines * 341 PPU dots = 89,342 dots on even frames, 89,341 on odd frames with rendering enabled; 60.0988 Hz). At 30.05 fps (1 tick per 2 PPU frames), 59,561 CPU cycles per game tick | NESdev Wiki: PPU frame timing (`https://www.nesdev.org/wiki/PPU_frame_timing`) | Emulator frame scheduler and `speed` test |
| Cycles and bytes in one blank period | 20 VBlank scanlines (scanlines 241..260) = 2,273.33 CPU cycles. OAM DMA (`$4014`) copies 256 bytes (all 64 sprites) in 513 CPU cycles (514 on odd cycles). After OAM DMA and NMI/scroll/palette setup (~260 cycles), ~1,500 cycles remain for `$2006`/`$2007` nametable/attribute/palette updates (~140 to 180 bytes with an unrolled loop). Writes to `$2003` (OAMADDR), `$2004` (OAMDATA), `$2006` (PPUADDR), or `$2007` (PPUDATA) during active rendering (scanlines 0..239 and pre-render 261 when `$2001` bits 3 or 4 are set) corrupt PPU state and are rejected/counted | NESdev Wiki: PPU rendering (`https://www.nesdev.org/wiki/PPU_rendering`), PPU OAM (`https://www.nesdev.org/wiki/PPU_OAM`) | Emulator VBlank timing check (`video-timing`) and `video-budget` test |
| RAM, and what is left for the game | 2 KiB internal CPU RAM (`$0000-$07FF`, mirrored to `$1FFF`): `$0000-$00FF` zero page (128 B static virtual registers + 128 B kernel scratch/pointers/MMC3 `$8000` shadow), `$0100-$01FF` 6502 hardware stack (256 B), `$0200-$02FF` OAM DMA shadow buffer (256 B), `$0300-$03FF` VBlank nametable/palette update queue (256 B), `$0400-$07FF` native runtime state (1,024 B: APU state, input, call-frame spill stack). Plus 8 KiB cartridge PRG-RAM (`$6000-$7FFF`, MMC3 TKROM): 7 KiB (`$6000-$7BFF`, 7,168 B) for Wasm linear memory (stack + static data + game state) and 1 KiB (`$7C00-$7FFF`, 1,024 B) reserved for double-buffered battery-backed saves (written directly to the inactive slot without an internal RAM staging buffer). Boot initializes `$6000-$7BFF` from dirty power-on RAM without touching `$7C00-$7FFF` | NESdev Wiki: CPU memory map (`https://www.nesdev.org/wiki/CPU_memory_map`), MMC3 (`https://www.nesdev.org/wiki/MMC3`) | `crates/build_nes/src/fit.rs` rejects Wasm linear memory/static footprint > 7,168 B; translated memory accesses trap on out-of-range offsets >= 7,168 |
| Program size and banking | MMC3 (iNES 2.0 Mapper 4, Nintendo TxROM): up to 512 KiB PRG-ROM (64 x 8 KiB banks) and up to 256 KiB CHR-ROM (256 x 1 KiB banks). `$E000-$FFFF` (8 KiB) is fixed to the last bank (native kernel, NMI/IRQ/RESET vectors, trampoline, PPU/APU/pad/save drivers), `$C000-$DFFF` (8 KiB) is fixed to the second-to-last bank (2 KiB quarter-square multiply tables + `i32`/`i64` math and memory helpers), and `$8000-$9FFF` (R6) + `$A000-$BFFF` (R7) are two switchable 8 KiB windows for translated game code and constant data. All MMC3 `$8000`/`$8001` writes keep an `$8000` bank-select shadow byte and restore it at NMI exit to prevent NMI bank-switch races. CHR-ROM uses 2x 2 KiB + 4x 1 KiB switchable windows into PPU `$0000-$1FFF` (512 active 8x8 2bpp tiles) | NESdev Wiki: MMC3 (`https://www.nesdev.org/wiki/MMC3`), NES 2.0 (`https://www.nesdev.org/wiki/NES_2.0`) | `crates/build_nes/src/fit.rs` rejects PRG-ROM > 512 KiB or CHR-ROM > 256 KiB with exact byte and bank counts |
| Save memory | 1 KiB battery-backed region (`$7C00-$7FFF`) inside the 8 KiB MMC3 battery-backed PRG-RAM (iNES 2.0 header byte 6 bit 1 = battery, byte 10 = `0x70`). Double-buffered into two 512 B slots, each carrying magic, generation counter, payload length, and CRC-32 (max 496 B save payload per slot). Saves write payload and checksum into the inactive slot first and commit the magic/generation header last, so a power cut mid-save leaves the previous valid slot intact and torn/empty saves are refused | NESdev Wiki: MMC3 PRG-RAM protect (`$A001`), NES 2.0 header (`https://www.nesdev.org/wiki/NES_2.0`) | `crates/nes` save store and `crates/build_nes/src/fit.rs` reject save payloads > 496 B |
| Screen size, tiles and layers | 256x240 pixels (32x30 tiles of 8x8 pixels; NTSC overscan crops ~8 px top and bottom to 256x224, so safe HUD area is Y=8..231). 1 background nametable layer (2 KiB internal CIRAM = two 32x30 nametables with MMC3 `$A000` H/V mirroring and fine X/Y scroll) + 1 hardware sprite layer. 256 active background 8x8 2bpp tiles + 256 active sprite 8x8 2bpp tiles (switchable via MMC3 CHR banks) | NESdev Wiki: PPU nametables (`https://www.nesdev.org/wiki/PPU_nametables`), Overscan (`https://www.nesdev.org/wiki/Overscan`) | `crates/build_nes/src/fit.rs` rejects atlases exceeding 256 BG or 256 sprite tiles per bank |
| Sprites, in all and on one line | 64 sprites total in OAM (8x8 or 8x16 mode, 4 bytes/sprite); hardware limit of 8 sprites per scanline (9th+ sprite on a scanline is dropped by the PPU and sets PPUSTATUS `$2002` bit 5 overflow) | NESdev Wiki: PPU sprite evaluation (`https://www.nesdev.org/wiki/PPU_sprite_evaluation`) | Runtime reports dropped sprites > 64; emulator enforces 8-per-scanline hardware drop and overflow flag (`sprite-limits`) |
| Colours and palettes | 54 usable colors from the 64-entry 6-bit NTSC master palette (`$00-$3F`, with duplicate blacks/mirrors). 8 sub-palettes (4 background + 4 sprite), each 3 colors + 1 shared universal backdrop color (`$3F00`) = max 25 colors on screen at once. Background palette assignment is per 16x16 pixel (2x2 tile) attribute block | NESdev Wiki: PPU palettes (`https://www.nesdev.org/wiki/PPU_palettes`) | `crates/build_nes/src/fit.rs` rejects assets needing > 4 BG or > 4 sprite 3-color sub-palettes |
| Sound channels | 5 hardware channels in Ricoh 2A03 APU (mono output): 2 Pulse channels (4 duty cycles: 12.5%, 25%, 50%, 75%, sweep + envelope), 1 Triangle channel (fixed volume), 1 Noise channel (15-bit LFSR, short/long mode), 1 DMC channel (1-bit delta PCM from `$C000-$FFFF`, steals up to 4 CPU cycles per DMA fetch) | NESdev Wiki: APU (`https://www.nesdev.org/wiki/APU`) | `crates/nes` audio table and emulator APU register checks (`sound`) |
| Players | 2 standard players (NES Control Deck / AV Famicom: `$4016` Controller 1, `$4017` Controller 2; 8 buttons per player). Polling checks `(port & 0x03) != 0` so both hardwired controllers (bit 0) and Famicom DA-15 expansion controllers (bit 1) work. Note: original 1983 Famicom Controller 2 lacks Start/Select and has a microphone bit on `$4016` bit 2; games targeting original Famicom 2P should not require P2 Start/Select | NESdev Wiki: Standard controller (`https://www.nesdev.org/wiki/Standard_controller`) | `crates/nes/src/pad.rs` and `controls` test |

## Controls

Standard NES / Famicom 8-button controller, read serially from `$4016` (Player 1) and `$4017` (Player 2) after writing `1` then `0` to `$4016` (OR-ing bits 0 and 1 to support both NES/Famicom hardwired pads and Famicom DA-15 expansion pads). Bit order is the hardware shift-register read order (read 0 through read 7). Opposite directions pressed together (`Up+Down` or `Left+Right`) are cancelled to `0` by the runtime and emulator.

No new engine button bits are required in `crates/game/src/input.rs`. Because `crates/runtime/src/bindings.rs` leaves keyboard keys unbound by default for P1 `secondary`, P2 `secondary`, and P2 `back`, Stage 4 binds three free keys (`KeyK`, `Period`, `Comma`, verified unused in `DEFAULT_CONFIG_JSON`) via `nes::pad::action_map()` (or in `runtime::bindings` if approved) so every NES button for both players works out of the box on keyboard and gamepad.

| Button | Hardware bit | `game::buttons` | Keyboard | Gamepad |
| --- | --- | --- | --- | --- |
| P1 A | `$4016` read 0 (bit 0/1) | `ACTION` | `KeyJ`, `ShiftLeft`, `ShiftRight` | P1 `South` |
| P1 B | `$4016` read 1 (bit 0/1) | `SECONDARY` | `KeyK` (via `nes::pad::action_map()`) | P1 `West` |
| P1 Select | `$4016` read 2 (bit 0/1) | `BACK` | `Backspace` | P1 `Select` |
| P1 Start | `$4016` read 3 (bit 0/1) | `START` | `Space` | P1 `Start` |
| P1 D-Pad Up / Down / Left / Right | `$4016` reads 4..7 (bit 0/1) | `axis` (`[±1, ±1]`) | `KeyW` / `KeyS` / `KeyA` / `KeyD` | P1 `DPadUp` / `DPadDown` / `DPadLeft` / `DPadRight` |
| P2 A | `$4017` read 0 (bit 0/1) | `ACTION` (player 2) | `Slash` | P2 `South` |
| P2 B | `$4017` read 1 (bit 0/1) | `SECONDARY` (player 2) | `Period` (via `nes::pad::action_map()`) | P2 `West` |
| P2 Select | `$4017` read 2 (bit 0/1) | `BACK` (player 2) | `Comma` (via `nes::pad::action_map()`) | P2 `Select` |
| P2 Start | `$4017` read 3 (bit 0/1) | `START` (player 2) | `Enter`, `NumpadEnter` | P2 `Start` |
| P2 D-Pad Up / Down / Left / Right | `$4017` reads 4..7 (bit 0/1) | `axis` (player 2) | `ArrowUp` / `ArrowDown` / `ArrowLeft` / `ArrowRight` | P2 `DPadUp` / `DPadDown` / `DPadLeft` / `DPadRight` |

## What a game cannot do here

- **No floating point**: any reachable `f32`/`f64` Wasm operation fails the build at Stage 3 and names the function (`floats-refused`).
- **No heap allocation (`alloc` / `dlmalloc` / `memory.grow`) or `DrawList` projection on the NES**: `DrawList` + `alloc` + default font data exceeds 7 KiB PRG-RAM by 40x and misses 30.05 fps (measured 77,570 to 80,597 cycles/frame, 22.1 to 23.0 fps). Even `game::Game::tick` with a 512 B fixed bump arena for `TickCtx`'s `Vec<Event>` leaves only 4.0% to 11.1% peak headroom on a simple coin collector. NES games implement a zero-allocation `NesGame` trait (using `fixed::Fx` and direct NES host imports for sprites, background tiles, HUD, scroll, APU, and saves, verified with a trapping allocator) bridged to `game::Game` on desktop for captures, replays, and tests (see Open decisions).
- **No 3D, shaders, lighting, alpha blending, scaled/rotated sprites, or arbitrary TTF text**: PPU hardware supports 8x8/8x16 2bpp indexed sprites (H/V flip only) and a single 32x30 tile background layer with 16x16 attribute palette blocks.
- **No > 7,168 B linear memory or > 496 B save payloads**: enforced by `fit.rs` with exact byte counts.
- **No > 64 sprites total or > 8 sprites per scanline**: OAM holds 64 sprites; hardware drops the 9th+ sprite on any scanline.
- **No > 180 bytes of nametable/palette updates per VBlank** (on top of the 256-byte OAM DMA): larger updates must be spread across frames or use CHR-ROM bank switching.
- **No online netplay, mouse/touch, crank, or compressed Ogg/WAV audio**: sound uses the 5-channel 2A03 APU (Pulse x2, Triangle, Noise, optional 1-bit DMC).
- **No PAL 2A07 (50 Hz) timing or Famicom expansion audio (VRC6/N163/FDS) in v1**: targets standard NTSC 2A03 + MMC3 (Mapper 4) cartridges, which run on both NTSC NES and Famicom consoles.

## Speed estimate

One NTSC PPU frame is **29,780.5 CPU cycles** (1,789,772.5 Hz / 60.0988 Hz). At the target frame rate of **30.05 fps** (half refresh, 1 game tick every 2 PPU frames), one game frame has a budget of **59,561 CPU cycles**, with **2,273 CPU cycles** per VBlank window (514 cycles OAM DMA + ~260 cycles NMI/scroll/palette + ~1,500 cycles for dirty nametable/palette writes).

### 1. Audited Ricoh 2A03 NMOS 6502 cost model (coalesced 3-address zero-page IR)

The AOT translator lowers Wasm stack operations into a **coalesced 3-address register IR** over zero-page static virtual registers (`$00-$7F`, 128 bytes = 32 x 32-bit or 16 x 64-bit slots), folding ~60% of `local.get`/`local.set`/`local.tee` and `i32.const` operands directly into ALU, compare, and helper calls. To keep PRG-ROM compact while pricing every bounds check honestly, memory loads/stores, multiplies, divides, and 64-bit shifts call fixed-ROM (`$C000-$DFFF`) helpers using a **3-register A/X/Y ZP-slot calling convention** (`LDA #zp_a; LDX #zp_b; LDY #zp_dst; JSR helper` = 9 bytes, 6-cycle setup, avoiding an 80-cycle inline-arg stack trampoline). Multiplication uses a **2 KiB quarter-square lookup table** in `$C000-$DFFF` (`a * b = ((a+b)^2 - (a-b)^2) / 4`, ~35 cycles per 8x8->16 product); `i64.mul` performs a ~30-cycle runtime high-32-bit sign-extension check to dispatch `Fx` 32x32->64 (~990 cycles total) vs full 64x64->64 (~2,240 cycles). Non-recursive functions use interprocedural ZP slot coloring (0 spills on call); recursive and indirect calls spill live ZP slots to the software call-frame stack in `$0400-$07FF` (both colored and conservative-spill totals are reported below).

| Wasm opcode class | 6502 code bytes | 2A03 CPU cycles | Implementation |
| --- | --- | --- | --- |
| `local.get` / `local.set` / `local.tee` | 6 avg (16 standalone) | 10 avg (24 standalone) | ~60% folded into 3-addr ZP operand; standalone 4-byte `LDA zp; STA zp` x4 = 16 B, 24 cyc |
| `global.get` / `global.set` | 20 | 28 | 4-byte `LDA abs; STA zp` x4 (or reverse) |
| `i32.const` | 6 avg (16 standalone) | 8 avg (20 standalone) | ~60% folded as immediate; standalone 4-byte `LDA #imm; STA zp` x4 = 16 B, 20 cyc |
| `i32.load` / `i32.store` (8/16/32) | 9 / 9 | 94 / 98 | A/X/Y + fixed-ROM `JSR` helper: upper-16 zero check + `offset + width <= $1C00` + `+$6000` + 4B `(zp),Y` |
| `i32.add` / `i32.sub` | 25 | 38 | 4-byte zero-page `ADC`/`SBC` |
| `i32.and` / `i32.or` / `i32.xor` / bit | 24 | 36 | 4-byte zero-page `AND`/`ORA`/`EOR` |
| `i32.cmp` / `i32.eqz` | 22 | 40 | 4-byte zero-page compare + flag/branch |
| `i32.shift` / `i32.rot` | 12 | 48 | Inline byte/bit shift or fixed-ROM `JSR` helper |
| `i32.mul` | 9 | 615 | A/X/Y + fixed-ROM `JSR` 32x32->32 quarter-square multiply helper |
| `i32.div` / `i32.rem` | 9 | 870 | A/X/Y + fixed-ROM `JSR` 32-bit restoring division + explicit zero trap |
| `i64.const` | 16 avg (32 standalone) | 24 avg (40 standalone) | 8-byte zero-page immediate store (partially folded) |
| `i64.load` / `i64.store` | 9 | 152 | A/X/Y + fixed-ROM `JSR` helper: upper-16 zero check + bounds check + 8B `(zp),Y` |
| `i64.add` / `i64.sub` | 49 | 74 | 8-byte zero-page `ADC`/`SBC` |
| `i64.and` / `i64.or` / `i64.xor` | 48 | 72 | 8-byte zero-page bitwise |
| `i64.cmp` / `i64.eqz` | 40 | 76 | 8-byte zero-page compare |
| `i64.shift` / `i64.rot` | 9 | 140 | A/X/Y + fixed-ROM `JSR` helper (used by `Fx::mul >> 16`) |
| `i64.mul` (`Fx` 32x32->64 / full 64x64) | 9 | 990 / 2,240 | A/X/Y + fixed-ROM `JSR` quarter-square helper + runtime hi32 check (2 KiB ROM table) |
| `i64.div` / `i64.rem` | 9 | 2,420 | A/X/Y + fixed-ROM `JSR` 64-bit restoring division + explicit zero trap |
| `i64.extend_i32_*` / `i32.wrap_i64` | 16 | 36 | Sign/zero extend high 4 bytes or truncate |
| `br` / `br_if` / `if` / `return` / `select` | 9 | 16 | Zero-page test + branch |
| `call` (ZP-colored / spilling) | 12 / 16 | 48 / 160 | Depth guard + `JSR`/`RTS` (+36 cross-bank MMC3 trampoline); spilling adds ~2 live `i32` ZP saves/restores |
| `memory.copy` / `memory.fill` | 9 | 200 | A/X/Y + fixed-ROM `JSR` bounds-checked page copy/fill loop |

### 2. Compiled real-game spike (`pocket_coin`-scale) and architecture comparison

Three compiled variants of a throwaway `#![no_std]` Rust `pocket_coin`-scale game (not committed: 256x240 arena, `fixed::Fx` Q16.16 acceleration and friction exercising 4 `i64.mul` per tick, coin pickup with PRNG respawn, patrolling hazard + stun, round timer, audio events, `"COIN 00  T30"` dirty HUD updates, 8 active sprites, and save trigger) were compiled against `crates/fixed` and `crates/game` (`--no-default-features --target wasm32-unknown-unknown`, `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `-C link-arg=-zstack-size=1024 --cfg=linterna_no_default_font`). Basic-block instrumentation via `wasm-encoder` counted exact executed raw Wasm opcodes per class over 120 frames, alongside eager-compiled `wasmi` fuel (`CompilationMode::Eager`, avoiding lazy first-call JIT fuel inflation). Native 6502 kernel + hardware overhead is **2,004 cycles/frame** (OAM DMA 514 + NMI/scroll/palette 260 + 8-sprite OAM builder 380 + dirty HUD nametable queue 240 + 5-channel APU driver 420 + 2P `$4016`/`$4017` controller poll 190).

| Architecture | Static ops / data / 6502 code | 120f dynamic ops & eager `wasmi` fuel | Total 2A03 cycles (ZP-colored / spilling) | Verdict vs 30.05 fps (59,561 cyc) & 7 KiB RAM |
| --- | --- | --- | --- | --- |
| **A. Zero-alloc `NesGame` trait + direct host calls (`nes_step_direct`, Recommended)** | 541 ops / 68 B data / 5,317 B code (9.83 B/op) + 6,144 B kernel = 11.2 KiB PRG-ROM; 0 heap alloc (proven via trapping allocator) | 298.5 avg / 645 max raw ops; 483.1 avg / 753 max fuel (peak f7) | **15,461 avg / 28,844 max** (colored); **16,528 avg / 31,532 max** (spilling) | **PASS**: 47.1% to 51.6% peak headroom; fits 7 KiB RAM and 512 KiB PRG-ROM (scaled to 25,674 ops: ~258 KiB = 50.4%) |
| B. `game::Game::tick` + 512 B fixed bump arena + direct host calls (`nes_step_game_direct`) | 1,835 ops / 168 B data / 17,495 B code (9.53 B/op) + 6,144 B kernel = 23.1 KiB PRG-ROM | 423.1 avg / 1,207 max raw ops; 816.1 avg / 1,795 max fuel (peak f7) | 19,803 avg / 52,950 max (colored); 20,883 avg / 57,206 max (spilling) | **TIGHT**: only 4.0% to 11.1% peak headroom because `TickCtx`/`Vec<Event>`/`Inputs` burns ~25k cycles on event frames |
| C. Full `game::Game` + `DrawList` + `alloc` (`nes_step_drawlist`) | 1,629 ops / 282,096 B data (5 Wasm pages = 320 KiB) / 16,322 B code | 2,058.3 avg / 2,159 max raw ops; 2,854.5 avg / 2,909 max fuel | 77,570 avg / 82,236 max (colored); 80,597 avg / 85,596 max (spilling) | **FAIL**: exceeds 7 KiB PRG-RAM by 40x and misses 30.05 fps (130.2% to 143.7% of budget, ~21.7 to 23.0 fps) |

- **Per-class breakdown of Option A (`nes_step_direct`, avg over 120 frames, ZP-colored)**: 67.42 `local.get/set` (674 cyc), 3.00 `global.get/set` (84 cyc), 92.53 `i32.const` (740 cyc), 25.63 `i32.load` (2,410 cyc), 7.96 `i32.store` (780 cyc), 26.83 `i32.add/sub` (1,020 cyc), 4.33 `i32.bit` (156 cyc), 10.72 `i32.cmp` (429 cyc), 9.16 `i32.shift` (440 cyc), 0.08 `i32.mul` (51 cyc), 1.10 `i32.div/rem` (957 cyc), 8.00 `i64.const` (192 cyc), 4.00 `i64.shift` (560 cyc), 4.00 `i64.mul` (3,960 cyc), 8.00 `i64.conv` (288 cyc), 16.23 `branch/ctrl` (260 cyc), 9.53 `call` (457 cyc).
- **Boot (`nes_init`)**: 32 raw ops, **1,676 CPU cycles** (0.0009 s) + 2-frame PPU warmup (~0.033 s) = **~0.034 s** (well under 2.0 s limit).

### 3. Native vs translated work split (Option A)

- **Native 6502 fixed kernel (`$C000-$FFFF`, ~6,144 B)**:
  - Power-on PPU 2-frame warmup, MMC3 init (`$8000` shadow + PRG/CHR setup), `$6000-$7BFF` linear-memory zeroing (preserving `$7C00-$7FFF` saves).
  - VBlank NMI handler: OAM DMA (`$4014`), dirty nametable/palette queue flush (`$2006`/`$2007`), scroll reset (`$2005`/`$2000`), `$8000` shadow restore, frame counter.
  - Sprite OAM shadow builder (`$0200-$02FF`), dirty HUD nametable queue (`$0300-$03FF`), 2P serial controller poller (`$4016`/`$4017` OR-ing bits 0..1 with opposite-direction cancel), 5-channel 2A03 APU driver (`$4000-$4015`), double-buffered CRC-32 save driver writing directly to the inactive `$7C00-$7FFF` slot.
  - Shared `i32`/`i64` math and bounds-checked memory helpers (with 2 KiB quarter-square table), `memory.copy`/`fill`, and MMC3 R6/R7 cross-bank call trampoline.
- **Translated from Wasm (MMC3 switchable 8 KiB PRG banks `$8000-$BFFF`)**:
  - Zero-alloc `NesGame::init`, `NesGame::tick`, and `NesGame::draw` logic (`fixed::Fx` Q16.16 math, collision, PRNG, timers, state) calling direct NES host imports (`nes_sprite_clear`, `nes_sprite_push`, `nes_bg_tile`, `nes_hud_write`, `nes_scroll`, `nes_apu_event`, `nes_save`, `nes_load`).

## Shared code

- **Reused from `develop`**: `builders` (`Builder` trait, `GameInfo`, `Release`, `Need`, `Artifact`, `conformance`), `fixed` and `game` (`#![no_std]` with `default-features = false`, for the desktop `Game` bridge), and approved workspace dependencies `wasmparser`, `wasmi`, `wat` (dev-only), `anyhow`, `serde`. Zero new external dependencies and zero third-party BIOS/ROM bytes.
- **Other 6502-family ports**: No 6502 crate is merged on `develop` yet. Open PR #127 (`feat/atari2600-export`, MOS 6507 with BCD) and PR #124 (`feat/lynx-s0`, GTE/CMD 65SC02 Stage 0) are unmerged. When a second 6502-family port merges, the NMOS 6502 CPU core (configurable for 2A03 no-BCD vs standard BCD) and Wasm-to-6502 coalesced emitter will be extracted into one shared crate in its own step rather than duplicated.

## Open decisions

1. **Zero-alloc `NesGame` trait bridged to `game::Game` on desktop (Option A, Recommended)**: Full `game::Game` + `DrawList` + `alloc` fails both 7 KiB PRG-RAM (by 40x) and 30.05 fps (130.2% to 143.7% of budget). `game::Game::tick` with a 512 B fixed bump arena (Option B) leaves only 4.0% to 11.1% peak headroom on a simple coin collector. Recommended: Option A (a zero-alloc `NesGame` trait in `crates/nes` proven with a trapping allocator, keeping 47.1% to 51.6% peak headroom at 30.05 fps, with a thin desktop adapter implementing `game::Game` over the same `NesGame` so desktop play, captures, and replays work unchanged).
2. **Default keyboard bindings for P1 B (`KeyK`), P2 B (`Period`), and P2 Select (`Comma`)**: `crates/runtime/src/bindings.rs` leaves those three keyboard bindings empty by default. Stage 4 will provide them in `nes::pad::action_map()` for desktop NES games unless the owner prefers adding them directly to `crates/runtime/src/bindings.rs`.

## Steps

Stage 1 (Honest machine: `crates/build_nes` cycle-accurate NTSC NES emulator) is split into two pull requests of at most 10 commits each, every step under 300 engine source lines:

### Stage 1a (`feat/nes-s1a`, Ricoh 2A03 6502 CPU + external instruction reference vectors)
1. `[NES-s1-1]` Create `crates/build_nes` (`--allow-new-member build_nes`) with 2A03 CPU registers, flags, `Bus` trait, cycle counter, and dirty-memory RAM init (`FF`, `55`, seeded PRNG) (~170 lines). First failing test: `crates/build_nes/tests/dirty_memory.rs`.
2. `[NES-s1-2]` Implement 6502 addressing modes (zero page, indexed, indirect, page-cross cycle penalties) and load/store/transfer/stack opcodes (~250 lines). First failing test: `crates/build_nes/tests/cpu_load_store.rs`.
3. `[NES-s1-3]` Implement 2A03 ALU (`ADC`/`SBC` ignoring `D` flag), logic, bit, compare, shift/rotate, and inc/dec opcodes (~260 lines). First failing test: `crates/build_nes/tests/cpu_alu_no_bcd.rs`.
4. `[NES-s1-4]` Implement 6502 branches (taken/page-cross cycles), jumps (`JMP (ind)` page-wrap bug), `JSR`/`RTS`, and `BRK`/IRQ/NMI/RESET vectors (`$FFFA-$FFFF`) (~220 lines). First failing test: `crates/build_nes/tests/cpu_control_and_traps.rs`.
5. `[NES-s1-5]` Verify 2A03 CPU against checked-in external `SingleStepTests/nes6502` Ricoh 2A03 per-instruction test vectors (binary-only `ADC`/`SBC` with `D=1`; `cpu-reference`, ~140 lines fixture + test). First failing test: `crates/build_nes/tests/cpu_reference.rs`.

### Stage 1b (`feat/nes-s1b`, Ricoh 2C02 PPU, MMC3 Mapper 4, 2A03 APU/IO, and Stage 1 evidence)
1. `[NES-s1-6]` Implement iNES 2.0 ROM loader and MMC3 (Mapper 4) PRG/CHR banking, mirroring (`$A000`), PRG-RAM protect (`$A001`), and scanline IRQ counter (`$C000-$E001`) (~240 lines). First failing test: `crates/build_nes/tests/mmc3_mapper.rs`.
2. `[NES-s1-7]` Implement 2C02 PPU registers (`$2000-$2007`), VRAM/CIRAM/palette RAM, 262-line * 341-dot frame timing, NMI on scanline 241, OAM DMA (`$4014`, 513/514 cycles), and active-display `$2003`/`$2004`/`$2006`/`$2007` write corruption/counting (`video-timing`, ~270 lines). First failing test: `crates/build_nes/tests/ppu_video_timing.rs`.
3. `[NES-s1-8]` Implement 2C02 PPU background nametable + attribute rendering and 64-sprite / 8-per-scanline OAM rendering with sprite-0 hit and overflow flag (`$2002`) (~270 lines). First failing test: `crates/build_nes/tests/ppu_render_256x240.rs`.
4. `[NES-s1-9]` Implement 2A03 APU registers (`$4000-$4015`: Pulse x2, Triangle, Noise, DMC), 2P serial controller ports (`$4016`/`$4017`, bits 0 and 1), and full machine step loop (~240 lines). First failing test: `crates/build_nes/tests/apu_and_controllers.rs`.
5. `[NES-s1-10]` Add Stage 1 evidence tests (`timing`, `video-timing`, `dirty-memory`, `trap-vector`) and update the NES port contract (~120 lines). First failing test: `crates/build_nes/tests/stage1_evidence.rs`.

## Evidence

| Id | Status | Test | Measured |
| --- | --- | --- | --- |
| `cpu-reference` | later |  |  |
| `timing` | later |  |  |
| `video-timing` | later |  |  |
| `dirty-memory` | later |  |  |
| `trap-vector` | later |  |  |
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
