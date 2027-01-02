# Palm OS port contract (PALMOS)

Written before the code and kept true at every stage. `port_check.py` of the linterna-port-system skill reads the lists and the evidence table, so keep their shape.

## Facts

- Slug: palmos
- Route: translator
- Output file: `<name>-<version>-<build>.prc` (Palm Resource Database, Motorola 68000 code resources)
- Screen refresh: 60 Hz
- Target frame rate: 30 fps
- Estimated frame rate: 52.5 fps (`palm_coin` 30 Hz peak steady frame; ~34.9 fps for 60 Hz `pocket_coin` running 2 ticks + 1 draw per 30 fps frame at `opt-level = "s"`, ~56 fps at `opt-level = "3"`)
- Measured frame rate: TBD
- Boot limit in seconds: 1.0 s

The target is the screen refresh, or an even part of it, and at least half of it. A lower one needs a line here starting "Owner approved:" with the date and the owner's words.

Route decision: Nightly is not needed; Rust 1.95.0 can build `core` and `alloc` for `m68k-unknown-none-elf`. `translator` is still the right route for now because the compiler itself crashes on `geom3d` and `sha2` in a release build for `m68k-unknown-none-elf`, and `game` depends on `geom3d` (verified by the owner on 2027-01-01).

Hardware baseline: Classic 68K Palm OS 3.5 and 4.x on Motorola MC68EZ328 (DragonBall EZ) at 16.580608 MHz with at least 2 MiB RAM / 128 KiB dynamic heap (Palm V, Palm Vx, Palm IIIx, Palm IIIxe, Palm m105 class). Using Palm OS APIs (`WinScreenLock`/`WinScreenUnlock`, `KeyCurrentState`, `SndDoCmd`, `Dm*`/`Pref*`) instead of raw DragonBall register pokes keeps the `.prc` compatible with faster DragonBall VZ (33.16 MHz) devices and Palm OS 5 (Garnet) handhelds via PACE.

## Limits

Each with its source (a link or a manual's page) and where a game that goes over it is stopped.

| Limit | Value | Source | Enforced by |
| --- | --- | --- | --- |
| Processor and clock | Motorola MC68EZ328 (DragonBall EZ, 68EC000 core, 16-bit external data bus, 24-bit address bus, big-endian) at 16.580608 MHz (32.768 kHz crystal x 506 via PLL) | Motorola MC68EZ328 User's Manual (MC68EZ328UM/D), Sec. 1 Overview and Sec. 5 Phase-Locked Loop and Power Control | In-tree 68000 emulator cycle counter and `crates/build_palmos` timing budget tests |
| Cycles in one frame | 276,343 raw cycles per 60 Hz LCD refresh; 552,687 raw cycles per 30 Hz game frame (~536,687 net cycles after 12,800 cycles LCD DMA across two 60 Hz refreshes and ~3,200 cycles 100 Hz timer/key overhead = 16,000 cycles) | MC68EZ328UM/D Sec. 5 (16.580608 MHz) and Sec. 12 LCD Controller; Palm OS Reference `SysTicksPerSecond` (100 Hz hardware tick) | `crates/build_palmos` speed test fails if measured rate over 120 frames drops below 30 fps |
| Cycles and bytes in one blank period | MC68EZ328 has no VBlank interrupt and no user-readable scanline/VBlank status register, and Palm OS exposes no VBlank wait trap. Instead, the port double-buffers via `WinScreenLock(winLockDontCare)` / `WinScreenUnlock()`: the native 68000 renderer draws into the locked 3,200-byte backbuffer while the LCD scans the front buffer, and `WinScreenUnlock()` commits it (whether `LSSA` at `0xFFFFFA00` waits for the next frame boundary is not confirmed in MC68EZ328UM/D, so the full 15,800-cycle 3,200-byte `MOVEM.L` copy stays in the frame budget) | MC68EZ328UM/D Sec. 12 LCD Controller (`LSSA`, no VBlank IRQ); Palm OS Programmer's Reference `Window.h` (`WinScreenLock`, `WinScreenUnlock`); M68000PM/AD `MOVEM.L` timing | In-tree emulator tracks the active front buffer (`LSSA`) vs. the locked backbuffer and fails any direct write to the visible front buffer outside `WinScreenUnlock()` (`front_buffer_writes > 0`) |
| RAM, and what is left for the game | 128 KiB dynamic heap on 2 MiB Palm OS 3.5 devices (256 KiB on 8 MiB devices); single `MemPtrNew` chunk < 65,500 bytes; OS + UI + system stack use ~24 KiB. Game budget: one 48 KiB (49,152-byte) `MemPtrNew` chunk for mutable Wasm linear memory (`0..49,152`: 4 KiB stack + mutable `.data` + `.bss` + heap) + 3 x 3,200-byte 1-bit buffers (9,600 bytes: cached tile bg, locked backbuffer, visible front buffer) = ~57.4 KiB total (~46 KiB free in 128 KiB heap). Read-only `.rodata` (`rodata_base..rodata_end`, up to 320 KiB, including `FontId::DEFAULT` if referenced) lives in locked `.prc` `rodt` chunks in storage ROM, addressed via `A3`; loads dispatch between mutable RAM (`addr < 49,152`) and storage ROM (`rodata_base <= addr < rodata_end`), while stores trap on any `addr >= 49,152` | Palm OS Programmer's Companion Vol. I, Ch. "Memory" (Palm OS 3.5/4.0 dynamic heap sizes: 128 KiB on 2 MiB devices, 256 KiB on 8 MiB; 65,500-byte chunk cap) | `crates/build_palmos/src/fit.rs` enforces `-zstack-size=4096` and mutable linear memory <= 48 KiB; translator runtime bounds check traps any store >= 49,152, traps any load outside `[0..49,152)` and `[rodata_base..rodata_end)`, and returns `-1` on `memory.grow` past 48 KiB |
| Program size and banking | Palm OS `.prc` `code` resources are limited to 65,500 bytes each; Motorola 68000 signed 16-bit PC-relative branches (`BRA.W`, `BSR.W`, `Bcc.W`) span +/-32,767 bytes (32 KiB). Multi-segment `.prc` uses `code` 0 (A5 jump table) + `code` 1..N up to 512 KiB total (8 segments) | Palm OS Programmer's Companion Vol. I, Ch. "Multi-Segment Applications"; Motorola M68000PM/AD Ch. 2 (16-bit signed displacement) | `crates/build_palmos/src/fit.rs` and PRC packer fail if any single translated function exceeds 32,000 bytes, any `code` segment exceeds 65,500 bytes, or total code exceeds 512 KiB |
| Save memory | Storage RAM database (`DmCreateDatabase` / `PrefSetAppPreferences`), fixed 4 KiB save record per game with magic header and CRC-32 checksum | Palm OS Programmer's Reference, Ch. "Data Manager" and "Preferences" | `crates/palmos` save format rejects payloads > 4,084 bytes and refuses torn or corrupt records |
| Screen size, tiles and layers | 160 x 160 pixels, 1-bit monochrome (20 bytes/row, 3,200 bytes/frame, MSB leftmost, 1 = black on Palm LCD); native 68000 software renderer consumes compact draw commands emitted from `DrawList` (1 byte-aligned 20x20 8x8 tile background layer cached in a 3,200-byte buffer with dirty-tile updates + 1 foreground sprite/text layer) | MC68EZ328UM/D Sec. 12 LCD Controller; Palm OS Programmer's Companion Ch. "Windows, Graphics, and Fonts" | `crates/build_palmos/src/fit.rs` requires `Game::SCREEN == Screen::new(160, 160)` and `Game::ONE_BIT.is_some()` |
| Sprites, in all and on one line | Native 68000 software-blitted masked 16x16 1-bit sprites (word-aligned `AND.L`/`OR.L` with arbitrary X shift): hard cap 32 sprites per frame, no hardware per-line sprite limit | Software blit budget from Stage 0 spike (~2,050 cycles per masked 16x16 sprite) | `crates/palmos` renderer caps at 32 sprites/frame and counts dropped sprites in its `Report` |
| Colours and palettes | 2 colours (1-bit monochrome: black ink on reflective LCD background); grey values mapped via `OneBit::THRESHOLD` (`Tone::Threshold(u8)`) or 8x8 Bayer `OneBit::PATTERN` (`Tone::Pattern`) | MC68EZ328UM/D Sec. 12 (1-bit mode); `crates/game/src/one_bit.rs`; `docs/superpowers/specs/2026-12-26-one-bit-handheld-contract.md` | `crates/build_palmos/src/fit.rs` refuses games without `Game::ONE_BIT` |
| Sound channels | 1 monophonic square-wave channel via Palm OS Sound Manager `SndDoCmd` using non-blocking `sndCmdFrqOn` (frequency in Hz + amplitude 0..64) and `sndCmdQuiet` timed by the frame loop (avoiding blocking `sndCmdFreqDurationAmp`), driving the DragonBall EZ PWM piezo buzzer (and PACE audio on Palm OS 5) | Palm OS Programmer's Reference `SoundMgr.h` (`SndDoCmd`, `sndCmdFrqOn`, `sndCmdQuiet`); MC68EZ328UM/D Sec. 8 Pulse-Width Modulator | `crates/palmos` audio scheduler routes the highest-priority active voice to the 1 piezo channel and counts dropped voices in `Report` |
| Players | 1 player (single handheld device) | Classic Palm OS handheld hardware (single set of front buttons) | `crates/palmos/src/pad.rs` populates `Inputs::players[0]` only |

## Controls

Only what the machine has. One row for each button and for the direction pad or stick. Classic Palm handhelds (Palm III/V/Vx/m105/m500) have 6 physical front buttons (`Hard1`, `Hard2`, `PageUp`, `PageDown`, `Hard3`, `Hard4`) polled via `KeyCurrentState()` (`KeyMgr.h`) plus the silkscreen `Menu` icon (`vchrMenu` in `Chars.h`). `keyBitPower` (`0x0001`) is reserved by Palm OS for power and backlight control. On real Palm OS, the event loop must intercept `hard1Chr`..`hard4Chr` before `SysHandleEvent` so pressing Hard1-Hard4 does not exit the game into the built-in PIM apps. Opposite directions (`Hard1 + Hard2` and `PageUp + PageDown`) cancel cleanly to `0`. Desktop keyboard and gamepad columns match `crates/runtime/src/bindings.rs` Player 0 defaults. Optional 5-way Navigator (`keyBitNav*`) and stylus pen (`EvtGetPen`) support may be added as an optional step in Stage 4.

| Button | Hardware bit | `game::buttons` | Keyboard | Gamepad |
| --- | --- | --- | --- | --- |
| PageUp (scroll up) | `keyBitPageUp` (`0x0002`, bit 1) | `axis[1] = +1` (MoveUp) | `KeyW` | `DPadUp` |
| PageDown (scroll down) | `keyBitPageDown` (`0x0004`, bit 2) | `axis[1] = -1` (MoveDown) | `KeyS` | `DPadDown` |
| Hard1 (Date Book, far left) | `keyBitHard1` (`0x0008`, bit 3) | `axis[0] = -1` (MoveLeft) | `KeyA` | `DPadLeft` |
| Hard2 (Address Book, mid left) | `keyBitHard2` (`0x0010`, bit 4) | `axis[0] = +1` (MoveRight) | `KeyD` | `DPadRight` |
| Hard3 (To Do, mid right) | `keyBitHard3` (`0x0020`, bit 5) | `buttons::ACTION` | `KeyJ`, `ShiftLeft`, `ShiftRight`, `MouseLeft` | `South` |
| Hard4 (Memo Pad, far right) | `keyBitHard4` (`0x0040`, bit 6) | `buttons::SECONDARY` | `MouseRight` | `West` |
| Menu (silkscreen icon) | `vchrMenu` (`0x0105`, event queue) | `buttons::START` | `Space` | `Start` |

## What a game cannot do here

- **Floating-point math**: Any reachable Wasm `f32`/`f64` instruction fails the build and names the offending function (DragonBall 68EC000 has no FPU, and Linterna simulation is fixed-point).
- **Colour, grayscale, 3D, video, shaders, or resolutions other than 160x160**: Only 1-bit monochrome (`Game::ONE_BIT`) at `Screen::new(160, 160)` is supported.
- **Standard library (`std`), threads, networking, or `unsafe` code**: Game crates must build with `#![no_std]` and `default-features = false`; online play, cloud saves, achievements, and content packs from disk are not available.
- **Polyphonic or PCM audio**: Only single-channel non-blocking square-wave tones (`sndCmdFrqOn` / `sndCmdQuiet`) on the DragonBall piezo buzzer are supported; simultaneous voices are prioritized to one channel and drops are counted.
- **Large heaps or unbounded allocations**: Mutable Wasm linear memory (`0..49,152`) is capped at 48 KiB (one `MemPtrNew` chunk inside the 128 KiB dynamic heap with a 4 KiB Wasm stack via `-C link-arg=-zstack-size=4096`); read-only `.rodata` (`rodata_base..rodata_end`) lives in locked `.prc` storage ROM chunks. Any store >= 49,152 or load outside both windows traps cleanly, and `memory.grow` past 48 KiB returns `-1`. Games must reuse `DrawList` and avoid per-frame heap growth.
- **Devices with < 2 MiB RAM (64 KiB dynamic heap)**: Minimum target is Palm OS 3.5 with 2 MiB RAM (128 KiB dynamic heap).
- **Multiplayer, crank, motion, or face input**: Single-player local input only.

## Speed estimate

Target hardware: Motorola MC68EZ328 (DragonBall EZ) at 16.580608 MHz. Frame budget at **30 FPS** is **552,687 raw cycles** (~536,687 net cycles after 16,000 cycles of 30 Hz overhead: 2 x 6,400 cycles of 60 Hz LCD DMA + 3,200 cycles for 100 Hz timer interrupts, `KeyCurrentState` polling, and `SndDoCmd`).

### Split between translated Wasm and native 68000 code

Translating a full tile/sprite/text renderer inside Wasm (as in PR #101's `pocket_coin`, ~26,000 fuel/frame) would cost ~894,400 cycles/frame (~18.5 fps) and miss 30 fps. On Palm OS, the work is split so only game logic is translated:

- **Translated from Wasm**: `Game::init`, `Game::tick`, `Game::draw` (plus compact serialization of `DrawList` items into a 512-byte host draw-command buffer), and `Game::hash` (invoked on save/replay checks, not every live frame).
- **Native 68000 runtime (hand-written 68000 machine code, ~6,144 bytes including 1 KiB 8x8 font)**:
  - Cached 20x20 byte-aligned 8x8 background tile buffer copied to the backbuffer via `MOVEM.L` (15,800 cycles) + up to 10 dirty tiles redrawn (2,400 cycles) = **18,200 cycles/frame**.
  - Native 8x8 monochrome bitmap text renderer: **240 cycles/glyph** (12-char HUD = **2,880 cycles**; 24-char HUD = **5,760 cycles**).
  - Masked 16x16 word-aligned (`AND.L`/`OR.L`) sprite blitter with arbitrary X bit-shift: **2,050 cycles/sprite** (3 sprites = **6,150 cycles**; 16 sprites = **32,800 cycles**; 32-sprite cap = **65,600 cycles**).
  - Double-buffered presentation via `WinScreenLock(winLockDontCare)` / `WinScreenUnlock()`: full 3,200-byte `MOVEM.L` copy (**15,800 cycles**) kept in the budget because `LSSA` next-frame latching is not confirmed in MC68EZ328UM/D.
  - Non-blocking piezo buzzer scheduler (`SndDoCmd` `sndCmdFrqOn`/`sndCmdQuiet`), save CRC-32 + `Dm*`/`Pref*` storage RAM persistence, `KeyCurrentState()` + `hard1Chr`..`hard4Chr` interception, and 30 Hz integer pacing.

### Motorola 68000 translated Wasm operator cost table (M68000PM/AD)

Register-cached AOT translator (`D0`-`D3` top-of-stack operand cache, `A6` = 48 KiB mutable Wasm RAM base, `A5` = globals/runtime, `A4` = spill stack, `A3` = `.prc` storage ROM `.rodata` chunk table, byte-safe little-endian loads/stores with bounds checks). Every **store** checks `addr < 49,152` and traps otherwise; every **load** checks `CMP.L #49152, D0; BLO.S ram_load` (+22 cycles on the RAM fast path) and falls through to the storage ROM chunk table (`rodata_base <= addr < rodata_end`, +28 cycles extra on ROM reads) before trapping if out of range. `Fx` fixed-point multiplies execute through `i64`:

| Wasm op class | 68000 implementation | Cycles | Bytes |
| --- | --- | --- | --- |
| `i32.const` | `MOVEQ` (-128..127) or `MOVE.L #imm, Dn` | 4 / 12 | 2 / 6 |
| `i32.add/sub/and/or/xor` | Native 32-bit `ADD.L`/`SUB.L`/`AND.L`/`OR.L`/`EOR.L` | 8 | 2 |
| `i32.cmp` / `eqz` | `CMP.L` + `Scc` + `ANDI.L #1` | 18 | 6 |
| `i32.shl/shr_s/shr_u` | `ANDI #31` + `LSL.L`/`ASR.L`/`LSR.L` | 24 | 4 |
| `i32.mul` | 32x32->32 via 3x `MULU.W` + shifts/adds | 250 | 32 |
| `i32.div_s/div_u/rem` | Software 32/32 division helper + trap checks | 600 | 48 |
| `local.get/set/tee`, `global.get/set` | `MOVE.L d16(A7/A5), Dn` | 16 | 4 |
| `i32.load8` / `store8` | RAM/ROM dispatch (`load`: +22 RAM / +50 ROM) + `MOVE.B` | 66 (94 ROM) / 44 | 20 / 14 |
| `i32.load16` / `store16` | RAM/ROM dispatch + 2x `MOVE.B` + `LSL.W #8` | 98 (126 ROM) / 76 | 28 / 22 |
| `i32.load` / `store` | RAM/ROM dispatch + 4x `MOVE.B` + 2x `LSL.W #8` + `SWAP` | 142 (170 ROM) / 120 | 38 / 32 |
| `i64.const` | 2x `MOVE.L #imm, Dn` (`D0:D1` pair) | 24 | 12 |
| `i64.add/sub/and/or/xor` | 64-bit `D0:D1` pair (`ADD.L` + `ADDX.L`, etc.) | 18 | 6 |
| `i64.cmp` / `eqz` | 2x `CMP.L` + branch + `Scc` | 32 | 12 |
| `i64.shl/shr_s/shr_u` (`Fx` `>> 16`) | 64-bit shift helper (`SWAP` / multi-word shift) | 72 | 18 |
| `i64.mul` (`Fx::mul`) | 64-bit multiply helper via `MULU.W` partial products | 520 | 48 |
| `i64.div_s/div_u/rem` | Software 64/64 division helper + trap checks | 1,100 | 56 |
| `i64.load` / `store` (`load32`/`store32`) | RAM/ROM dispatch + 2x 32-bit LE (1x + extend for 32) | 262 (290 ROM) / 240 (152 / 130) | 62 / 56 (42 / 36) |
| `i32.wrap_i64`, `i64.extend_i32_*` | Register move / `EXT.L` / sign-mask | 12 | 4 |
| `br`, `br_if`, `call`, `return` | `BRA.W` (10), `TST.L`+`BNE.W` (18), `JSR` (26), `RTS` (16) | 10-26 | 2-6 |

### Spike measurement (`palm_coin`, `pocket_coin`-sized game)

Uncommitted throwaway spike compiling `palm_coin` (same gameplay scope as PR #101 `pocket_coin`: player, coin, patrolling hazard using `Fx` `i64` multiply, HUD text `"COIN 00  T00"`, sound events, save/load hooks, `DrawList` -> compact command buffer, and `StateHasher`) to `wasm32-unknown-unknown` (`opt-level = "s"`, `lto = true`, `-C link-arg=-zstack-size=4096`):

- **Wasm & 68000 code size**:
  - `palm_coin`: 30 functions, **5,243 static Wasm ops** (including 127 64-bit/conversion ops: `const64` 49, `mem64` 55, `shift64` 7, `mul64` 4, `cmp64` 1, `conv` 11).
  - Translated 68000 code: **35,914 bytes** (~6.85 bytes/Wasm op) + native 68000 runtime **6,144 bytes** = **42,058 bytes total** (**64.2%** of one 65,500-byte `.prc` `code` segment; **8.0%** of the 512 KiB whole-program limit).
  - Largest single function: **9,224 bytes** (1,418 ops) = **28.8%** of the 32,000-byte per-function signed-branch limit.
  - Scaled to PR #101 `pocket_coin`'s exact **25,674 Wasm ops** (at 6.85 bytes/op + 6,144-byte native runtime): **~182,008 bytes total** = **3 `.prc` `code` segments** (**34.7%** of the 512 KiB whole-program limit).
  - Note: `game::text::DEFAULT_FONT_ATLAS`/`DEFAULT_FONT_BITS` added 282,592 bytes of `.rodata` to the raw Wasm; `build_palmos` keeps `.rodata` in `.prc` storage ROM and replaces `FontId::DEFAULT` with the 1 KiB native 8x8 font so mutable RAM stays inside the 48 KiB dynamic heap budget.
- **Dynamic speed over 120 frames in `wasmi`**:
  - `palmos_init`: 34,008 ops (~1.22M cycles = **0.073 s boot time**, well under 1.0 s).
  - `palmos_step` (30 Hz tick rate, 1 tick + 1 draw per 30 fps frame, steady-state frames 1..119): **avg 3,780 ops/frame**, **peak 7,180 ops/frame** (weighted avg 28.6 cycles/op including the +22-cycle RAM/ROM load dispatch; **35.8 cycles/op** with 1.25x margin).
  - **`palm_coin` (30 Hz tick, peak steady frame)**: 257,044 cycles (translated Wasm, 7,180 ops) + 59,030 cycles (native 68K runtime: 18,200 tile bg + 2,880 HUD + 6,150 3 sprites + 15,800 full copy + 16,000 30 Hz DMA/OS) = **316,074 cycles/frame** (57.2% of 30 Hz budget; **52.5 fps** peak, **85.3 fps** steady average).
  - **60 Hz game running 2 ticks + 1 draw per 30 fps frame** (reviewer's measurement of unchanged `pocket_coin` through `Session` over 600 frames, plus RAM/ROM load dispatch and 1.25x margin):
    - `opt-level = "s"`: 2 x 3,453 tick ops + 1,845 draw ops = **8,751 Wasm ops/frame** -> ~313,286 translated cycles + 59,030..162,000 native/overhead = **~475,000 cycles/frame (~34.9 fps)** (462,000 cycles / ~36 fps before the +22-cycle load dispatch).
    - `opt-level = "3"`: 2 x 1,864 tick ops + 1,522 draw ops = **5,250 Wasm ops/frame** -> ~187,950 translated cycles + native/overhead = **~296,000 cycles/frame (~56 fps)**.
  - **Game-logic ceiling at 30 fps**: With 16 masked sprites + cached 20x20 tiles + 24 HUD chars (88,560 native cycles), **464,127 cycles (~12,960 translated Wasm ops/frame)** remain for game logic. At the 32-sprite hard cap (121,360 native cycles), **431,327 cycles (~12,050 translated Wasm ops/frame)** remain.

## Shared code

- **Reused directly from `origin/develop`**: `builders` (`Builder`, `GameInfo`, `Release`, `Need`, `Artifact`, `builders::conformance`), `fixed` (`no_std`), `game` (`no_std`, `Game`, `Inputs`, `DrawList`, `OneBit`, `buttons`), `wasmparser` and `wasmi` (already in `Cargo.lock` for Wasm parsing and Stage 3 differential verification), and `crc32fast` / `miniz_oxide` (already in `Cargo.lock` for save checksums and packed assets).
- **Shared with `handheld` / `render_mono`**: `handheld::pace::Pace` already handles 30 Hz integer tick pacing; Palm OS runtime (`crates/palmos`) will reuse `handheld::pace` or match its exact integer accumulator, and reuse `render_mono`'s brightness formula `(77*r + 150*g + 29*b) / 256` and 8x8 Bayer matrix rather than inventing a second monochrome dither table.
- **Other translator ports**: Open PRs `#101` (Game Boy), `#102` (SNES), `#103` (Intellivision), and `#109` (SMS) are not yet merged into `origin/develop`. If any shared Wasm-reader or stage-writer crate merges before Stage 2/3, Palm OS will depend on it rather than duplicating it.

## Steps

Stage 1 ("Honest machine") builds the Motorola 68000 + DragonBall EZ + Palm OS `.prc` emulator in `crates/build_palmos` in two small pull requests (`feat/palmos-s1a` and `feat/palmos-s1b`), each under 10 commits and under 300 changed engine source lines per step:

### Stage 1a (`feat/palmos-s1a`: crate skeleton, PRC container, 68000 CPU core)
1. `[PALMOS-s1a-1]` Add `crates/build_palmos` crate skeleton and `builders::Builder` conformance stub (~120 lines; `--allow-new-member build_palmos`; first failing test: `crates/build_palmos/tests/conformance.rs`).
2. `[PALMOS-s1a-2]` Parse and write Palm `.prc` resource database headers and resource records (~200 lines; first failing test: `crates/build_palmos/tests/prc_format.rs`).
3. `[PALMOS-s1a-3]` Add 68000 CPU state, memory bus, dirty-memory init (`FF`, `55`, seeded PRNG), and exception vector dispatch (~220 lines; first failing test: `crates/build_palmos/tests/dirty_memory_and_vectors.rs`).
4. `[PALMOS-s1a-4]` Implement 68000 effective addressing modes and `MOVE` / `MOVEQ` / `LEA` / `MOVEM` instructions with cycle counts (~260 lines; first failing test: `crates/build_palmos/tests/cpu_move_vectors.rs`).
5. `[PALMOS-s1a-5]` Implement 68000 integer arithmetic (`ADD`, `SUB`, `NEG`, `CMP`, `EXT`, `MULU`, `MULS`, `DIVU`, `DIVS`) with cycle counts (~270 lines; first failing test: `crates/build_palmos/tests/cpu_arith_vectors.rs`).
6. `[PALMOS-s1a-6]` Implement 68000 logic, shifts, rotates, and bit ops (`AND`, `OR`, `EOR`, `NOT`, `LSL`, `LSR`, `ASR`, `ROL`, `ROR`, `SWAP`, `BTST`/`BSET`/`BCLR`) (~260 lines; first failing test: `crates/build_palmos/tests/cpu_logic_shift_vectors.rs`).
7. `[PALMOS-s1a-7]` Implement 68000 control flow (`Bcc`, `BRA`, `BSR`, `JMP`, `JSR`, `RTS`, `RTE`, `DBF`, `Scc`, `LINK`, `UNLK`, `TRAP`, A-line `0xAxxx` SysTrap) (~250 lines; first failing test: `crates/build_palmos/tests/cpu_flow_and_traps.rs`).

### Stage 1b (`feat/palmos-s1b`: reference vectors, DragonBall EZ LCD double-buffering, timer, keys, buzzer, Palm OS SysTrap host)
8. `[PALMOS-s1b-1]` Verify 68000 CPU against published Motorola M68000 / SingleStepTests reference instruction vectors and loop cycle timing (~180 lines; first failing test: `crates/build_palmos/tests/cpu_reference_vectors.rs`, settles `cpu-reference` and `timing`).
9. `[PALMOS-s1b-2]` Add DragonBall EZ 160x160 1-bit LCD controller with DMA cycle stealing and `WinScreenLock`/`WinScreenUnlock` double-buffering that flags direct writes to the visible front buffer (`LSSA`) (~240 lines; first failing test: `crates/build_palmos/tests/video_timing.rs`, settles `video-timing`).
10. `[PALMOS-s1b-3]` Add DragonBall EZ 100 Hz timer, `KeyCurrentState` hardware bitmask, `hard1Chr`..`hard4Chr` event interception, non-blocking `SndDoCmd` (`sndCmdFrqOn`/`sndCmdQuiet`) piezo buzzer state, and Palm OS A-line SysTrap dispatcher (`MemPtrNew`, `WinScreenLock`, `WinScreenUnlock`, `Dm*`/`Pref*` storage RAM) (~260 lines; first failing test: `crates/build_palmos/tests/hardware_and_systraps.rs`, settles `dirty-memory` and `trap-vector`).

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
