# Sega Master System port contract (SMS)

Written before the code and kept true at every stage. `port_check.py` of the linterna-port-system skill reads the lists and the evidence table, so keep their shape.

This port reuses the shared Sega 8-bit hardware crate (`crates/sega8_hw`, landed on `develop` in `[GAMEGEAR-s1-1]`..`[GAMEGEAR-s1-10]`) and the shared narrow-width SSA Z80 translator design from `docs/superpowers/specs/2027-01-01-gamegear-port-contract.md`. Sections below focus on what differs from the Game Gear (controllers, screen size, colours, mono sound, cartridge RAM, limits, and the sample game) while keeping every required limit, control, and budget explicit. PR #109 (`origin/feat/sms-export`) is kept only as a sketch to copy portable pieces from and is not added to.

## Facts

- Slug: sms
- Route: translator
- Output file: `<name>-<version>-<build>.sms`
- Screen refresh: 59.92 Hz (NTSC 3,579,545 Hz / (228 * 262))
- Target frame rate: 29.96 fps (half refresh, 1 game tick every 2 VDP frames, 119,472 Z80 T-states)
- Estimated frame rate: 29.96 fps via safe `sms::SmsFrame` wire buffer (`#![forbid(unsafe_code)]`, `opt-level = 3`) + narrow-width SSA Z80 with sound 32-bit SRAM helpers (94,503 T-states steady, 20.9% headroom; 102,205 T-states worst event frame, 14.5% headroom)
- Measured frame rate: TBD
- Boot limit in seconds: 2.0

The target is the screen refresh, or an even part of it, and at least half of it. A lower one needs a line here starting "Owner approved:" with the date and the owner's words.

## Limits

Each with its source (a link or a manual's page) and where a game that goes over it is stopped. Hardware identical to the Game Gear (Z80A clock, 262-line NTSC VDP frame, 69-line VBlank, Sega Mapper banking) is shared via `crates/sega8_hw`; Master System differences are noted explicitly.

| Limit | Value | Source | Enforced by |
| --- | --- | --- | --- |
| Processor and clock | Zilog Z80A at 3.579545 MHz (same as Game Gear; shared in `crates/sega8_hw`) | SMS Power! Hardware Reference (`https://www.smspower.org/Development/OfficialDocs`) | `crates/sega8_hw` Z80 cycle counter and Stage 2/4/5 `speed` tests |
| Cycles in one frame | 59,736 T-states per NTSC VDP frame (262 scanlines * 228 T-states/line, 59.9227 Hz); 119,472 T-states per 29.96 fps game tick | SMS Power! VDP Documentation (`https://www.smspower.org/Development/VDP`) | `crates/sega8_hw` frame scheduler and `speed` test |
| Cycles and bytes in one blank period | 69 safe VBlank scanlines (lines 192..260; line 261 prefetches sprites) = 15,732 T-states; safe transfer budget ~940 bytes via unrolled `OUTI` (16 T/byte) or ~720 bytes via `OTIR` (21 T/byte) after ISR (400 T) and per-region VDP address setups (~50 T each). Active-display VRAM/CRAM writes closer than 29 T-states (lines 0..191 and 261) are dropped and counted. Unlike Game Gear's 720-byte 20x18 viewport, a full SMS 32x24 visible nametable (1,536 bytes) exceeds one VBlank: live frames send only dirty rows (64 B/row, capped at <= 10 dirty rows = 640 B + 192 B SAT + 12 VDP setups 600 T + 400 T ISR = 14,312 T < 15,732 T); full-screen scene transitions (`Change::All`) blank the display (`VDP reg 1 bit 6 = 0`) for one clean burst or split across 3 VBlanks (8 rows = 512 B + 192 B SAT + 10 VDP setups 500 T + 400 T ISR = 12,164 T < 15,732 T) | SMS Power! VDP Documentation (`https://www.smspower.org/Development/VDP`, "VRAM access timing") | `crates/sega8_hw` VDP timing check (`video-timing`) and `video-budget` test |
| RAM, and what is left for the game | 8 KiB internal Work RAM (`0xC000..0xDFFF`, mirrored at `0xE000..0xFFFF`; Z80 `SP` starts at `0xDFF0`, safely below the `0xDFFC..0xDFFF` RAM shadow written through when the Z80 writes the Sega Mapper registers at `0xFFFC..0xFFFF`) + 32 KiB standard Sega Mapper cartridge SRAM (two 16 KiB banks at `0x8000..0xBFFF`, controlled by `$FFFC` bit 3 enable / bit 2 bank; fixes PR #109's non-hardware 512 KiB SRAM). Internal Work RAM holds Z80 stack, Wasm value/call stack with explicit depth/collision guard (fixing PR #109's unguarded `op_call`), shadow SAT/dirty row queue, save staging buffer, and runtime state. SRAM Bank 0 gives 16 KiB direct-mapped Wasm linear memory (stack + static data + arena <= 16 KiB); SRAM Bank 1 is reserved for battery-backed saves. Boot clears Bank 0 without touching Bank 1 | SMS Power! Memory Map & Sega Mapper (`https://www.smspower.org/Development/MemoryMap`, `https://www.smspower.org/Development/Mappers`) | `crates/build_sms/src/fit.rs` rejects Wasm linear memory/static footprint > 16 KiB; runtime traps via `RST 0x30` (`0x0030`, avoiding IM 1 VBlank IRQ `0x0038` and Pause NMI `0x0066`) on access >= 16,384 or stack overflow |
| Program size and banking | Sega Mapper (`0xFFFC..0xFFFF`): Slot 0 (`0x0000..0x3FFF`, Bank 0 kernel with `0x0000..0x03FF` hardware-fixed) and Slot 1 (`0x4000..0x7FFF`, switchable 16 KiB ROM banks; Bank 1 reserves `0x7FF0..0x7FFF` for the 16-byte `TMR SEGA` BIOS header and 16-bit checksum) while Slot 2 (`0x8000..0xBFFF`) maps SRAM Bank 0. `fit.rs` caps ROM at 512 KiB (32 banks: Bank 0 kernel + 31 Slot-1 code/asset banks, largest standard SMS cartridge with SRAM) | SMS Power! Mappers & ROM Header (`https://www.smspower.org/Development/Mappers`, `https://www.smspower.org/Development/ROMHeader`) | `crates/build_sms/src/fit.rs` rejects ROM > 512 KiB with exact byte count and bank breakdown |
| Save memory | 16 KiB battery-backed SRAM (Sega Mapper SRAM Bank 1, `$FFFC` bits 3 and 2 set). Switching to Bank 1 unmaps Bank 0 (Wasm linear memory), so save payloads (up to 4 KiB per slot) are chunk-staged through internal Work RAM into an atomic double-buffered slot with CRC/checksum so torn or empty saves are rejected | SMS Power! Mappers (`https://www.smspower.org/Development/Mappers`, `$FFFC` RAM control) | `crates/sms` save store and `crates/build_sms/src/fit.rs` reject save payloads > 4 KiB per slot |
| Screen size, tiles and layers | Full Mode 4 256x192 pixels (32x24 visible 8x8 tiles; differs from Game Gear's 160x144 / 20x18 crop). 16 KiB VRAM holds 1 background nametable layer (32x28 tiles, 1,792 bytes, horizontal/vertical scroll) and up to 448 unique 4bpp 8x8 tiles (32 bytes/tile) alongside the SAT | SMS Power! VDP Documentation (`https://www.smspower.org/Development/VDP`) | `crates/build_sms/src/fit.rs` rejects tile sets > 448 tiles |
| Sprites, in all and on one line | 64 hardware sprites total in SAT (`0x3F00`, `0xD0` Y-terminator), 8x8 or 8x16 mode, max 8 sprites per scanline (same VDP hardware limit as Game Gear, across the full 256px width) | SMS Power! VDP Documentation (`https://www.smspower.org/Development/VDP`, "Sprites") | `crates/sms` projector caps at 64 sprites / 8 per scanline, shifts SAT raw `Y = 0xD0` (screen `Y = 209`) to `0xCF` so a live entry never terminates the SAT early, and counts overflow in its report |
| Colours and palettes | 32-byte CRAM = 32 simultaneous colours from a 64-colour 6-bit RGB palette (`--BBGGRR`, 2 bits/channel: steps `0, 85, 170, 255`; differs from Game Gear's 64-byte 12-bit 4,096-colour CRAM and needs no 2-byte CRAM latch). Palette 0 (16 BG colours) and Palette 1 (16 sprite colours, index 0 transparent for sprites; BG tiles may also select palette 1 via nametable bit 11) | SMS Power! VDP Documentation (`https://www.smspower.org/Development/VDP`, "CRAM") | `crates/build_sms/src/fit.rs` rejects assets exceeding 16 BG or 15+transparent sprite colours; 24-bit sRGB quantized to 2-bit channels |
| Sound channels | Mono Texas Instruments SN76489 PSG on I/O port `0x7F`: 3 square-wave tone channels (10-bit frequency, 4-bit attenuation) + 1 noise channel (periodic/white, 3 preset rates or Tone 2 rate, 4-bit attenuation). Differs from Game Gear: no stereo panning register at port `0x06`. Optional Japanese FM YM2413 add-on is out of scope for v1 | SMS Power! SN76489 Documentation (`https://www.smspower.org/Development/SN76489`) | `crates/sms` sound driver drops excess voices (> 3 tone + 1 noise) and counts dropped voices in its report |
| Players | 2 players natively via two 9-pin DE-9 Control Pad ports (`0xDC` and `0xDD`, active low), plus console `PAUSE` (NMI `0x0066`) and SMS 1 console `RESET` (`0xDD` bit 4, active low; absent on SMS II). Differs from Game Gear's 1-player handheld | SMS Power! Port I/O (`https://www.smspower.org/Development/PortIO`) | `crates/sms/src/pad.rs` exposes players 0 and 1; `fit.rs` warns/rejects > 2-player configs |

## Controls

Only what the Master System has: two Control Pads (D-Pad, Button 1 / Start, Button 2) and the console's physical `PAUSE` and SMS 1 `RESET` buttons. Unlike PR #109's sketch, `crates/game/src/input.rs` is not modified with console-named aliases; `crates/sms/src/pad.rs` maps directly to existing `game::buttons` and `PlayerInput::axis`.

| Button | Hardware bit | `game::buttons` | Keyboard | Gamepad |
| --- | --- | --- | --- | --- |
| P1 D-Pad Up | Port `0xDC` bit 0 (active low) | P1 `PlayerInput::axis[1] = +1` | `KeyW` | P1 `DPadUp` / `LeftY+` |
| P1 D-Pad Down | Port `0xDC` bit 1 (active low) | P1 `PlayerInput::axis[1] = -1` | `KeyS` | P1 `DPadDown` / `LeftY-` |
| P1 D-Pad Left | Port `0xDC` bit 2 (active low) | P1 `PlayerInput::axis[0] = -1` | `KeyA` | P1 `DPadLeft` / `LeftX-` |
| P1 D-Pad Right | Port `0xDC` bit 3 (active low) | P1 `PlayerInput::axis[0] = +1` | `KeyD` | P1 `DPadRight` / `LeftX+` |
| P1 Button 1 (`1 / Start`) | Port `0xDC` bit 4 (active low) | P1 `buttons::ACTION` | `KeyJ` / `ShiftLeft` / `ShiftRight` | P1 `South` |
| P1 Button 2 (`2`) | Port `0xDC` bit 5 (active low) | P1 `buttons::SECONDARY` | `KeyK` (sample game desktop `ActionManifest`; engine default is `Mouse::Right`) | P1 `West` |
| Console `PAUSE` | Z80 NMI vector `0x0066` (edge-triggered, latched per tick) | P1 `buttons::START` | `Space` | P1 `Start` |
| Console `RESET` (SMS 1) | Port `0xDD` bit 4 (active low; absent on SMS II, optional soft reset) | P1 `buttons::BACK` | `Backspace` | P1 `Select` |
| P2 D-Pad Up | Port `0xDC` bit 6 (active low) | P2 `PlayerInput::axis[1] = +1` | `ArrowUp` | P2 `DPadUp` / `LeftY+` |
| P2 D-Pad Down | Port `0xDC` bit 7 (active low) | P2 `PlayerInput::axis[1] = -1` | `ArrowDown` | P2 `DPadDown` / `LeftY-` |
| P2 D-Pad Left | Port `0xDD` bit 0 (active low) | P2 `PlayerInput::axis[0] = -1` | `ArrowLeft` | P2 `DPadLeft` / `LeftX-` |
| P2 D-Pad Right | Port `0xDD` bit 1 (active low) | P2 `PlayerInput::axis[0] = +1` | `ArrowRight` | P2 `DPadRight` / `LeftX+` |
| P2 Button 1 (`1 / Start`) | Port `0xDD` bit 2 (active low) | P2 `buttons::ACTION` | `Slash` | P2 `South` |
| P2 Button 2 (`2`) | Port `0xDD` bit 3 (active low) | P2 `buttons::SECONDARY` | `Period` (sample game desktop `ActionManifest`; engine default has `pad:West` only) | P2 `West` |

Opposite D-Pad directions pressed simultaneously cancel to 0 on that axis for both players. All 14 inputs map to existing `game::buttons` and `PlayerInput::axis` with zero changes to engine crates.

## What a game cannot do here

- No floating-point operations (`f32`/`f64`): reachable float Wasm instructions fail the build and name the offending function.
- No 3D rendering, lights, occluders, shaders, materials, render targets, alpha blending, rotated sprites, or video playback.
- No stereo panning (Game Gear port `0x06`), no FM YM2413 synth (v1), and no PCM/WAV/Ogg audio playback: mono SN76489 PSG (3 tone + 1 noise) only.
- No 64+ colour scenes, no > 448 unique tiles, and no > 64 sprites / > 8 sprites per scanline.
- No full-screen 32x24 nametable rewrite inside a single active VBlank without blanking the display or splitting across 3 VBlanks.
- No linear memory above 16 KiB (SRAM Bank 0) or cartridge SRAM above 32 KiB total (Bank 0 linear memory + Bank 1 saves). PR #109's non-hardware 512 KiB SRAM is disallowed.
- No silent boot failure: if game initialization returns an error, the console traps visibly on `RST 0x30` (`0x0030`) rather than showing a blank screen.
- No Light Phaser, 3D Glasses, Paddle Control, online netplay, mouse/touch input, or `std` library.

## Speed estimate

One NTSC VDP frame is 59,736 Z80 T-states (262 * 228 at 3.579545 MHz). At the target frame rate of **29.96 fps** (half refresh, 1 game tick every 2 VDP frames), one tick has a budget of **119,472 T-states** (spanning 2 VBlank ISRs = 800 T), with **15,732 T-states** per safe 69-line VBlank window (~940 bytes via unrolled `OUTI` after ISR and VDP address setup).

### Why PR #109 (and 12-item translated `DrawList`) missed the target, and the SMS design

PR #109 translated nearly every Wasm operation into a helper call on a software stack (~44M Z80 instructions / ~49+ s per tick) and wrote the whole 1,792-byte nametable without VBlank checks. Measuring our compiled 2-player 256x192 `EmeraldRun` spike (`sms_spike_wasm`) also showed that pushing 12 76-byte `DrawItem`s into `game::DrawList` and scanning them back out in translated Wasm executes **6,124 `wasmi` ops + 1,814 bytes of `memory.copy` (`LDIR` = 38,094 T)** per frame, which exceeds 119,472 T (~15 fps).

Three safe, buildable design choices bring the full 2-player 256x192 game cleanly inside 119,472 T with zero `unsafe` in `crates/sms` and zero `build_web` breakage:

- **100% safe `sms::SmsFrame` wire buffer (`#![forbid(unsafe_code)]`, no `extern "C"`, no `#[cfg(target_arch = "wasm32")]`):** `crates/sms` defines a plain safe Rust `SmsFrame` struct (`sat_y: [u8; 64]`, `sat_xn: [u8; 128]`, `sat_count: u8`, dirty-row bitmask, HUD cells, PSG event slot). An SMS game writes its scene once into `SmsFrame`: on desktop, web (`build_web`), headless `Session`, and replays, `Game::draw(&state, &mut DrawList)` converts `SmsFrame` into `DrawList`; on Master System, `build_sms`'s generated Wasm staging wrapper calls `draw_sms` directly into a static `SmsFrame` buffer in SRAM Bank 0, which the native Bank 0 Z80 kernel reads after `sms_step` returns (zero `LDIR` copies, zero `DrawItem` allocation/drop, and Stage 4 verifies pixel-identical 256x192 output between both paths). Small unchanged `Game::draw(&state, &mut DrawList)` games (<= 5 items, like Game Gear's `pocket_coin`) remain supported via the shared `LeanRunner` path; heavier 2-player 256x192 SMS scenes use `SmsFrame`.
- **Speed-tuned Wasm (`opt-level = 3`, `lto = true`):** Because the Sega Mapper provides 512 KiB of ROM while a compiled game uses < 10% of it, staging with `opt-level = 3` instead of `opt-level = "z"` trades ~8 KiB of ROM to cut executed ops by 29% (`2,990 -> 2,113` steady, `3,285 -> 2,270` event).
- **Narrow-width SSA Z80 + sound 32-bit SRAM bounds checks:** Reuses the Game Gear narrow-width SSA register allocator (8/16-bit register ops, fixed Work RAM slots for non-recursive locals, `IX+d` frames + explicit depth/collision guard for recursive calls, constant mul/div folding, quarter-square multiply table, `Fx::mul` 32x32->64 fast path at 1,450 T). Memory loads/stores are 100% sound:
  - **Compile-time constant addresses** (`i32.const A; i32.load/store offset=O` where `A + O + width <= 16,384` is checked at compile time): emit direct Z80 `LD HL,(0x8000+a)` + `LD DE,(0x8000+a+2)` (**36 T**, 7 bytes).
  - **Dynamic addresses:** call the Bank 0 bounds-checked helper checking full 32-bit `DE == 0`, `HL + offset` carry, and `HL + offset + width <= 16,384` before `SET 7, H` (**165 T load / 185 T store**, 5-byte `CALL`, trapping on `RST 0x30` at `0x0030` on any out-of-range or boundary-straddling access so Work RAM at `0xC000` can never be corrupted and IM 1 VBlank IRQ at `0x0038` is never disturbed).
- **Native Z80 Bank 0 kernel (~5,120 B) vs translated Wasm (Slot 1 banks):**
  - **Translated Wasm:** `Game::tick`, `draw_sms` into `SmsFrame`, and PSG event dispatch.
  - **Native Z80 kernel:** 2 VBlank ISRs per tick (800 T), VBlank `OUTI` transfer of SAT (192 B = 3,072 T + 2 SAT setups 100 T) + dirty nametable rows (0 B when unchanged; **64 B** = 1,024 T + 50 T setup for 1 dirty 32-cell HUD row; <= 10 dirty rows = 640 B + 192 B SAT + 12 setups 600 T + 400 T ISR = 14,312 T < 15,732 T; full 32x24 `Change::All` transitions blank the display for one ~25,000 T burst or split across 3 VBlanks at 8 rows = 512 B + 192 B SAT + 10 setups 500 T + 400 T ISR = 12,164 T < 15,732 T), mono SN76489 writes (240 T), 2-player `0xDC`/`0xDD` + NMI pause polling (120 T), `i32`/`i64` helpers, Slot-1 bank trampoline (+96 T/cross-bank call), and chunk-staged SRAM Bank 1 save/load.

### Compiled real-game spike (`EmeraldRun`, 256x192, 2-player, `wasmi` eager mode)

Measured on a throwaway compiled `#![no_std]` `game::Game` (`sms_spike_wasm`, not committed) implementing 2-player `EmeraldRun` (256x192, integer pixel coordinates matching PR #109's sketch, 3 emeralds, 3 patrol drones, 4 pulse bolts, dash/shield, `ctx.rand`, `ctx.emit`, score/timer HUD, 10 active hardware sprites written into safe `SmsFrame`; `opt-level = 3`, `lto = true`, `-C link-arg=-zstack-size=2048`), compiled to `wasm32-unknown-unknown` and metered with `wasmi` 2.0.6 (`CompilationMode::Eager`, zero lazy-translation fuel) + `wasmparser` 0.264.0 over 120 frames of active 2-player gameplay:

- **Compiled `.wasm` & Linear RAM footprint (vs 16 KiB SRAM Bank 0 limit):** 12,221 B `.wasm`, 16 functions, **4,328 static Wasm ops**, 0 float ops; 2,048 B stack + 616 B static data + `Runner`/`SmsFrame` BSS + scratch arena = **~5.2 KiB** (33% of 16 KiB SRAM Bank 0, > 10 KiB headroom).
- **Measured `wasmi` eager fuel (0 `memory.copy` bytes per frame):**
  - `sms_init` (boot): **198 op fuel + 320 bulk bytes** (~15,000 T-states = **0.004 s**, well under 2.0 s limit).
  - Steady gameplay (103/120 frames): **2,113 op fuel avg**, **0 bulk bytes**.
  - Event frames (shoot, dash, pickup, HUD change; 17/120 frames): **2,270 op fuel max**, **0 bulk bytes**.

Per-opcode-class mix across all 4,328 static ops of `sms_spike_wasm` priced with conservative sound Z80A helper costs (`182,732 T / 4,328 = 42.22 T/op` weighted average; Stage 2 validates live Z80 T-states directly on `crates/sega8_hw`):

| Opcode class | Static ops | Share | Unit Z80 T | Subtotal | Notes |
| --- | --- | --- | --- | --- | --- |
| `local` | 1,435 | 33.2% | 24 | 34,440 T | Register or fixed 1/2/4 B Work RAM slot |
| `i32.const` | 969 | 22.4% | 16 | 15,504 T | Narrow `LD r,n` / `LD rr,nn` |
| `branch` | 416 | 9.6% | 30 | 12,480 T | Conditional/unconditional jump |
| `i32.alu` | 378 | 8.7% | 32 | 12,096 T | 8/16-bit register ALU when narrow; 32-bit when wide |
| `i32.load` (static / dynamic) | 123 / 314 | 10.1% | 36 / 165 | 56,238 T | 123 compile-time-checked direct; 314 sound 32-bit Bank 0 helper |
| `i32.cmp` / `i32.shift` | 308 | 7.1% | 31 | 9,636 T | Narrow register cmp/shift |
| `i32.store` (static / dynamic) | 75 / 108 | 4.2% | 36 / 185 | 22,680 T | 75 compile-time-checked direct; 108 sound 32-bit Bank 0 helper |
| `i64.*` (const/load/store/cmp) | 75 | 1.7% | 158 | 11,843 T | 64-bit loads (230 T), stores (240 T), consts (48 T); `i64.mul` (`Fx`) = 1,450 T |
| `call` / `return` | 37 | 0.9% | 83 | 3,085 T | Direct `CALL`/`RET` (plus depth guard if recursive) |
| `i32.mul` / `i32.div` (const) + `global` + `mem.bulk` + `other` | 90 | 2.1% | 51 | 4,730 T | Constant `/ 30` and stride folds; `LDIR` = 110 + 21/B |

- **Projected Z80 T-state total at 29.96 fps (119,472 T-state budget):**
  - Translated Wasm (`2,113 * 42.22` steady; `2,270 * 42.22` max event): **89,211 T steady** / **95,839 T max event**.
  - Cross-bank Slot-1 calls (10 calls/frame * 96 T): **960 T**.
  - Native Z80 kernel + SMS hardware I/O (2 VBlank ISRs 800 T + 64-sprite SAT `OUTI` 3,072 T + 2 SAT setups 100 T + mono PSG 240 T + 2P `0xDC`/`0xDD` & NMI 120 T; + 1,074 T for 1 dirty 32-cell HUD row + 1 VDP setup on event frames): **4,332 T steady** / **5,406 T event frame**.
  - **Total:** **94,503 T-states steady** (**29.96 fps**, **20.9% headroom**) and **102,205 T-states worst event frame** (**29.96 fps**, **14.5% headroom**). Even if a game adds 4 `Fx::mul` (`i64.mul`) calls per tick (+5,800 T), worst-frame total is 108,005 T (**9.6% headroom**).
- **Z80 code size vs 512 KiB ROM limit (power-of-two SMS mask ROM sizes):**
  - `sms_spike_wasm` (`opt-level = 3`, 4,328 static ops): **~23,804 Z80 bytes** (~5.5 B/op; Bank 0 memory helpers are 5-byte `CALL`s and static direct loads/stores are 7 bytes) + **5,120 B Bank 0 kernel** = **28,924 B** -> fits in a **64 KiB ROM** (4 banks, `TMR SEGA` size code `0xE`; 12.5% of 512 KiB limit).
  - Larger `SmsFrame` games up to ~25,674 static Wasm ops (~141 KiB Z80 code + 5,120 B kernel = 10 Slot-1 banks) fit in a **256 KiB ROM** (16 banks, `TMR SEGA` size code `0x0`; 50.0% of 512 KiB limit), leaving 336 KiB of a 512 KiB cartridge for tiles, palettes, and PSG music.

### Sample game (`crates/emerald_run`, Stage 5)

Adapted from PR #109's `crates/emerald_run` sketch into a compact `#![no_std]` 256x192 2-player co-op arcade game using `sms::SmsFrame` and exercising every Master System feature: P1 and P2 D-pads + Button 1 (pulse bolt) + Button 2 (dash/shield), console `PAUSE` (NMI `0x0066`), optional `RESET` (`0xDD` bit 4), 6-bit 64-colour palette, mono SN76489 PSG sound effects, and battery-backed best-score saving in SRAM Bank 1 (added cleanly; PR #109 had no saves).

## Shared code

- **Reused directly from `origin/develop` (`crates/sega8_hw`):** Zilog Z80A CPU, Sega Mapper (`0xFFFC..0xFFFF`, 32 KiB 2-bank SRAM, dirty-memory power-on), Mode 4 VDP (`SystemKind::MasterSystem` 256x192 + 6-bit CRAM + 29-T active-display VRAM rejection), SN76489 PSG, I/O ports (`0xDC`/`0xDD` 2-player + `sms_pause_nmi`), and `Machine` cycle-accurate loop.
- **Reused from `develop`:** `builders` (`Builder`, `conformance`), `fixed` and `game` (`#![no_std]`, `default-features = false`), and approved dependencies `wasmparser`, `wasmi`, `wat` (dev-only), `anyhow`, `serde`.
- **Shared Wasm-to-Z80 translator (Stage 2/3):** Before Master System duplicates any Z80 lowering, SSA register allocation, or Bank 0 arithmetic/mapper kernel from the Game Gear port, those pieces live in a shared crate (`crates/sega8_z80` or equivalent) depended on by both `build_gamegear` and `build_sms`.
- **Sketch reference only:** PR #109 (`origin/feat/sms-export`) is read-only reference for portable SMS pad helpers, 6-bit CRAM quantization, and `emerald_run` gameplay; none of its software-stack AOT, fabricated 512 KiB SRAM, or unguarded VDP writes are carried over.

## Steps

Because `crates/sega8_hw` already implements and tests Z80A, Sega Mapper, Mode 4 VDP (`SystemKind::MasterSystem`), SN76489 PSG, and I/O ports on `origin/develop`, Stage 1 (Honest machine) for Master System is 2 small commits:

1. `[SMS-s1-1]` Add Master System 1 console Reset button (port `0xDD` bit 4, active low) to `sega8_hw::io::IoPorts` (~25 lines). First failing test: `crates/sega8_hw/tests/sms_reset_and_pause.rs`.
2. `[SMS-s1-2]` Add `SystemKind::MasterSystem` Stage 1 evidence tests (`timing`, `video-timing` at 256x192 with 6-bit CRAM, `dirty-memory`, `trap-vector` using `RST 0x30` at `0x0030` with `IM 1` VBlank IRQ active at `0x0038`, and 2-player `0xDC`/`0xDD` + Pause NMI `0x0066`) and settle all 5 Stage 1 evidence rows in this sheet (including `cpu-reference` via the shared `crates/sega8_hw/tests/cpu_reference_vectors.rs::zilog_um0080_worked_examples` already on `origin/develop`) (~120 lines). First failing test: `crates/sega8_hw/tests/sms_stage1_evidence.rs`.

## Evidence

| Id | Status | Test | Measured |
| --- | --- | --- | --- |
| `cpu-reference` | pass | `crates/sega8_hw/tests/cpu_reference_vectors.rs::zilog_um0080_worked_examples` | Zilog Z80 CPU User Manual (UM008011-0816) worked examples for ALU8 (ADD/ADC/SUB/SBC/AND/XOR/OR/CP/DAA add+sub), CB shifts (SRA/SRL/SLA), LDIR/CPIR/OTIR, RLD/RRD, NEG, IX/IY, DDCB match documented registers, checked flags, and T-states (14..23 T; full PV/H overflow flag coverage is in `z80_alu_and_stack.rs`) |
| `timing` | pass | `crates/sega8_hw/tests/sms_stage1_evidence.rs::sms_timing_known_loop_and_ntsc_frame_budget` | Master System 256-iteration DJNZ loop + 4-byte LDIR transfer takes 3,443 T-states and 1 NTSC VDP frame takes 59,736 T-states (262 * 228) |
| `video-timing` | pass | `crates/sega8_hw/tests/sms_stage1_evidence.rs::sms_video_timing_256x192_and_6bit_cram_drops_active_writes` | Z80 `OUT` active-display VRAM/6-bit CRAM writes (18 T < 29 T) and line-261 prefetch writes are dropped and counted (3 drops), while VBlank ISR 18-T writes succeed (0 drops) and render green `[0, 255, 0]` pixels across the full 256x192 framebuffer |
| `dirty-memory` | pass | `crates/sega8_hw/tests/sms_stage1_evidence.rs::sms_dirty_memory_patterns_ff_55_and_seeded` | Master System Work RAM, 32 KiB SRAM, VRAM, and CRAM initialize to 0xFF (AllFf), 0x55 (Pattern55), and non-constant Seeded(0xDEAD_BEEF) bytes |
| `trap-vector` | pass | `crates/sega8_hw/tests/sms_stage1_evidence.rs::sms_trap_rst30_coexists_with_im1_vblank_irq_and_pause_nmi` | Pause NMI (`0x0066`, count 2) and IM 1 VBlank IRQ (`0x0038`, count 1) both run, and `RST 0x30` pushes return PC `0x0118` (SP `0xDFF0 -> 0xDFEE`) to the program's `0x0030` looping trap handler (`0xC000 = 0xEE`, `DI`, `HALT; JR -3`) without emulator interception or fallthrough into `0x0038` |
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
