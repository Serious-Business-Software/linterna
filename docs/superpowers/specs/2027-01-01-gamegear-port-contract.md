# Sega Game Gear port contract (GAMEGEAR)

Written before the code and kept true at every stage. `port_check.py` of the linterna-port-system skill reads the lists and the evidence table, so keep their shape.

## Facts

- Slug: gamegear
- Route: translator
- Output file: `<name>-<version>-<build>.gg`
- Screen refresh: 59.92 Hz (NTSC 3,579,545 Hz / (228 * 262))
- Target frame rate: 29.96 fps (half refresh, 1 game tick every 2 VDP frames, 119,472 Z80 T-states)
- Estimated frame rate: 29.96 fps avg (64,766 T-states, 45.8% headroom vs target) and 29.96 fps worst event frame (94,184 T-states, 21.2% headroom) on a pocket_coin-scale game using the direct sprite/tile/PSG path
- Measured frame rate: TBD
- Boot limit in seconds: 2.0

The target is the screen refresh, or an even part of it, and at least half of it. A lower one needs a line here starting "Owner approved:" with the date and the owner's words.

## Limits

Each with its source (a link or a manual's page) and where a game that goes over it is stopped.

| Limit | Value | Source | Enforced by |
| --- | --- | --- | --- |
| Processor and clock | Zilog Z80A at 3.579545 MHz (32.215905 MHz master crystal / 9; VDP clock 10.738635 MHz) | SMS Power! Hardware Reference (`https://www.smspower.org/Development/GameGear`); Sega Game Gear Hardware Reference Manual | In-tree Z80 emulator cycle counter (`crates/sega8_hw`) and Stage 2/4/5 speed tests |
| Cycles in one frame | 59,736 T-states per VDP frame (262 scanlines * 228 T-states/line, 59.9227 Hz); 119,472 T-states per 29.96 fps game tick | SMS Power! VDP Documentation (`https://www.smspower.org/Development/VDP`) | Emulator frame scheduler and `speed` test |
| Cycles and bytes in one blank period | 69 safe VBlank scanlines (lines 192..260; line 261 pre-fetches sprites for line 0) = 15,732 T-states; safe VRAM transfer budget ~940 bytes with unrolled `OUTI` (16 T-states/byte) or ~720 bytes with `OTIR` (21 T-states/byte) after ISR overhead. During active display (lines 0..191 and 261), consecutive VRAM writes closer than 29 T-states (8 us floor) are dropped and counted | SMS Power! VDP Documentation (`https://www.smspower.org/Development/VDP`, "VRAM access timing") | Emulator VDP timing check (`video-timing`) and `video-budget` test |
| RAM, and what is left for the game | 8 KiB internal Work RAM (`0xC000..0xDFFF`, mirrored at `0xE000..0xFFFF`; Z80 `SP` starts at `0xDFF0`, safely below the `0xDFFC..0xDFFF` mirror of mapper registers `0xFFFC..0xFFFF`) + up to 32 KiB Sega Mapper cartridge SRAM (two 16 KiB banks at `0x8000..0xBFFF`). Internal Work RAM holds Z80 stack, Wasm value stack/call frames, VDP shadow SAT/CRAM/dirty queue, save staging buffer, and runtime state. SRAM Bank 0 provides 16 KiB direct-mapped Wasm linear memory (stack + static data + arena <= 16 KiB); SRAM Bank 1 is reserved for battery-backed saves. Because both banks share one battery-backed SRAM chip, boot initializes Bank 0 from dirty state without touching Bank 1 | SMS Power! Memory Map & Sega Mapper (`https://www.smspower.org/Development/MemoryMap`, `https://www.smspower.org/Development/Mappers`) | `crates/build_gamegear/src/fit.rs` rejects Wasm linear memory/static footprint > 16 KiB; runtime traps on access >= 16,384 |
| Program size and banking | Sega Mapper (`0xFFFC..0xFFFF`): Slot 0 (`0x0000..0x3FFF`, bank 0 kernel with `0x0000..0x03FF` hardware-fixed to bank 0) and Slot 1 (`0x4000..0x7FFF`, switchable 16 KiB ROM banks; Bank 1 reserves `0x7FF0..0x7FFF` for the 16-byte `TMR SEGA` header/checksum) execute code while Slot 2 (`0x8000..0xBFFF`) maps SRAM Bank 0 for Wasm linear memory. Standard Sega Mapper supports up to 1 MiB (64 banks); `fit.rs` caps ROM at 512 KiB (32 banks: Bank 0 kernel + 31 Slot-1 code/asset banks, largest common Game Gear cartridge with SRAM) | SMS Power! Mappers (`https://www.smspower.org/Development/Mappers`) | `crates/build_gamegear/src/fit.rs` rejects ROM > 512 KiB with exact byte count and bank breakdown |
| Save memory | 16 KiB battery-backed SRAM (Sega Mapper SRAM Bank 1, selected via `0xFFFC` bit 3 = 1, bit 2 = 1); switching to Bank 1 unmaps Bank 0 (Wasm linear memory), so save payloads (up to 4 KiB per slot) are chunk-staged through internal Work RAM (`0xC000..0xDFFF`) into an atomic double-buffered slot with CRC/checksum so torn writes are rejected | SMS Power! Mappers (`https://www.smspower.org/Development/Mappers`, `$FFFC` RAM control) | `crates/gamegear` save store and `crates/build_gamegear/src/fit.rs` reject save payloads > 4 KiB per slot |
| Screen size, tiles and layers | Physical LCD 160x144 pixels (20x18 visible 8x8 tiles), cropped from the VDP Mode 4 256x192 canvas at offset X=48, Y=24. 16 KiB VRAM holds 1 background nametable layer (32x28 tiles, 2 bytes/entry, horizontal/vertical scroll) and up to 448 unique 4bpp 8x8 tiles (32 bytes/tile) alongside the SAT | SMS Power! Game Gear VDP (`https://www.smspower.org/Development/GameGear`, `https://www.smspower.org/Development/VDP`) | `crates/build_gamegear/src/fit.rs` rejects tile sets > 448 tiles; `crates/gamegear` clips/counts out-of-viewport items |
| Sprites, in all and on one line | 64 hardware sprites total in SAT (`0x3F00`), 8x8 or 8x16 mode, max 8 sprites per scanline (sprites outside the 160x144 LCD window still count against the 8-per-line VDP limit) | SMS Power! VDP Documentation (`https://www.smspower.org/Development/VDP`, "Sprites") | `crates/gamegear` direct sprite host path caps at 64 sprites / 8 per scanline and records overflow in its report |
| Colours and palettes | 64-byte CRAM = 32 simultaneous colours from a 4,096-colour 12-bit RGB palette (`----BBBBGGGGRRRR`): palette 0 (16 colours) and palette 1 (16 colours, index 0 transparent for sprites). Mode 4 background tiles may select either palette 0 or palette 1 via nametable bit 11; the builder defaults BG tiles to palette 0 and sprites to palette 1 | SMS Power! Game Gear VDP (`https://www.smspower.org/Development/GameGear`, "Palette") | `crates/build_gamegear/src/fit.rs` rejects assets exceeding 16 BG or 15+transparent sprite colours; 24-bit sRGB quantized to 4-bit channels |
| Sound channels | Stereo Texas Instruments SN76489 PSG: 3 square-wave tone channels (10-bit frequency, 4-bit attenuation) + 1 noise channel (periodic/white, 3 preset rates or Tone 2 rate, 4-bit attenuation), routed to Left/Right speakers via Game Gear stereo register at I/O port `0x06` (bits 0..3 Right, bits 4..7 Left) | SMS Power! SN76489 & Game Gear Stereo (`https://www.smspower.org/Development/SN76489`, `https://www.smspower.org/Development/GameGear`) | `crates/gamegear` sound driver drops excess voices (> 3 tone + 1 noise) and counts dropped voices in its report |
| Players | 1 player natively on the handheld (Gear-to-Gear serial link cable multiplayer is out of scope for v1) | Sega Game Gear Hardware Reference Manual | `crates/gamegear/src/pad.rs` exposes player 0 only; `fit.rs` warns/rejects multi-player configs |

## Controls

Only what the machine has. One row for each button and for the direction pad or stick.

| Button | Hardware bit | `game::buttons` | Keyboard | Gamepad |
| --- | --- | --- | --- | --- |
| D-Pad Up | Port `0xDC` bit 0 (active low) | `PlayerInput::axis[1] = +1` | `KeyW` | `DPadUp` / `LeftY+` |
| D-Pad Down | Port `0xDC` bit 1 (active low) | `PlayerInput::axis[1] = -1` | `KeyS` | `DPadDown` / `LeftY-` |
| D-Pad Left | Port `0xDC` bit 2 (active low) | `PlayerInput::axis[0] = -1` | `KeyA` | `DPadLeft` / `LeftX-` |
| D-Pad Right | Port `0xDC` bit 3 (active low) | `PlayerInput::axis[0] = +1` | `KeyD` | `DPadRight` / `LeftX+` |
| Button 1 | Port `0xDC` bit 4 (active low) | `buttons::ACTION` | `KeyJ` / `ShiftLeft` / `ShiftRight` | `South` |
| Button 2 | Port `0xDC` bit 5 (active low) | `buttons::SECONDARY` | `KeyK` (bound in sample game's desktop `ActionManifest`; engine default in `bindings.rs` is `Mouse::Right`) | `West` |
| Start | Port `0x00` bit 7 (active low) | `buttons::START` | `Space` | `Start` |

Opposite D-Pad directions pressed simultaneously cancel to 0 on that axis (safe against hardware/emulator glitches). All 7 inputs map to existing `game::buttons` and `PlayerInput::axis`; no new shared button bits are needed in `crates/game/src/input.rs`. On desktop, `crates/runtime/src/bindings.rs` leaves `secondary` without a default keyboard key (`["mouse:Right", "pad:West"]`), so the Stage 5 Game Gear sample game binds `KeyK` in its desktop `ActionManifest` so every button works from both keyboard and gamepad on a computer.

## What a game cannot do here

- No floating-point operations (`f32`/`f64`): reachable float Wasm instructions fail the build and name the offending function.
- No 3D rendering, lights, occluders, shaders, materials, render targets, alpha blending, rotated sprites, or video playback.
- No PCM/WAV/Ogg audio playback: sound uses the 3 square-wave + 1 noise stereo SN76489 PSG channels only.
- No Gear-to-Gear link cable multiplayer, online netplay, mouse/touch input, motion/face/crank sensors, or cloud saves.
- No runtime `DrawList` projection on the Z80: building and projecting `DrawList` in Wasm misses 29.96 fps (see Speed estimate). Games still implement `Game::draw(&state, &mut DrawList)` for desktop, headless `Session`, replays, and MCP agents, while the Game Gear runtime uses a zero-allocation direct sprite/tile/text/PSG host path (`crates/gamegear`) from Stage 2 onward.
- No dynamic heap growth past 16 KiB total linear memory (stack + static data + arena). Exceeding 16 KiB linear RAM, 512 KiB ROM, 448 tiles, or 16 colours per palette fails the build.
- No `std` library: games target `#![no_std]` with `default-features = false` on `fixed` and `game`.

## Speed estimate

One VDP frame is 59,736 Z80 T-states (262 scanlines * 228 T-states at 3.579545 MHz, 59.9227 Hz). At the target frame rate of 29.96 fps (half refresh), one game tick has a budget of **119,472 T-states** (2 VDP frames), with **15,732 T-states** per safe 69-line VBlank window for VRAM/CRAM transfers.

### Native vs translated work split (part of the design from Stage 2)

- **Translated Wasm (Slot 1 ROM banks, register-IR Z80 lowering):** `Game::tick` (real deterministic Linterna simulation: `Inputs`, `TickCtx`, `Fx` Q16.16 fixed-point physics, `ctx.rand`, `ctx.emit`, collision, timers, save/load triggers), HUD byte formatting, and direct zero-allocation host calls (`gg_sprite_clear`, `gg_sprite_push`, dirty-only `gg_text_write`, `gg_psg_event`).
- **Native Z80 Bank 0 kernel (hand-written Z80 subroutines, ~5,120 bytes):** VDP SAT assembly (`85 T/sprite`), 8x8 ASCII tile-nametable HUD writes (`45 T/char`, zero `String` allocation), SN76489 stereo PSG register writes (`300 T`), dirty-only VBlank `OUTI` transfers (`280 B * 16 = 4,480 T`), input port polling (`80 T`), VBlank ISR (`400 T`), `i32`/`i64` arithmetic helpers, Slot-1 bank-switch trampoline, and chunk-staged SRAM Bank 1 save/load.

### Per-opcode Z80 T-state and code-size cost model

Every memory load/store includes the 16 KiB bounds check (`DE == 0 && HL + offset + width <= 16384`) before `set 7, h` maps linear address `0x0000..0x3FFF` into Sega Mapper SRAM Bank 0 (`0x8000..0xBFFF`). Recursive functions use `IX+d` call frames with a recursion depth guard; statically proven non-recursive leaf functions use fixed Work RAM local slots. 64-bit operations (`i64`) call Bank 0 helpers (`Fx` Q16.16 multiplication widens through `i64`).

| Wasm opcode class | Stack-cached T | Register-IR T | Z80 code bytes | Notes |
| --- | --- | --- | --- | --- |
| `local.get` / `local.set` / `local.tee` | 78 | 40 | 8 | `IX+d` frame vs fused/static leaf local |
| `global.get` / `global.set` | 58 | 36 | 6 | Direct Work RAM address |
| `i32.const` | 44 | 24 | 6 | `LD HL, lo; LD DE, hi` |
| `i32.load` / `i32.store` (8/16/32) | 170 / 185 | 155 / 170 | 5 | Bank 0 helper `CALL`: full 16 KiB bounds check + `set 7, h` + 4-byte transfer |
| `i32.add` / `i32.sub` / `i32.bit` | 76 / 75 | 56 / 64 | 6 / 12 | 32-bit `DE:HL` ALU (`i32.bit` runs 4 byte passes through `A`) |
| `i32.cmp` / `i32.shift` | 68 / 95 | 46 / 64 | 5 / 3 | Inline cmp; shift helper |
| `i32.mul` / `i32.div` / `i32.rem` | 360 / 1,050 | 280 / 950 | 3 | Bank 0 helper `CALL` |
| `i64.const` | 88 | 48 | 11 | 8-byte immediate load |
| `i64.load` / `i64.store` | 240 | 210 | 5 | Includes 16 KiB bounds check + 8-byte transfer |
| `i64.add` / `i64.sub` / `i64.bit` / `i64.cmp` | 145 / 125 / 140 | 110 / 95 / 105 | 3 | Bank 0 helper `CALL` |
| `i64.mul` | 3,800 | 3,800 (1,450 `Fx` fast path) | 3 | Full 64x64 Bank 0 helper (3,800 T); 32x32->64 fast path for sign-extended `Fx::mul` (1,450 T) |
| `i64.div` / `i64.rem` | 2,800 | 2,800 | 3 | Full 64-bit Bank 0 helper |
| `i64.shift` (`shl` / `shr_s` / `shr_u`) | 190 | 140 | 3 | Bank 0 helper (used by `Fx::mul >> 16`) |
| `i64.extend_i32_*` / `i32.wrap_i64` | 54 / 24 | 36 / 12 | 3 / 2 | Sign/zero extend and low-32 truncate |
| `call` (intra-bank) / `return` | 150 / 95 | 120 / 75 | 3 / 4 | Depth guard + frame setup/teardown |
| Cross-bank `call` surcharge (Slot 1) | +96 | +96 | 6 | `CALL trampoline` (3 B) + bank (1 B) + addr (2 B); saves/switches/restores `0xFFFE` |
| `br` / `br_if` / `select` | 44 / 58 | 32 / 42 | 6 | Conditional/unconditional jump |
| `memory.copy` / `memory.fill` | 140 + 21/B | 110 + 21/B | 5 | Bounds check + native Z80 `LDIR` |

### Compiled real-game spike (`pocket_coin`-scale)

Measured with a throwaway compiled `#![no_std]` Linterna `Game` (`gg_real_spike`, matching `pocket_coin` from PR 101: player with `Fx` Q16.16 acceleration and friction exercising `i64.mul` every tick, coin pickup with `ctx.rand`, patrolling hazard, stun timer, round timer, `ctx.emit` sound events, `"COIN 00  T30"` HUD text, 8 active sprites, and `SaveGame`), compiled with `opt-level = "z"`, `lto = true`, `-C link-arg=-zstack-size=2048` against `crates/fixed` and `crates/game` (`--no-default-features --target wasm32-unknown-unknown`). Basic-block instrumentation via `wasm-encoder` counted **exact raw Wasm opcodes** over 120 steady-state frames (including coin pickups and HUD/sound updates; no `wasmi_ir` fusion):

- **Direct sprite/tile/PSG path (`gg_step_direct`, chosen design):**
  - **Raw Wasm ops/frame:** **852 avg**, **1,239 worst single frame** (154.9 `local.get`, 113.3 `local.set`, 186.3 `i32.const`, 91.5 `i32.add/sub`, 48.9 `i32.load`, 20.0 `i32.store`, 44.5 `i32.cmp`, 60.7 `branch`, 12.3 `call`, 3.41 `i64.mul`, 5.96 `i64.shift`, 4.27 `i64.extend`, 3.42 `i32.wrap`, 1.15 `i64.mem`, 1.00 `i64.cmp`, plus 100.4 `ctrl`/`i32.bit`/`i32.shift`/`i32.div`/`i32.mul`/`i64.const`/`select`/`global`/`return`, and 0 `memory.copy`). `wasmi` fuel: 1,122 avg.
  - **Cross-bank calls:** 6 cross-bank calls/frame (half of 12 calls) * 96 T = **576 T-states/frame** (0.48% of budget).
  - **Native Z80 kernel + hardware overhead (8 sprites, 12-char HUD, PSG, 280 B VBlank `OUTI`, IO, ISR):** **6,520 T-states/frame**.
  - **Total (register-IR Z80, strict Z80A helper timings with full 3,800 T `i64.mul`):** **64,766 T-states avg** (**29.96 fps**, 2 VDP frames; **45.8% headroom** vs 119,472 T target) and **94,184 T-states worst single event frame** (**29.96 fps**, 2 VDP frames; **21.2% headroom**). With the 32x32->64 `Fx::mul` fast path (1,450 T), average drops to ~56,750 T.
  - **Boot (`gg_init`):** 207 raw ops (~13,859 T-states = **0.004 s**, well under 2.0 s limit).
- **Why `DrawList` projection in Wasm is rejected (`gg_step_drawlist`):**
  - Even with only 5 `DrawItem`s and no Wasm tile rasterizer, `gg_step_drawlist` runs **2,036 raw ops/frame** (2,523 worst frame) + **11 `memory.copy` bulk ops (~27,720 T `LDIR`)** = **134,909 T-states avg (19.97 fps, -12.9% headroom -> misses 29.96 fps)**. Adding a Wasm-side `DrawList`-to-tile projector like PR 101's `pocket_coin` (~26,000 `wasmi` fuel/frame) pushes this to ~1.2M T-states (~3 fps). Making the direct sprite/tile/PSG path the primary Game Gear runtime design from Stage 2 eliminates all `DrawItem` copying and Wasm tile projection.

### Code size in Z80 bytes and ROM banking

- **Size-tuned spike (`gg_real_spike`, 3,236 static Wasm ops across 33 functions):** **19,558 Z80 bytes** (~6.04 Z80 bytes/op, including 18 B/function prologue/epilogue) + **5,120 B Bank 0 kernel** = **2 Slot-1 16 KiB ROM banks** (48 KiB total ROM; 9.4% of the 512 KiB / 32-bank limit).
- **Scaled to speed-tuned `pocket_coin` (PR 101, 25,674 static Wasm ops including full `serde` save codec):** at 6.04 Z80 bytes/op, **~155,100 Z80 bytes** + **5,120 B Bank 0 kernel** = **10 Slot-1 16 KiB ROM banks** (176 KiB total ROM; 34.4% of the 512 KiB / 32-bank limit), leaving 21 banks (336 KiB) for tile sets, palettes, and PSG music data.

## Shared code

- **Shared Sega 8-bit hardware crate (`crates/sega8_hw`, built from Stage 1a Step 1):** The Zilog Z80A CPU, Mode 4 VDP (configurable between Master System 256x192 / 6-bit CRAM and Game Gear 160x144 / 12-bit CRAM), SN76489 PSG (mono + Game Gear stereo port `0x06`), and Sega Mapper (`0xFFFC..0xFFFF` + dirty-memory power-on) are built directly in `crates/sega8_hw` from the very first Stage 1 commit rather than inside `crates/build_gamegear`. Both Game Gear and any future/refactored Master System port depend on `crates/sega8_hw` with zero duplication. PR #109 (`feat/sms-export`) is not modified.
- **Reused from `develop`:** `builders` (`Builder` trait, `GameInfo`, `Release`, `Need`, `Artifact`, `conformance`), `fixed` and `game` (`#![no_std]` with `default-features = false`), and approved dependencies `wasmparser`, `wasmi`, `wat` (dev-only), `anyhow`, `serde`.
- **Future Wasm-to-Z80 translator sharing:** When a second Z80 port (such as Master System) adopts the register-IR Wasm-to-Z80 translator, the Z80 emitter and Wasm lowering will live in a shared crate before any second port duplicates them.

## Steps

Stage 1 (Honest machine) puts all shared Sega 8-bit hardware in `crates/sega8_hw` from Step 1 and is split into two pull requests of at most 10 commits each, every step under 300 engine source lines:

### Stage 1a (`feat/gamegear-s1a`, shared Z80A CPU in `crates/sega8_hw` and external instruction vectors)
1. `[GAMEGEAR-s1-1]` Create `crates/sega8_hw` (`--allow-new-member sega8_hw`) with Z80A registers, flags, memory/IO bus trait and T-state counter (~180 lines). First failing test: `crates/sega8_hw/tests/z80_bus_and_reset.rs`.
2. `[GAMEGEAR-s1-2]` Implement Z80A 8-bit load, exchange, and 8-bit ALU opcodes with exact T-states in `crates/sega8_hw` (~260 lines). First failing test: `crates/sega8_hw/tests/z80_alu8.rs`.
3. `[GAMEGEAR-s1-3]` Implement Z80A 16-bit load, 16-bit ALU, push/pop, and control-flow opcodes (JP/JR/CALL/RET/RST/DJNZ/HALT) (~260 lines). First failing test: `crates/sega8_hw/tests/z80_control_and_alu16.rs`.
4. `[GAMEGEAR-s1-4]` Implement Z80A `CB`-prefixed bit, rotate, and shift opcodes (~200 lines). First failing test: `crates/sega8_hw/tests/z80_cb_ops.rs`.
5. `[GAMEGEAR-s1-5]` Implement Z80A `ED`-prefixed block transfer (`LDIR`/`LDDR`/`CPIR`), I/O (`IN`/`OUT`/`OUTI`/`OTIR`), `NEG`, `SBC/ADC HL`, and interrupt mode/RETI/RETN opcodes (~270 lines). First failing test: `crates/sega8_hw/tests/z80_ed_ops.rs`.
6. `[GAMEGEAR-s1-6]` Implement Z80A `DD`/`FD` (`IX`/`IY`) indexed opcodes and `DDCB`/`FDCB` indexed bit ops (~260 lines). First failing test: `crates/sega8_hw/tests/z80_indexed_ops.rs`.
7. `[GAMEGEAR-s1-7]` Implement Z80A maskable interrupt (`IM 1` vector `0x0038`), `NMI` (`0x0066`), and `RST` hardware vectors (~140 lines). First failing test: `crates/sega8_hw/tests/z80_interrupts_and_traps.rs`.
8. `[GAMEGEAR-s1-8]` Verify Z80A CPU against checked-in external Zilog Z80 CPU User Manual worked examples / SingleStepTests/z80 per-instruction test vectors (no test-time downloads; `cpu-reference`, ~100 lines data fixture + test). First failing test: `crates/sega8_hw/tests/cpu_reference_vectors.rs`.

### Stage 1b (`feat/gamegear-s1b`, shared Sega Mapper, Mode 4 VDP, Stereo PSG in `crates/sega8_hw`, plus `crates/build_gamegear` harness and Stage 1 evidence)
1. `[GAMEGEAR-s1-9]` Implement shared Sega Mapper (`0xFFFC..0xFFFF`, 16 KiB ROM banks, fixed `0x0000..0x03FF`, 32 KiB 2-bank SRAM) and dirty-memory power-on (`FF`, `55`, seeded PRNG) in `crates/sega8_hw` (~220 lines). First failing test: `crates/sega8_hw/tests/mapper_and_dirty_memory.rs`.
2. `[GAMEGEAR-s1-10]` Implement shared Mode 4 VDP registers, 16 KiB VRAM, 6-bit/12-bit CRAM latch, and 262-line * 228-T-state timing with active-display VRAM write rejection (< 29 T-states on lines 0..191 and 261) in `crates/sega8_hw` (~270 lines). First failing test: `crates/sega8_hw/tests/vdp_timing_and_cram.rs`.
3. `[GAMEGEAR-s1-11]` Implement shared Mode 4 VDP background tile rendering and 64-sprite / 8-per-scanline renderer with configurable SMS (256x192) and Game Gear (160x144 at `X+48, Y+24`) viewport crop in `crates/sega8_hw` (~260 lines). First failing test: `crates/sega8_hw/tests/vdp_render_160x144.rs`.
4. `[GAMEGEAR-s1-12]` Implement shared SN76489 PSG (port `0x7F` tone/noise/attenuation + Game Gear stereo panning port `0x06`) in `crates/sega8_hw` (~220 lines). First failing test: `crates/sega8_hw/tests/stereo_psg.rs`.
5. `[GAMEGEAR-s1-13]` Implement shared I/O ports (`0xDC` D-Pad + Buttons 1/2, `0x00` Start) and full machine loop stepping CPU + VDP + PSG by exact T-states in `crates/sega8_hw` (~200 lines). First failing test: `crates/sega8_hw/tests/machine_timing_and_io.rs`.
6. `[GAMEGEAR-s1-14]` Create `crates/build_gamegear` (`--allow-new-member build_gamegear`) wiring `sega8_hw` in Game Gear mode, add Stage 1 evidence tests (`timing`, `video-timing`, `dirty-memory`, `trap-vector`), and update port contract (~120 lines). First failing test: `crates/build_gamegear/tests/stage1_evidence.rs`.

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
