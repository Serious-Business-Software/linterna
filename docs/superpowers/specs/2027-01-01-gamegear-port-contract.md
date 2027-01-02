# Sega Game Gear port contract (GAMEGEAR)

Written before the code and kept true at every stage. `port_check.py` of the linterna-port-system skill reads the lists and the evidence table, so keep their shape.

## Facts

- Slug: gamegear
- Route: translator
- Output file: `<name>-<version>-<build>.gg`
- Screen refresh: 59.92 Hz (NTSC 3,579,545 Hz / (228 * 262))
- Target frame rate: 29.96 fps (half refresh, 1 game tick every 2 VDP frames, 119,472 Z80 T-states)
- Estimated frame rate: 29.96 fps on unchanged Game::draw via lean dirty-cell DrawList + narrow-width SSA Z80 (86,860 T-states steady, 27.3% headroom; 102,080 T-states worst event frame, 14.6% headroom)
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
- No runtime software rasterization of arbitrary vector/mesh/rotated items on the Z80: games keep a single `Game::draw(&state, &mut DrawList)` implementation (identical on desktop, headless `Session`, replays, and Game Gear), projected on the console by the lean dirty-cell `DrawList` projector in `crates/gamegear` (following `proto/gb-fast`'s `lean.rs` design). Items the hardware cannot render (meshes, rotations, alpha blends, custom materials) are counted in `Report::unsupported`.
- No dynamic heap growth past 16 KiB total linear memory (stack + static data + arena). Exceeding 16 KiB linear RAM, 512 KiB ROM, 448 tiles, or 16 colours per palette fails the build.
- No `std` library: games target `#![no_std]` with `default-features = false` on `fixed` and `game`.

## Speed estimate

One VDP frame is 59,736 Z80 T-states (262 scanlines * 228 T-states at 3.579545 MHz, 59.9227 Hz). At the target frame rate of 29.96 fps (half refresh), one game tick has a budget of **119,472 T-states** (2 VDP frames), with **15,732 T-states** per safe 69-line VBlank window for VRAM/CRAM transfers.

### How a game draws on the console (one `Game::draw`, lean dirty-cell projection)

Every Linterna game implements one `Game::draw(&state, &mut DrawList)` method. There is no second console-only draw method for game code to maintain, so desktop and Game Gear cannot drift apart.

- **Single interface:** `crates/gamegear` exports `gamegear::LeanRunner<G>` (mirroring `proto/gb-fast`'s `crates/gameboy/src/lean.rs`), which runs `G::tick` and `G::draw(&state, &mut list)` and projects `DrawList` into a compact wire buffer (`OUT_SPRITES`, `OUT_CELLS_CHANGED`, `OUT_PSG`, `OUT_SAT`, `OUT_CELLS`):
  - **Dirty-only map log (`MapLog`):** compares background `Fill` and `Text` items against the previous frame. When nothing changed (`Change::Nothing`), zero tilemap cells are rewritten; when a single HUD text line changed (`Change::Line(row)`), only that 20-cell row is updated; only layout changes (`Change::All`) rebuild the 20x18 visible tilemap.
  - **16-bit sprite projection:** small `Rect`, `Circle`, and `Sprite` items project directly into the 64-entry VDP SAT using 16-bit pixel coordinates, leaving the static 8x8 font and plain shape tiles in Bank 0 ROM.
- **Picture equivalence test:** Stage 4 adds `crates/gamegear/tests/lean_picture.rs`, which runs the same game state through both the full reference Mode 4 projector and `LeanRunner` and asserts pixel-identical 160x144 output (matching `crates/gameboy/tests/lean_picture.rs` in `proto/gb-fast`).
- **Native vs translated split:**
  - **Translated Wasm (Slot 1 ROM banks, narrow-width SSA Z80 lowering):** `Game::tick`, `Game::draw(&state, &mut DrawList)`, `MapLog` dirty check, 16-bit SAT projection, and PSG event dispatch.
  - **Native Z80 Bank 0 kernel (~5,120 bytes):** VBlank `OUTI` transfer of SAT + only changed tilemap rows (0 bytes when `Change::Nothing`, 40 bytes for 1 dirty row, 720 bytes for full 20x18 map), SN76489 stereo PSG register writes (`300 T`), input port polling (`80 T`), VBlank ISR (`400 T`), `i32`/`i64` arithmetic + quarter-square multiply table, Slot-1 bank trampoline, and chunk-staged SRAM Bank 1 save/load.

### Per-opcode Z80 T-state and code-size cost model

Following `proto/gb-fast` (`fast/{ssa,alloc,bytes,emit}`), the translator lowers Wasm to SSA, narrows each value to its live width (1, 2, 4, or 8 bytes), allocates registers (`A`, `BC`, `DE`, `HL`, `IX`/`IY`) and fixed Work RAM slots (for non-recursive functions; `IX+d` frames + depth guard for recursive functions), folds constant multiplies and divides into shifts/adds, and uses a quarter-square lookup table for 8x8/16x16 products. Every linear memory load/store includes the 16 KiB bounds check (`DE == 0 && HL + offset + width <= 16384`) before `set 7, h` maps `0x0000..0x3FFF` into Sega Mapper SRAM Bank 0 (`0x8000..0xBFFF`).

| Wasm opcode class | Full 32-bit T | Narrow SSA Z80 T | Z80 code bytes | Notes |
| --- | --- | --- | --- | --- |
| `local.get` / `local.set` / `local.tee` | 78 | 16..34 | 4..8 | Register or fixed 1/2/4 B Work RAM slot (`IX+d` if recursive) |
| `global.get` / `global.set` | 58 | 24..36 | 6 | Direct Work RAM address |
| `i32.const` | 44 | 10..24 | 3..6 | `LD r, n` / `LD rr, nn` for narrow values |
| `i32.load` / `i32.store` (8/16/32) | 170 / 185 | 95..155 / 105..170 | 5 | Bank 0 helper `CALL`: 16 KiB bounds check + `set 7, h` + 1/2/4 B transfer |
| `i32.add` / `i32.sub` / `i32.bit` | 76 / 75 | 15..56 / 16..64 | 2..12 | 8/16-bit register ALU when narrow; 32-bit `DE:HL` when wide |
| `i32.cmp` / `i32.shift` | 68 / 95 | 18..46 / 24..64 | 3..5 | Narrow register cmp/shift; helper when wide |
| `i32.mul` (variable / constant) | 1,100 | 750 / 40..120 | 3 | Quarter-square table (10 8x8 products + carries); constant mul folds to shifts/adds |
| `i32.div` / `i32.rem` (variable / constant) | 3,200 | 3,200 / 60..400 | 3 | 32-pass restoring divide (~100 T/pass); constant div folds to shifts/reciprocal |
| `i64.const` | 88 | 48 | 11 | 8-byte immediate load |
| `i64.load` / `i64.store` | 240 | 210 | 5 | Includes 16 KiB bounds check + 8-byte transfer |
| `i64.add` / `i64.sub` / `i64.bit` / `i64.cmp` | 145 / 125 / 140 | 110 / 95 / 105 | 3 | Bank 0 helper `CALL` |
| `i64.mul` | 3,800 | 3,800 (1,450 `Fx` fast path) | 3 | Full 64x64 helper (3,800 T); 32x32->64 quarter-square fast path for `Fx::mul` (1,450 T) |
| `i64.div` / `i64.rem` (variable / constant) | 12,500 | 12,500 / 120..500 | 3 | 64-pass restoring divide (~4x 32-bit); constant div folds to shifts |
| `i64.shift` (`shl` / `shr_s` / `shr_u`) | 190 | 140 | 3 | Bank 0 helper (byte-aligned `>> 16` for `Fx::mul` is ~65 T) |
| `i64.extend_i32_*` / `i32.wrap_i64` | 54 / 24 | 36 / 12 | 3 / 2 | Sign/zero extend and low-32 truncate |
| `call` (intra-bank) / `return` | 150 / 95 | 85 / 55 | 3 / 4 | Leaf direct `CALL`/`RET`; depth guard + `IX` frame when recursive |
| Cross-bank `call` surcharge (Slot 1) | +96 | +96 | 6 | `CALL trampoline` (3 B) + bank (1 B) + addr (2 B); saves/switches/restores `0xFFFE` |
| `br` / `br_if` / `select` | 44 / 58 | 22..32 / 42 | 3..6 | Conditional/unconditional jump |
| `memory.copy` / `memory.fill` | 140 + 21/B | 110 + 21/B | 5 | Bounds check + native Z80 `LDIR` |

### Compiled real-game spike (`pocket_coin`-scale, unchanged `Game::draw`)

Re-estimated against `proto/gb-fast` (`crates/gameboy/src/lean.rs` + `crates/build_gameboy/src/fast/`) and our compiled `#![no_std]` `pocket_coin`-scale `Game` (`gg_real_spike`: `Fx` Q16.16 physics via `i64.mul`, `ctx.rand`, `ctx.emit`, `"COIN 00  T30"` HUD text, 8 sprites, saves; `opt-level = "z"`, `lto = true`, `-C link-arg=-zstack-size=2048`):

- **Reference measurement (`proto/gb-fast` on SM83):** Runs unchanged `pocket_coin` (`DrawList` included, 2 game ticks per 30 fps picture, text, sound, saves) in **~102,000 SM83 cycles** out of 140,448 using **81 KiB** of code.
- **Game Gear estimate (unchanged `Game::draw` + `LeanRunner` + narrow-width SSA Z80, 30 Hz = 1 tick per 29.96 fps picture, 119,472 T-state budget):**
  - `gg_step_drawlist` executes **2,036 raw Wasm ops/frame** avg (**2,523 worst event frame**) plus ~350 ops for `MapLog` dirty-row check (~2,386 steady / ~2,873 worst ops). Constant divides (`div_ceil(30)`, `% span`) fold to shifts/short helpers; variable `i32.mul` (3/frame) uses the 750 T quarter-square helper and `Fx::mul` (3.41/frame) uses `i64.mul`.
  - With narrow-width SSA (most coordinates, flags, and tile indices narrowed to 8/16 bits at ~28 T weighted avg): **~67,200 T-states steady** (**~82,000 T worst event frame**).
  - `DrawList` `LDIR` copies (5 items * 120 B * 21 T): **12,600 T-states**.
  - Cross-bank calls (10 calls/frame * 96 T): **960 T-states**.
  - Native Z80 kernel + hardware overhead (SAT + 1 dirty HUD row `OUTI` + PSG + IO + ISR): **6,100 T-states** (6,520 T on HUD/sound event frame).
  - **Total (unchanged `Game::draw` + lean `DrawList`):** **~86,860 T-states steady** (**29.96 fps**, 2 VDP frames; **27.3% headroom** vs 119,472 T) and **~102,080 T-states worst event frame** (**29.96 fps**, 2 VDP frames; **14.6% headroom**).
  - **Boot (`gg_init`):** 207 raw ops (~13,859 T-states = **0.004 s**, limit 2.0 s).
- **Direct-path fallback note:** Only if Stage 2/4 measurements on the real Z80 emulator miss 119,472 T-states on a heavier game would we revisit a direct sprite path; keeping one `Game::draw` via `LeanRunner` + narrow-width SSA is the primary design.

### Code size in Z80 bytes and ROM banking

- **Size-tuned spike (`gg_real_spike`, 3,236 static Wasm ops across 33 functions):** **19,558 Z80 bytes** (~6.04 Z80 bytes/op) + **5,120 B Bank 0 kernel** = **2 Slot-1 16 KiB ROM banks** (48 KiB total ROM; 9.4% of the 512 KiB / 32-bank limit).
- **Unchanged `pocket_coin` with narrow-width SSA (comparable to `proto/gb-fast`'s 81 KiB SM83 binary):** **~80 to 95 KiB of Z80 code** + **5,120 B Bank 0 kernel** = **6 Slot-1 16 KiB ROM banks** (112 KiB total ROM; 21.9% of the 512 KiB / 32-bank limit), or up to ~155 KiB (10 Slot-1 banks, 176 KiB / 34.4% of ROM) for an un-narrowed speed-tuned 25,674-op build, leaving over 336 KiB for tiles, palettes, and PSG music.

## Shared code

- **Shared Sega 8-bit hardware crate (`crates/sega8_hw`, built from Stage 1a Step 1):** The Zilog Z80A CPU, Mode 4 VDP (configurable between Master System 256x192 / 6-bit CRAM and Game Gear 160x144 / 12-bit CRAM), SN76489 PSG (mono + Game Gear stereo port `0x06`), and Sega Mapper (`0xFFFC..0xFFFF` + dirty-memory power-on) are built directly in `crates/sega8_hw` from the very first Stage 1 commit rather than inside `crates/build_gamegear`. Both Game Gear and any future/refactored Master System port depend on `crates/sega8_hw` with zero duplication. PR #109 (`feat/sms-export`) is not modified.
- **Reused from `develop`:** `builders` (`Builder` trait, `GameInfo`, `Release`, `Need`, `Artifact`, `conformance`), `fixed` and `game` (`#![no_std]` with `default-features = false`), and approved dependencies `wasmparser`, `wasmi`, `wat` (dev-only), `anyhow`, `serde`.
- **Future Wasm-to-Z80 translator sharing:** When a second Z80 port (such as Master System) adopts the register-IR Wasm-to-Z80 translator, the Z80 emitter and Wasm lowering will live in a shared crate before any second port duplicates them.

## Steps

Stage 1 (Honest machine) puts all shared Sega 8-bit hardware in `crates/sega8_hw` from Step 1 in one PR of 10 commits, every step under 300 engine source lines:

1. `[GAMEGEAR-s1-1]` Create `crates/sega8_hw` (`--allow-new-member sega8_hw`) with Z80A registers, flags, `Bus` trait, T-state counter, and 8-bit load/exchange/misc opcodes (~260 lines). First failing test: `crates/sega8_hw/tests/z80_bus_and_ld8.rs`.
2. `[GAMEGEAR-s1-2]` Implement Z80A 8-bit ALU and 16-bit load/ALU/stack opcodes with exact T-states (~270 lines). First failing test: `crates/sega8_hw/tests/z80_alu_and_stack.rs`.
3. `[GAMEGEAR-s1-3]` Implement Z80A control flow (JP/JR/CALL/RET/RST/DJNZ/HALT), IM 1/NMI interrupts, and `CB`-prefixed bit/rotate/shift opcodes (~270 lines). First failing test: `crates/sega8_hw/tests/z80_control_and_cb.rs`.
4. `[GAMEGEAR-s1-4]` Implement Z80A `ED`-prefixed block transfer (`LDIR`/`LDDR`/`CPIR`), I/O (`IN`/`OUT`/`OUTI`/`OTIR`), `NEG`, `ADC/SBC HL`, and `RETI`/`RETN` opcodes (~250 lines). First failing test: `crates/sega8_hw/tests/z80_ed_ops.rs`.
5. `[GAMEGEAR-s1-5]` Implement Z80A `DD`/`FD` (`IX`/`IY`) indexed opcodes and `DDCB`/`FDCB` indexed bit ops, and verify against checked-in external Zilog Z80 CPU User Manual worked examples (`cpu-reference`, ~270 lines). First failing test: `crates/sega8_hw/tests/cpu_reference_vectors.rs`.
6. `[GAMEGEAR-s1-6]` Implement shared Sega Mapper (`0xFFFC..0xFFFF`, 16 KiB ROM banks, fixed `0x0000..0x03FF`, 32 KiB 2-bank SRAM) and dirty-memory power-on (`FF`, `55`, seeded PRNG) (~230 lines). First failing test: `crates/sega8_hw/tests/mapper_and_dirty_memory.rs`.
7. `[GAMEGEAR-s1-7]` Implement shared Mode 4 VDP registers, 16 KiB VRAM, 6-bit SMS / 12-bit Game Gear CRAM latch, and 262-line * 228-T-state timing with active-display VRAM write rejection (< 29 T-states on lines 0..191 and 261) (~270 lines). First failing test: `crates/sega8_hw/tests/vdp_timing_and_cram.rs`.
8. `[GAMEGEAR-s1-8]` Implement shared Mode 4 VDP background tile rendering and 64-sprite / 8-per-scanline renderer with SMS (256x192) and Game Gear (160x144 at `X+48, Y+24`) viewport crop (~270 lines). First failing test: `crates/sega8_hw/tests/vdp_render_modes.rs`.
9. `[GAMEGEAR-s1-9]` Implement shared SN76489 PSG (port `0x7F` tone/noise/attenuation + Game Gear stereo port `0x06`) and SMS/Game Gear I/O ports (`0xDC`/`0xDD` + `0x00` Start) (~260 lines). First failing test: `crates/sega8_hw/tests/psg_and_io.rs`.
10. `[GAMEGEAR-s1-10]` Implement shared `Machine` loop stepping CPU + VDP + PSG by exact T-states in SMS or Game Gear mode, add Stage 1 evidence tests (`timing`, `video-timing`, `dirty-memory`, `trap-vector`), and update port contract evidence (~220 lines). First failing test: `crates/sega8_hw/tests/stage1_evidence.rs`.

## Evidence

| Id | Status | Test | Measured |
| --- | --- | --- | --- |
| `cpu-reference` | pass | `crates/sega8_hw/tests/cpu_reference_vectors.rs::zilog_um0080_worked_examples` | Zilog Z80 CPU User Manual (UM008011-0816) worked examples for ALU8 (ADD/ADC/SUB/SBC/AND/XOR/OR/CP/DAA add+sub), CB shifts (SRA/SRL/SLA), LDIR/CPIR/OTIR, RLD/RRD, NEG, IX/IY, DDCB match exact registers, flags, and T-states (14..23 T) |
| `timing` | pass | `crates/sega8_hw/tests/stage1_evidence.rs::known_loop_takes_documented_tstates_and_frame_budget` | 256-iteration DJNZ loop + 4-byte LDIR transfer takes exactly 3,443 T-states and 1 full VDP frame takes exactly 59,736 T-states (262 * 228) |
| `video-timing` | pass | `crates/sega8_hw/tests/stage1_evidence.rs::late_active_display_vram_write_is_dropped_and_counted` | Active-display VRAM/CRAM writes (18 T < 29 T) and line-261 prefetch writes are dropped and counted, while VBlank 16-T writes succeed (0 drops) |
| `dirty-memory` | pass | `crates/sega8_hw/tests/stage1_evidence.rs::dirty_memory_patterns_power_on_ff_55_and_seeded` | Work RAM, SRAM, VRAM, and CRAM initialize to 0xFF (AllFf), 0x55 (Pattern55), and non-constant Seeded(0xCAFE_BABE) bytes across GG and SMS |
| `trap-vector` | pass | `crates/sega8_hw/tests/stage1_evidence.rs::trap_follows_program_rst_vector_and_never_halts_emulator` | RST 0x38 pushes return PC 0x0006 onto stack (SP 0xDFF0 -> 0xDFEE) and jumps to ROM handler at 0x0038 without emulator interception; handler writes 0xEE to 0xC000 and halts |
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
