# Atari 2600 port contract (ATARI2600)

Written before the code and kept true at every stage. `port_check.py` of the linterna-port-system skill reads the lists and the evidence table, so keep their shape.

> **Stage 0 verdict: DO NOT PROCEED as an unchanged `Game` port on a pure 6507 cartridge.** Measured from compiled WebAssembly games against a real `3E` cartridge board and exact NTSC TIA blanking cycles, an unchanged `game::Game` misses 29.96 fps by **15x to 17x** (~1.8 fps peak, 130,312 avg / 147,895 peak cycles vs 8,664 net free cycles) and overflows 32 KiB `3E` RAM by 4x. Even a stripped, zero-alloc `AtariGame` trait with `fixed::Fx` runs at ~15.4 fps peak, and removing `Fx` entirely still misses 29.96 fps at ~20.2 fps peak. See [Speed estimate](#speed-estimate) and [Open decisions](#open-decisions) for the numbers and options, including stopping the port.

## Facts

- Slug: atari2600
- Route: translator
- Output file: `<name>-<version>-<build>.a26` (headerless raw `3E` banked ROM image, multiple of 2,048 bytes, up to 480 KiB for Kroko Cart / Cuttle Cart 2 compatibility or 512 KiB max)
- Screen refresh: 59.92 Hz (NTSC TIA: 3.57954545 MHz crystal / 3 = 1,193,181.82 Hz MOS 6507 clock; 262 scanlines * 76 CPU cycles = 19,912 CPU cycles per refresh, 59.9227 Hz)
- Target frame rate: 29.96 fps (half refresh, 1 game step every 2 TV refreshes: 39,824 total CPU cycles, 10,184 raw blank cycles, 8,664 net free cycles after native TIA/RIOT/audio overhead)
- Estimated frame rate: 1.8 fps peak (2.0 fps avg) for an unchanged `game::Game` + `DrawList` + `alloc`; 15.4 fps peak (17.5 fps avg) for zero-alloc `AtariGame` with `Fx`; 20.2 fps peak (24.0 fps avg) for zero-alloc integer-only `AtariGame` (all miss 29.96 fps)
- Measured frame rate: TBD
- Boot limit in seconds: 2.0 s

The target is the screen refresh, or an even part of it, and at least half of it. A lower one needs a line here starting "Owner approved:" with the date and the owner's words.

## Limits

Each with its source (a link or a manual's page) and where a game that goes over it is stopped.

| Limit | Value | Source | Enforced by |
| --- | --- | --- | --- |
| Processor and clock | MOS 6507 (pin-reduced NMOS 6502: 13-bit address bus `A0..A12` = 8 KiB address space, no NMI pin, no IRQ pin, no `R/W` pin on cartridge slot; standard 6502 BCD mode present on `ADC`/`SBC` when `D=1`) at 1.19318182 MHz (NTSC colorburst crystal 3.57954545 MHz / 3; 3 TIA color clocks per CPU cycle) | Stella Programmer's Guide (Steve Wright, Dec 1979), Sec. 2 & 3; MOS 6507 datasheet | Cycle-accurate 6507 CPU emulator (if port proceeds) |
| Cycles in one frame | 19,912 CPU cycles per NTSC TV refresh (262 scanlines * 76 CPU cycles/line; 228 TIA color clocks/line = 68 HBlank + 160 visible). At 29.96 fps (1 step per 2 refreshes), 39,824 total CPU cycles, of which 29,184 cycles (2 * 192 * 76) are locked inside the racing-the-beam TIA picture kernels | Stella Programmer's Guide, Sec. 3 ("Television Frame") | Emulator 262-scanline TIA beam scheduler and `speed` test |
| Cycles and bytes in one blank period | Outside the 192-line visible picture and 3-line VSYNC (228 cyc): 37 VBlank scanlines (2,812 CPU cycles) + 30 Overscan scanlines (2,280 CPU cycles) = **5,092 raw CPU cycles per TV refresh** (**10,184 raw cycles** per step at 29.96 fps). Minus ~760 cycles/refresh of mandatory native work (VSYNC/RIOT `TIM64T`/`INTIM` sync ~150, `RESP0/1`/`RESM0/1`/`RESBL`/`HMOVE` horizontal positioning ~260, `SWCHA`/`SWCHB`/`INPT4`/`INPT5` input read ~90, 2-channel TIA audio tick ~140, cooperative yield context save/restore ~120) leaves **4,332 net free CPU cycles per refresh** (**8,664 net free cycles** per step at 29.96 fps). Active picture lines (192 * 76 = 14,592 cyc) have 0 cycles free for general game logic; TIA register writes take effect immediately on the current beam color clock and corrupt the display if timed late | Stella Programmer's Guide, Sec. 3, 5, 7, 8 | Emulator TIA color-clock timing check (`video-timing`) and `video-budget` test |
| RAM, and what is left for the game | **128 bytes internal RIOT RAM** (`$0080-$00FF`, mirrored at `$0180-$01FF` so the 6507 hardware stack shares the same 128 bytes as zero page): ~24 B hardware stack (`$E8-$FF`), ~32 B TIA kernel / RIOT / audio / bank-shadow state (`$80-$9F`), 4 B pinned Wasm `__stack_pointer` (`$A0-$A3`), leaving **68 B (`$A4-$E7`)** for static virtual registers (17 x 32-bit slots). Plus **32 KiB cartridge RAM** on a real `3E` board: 32 banks of 1 KiB each, paged one 1 KiB bank at a time into `$1000-$17FF` (`$1000-$13FF` read port, `$1400-$17FF` write port) by writing bank index `0..31` to `$3E`. Every cartridge RAM access unmaps the lower 2 KiB ROM window and must run from the fixed upper 2 KiB ROM bank (`$1800-$1FFF`). PR 127's `$3D` high-bank register and 544 KiB RAM do not exist on real `3E` hardware or in Stella | Stella emulator `src/emucore/Cart3E.hxx` (`https://github.com/stella-emu/stella/blob/master/src/emucore/Cart3E.hxx`); MOS 6532 RIOT datasheet | `fit.rs` rejects linear memory > 32,768 B (minus kernel/display staging buffers); translated accesses trap on out-of-range offsets |
| Program size and banking | **Real `3E` cartridge board** (Tigervision `3F` + 32 KiB RAM; Andrew Davie *Boulder Dash* / Kroko Cart / Cuttle Cart 2 / Harmony Cart / PlusCart / Stella `Cartridge3E`). The 4 KiB cartridge window (`$1000-$1FFF`) splits into two 2 KiB halves: `$1800-$1FFF` is **fixed** to the last 2 KiB bank of the ROM image (holds reset/BRK vectors at `$1FFC-$1FFF`, TIA display kernel, bank trampoline, and `3E` RAM load/store helpers); `$1000-$17FF` is **switchable** via writes to `$3F` (ROM bank `0..239` = **480 KiB** Kroko/CC2 safe limit, or `0..255` = **512 KiB** Stella max) or `$3E` (RAM bank `0..31` = **32 KiB**). No `$3D` hotspot exists | Stella emulator `src/emucore/Cart3E.hxx` (`https://github.com/stella-emu/stella/blob/master/src/emucore/Cart3E.hxx`) | `fit.rs` enforces <= 480 KiB ROM (240 x 2 KiB banks), fixed bank <= 2,048 B, and `3E`-only `$3E`/`$3F` banking |
| Save memory | **None** on a standard `3E` cartridge (`3E` RAM is volatile SRAM, not battery-backed). External AtariVox / SaveKey 32 KiB I2C EEPROM plugs into the right controller port, which displaces Player 2 | Stella `Cart3E.hxx`; AtariAge SaveKey / AtariVox specification | `saves` is `n/a` for `3E`; games using `SaveGame` fail or report unsupported in `fit.rs` |
| Screen size, tiles and layers | **160 x 192 visible NTSC pixels** (no framebuffer, no tilemap, no scrolling hardware). One 40-bit playfield (`PF0` 4 bits reversed + `PF1` 8 bits MSB-first + `PF2` 8 bits LSB-first = 20 bits per half, stretched 4 color clocks per bit; mirrored or repeated across left/right halves, or rewritten mid-scanline for 40-bit asymmetric playfield at the cost of 6 writes per scanline) | Stella Programmer's Guide, Sec. 4 & 5 | TIA scanline kernel and `fit.rs` |
| Sprites, in all and on one line | **5 hardware moveable objects total on any scanline**: Player 0 (`GRP0`, 8 px wide, 1x/2x/4x width or 2-3 copies via `NUSIZ0`), Player 1 (`GRP1`, 8 px wide, `NUSIZ1`), Missile 0 (`ENAM0`, 1/2/4/8 px, shares `COLUP0`), Missile 1 (`ENAM1`, 1/2/4/8 px, shares `COLUP1`), Ball (`ENABL`, 1/2/4/8 px, shares `COLUPF`). Vertical repositioning/reuse requires kernel cycles between bands | Stella Programmer's Guide, Sec. 6 & 7 | TIA kernel and `sprite-limits` report |
| Colours and palettes | **128 NTSC colors** (16 hues * 8 luminances, 7-bit register value `HHHHLLL0`). Only **4 color registers** active simultaneously on a scanline: `COLUBK` (background), `COLUPF` (playfield + ball), `COLUP0` (player 0 + missile 0), `COLUP1` (player 1 + missile 1) | Stella Programmer's Guide, Sec. 9 & TIA Color Chart | `palette.rs` quantization and TIA kernel |
| Sound channels | **2 mono TIA channels** (`AUDC0/1` 4-bit polynomial waveform distortion, `AUDF0/1` 5-bit frequency divider of ~30 kHz clock, `AUDV0/1` 4-bit volume 0..15). No PCM DAC or envelope hardware (envelopes run in CPU during VBlank/Overscan) | Stella Programmer's Guide, Sec. 10 ("Audio") | TIA audio driver in native kernel |
| Players | **2 players** via two DE-9 CX40 joystick ports (`SWCHA` + `INPT4`/`INPT5`) plus shared console front-panel switches (`SWCHB`) | Stella Programmer's Guide, Sec. 12 ("Input Ports") | `atari2600::pad` and emulator RIOT/TIA input registers |

## Controls

Only what the machine has. One row for each button and for the direction pad or stick. (All hardware bits below are active-low on real hardware except `LEFT/RIGHT DIFFICULTY` where `1` = A/Expert and `0` = B/Novice, and `TV TYPE` where `1` = Color and `0` = B&W.)

| Button | Hardware bit | `game::buttons` | Keyboard | Gamepad |
| --- | --- | --- | --- | --- |
| P1 Joystick Up / Down / Left / Right | `SWCHA` (`$0280`) bits 4 / 5 / 6 / 7 (active-low) | P1 `axis` (`+y` / `-y` / `-x` / `+x`) | `W`/`S`/`A`/`D` | Left Stick / D-Pad |
| P1 Fire | `INPT4` (`$0C`) bit 7 (active-low) | P1 `ACTION` | `Space` / `KeyF` | South |
| P2 Joystick Up / Down / Left / Right | `SWCHA` (`$0280`) bits 0 / 1 / 2 / 3 (active-low) | P2 `axis` (`+y` / `-y` / `-x` / `+x`) | `ArrowUp`/`ArrowDown`/`ArrowLeft`/`ArrowRight` | P2 Left Stick / D-Pad |
| P2 Fire | `INPT5` (`$0D`) bit 7 (active-low) | P2 `ACTION` | `Slash` | P2 South |
| Game Reset (console panel) | `SWCHB` (`$0282`) bit 0 (active-low) | P1 `START` | `Enter` | Start |
| Game Select (console panel) | `SWCHB` (`$0282`) bit 1 (active-low) | P1 `SECONDARY` | `Tab` | Select |
| Left / Right Difficulty A/B (console panel) | `SWCHB` (`$0282`) bits 6 / 7 (`1` = A/Expert, `0` = B/Novice) | Console switch state (no shared button bit needed; read via typed pad or config) | `F1` / `F2` (toggle) | Left / Right Bumper (toggle) |

Note: `SWCHB` bit 3 (`TV TYPE`, Color/B&W) is a hardware console toggle switch, not a gameplay button; if implemented, it switches the palette between NTSC color and monochrome luminance.

## What a game cannot do here

- **Run an unchanged `game::Game` at 30 steps a second.** Even with a coalesced 3-address zero-page 6507 AOT translator (far faster than PR 127's software-stack interpreter), a minimal `star_vault`-scale `game::Game` + `DrawList` + `alloc` needs 130,312 avg / 147,895 peak CPU cycles per step against only 8,664 net free cycles at 29.96 fps (~1.8 fps peak, a 15x to 17x shortfall) and requires 128 KiB of Wasm linear memory (4x the 32 KiB `3E` RAM limit).
- **Use `DrawList`, heap allocation, `TickCtx`/`Vec<Event>`, or arbitrary sprites/tiles.** There is no framebuffer, no tilemap, and only 5 moveable hardware objects per scanline (`P0`, `P1`, `M0`, `M1`, `BL`) plus a 40-bit playfield (`PF0/1/2`).
- **Use `fixed::Fx` freely at 29.96 fps.** Four `Fx` multiplies (`i64.mul`) per frame alone cost ~4,080 CPU cycles (~47% of the entire 8,664-cycle 29.96 fps budget).
- **Save progress on a standard `3E` cartridge.** `3E` RAM is volatile and not battery-backed.
- **Use floating point, 3D, lighting, shaders, or PCM audio.** The 6507 has no FPU and no hardware multiply/divide; TIA audio is 2 polynomial-counter channels.

## Speed estimate

One NTSC TV refresh is **19,912 CPU cycles** (262 scanlines * 76 CPU cycles/line at 1.19318182 MHz = 59.9227 Hz). The 192-line visible picture consumes **14,592 CPU cycles** racing the TIA beam (0 cycles free for general game logic), and VSYNC consumes **228 cycles** (3 lines). Outside the picture, **37 VBlank lines (2,812 cyc) + 30 Overscan lines (2,280 cyc) = 5,092 raw CPU cycles per TV refresh** (**10,184 raw cycles** per step at 29.96 fps).

Mandatory native housekeeping per TV refresh costs **~760 CPU cycles**:
- VSYNC + RIOT `TIM64T`/`INTIM` timer setup and `WSYNC` alignment: ~150 cycles
- Horizontal positioning (`RESP0/1`, `RESM0/1`, `RESBL`, divide-by-15 + `HMOVE`): ~260 cycles
- RIOT + TIA input poll (`SWCHA`, `SWCHB`, `INPT4`, `INPT5`, opposite-direction cancel): ~90 cycles
- 2-channel TIA polynomial audio envelope tick (`AUDC/F/V0..1`): ~140 cycles
- Cooperative yield context save/restore across VBlank and Overscan: ~120 cycles

That leaves **4,332 net free CPU cycles per TV refresh**, or **8,664 net free CPU cycles per step at 29.96 fps** (half refresh).

### 1. Audited MOS 6507 + `3E` cartridge cost model (coalesced 3-address zero-page IR)

Compared to the NES (Ricoh 2A03 + MMC3 with 256 B dedicated zero page, 16 KiB fixed ROM, and permanently mapped `$6000-$7FFF` PRG-RAM), the Atari 2600 + `3E` has two extra structural penalties:
1. **Bank-switched RAM with split read/write ports**: `3E` cartridge RAM shares `$1000-$17FF` with switchable ROM (`$1000-$13FF` read, `$1400-$17FF` write). Every Wasm linear memory load/store from a switchable ROM bank must call a helper in the fixed 2 KiB bank (`$1800-$1FFF`), bounds-check against 32 KiB, write the RAM bank to `$3E`, read at `$1000+off` or write at `$1400+off` (handling 1 KiB bank crossings), and restore the caller's ROM bank via `$3F` before returning (~128 cyc load, ~134 cyc store).
2. **2 KiB fixed bank**: `$1800-$1FFF` is only 2,048 bytes and must hold the 192-line TIA kernel, positioning, RIOT/audio, bank trampoline, and RAM load/store helpers. It cannot also hold a 2 KiB quarter-square multiply table, so `i32.mul`/`i64.mul`/`div` helpers live in a switchable math ROM bank (+30 cyc bank-switch trampoline overhead).
3. **68 B virtual register budget**: RIOT RAM (`$80-$FF`, 128 B) is shared with the 6507 hardware stack (`$E8-$FF`), kernel state (`$80-$9F`), and the pinned 4 B Wasm `__stack_pointer` (`$A0-$A3`), leaving 68 B (17 x 32-bit slots). Both ZP-colored (best case, 0 spills on leaf/non-recursive calls) and conservative spilling (spilling live ZP slots to `3E` RAM) are reported below.

| Wasm opcode class | 6507 code bytes | 6507 + `3E` CPU cycles | Implementation |
| --- | --- | --- | --- |
| `local.get` / `local.set` / `local.tee` | 6 avg (16 standalone) | 10 avg (24 standalone) | ~60% folded into 3-addr ZP operand; standalone 4-byte `LDA zp; STA zp` x4 = 16 B, 24 cyc |
| `global.get` / `global.set` | 16 (ZP) / 9 (`3E` RAM) | 24 (ZP; 28 modeled) / 128 to 134 (`3E` RAM) | Pinned `__stack_pointer` in RIOT ZP (`$A0-$A3`, 4B `LDA zp; STA zp`); any additional mutable global in `3E` RAM needs a `$3E`/`$3F` bank-switched helper (spike used 28 cyc, only Variant A has `global.*`) |
| `i32.const` | 6 avg (16 standalone) | 8 avg (20 standalone) | ~60% folded as immediate; standalone 4-byte `LDA #imm; STA zp` x4 = 16 B, 20 cyc |
| `i32.load*` / `i32.store*` | 9 / 9 | 128 / 134 | Fixed-ROM (`$1800-$1FFF`) helper: bounds check <= 32 KiB + `STA $3E` + 4B read (`$1000+`) or write (`$1400+`) + `STA $3F` restore |
| `i32.add` / `i32.sub` | 25 | 38 | 4-byte zero-page `ADC`/`SBC` |
| `i32.and` / `i32.or` / `i32.xor` / bit | 24 | 36 | 4-byte zero-page `AND`/`ORA`/`EOR` |
| `i32.cmp` / `i32.eqz` | 22 | 40 | 4-byte zero-page compare + flag/branch |
| `i32.shift` / `i32.rot` | 12 | 48 | Inline byte/bit shift or fixed-ROM helper |
| `i32.mul` | 9 | 645 | Switchable math-bank quarter-square 32x32->32 helper (+30 cyc `3E` bank switch) |
| `i32.div` / `i32.rem` | 9 | 900 | Switchable math-bank 32-bit restoring division + explicit zero trap |
| `i64.const` | 16 avg (32 standalone) | 24 avg (40 standalone) | 8-byte zero-page immediate store (partially folded) |
| `i64.load*` / `i64.store*` | 9 / 9 | 192 / 198 | Fixed-ROM `3E` bank-switched 8-byte load/store helper |
| `i64.add` / `i64.sub` | 49 | 74 | 8-byte zero-page `ADC`/`SBC` |
| `i64.and` / `i64.or` / `i64.xor` | 48 | 72 | 8-byte zero-page bitwise |
| `i64.cmp` / `i64.eqz` | 40 | 76 | 8-byte zero-page compare |
| `i64.shift` / `i64.rot` | 9 | 170 | Math-bank 64-bit shift helper (used by `Fx::mul >> 16`) |
| `i64.mul` (`Fx` 32x32->64) | 9 | 1,020 | Math-bank quarter-square 32x32->64 helper + runtime hi32 check (+30 cyc bank switch) |
| `i64.div` / `i64.rem` | 9 | 2,450 | Math-bank 64-bit restoring division + explicit zero trap |
| `i64.extend_i32_*` / `i32.wrap_i64` | 16 | 36 | Sign/zero extend high 4 bytes or truncate |
| `br` / `br_if` / `if` / `return` / `select` | 9 | 16 | Zero-page test + branch |
| `call` (ZP-colored / spilling) | 12 / 16 | 56 / 196 | Depth guard + `3E` 2 KiB bank trampoline; spilling saves/restores ~2 live `i32` slots to `3E` RAM |
| `memory.copy` / `memory.fill` | 9 | 260 | Fixed-ROM `3E` bank-switched bounds-checked copy/fill loop |

### 2. Compiled game measurements (throwaway spike, 120 frames, not committed)

Three `#![no_std]` Rust variants of a `star_vault`-scale Atari 2600 arcade game (player ship with acceleration/drag, plasma shot `M0`, patrolling drone `P1`, enemy hazard `M1`, energy core `BL` with PRNG respawn, two barrier rectangles, collision, score/shields, and sound events) were compiled against `crates/fixed` and `crates/game` (`--no-default-features --target wasm32-unknown-unknown`, `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `RUSTFLAGS="--cfg=linterna_no_default_font -C link-arg=-zstack-size=1024"`). Basic-block instrumentation via `wasm-encoder` counted exact dynamic opcodes per class over 120 active gameplay frames, alongside eager-compiled `wasmi` fuel (`CompilationMode::Eager`).

| Architecture (compiled `wasm32-unknown-unknown`) | Static ops / data / est. 6507 code | 120f dynamic ops & eager `wasmi` fuel | Translated 6507 + `3E` cycles (colored / spilling) | Verdict vs 29.96 fps (8,664 net cyc) & 32 KiB `3E` RAM |
| --- | --- | --- | --- | --- |
| **A. Unchanged `game::Game` + `DrawList` + `alloc`** (`mode_game.wasm`, before TIA `DrawList` projection) | 2,991 ops / 208 B data + 64 KiB heap (2 pages = 128 KiB) / 29,355 B code (9.81 B/op) | 3,039.0 avg / 3,525 max raw ops; 4,500.7 avg / 5,080 max fuel | **130,312 avg / 147,895 peak** (colored); **136,425 avg / 155,315 peak** (spilling) | **FAIL (15x to 17x too slow, 4x over RAM)**: 1,504% avg / 1,707% peak of budget -> **1.8 fps peak / 2.0 fps avg** (needs 31 to 35 TV refreshes/step) |
| **B. Zero-alloc `AtariGame` + `fixed::Fx` + direct TIA host calls** (`mode_direct_fx.wasm`, 0 heap via trapping allocator) | 593 ops / 76 B data (fits 32 KiB `3E` RAM) / 5,942 B code (10.02 B/op) | 303.0 avg / 359 max raw ops; 522.0 avg / 536 max fuel | **14,830 avg / 16,906 peak** (colored); **15,892 avg / 18,166 peak** (spilling) | **FAIL (1.7x to 2.0x too slow)**: 171.2% avg / 195.1% peak of budget -> **15.4 fps peak / 17.5 fps avg** (needs 4 TV refreshes/step) |
| **C. Zero-alloc `AtariGame` integer-only (no `Fx`/`i64.mul`) + direct TIA host calls** (`mode_direct_int.wasm`, 0 heap via trapping allocator) | 579 ops / 76 B data (fits 32 KiB `3E` RAM) / 5,718 B code (9.88 B/op) | 281.3 avg / 345 max raw ops; 503.6 avg / 522 max fuel | **10,805 avg / 12,830 peak** (colored); **11,848 avg / 14,090 peak** (spilling) | **FAIL (1.25x to 1.48x too slow)**: 124.7% avg / 148.1% peak of budget -> **20.2 fps peak / 24.0 fps avg** (needs 3 TV refreshes/step) |

- **Per-class breakdown of Variant A (`mode_game.wasm`, avg/frame, colored)**: 1,105.14 `local.*` (11,051 cyc), 50.37 `global.*` (1,410 cyc), 572.91 `i32.const` (4,583 cyc), 179.63 `i32.load*` (22,993 cyc), 168.82 `i32.store*` (22,623 cyc), 330.04 `i32.add/sub` (12,542 cyc), 27.24 `i32.bit` (981 cyc), 134.59 `i32.cmp` (5,384 cyc), 41.79 `i32.shift` (2,006 cyc), 8.24 `i32.mul` (5,316 cyc), 8.59 `i32.div/rem` (7,732 cyc), 59.16 `i64.const` (1,420 cyc), 9.66 `i64.load*` (1,854 cyc), 57.31 `i64.store*` (11,347 cyc), 1.34 `i64.bit` (97 cyc), 8.43 `i64.shift` (1,434 cyc), 7.07 `i64.mul` (7,208 cyc), 25.39 `i64.conv` (914 cyc), 184.15 `branch/ctrl` (2,946 cyc), 43.67 `call` (2,445 cyc), 15.48 `memory.copy/fill` (4,026 cyc).
- **Per-class breakdown of Variant B (`mode_direct_fx.wasm`, avg/frame, colored)**: 67.42 `local.*` (674 cyc), 83.92 `i32.const` (671 cyc), 31.28 `i32.load*` (4,004 cyc), 8.93 `i32.store*` (1,197 cyc), 20.57 `i32.add/sub` (782 cyc), 7.78 `i32.bit` (280 cyc), 20.37 `i32.cmp` (815 cyc), 7.62 `i32.shift` (366 cyc), 8.00 `i64.const` (192 cyc), 4.00 `i64.shift` (680 cyc), 4.00 `i64.mul` (4,080 cyc), 8.00 `i64.conv` (288 cyc), 23.52 `branch/ctrl` (376 cyc), 7.58 `call` (425 cyc). Just 4 `Fx` multiplies (4,080 cyc) plus `3E` RAM loads/stores (5,201 cyc) already exceed the entire 8,664-cycle 29.96 fps budget.
- **Per-class breakdown of Variant C (`mode_direct_int.wasm`, avg/frame, colored)**: 69.24 `local.*` (692 cyc), 84.05 `i32.const` (672 cyc), 30.82 `i32.load*` (3,945 cyc), 8.93 `i32.store*` (1,197 cyc), 21.72 `i32.add/sub` (825 cyc), 7.47 `i32.bit` (269 cyc), 19.43 `i32.cmp` (777 cyc), 7.44 `i32.shift` (357 cyc), 2.00 `i32.mul` (1,290 cyc), 22.73 `branch/ctrl` (364 cyc), 7.45 `call` (417 cyc).
- **Scale comparison**:
  - PR 127's software-stack translator measured **~8,150 TV refreshes per step (136 seconds/step, ~0.007 fps)** on `star_vault`. Replacing its software stack with a coalesced 3-address ZP 6507 translator improves an unchanged `Game` by ~250x to **~1.8 fps peak**, which is still **15x to 17x too slow** for 29.96 fps.
  - A full `pocket_coin`-scale `game::Game` (~26,000 `wasmi` fuel/frame, 25,674 static Wasm ops) is ~5.8x heavier than Variant A (4,501 fuel/frame), which would exceed **750,000 cycles/step (~0.35 fps)** and ~246 KiB of 6507 code (~51.2% of the 480 KiB `3E` ROM limit).
  - Note on pacing: the headline fps figures (`1.8 / 2.0`, `15.4 / 17.5`, `20.2 / 24.0` fps) are continuous throughput (`59.9227 * 4,332 / cycles`); lockstep integer TV-refresh pacing (`59.9227 / ceil(cycles / 4,332)`) quantizes peak rates to **1.71 fps** (35 refreshes), **14.98 fps** (4 refreshes), and **19.97 fps** (3 refreshes).
- **Boot (`spike_init`)**: Variant A: 1,085 ops / 72,040 cycles (~17 TV refreshes = 0.28 s). Variants B & C: 132 ops / 7,404 cycles (~2 TV refreshes = 0.03 s). All are well under the 2.0 s boot limit; runtime frame budget is the blocker, not boot time.

### 3. Native vs translated work split

- **Native 6507 fixed bank (`$1800-$1FFF`, 2,048 B) + math helper ROM bank (2,048 B)**:
  - Power-on RIOT/TIA clear, `3E` RAM initialization (without assuming zeroed power-on RAM).
  - Locked 262-scanline NTSC racing-the-beam TIA kernel (3 VSYNC + 37 VBlank + 192 active lines + 30 Overscan) with `TIM64T`/`INTIM` timing and divide-by-15 `RESP*`/`HMOVE` positioning.
  - RIOT + TIA joystick/switch polling (`SWCHA`, `SWCHB`, `INPT4`, `INPT5`), 2-channel TIA audio envelope driver (`AUDC/F/V0..1`), `3E` RAM load/store helpers, and 2 KiB bank-switch trampoline.
- **Translated from Wasm (`3E` switchable 2 KiB ROM banks `$1000-$17FF`)**:
  - Game `init` and per-step `tick`/`draw` logic calling native TIA host imports (`set_p0`, `set_p1`, `set_m0`, `set_m1`, `set_bl`, `set_score`, `sfx`).

## Shared code

- **Reused from `develop`**: `builders` (`Builder` trait, `GameInfo`, `Release`, `Need`, `Artifact`, `conformance`), `fixed` and `game` (`#![no_std]` with `default-features = false`), and approved workspace dependencies `wasmparser`, `wasmi`, `wat` (dev-only), `anyhow`, `serde`. Zero new external dependencies and zero third-party BIOS/ROM bytes.
- **Other 6502-family ports**: No 6502 crate is merged on `develop` yet (PR #138 NES Stage 0 and PR #124 Lynx Stage 0 are open). If Atari 2600 proceeded on the `translator` route alongside another 6502-family port, the NMOS 6502 CPU core (with BCD flag configurable for 6507 vs 2A03) and coalesced Wasm-to-6502 emitter would be extracted into one shared crate rather than duplicated.

## Open decisions

The compiled-game measurements confirm that **an unchanged `game::Game` cannot run on the Atari 2600 at 30 steps a second** (~1.8 fps peak on a real `3E` board), and even heavily stripped zero-alloc Rust->Wasm games miss 29.96 fps (~15.4 fps peak with `Fx`, ~20.2 fps peak integer-only). Four options for the owner:

1. **Stop the Atari 2600 port (Recommended).** Close PR #127 and do not build Stage 1+. The 1.193 MHz 6507 spends 73.3% of every TV refresh racing the TIA beam (14,592 of 19,912 cycles), shares 128 B of internal RAM with the hardware stack, and has no permanently mapped cartridge RAM on a `3E` board. Stopping after Stage 0 saves 10,000+ lines of code on hardware that cannot run Linterna's `Game` model at 30 fps.
2. **Pivot to a real ARM-assisted Atari 2600 cartridge (`CDFJ` / `CDFJ+` on Melody / Harmony Encore / PlusCart) via the `adapter` route.** Real commercial Atari 2600 homebrew cartridges include a 70 MHz 32-bit ARM7TDMI (`thumbv4t-none-eabi`) coprocessor with 32 to 512 KiB Flash and 8 to 32 KiB SRAM, emulated natively by Stella 6.7+. The 6507 runs a small fast-fetch TIA kernel while native compiled Rust runs on the ARM during VBlank/Overscan (~300,000 ARM cycles per refresh, ~70x more compute than the 6507, with no Wasm translator). Caveats: requires `RUSTC_BOOTSTRAP=1 -Z build-std=core,alloc` for `thumbv4t-none-eabi`, Stella for external tests, and still needs a zero-alloc `AtariGame` trait (not full `DrawList`) to fit in 8 to 32 KiB SRAM.
3. **Owner approves 14.98 fps (1/4 refresh, 17,328 net cycles/step) AND a zero-alloc `AtariGame` trait on `3E`.** With an explicit `Owner approved:` line for 14.98 fps, Variant C (integer-only `AtariGame`, no `Fx`) fits at 10,805 avg / 12,830 peak cycles (74.0% peak), and Variant B (`AtariGame` + `Fx`) is borderline at 14,830 avg / 16,906 peak cycles (97.6% peak). An unchanged `game::Game` still fails by 8.5x even at 14.98 fps.
4. **Switch to `3E+` (4 x 1 KiB ROM / 512 B RAM segments) with hot state pinned in RIOT zero page + 14.98 fps.** Keeping one 512 B RAM segment mapped alongside two 1 KiB ROM segments eliminates the `$3E`/`$3F` switch on each load/store (~35 cyc saved/access, ~1,400 cyc/frame on Variant C -> ~9,400 avg / ~11,400 peak cycles), which still misses 29.96 fps (8,664 cyc) and still requires a custom zero-alloc integer-only `AtariGame` model rather than `game::Game`.

## Steps

**Held pending owner review of Stage 0.** No port code is written until the owner chooses among Options 1 to 4 above.

If Option 1 (stop the port) is chosen, this sheet is the final record and no further stages run. If Option 2 (`CDFJ` ARM `adapter`) is chosen, this sheet will be updated to `Route: adapter` with a `thumbv4t-none-eabi` build spike before Stage 1. Only if Option 3 (`3E` at owner-approved 14.98 fps with zero-alloc `AtariGame`) is chosen would Stage 1 begin:

1. `[ATARI2600-s1-1]` Create `crates/build_atari2600` (`--allow-new-member build_atari2600`) with MOS 6507 CPU state, 13-bit bus trait, cycle counter, and dirty-memory RAM init (`FF`, `55`, seeded PRNG) (~170 lines). First failing test: `crates/build_atari2600/tests/dirty_memory.rs`.
2. `[ATARI2600-s1-2]` Implement 6507 addressing modes and load/store/transfer/stack opcodes (~250 lines). First failing test: `crates/build_atari2600/tests/cpu_load_store.rs`.
3. `[ATARI2600-s1-3]` Implement 6507 ALU (including standard NMOS BCD `ADC`/`SBC` when `D=1`), logic, compare, shift, and inc/dec opcodes (~260 lines). First failing test: `crates/build_atari2600/tests/cpu_alu_bcd.rs`.
4. `[ATARI2600-s1-4]` Implement branches, jumps (`JMP (ind)` page-wrap bug), `JSR`/`RTS`, and `BRK`/RESET vectors (`$1FFC-$1FFF`) (~220 lines). First failing test: `crates/build_atari2600/tests/cpu_control_and_traps.rs`.
5. `[ATARI2600-s1-5]` Verify 6507 CPU against external `SingleStepTests/65x02` per-instruction test vectors (`cpu-reference`, ~140 lines). First failing test: `crates/build_atari2600/tests/cpu_reference.rs`.
6. `[ATARI2600-s1-6]` Implement real `3E` cartridge banking (`$3F` ROM, `$3E` 32 x 1 KiB RAM with `$1000-$13FF` read / `$1400-$17FF` write, fixed `$1800-$1FFF`, rejecting `$3D` and >32 KiB RAM) and 6532 RIOT (`128 B` RAM, `SWCHA`/`SWCHB`, `TIM1T..T1024T`) (~260 lines). First failing test: `crates/build_atari2600/tests/cart_3e_and_riot.rs`.
7. `[ATARI2600-s1-7]` Implement NTSC TIA color-clock beam (`VSYNC`, `VBLANK`, `WSYNC`, `RESP*`/`HMOVE`, `PF0..2`, `GRP0..1`, `ENAM0..1`, `ENABL`, `COLU*`, `AUD*`) and Stage 1 evidence (`timing`, `video-timing`, `dirty-memory`, `trap-vector`) (~280 lines). First failing test: `crates/build_atari2600/tests/tia_beam_timing.rs`.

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
