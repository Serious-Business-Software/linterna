# NES / Family Computer (Famicom) port contract (NES)

Written before the code and kept true at every stage. `port_check.py` of the linterna-port-system skill reads the lists and the evidence table, so keep their shape.

## Facts

- Slug: nes
- Route: translator
- Output file: `<name>-<version>-<build>.nes` (iNES 2.0 header, Mapper 4 / Nintendo MMC3 TxROM with 8 KiB battery-backed PRG-RAM, PRG-ROM + CHR-ROM)
- Screen refresh: 60.10 Hz (NTSC Ricoh 2C02 PPU: 1,789,772.5 Hz CPU clock / 29,780.5 CPU cycles per frame, 60.0988 Hz)
- Target frame rate: 30.05 fps (half refresh, 1 game tick every 2 PPU frames, 59,561 CPU cycles)
- Estimated frame rate: 30.05 fps avg (~37,133 CPU cycles, 37.7% headroom vs 59,561-cycle target) and 30.05 fps peak (~40,500 CPU cycles, 32.0% headroom) for an unchanged `game::Game` with its `DrawList` and allocation under the `proto/gb-fast` byte-SSA / fixed-address / dirty-redraw design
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
| RAM, and what is left for the game | 2 KiB internal CPU RAM (`$0000-$07FF`, mirrored to `$1FFF`): `$0000-$00FF` zero page (128 B static virtual byte slots + 128 B kernel scratch/pointers/MMC3 `$8000` shadow), `$0100-$01FF` 6502 hardware stack (256 B), `$0200-$02FF` OAM DMA shadow buffer (256 B), `$0300-$03FF` VBlank nametable/palette update queue (256 B), `$0400-$07FF` native runtime state + fixed byte-SSA variable slots (1,024 B: APU state, input, fixed-address locals). Plus 8 KiB cartridge PRG-RAM (`$6000-$7FFF`, MMC3 TKROM): 7 KiB (`$6000-$7BFF`, 7,168 B) for Wasm linear memory linked with `--global-base=0x6000` (stack + static data + game state + lean heap) and 1 KiB (`$7C00-$7FFF`, 1,024 B) reserved for double-buffered battery-backed saves (written directly to the inactive slot without an internal RAM staging buffer). Boot initializes `$6000-$7BFF` from dirty power-on RAM without touching `$7C00-$7FFF` | NESdev Wiki: CPU memory map (`https://www.nesdev.org/wiki/CPU_memory_map`), MMC3 (`https://www.nesdev.org/wiki/MMC3`) | `crates/build_nes/src/fit.rs` rejects Wasm linear memory/static footprint > 7,168 B; translated memory accesses trap on out-of-range addresses outside `$6000-$7BFF` |
| Program size and banking | MMC3 (iNES 2.0 Mapper 4, Nintendo TxROM): up to 512 KiB PRG-ROM (64 x 8 KiB banks) and up to 256 KiB CHR-ROM (256 x 1 KiB banks). `$E000-$FFFF` (8 KiB) is fixed to the last bank (native kernel, NMI/IRQ/RESET vectors, trampoline, PPU/APU/pad/save drivers), `$C000-$DFFF` (8 KiB) is fixed to the second-to-last bank (2 KiB quarter-square multiply tables + `i32`/`i64` math and memory helpers), and `$8000-$9FFF` (R6) + `$A000-$BFFF` (R7) are two switchable 8 KiB windows for translated game code and constant data. All MMC3 `$8000`/`$8001` writes keep an `$8000` bank-select shadow byte and restore it at NMI exit to prevent NMI bank-switch races. CHR-ROM uses 2x 2 KiB + 4x 1 KiB switchable windows into PPU `$0000-$1FFF` (512 active 8x8 2bpp tiles) | NESdev Wiki: MMC3 (`https://www.nesdev.org/wiki/MMC3`), NES 2.0 (`https://www.nesdev.org/wiki/NES_2.0`) | `crates/build_nes/src/fit.rs` rejects PRG-ROM > 512 KiB or CHR-ROM > 256 KiB with exact byte and bank counts |
| Save memory | 1 KiB battery-backed region (`$7C00-$7FFF`) inside the 8 KiB MMC3 battery-backed PRG-RAM (iNES 2.0 header byte 6 bit 1 = battery, byte 10 = `0x70`). Double-buffered into two 512 B slots, each carrying magic, generation counter, payload length, and CRC-32 (max 496 B save payload per slot). Saves write payload and checksum into the inactive slot first and commit the magic/generation header last, so a power cut mid-save leaves the previous valid slot intact and torn/empty saves are refused | NESdev Wiki: MMC3 PRG-RAM protect (`$A001`), NES 2.0 header (`https://www.nesdev.org/wiki/NES_2.0`) | `crates/nes` save store and `crates/build_nes/src/fit.rs` reject save payloads > 496 B |
| Screen size, tiles and layers | 256x240 pixels (32x30 tiles of 8x8 pixels; NTSC overscan crops ~8 px top and bottom to 256x224, so safe HUD area is Y=8..231). 1 background nametable layer (2 KiB internal CIRAM = two 32x30 nametables with MMC3 `$A000` H/V mirroring and fine X/Y scroll) + 1 hardware sprite layer. 256 active background 8x8 2bpp tiles + 256 active sprite 8x8 2bpp tiles (switchable via MMC3 CHR banks) | NESdev Wiki: PPU nametables (`https://www.nesdev.org/wiki/PPU_nametables`), Overscan (`https://www.nesdev.org/wiki/Overscan`) | `crates/build_nes/src/fit.rs` rejects atlases exceeding 256 BG or 256 sprite tiles per bank |
| Sprites, in all and on one line | 64 sprites total in OAM (8x8 or 8x16 mode, 4 bytes/sprite); hardware limit of 8 sprites per scanline (9th+ sprite on a scanline is dropped by the PPU and sets PPUSTATUS `$2002` bit 5 overflow) | NESdev Wiki: PPU sprite evaluation (`https://www.nesdev.org/wiki/PPU_sprite_evaluation`) | Runtime reports dropped sprites > 64; emulator enforces 8-per-scanline hardware drop and overflow flag (`sprite-limits`) |
| Colours and palettes | 54 usable colors from the 64-entry 6-bit NTSC master palette (`$00-$3F`, with duplicate blacks/mirrors). 8 sub-palettes (4 background + 4 sprite), each 3 colors + 1 shared universal backdrop color (`$3F00`) = max 25 colors on screen at once. Background palette assignment is per 16x16 pixel (2x2 tile) attribute block | NESdev Wiki: PPU palettes (`https://www.nesdev.org/wiki/PPU_palettes`) | `crates/build_nes/src/fit.rs` rejects assets needing > 4 BG or > 4 sprite 3-color sub-palettes |
| Sound channels | 5 hardware channels in Ricoh 2A03 APU (mono output): 2 Pulse channels (4 duty cycles: 12.5%, 25%, 50%, 75%, sweep + envelope), 1 Triangle channel (fixed volume), 1 Noise channel (15-bit LFSR, short/long mode), 1 DMC channel (1-bit delta PCM from `$C000-$FFFF`, steals up to 4 CPU cycles per DMA fetch) | NESdev Wiki: APU (`https://www.nesdev.org/wiki/APU`) | `crates/nes` audio table and emulator APU register checks (`sound`) |
| Players | 2 standard players (NES Control Deck / AV Famicom: `$4016` Controller 1, `$4017` Controller 2; 8 buttons per player). Polling checks `(port & 0x03) != 0` so both hardwired controllers (bit 0) and Famicom DA-15 expansion controllers (bit 1) work. Note: original 1983 Famicom Controller 2 lacks Start/Select and has a microphone bit on `$4016` bit 2; games targeting original Famicom 2P should not require P2 Start/Select | NESdev Wiki: Standard controller (`https://www.nesdev.org/wiki/Standard_controller`) | `crates/nes/src/pad.rs` and `controls` test |

## Controls

Standard NES / Famicom 8-button controller, read serially from `$4016` (Player 1) and `$4017` (Player 2) after writing `1` then `0` to `$4016` (OR-ing bits 0 and 1 to support both NES/Famicom hardwired pads and Famicom DA-15 expansion pads). Bit order is the hardware shift-register read order (read 0 through read 7). Opposite directions pressed together (`Up+Down` or `Left+Right`) are cancelled to `0` by the runtime and emulator.

No new engine button bits are required in `crates/game/src/input.rs`. The three desktop keyboard keys missing from `crates/runtime/src/bindings.rs` (`KeyK` for P1 B, `Period` for P2 B, `Comma` for P2 Select; all verified unused in `DEFAULT_CONFIG_JSON`) live in `nes::pad::action_map()`, which changes no other game.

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
- **No built-in 282 KiB TTF font atlas on the cartridge**: cartridge builds pass `--cfg=linterna_no_default_font` (the same flag used by `proto/gb-fast` to omit the 282,096 B default font) and draw text with the NES 8x8 CHR-ROM tile font.
- **No 3D, shaders, lighting, alpha blending, scaled/rotated sprites, or arbitrary TTF text**: PPU hardware supports 8x8/8x16 2bpp indexed sprites (H/V flip only) and a single 32x30 tile background layer with 16x16 attribute palette blocks.
- **No > 7,168 B linear memory or > 496 B save payloads**: enforced by `fit.rs` with exact byte counts.
- **No > 64 sprites total or > 8 sprites per scanline**: OAM holds 64 sprites; hardware drops the 9th+ sprite on any scanline.
- **No > 180 bytes of nametable/palette updates per VBlank** (on top of the 256-byte OAM DMA): larger updates must be spread across frames or use CHR-ROM bank switching.
- **No online netplay, mouse/touch, crank, or compressed Ogg/WAV audio**: sound uses the 5-channel 2A03 APU (Pulse x2, Triangle, Noise, optional 1-bit DMC).
- **No PAL 2A07 (50 Hz) timing or Famicom expansion audio (VRC6/N163/FDS) in v1**: targets standard NTSC 2A03 + MMC3 (Mapper 4) cartridges, which run on both NTSC NES and Famicom consoles.

## Speed estimate

One NTSC PPU frame is **29,780.5 CPU cycles** (1,789,772.5 Hz / 60.0988 Hz). At the target frame rate of **30.05 fps** (half refresh, 1 game tick every 2 PPU frames), one game frame has a budget of **59,561 CPU cycles**, with **2,273 CPU cycles** per VBlank window (514 cycles OAM DMA + ~260 cycles NMI/scroll/palette + ~1,500 cycles for dirty nametable/palette writes).

### 1. Chosen translator design: unchanged `game::Game` + `DrawList` via `proto/gb-fast` byte-SSA lowering

Rather than inventing a NES-only game trait, the NES translator adopts the design proven in `proto/gb-fast` (`crates/build_gameboy/src/fast/`: `ssa` -> `bytes` -> `alloc` -> `emit` -> `link`) to run an **unchanged `game::Game` with its `DrawList` and lean allocation**:

1. **Byte-level SSA narrowing (`ssa` -> `bytes`)**: lowers Wasm to SSA, simplifies, and splits values into individual bytes, discarding dead, constant, and duplicate high bytes so 8-bit and 16-bit quantities (coordinates, counters, booleans, tile indices, small shape dimensions) only compute and store 1 or 2 bytes instead of 4.
2. **Zero-page + fixed-address allocation (`alloc`)**: assigns every live byte a zero-page slot (`$00-$7F`, 128 B) or fixed internal RAM slot (`$0400-$07FF`) via interprocedural graph coloring across non-recursive call trees, eliminating software stack frames and register spills on non-recursive calls.
3. **Direct PRG-RAM linear memory (`--global-base=0x6000`)**: links Wasm linear memory directly at `$6000..$7BFF` (7,168 B), so fixed-address loads/stores (`Src::Mem(u16)`) emit a single `LDA $6xxx` / `STA $6xxx` (3 bytes, 4 cycles per live byte) with no runtime base addition. Pointer-indexed loads/stores (`Base::Ptr`) check that the high address byte is in `$60..$7B` and access via `(zp),Y`.
4. **Constant multiply/divide via shifts + 2 KiB quarter-square table**: constant multiplications and divisions (e.g., `ticks_left / 30`, `c / 10`, `c % 10`) lower to shifts and multiply-high (~120 cycles), while general `i32.mul` / `i64.mul` use a 2 KiB quarter-square table in fixed ROM `$C000-$DFFF`.
5. **Short path from `DrawList` to OAM sprites and dirty background cells + `--cfg=linterna_no_default_font`**: omits the 282,096 B built-in font atlas, projects small shapes directly into OAM entries (`$0200-$02FF`), and diffs background/HUD rows so only changed tiles enter the VBlank queue (`$0300-$03FF`).

**Fallback if empirical Stage 2 measurement misses:** we will **not** introduce a NES-only `NesGame` trait. If Stage 2 measurements of the unchanged `Game` + `DrawList` design still miss 30.05 fps or 7,168 B PRG-RAM on real hardware timings, we will stop and propose one small shared trait with the Atari Lynx port (PR #124) in its own step before Stage 2.

### 2. Audited Ricoh 2A03 NMOS 6502 cost table (byte-SSA + fixed-ROM helpers)

Fixed-ROM helpers (`$C000-$DFFF`) use a 3-register A/X/Y zero-page slot calling convention (`LDA #a; LDX #b; LDY #dst; JSR helper` = 9 bytes, 6-cycle setup). Non-constant division prices reflect real NMOS 6502 restoring division: each of 32 passes shifts 8 bytes (~40 cycles) and tries a 4-byte subtraction (~26 cycles), giving **~2,270 cycles** for `i32.div`/`i32.rem` and **~8,600 cycles** for `i64.div`/`i64.rem` (64 passes).

| Wasm opcode class | 6502 code bytes (4B / byte-SSA avg) | 2A03 CPU cycles (4B / byte-SSA avg) | Implementation |
| --- | --- | --- | --- |
| `local.get` / `local.set` / `local.tee` | 16 standalone / ~4 narrowed | 24 standalone / ~5 narrowed | Byte-SSA eliminates copies; live bytes stay in ZP/fixed RAM |
| `global.get` / `global.set` | 20 / ~10 narrowed | 28 / ~14 narrowed | `LDA abs; STA zp` per live byte (~2 live bytes avg) |
| `i32.const` | 16 standalone / ~4 narrowed | 20 standalone / ~4 narrowed | Constant propagation + immediate folding per live byte |
| `i32.load` / `i32.store` (fixed addr, `--global-base=0x6000`) | 12 (4B) / 6 (2B) | 16 (4B) / 8 (2B) | Direct `LDA $6xxx` / `STA $6xxx` (3 B, 4 cyc per live byte) |
| `i32.load` / `i32.store` (pointer-indexed) | 9 (helper) to 28 | 38 (2B) / 80 (4B) | High-byte `$60..$7B` bounds check + `(zp),Y` transfer |
| `i32.add` / `i32.sub` | 25 (4B) / 13 (2B) | 38 (4B) / 19 (2B) | Byte-SSA narrowed ZP `ADC`/`SBC` |
| `i32.and` / `i32.or` / `i32.xor` / bit | 24 (4B) / 12 (2B) | 36 (4B) / 18 (2B) | Byte-SSA narrowed ZP `AND`/`ORA`/`EOR` |
| `i32.cmp` / `i32.eqz` | 22 (4B) / 11 (2B) | 40 (4B) / 20 (2B) | Narrowed ZP compare + branch |
| `i32.shift` / `i32.rot` | 12 | 24 to 48 | Byte-lane shuffle for multiples of 8; inline/helper for 1..7 bits |
| `i32.mul` (general / constant) | 9 / ~16 | 615 / ~40 | Fixed-ROM quarter-square helper (2 KiB table) / shift-add for constants |
| `i32.div` / `i32.rem` (general / constant) | 9 / ~24 | **2,270** / ~120 | 32-pass 8B shift (40 cyc) + 4B trial sub (26 cyc) + zero trap / multiply-high shift for constants |
| `i64.const` | 32 standalone / ~16 narrowed | 40 standalone / ~20 narrowed | Per-live-byte immediate store |
| `i64.load` / `i64.store` | 9 (helper) to 24 | 32 (fixed) / 140 (ptr) | Direct `$6xxx` or bounds-checked `(zp),Y` helper |
| `i64.add` / `i64.sub` | 49 (8B) / ~25 narrowed | 74 (8B) / ~38 narrowed | Narrowed ZP `ADC`/`SBC` |
| `i64.and` / `i64.or` / `i64.xor` | 48 / ~24 narrowed | 72 / ~36 narrowed | Narrowed ZP bitwise |
| `i64.cmp` / `i64.eqz` | 40 / ~20 narrowed | 76 / ~38 narrowed | Narrowed ZP compare |
| `i64.shift` / `i64.rot` | 9 | 140 (24 for `>> 16`) | Byte-lane move for `>> 16` (`Fx::mul`); helper for variable shifts |
| `i64.mul` (`Fx` 32x32->64 / full 64x64) | 9 | 990 / 2,240 | A/X/Y + fixed-ROM quarter-square helper + runtime hi32 check |
| `i64.div` / `i64.rem` (general / constant) | 9 / ~32 | **8,600** / ~240 | 64-pass restoring division + zero trap / shift-mul for constants |
| `i64.extend_i32_*` / `i32.wrap_i64` | 16 / 0 | 36 / 0 | Sign/zero extend high bytes; wrap is free in byte-SSA |
| `br` / `br_if` / `if` / `return` / `select` | 9 | 16 | Zero-page test + branch |
| `call` (ZP-colored / recursive spill) | 12 / 16 | 48 / 160 | Depth guard + `JSR`/`RTS` (+36 cross-bank MMC3 trampoline) |
| `memory.copy` / `memory.fill` | 9 | 200 | A/X/Y + fixed-ROM bounds-checked page copy/fill loop |

### 3. Compiled real-game spike (`pocket_coin`-scale) priced under `proto/gb-fast`

Our compiled throwaway `pocket_coin`-scale spike (`nes_step_drawlist`: unchanged `Game::tick` + `Game::draw` filling a real `DrawList` + `String` HUD + bump `alloc`, compiled against `crates/fixed` and `crates/game` with `--no-default-features --target wasm32-unknown-unknown`, instrumented with `wasm-encoder` over 120 frames, eager `wasmi` fuel 2,854.5 avg / 2,909 max, 2,058.3 avg / 2,159 max raw Wasm ops/frame) is priced below under the `proto/gb-fast` byte-SSA / `--global-base=0x6000` / constant-div-by-shift / dirty-redraw design, and cross-checked against `proto/gb-fast`'s empirical measurement of unchanged `pocket_coin` in the Game Boy emulator:

- **Compiled `nes_step_drawlist` priced with `proto/gb-fast` lowering (120-frame avg / peak):**
  - Narrowed loads/stores (223.7 ops/f: ~60% fixed `$6xxx` at 8 cyc/2B, ~40% pointer-indexed at 38 cyc/2B -> ~20 cyc avg): **~4,500 cycles**.
  - Narrowed ALU/cmp/bit/shift/locals/const (1,515.3 ops/f at ~2.0 live bytes avg, dead/copy bytes pruned): **~10,500 cycles**.
  - `i64.mul` (7.00/f * 990): **6,930 cycles**; `i32.mul` (8.00/f * 615 upper bound, before constant-mul folding): **4,920 cycles**.
  - `i64` load/store/const/shift/conv (102/f narrowed): **~2,500 cycles**.
  - Branches (120.12/f * 16): **1,922 cycles**; ZP-colored calls (27.02/f * 48): **1,297 cycles**; bulk copy (11/f * 200): **2,200 cycles**.
  - Constant divisions (`ticks_left / 30`, `c / 10`, `c % 10`, 3.02/f * ~120 via shifts; note: 1 general `i32.div` would add 2,270 cycles and still stay under budget): **~360 cycles**.
  - Native 6502 kernel + hardware overhead (OAM DMA 514 + NMI/scroll/palette 260 + OAM builder 380 + dirty HUD nametable queue 240 + 5-channel APU driver 420 + 2P `$4016`/`$4017` poll 190): **2,004 cycles**.
  - **Total**: **~37,133 cycles avg** (**62.3%** of the 59,561-cycle 30.05 fps budget; **37.7% headroom**) and **~40,500 cycles peak** (**68.0%** of budget; **32.0% headroom**).
- **Cross-check against `proto/gb-fast` empirical measurement of unchanged `pocket_coin` (`DrawList` + `alloc`, 2 ticks per 30 fps picture):**
  - Busy time: **~25,500 SM83 machine cycles** (on NES, the same 30.05 fps frame has **59,561 CPU cycles**, 2.33x the busy count).
  - Cartridge RAM: **~6.4 KiB** (fits inside our **7,168 B** NES PRG-RAM `$6000-$7BFF` once `--cfg=linterna_no_default_font` omits the 282,096 B default font).
  - Translated code size: **~81 KiB** (+ 6,144 B fixed kernel = **~87 KiB**, which is **17.0%** of our **512 KiB** MMC3 PRG-ROM limit; even 2x expansion on 6502 is ~33% of PRG-ROM).
- **Why naive 32-bit `JSR`-helper translation of `DrawList` missed earlier**: without byte-SSA narrowing, `--global-base=0x6000`, and constant-div-by-shift, `nes_step_drawlist` hit 77,570 to 80,597 cycles/frame (130.2% to 143.7% of 30.05 fps), and without `--cfg=linterna_no_default_font` it pulled 282,096 B of font data. Adopting the `proto/gb-fast` design resolves both.
- **Boot**: `nes_init` is 32 raw ops (~1,676 cycles = 0.0009 s) + 2-frame PPU warmup (~0.033 s) = **~0.034 s** (well under 2.0 s limit).

### 4. Native vs translated work split

- **Native 6502 fixed kernel (`$C000-$FFFF`, ~6,144 B)**:
  - Power-on PPU 2-frame warmup, MMC3 init (`$8000` shadow + PRG/CHR setup), `$6000-$7BFF` linear-memory zeroing (preserving `$7C00-$7FFF` saves).
  - VBlank NMI handler: OAM DMA (`$4014`), dirty nametable/palette queue flush (`$2006`/`$2007`), scroll reset (`$2005`/`$2000`), `$8000` shadow restore, frame counter.
  - OAM shadow writer (`$0200-$02FF`), dirty nametable/HUD queue (`$0300-$03FF`), 2P serial controller poller (`$4016`/`$4017` OR-ing bits 0..1 with opposite-direction cancel), 5-channel 2A03 APU driver (`$4000-$4015`), double-buffered CRC-32 save driver writing directly to the inactive `$7C00-$7FFF` slot.
  - Shared `i32`/`i64` math helpers (with 2 KiB quarter-square table), bounds-checked pointer memory helpers, `memory.copy`/`fill`, and MMC3 R6/R7 cross-bank call trampoline.
- **Translated from Wasm (MMC3 switchable 8 KiB PRG banks `$8000-$BFFF`)**:
  - Unchanged `game::Game::init`, `Game::tick`, and `Game::draw` plus the lean `DrawList`-to-OAM/dirty-tile projection shim (compiled with `--cfg=linterna_no_default_font` and `--global-base=0x6000`, lowered through byte-SSA and fixed-address allocation).

## Shared code

- **Reused from `develop`**: `builders` (`Builder` trait, `GameInfo`, `Release`, `Need`, `Artifact`, `conformance`), `fixed` and `game` (`#![no_std]` with `default-features = false`), and approved workspace dependencies `wasmparser`, `wasmi`, `wat` (dev-only), `anyhow`, `serde`. Zero new external dependencies and zero third-party BIOS/ROM bytes.
- **Shared byte-SSA translator & `--cfg=linterna_no_default_font`**: As `proto/gb-fast` lands in small steps, its Wasm-to-SSA (`ssa.rs`) and byte-narrowing (`bytes.rs`) passes and `--cfg=linterna_no_default_font` support in `crates/game` are direct candidates to share rather than duplicate when NES reaches Stage 2/3.
- **Other 6502-family ports**: No 6502 crate is merged on `develop` yet. Open PR #127 (`feat/atari2600-export`, MOS 6507 with BCD) and PR #124 (`feat/lynx-s0`, GTE/CMD 65SC02 Stage 0) are unmerged. When a second 6502-family port merges, the NMOS 6502 CPU core (configurable for 2A03 no-BCD vs standard BCD) and 6502 emitter will be extracted into one shared crate in its own step rather than duplicated. If Stage 2 proves an unchanged `Game` + `DrawList` still misses 30.05 fps on NES, any smaller game trait will be shared with Lynx (PR #124) in its own step rather than created for NES alone.

## Steps

Stage 1 (Honest machine: `crates/build_nes` cycle-accurate NTSC NES emulator) is split into two pull requests of at most 10 commits each, every step under 300 engine source lines:

### Stage 1a (`feat/nes-s1a`, Ricoh 2A03 6502 CPU + external instruction reference vectors)
1. `[NES-s1-1]` Create `crates/build_nes` (`--allow-new-member build_nes`) with 2A03 CPU registers, flags, `Bus` trait, cycle counter, and dirty-memory RAM init (`FF`, `55`, seeded PRNG) (~170 lines). First failing test: `crates/build_nes/tests/dirty_memory.rs`.
2. `[NES-s1-2]` Implement 6502 addressing modes (zero page, indexed, indirect, page-cross cycle penalties) and load/store/transfer/stack opcodes (~250 lines). First failing test: `crates/build_nes/tests/cpu_load_store.rs`.
3. `[NES-s1-3]` Implement 2A03 ALU (`ADC`/`SBC` ignoring `D` flag), logic, bit, compare, shift/rotate, and inc/dec opcodes (~260 lines). First failing test: `crates/build_nes/tests/cpu_alu_no_bcd.rs`.
4. `[NES-s1-4]` Implement 6502 branches (taken/page-cross cycles), jumps (`JMP (ind)` page-wrap bug), `JSR`/`RTS`, and `BRK`/IRQ/NMI/RESET vectors (`$FFFA-$FFFF`) (~220 lines). First failing test: `crates/build_nes/tests/cpu_control_and_traps.rs`.
5. `[NES-s1-5]` Verify 2A03 CPU against checked-in external MOS Technology MCS6500 Programming Manual (1976) worked examples and NESdev Wiki Ricoh 2A03 instruction specification vectors covering all 151 official opcodes (including binary-only `ADC`/`SBC` with `D=1`, page crosses, and all 8 branches; `cpu-reference`, ~140 lines fixture + test). First failing test: `crates/build_nes/tests/cpu_reference.rs`.

### Stage 1b (`feat/nes-s1b`, Ricoh 2C02 PPU, MMC3 Mapper 4, 2A03 APU/IO, and Stage 1 evidence)
1. `[NES-s1-6]` Implement iNES 2.0 ROM loader and MMC3 (Mapper 4) PRG/CHR banking, mirroring (`$A000`), PRG-RAM protect (`$A001`), and scanline IRQ counter (`$C000-$E001`) (~240 lines). First failing test: `crates/build_nes/tests/mmc3_mapper.rs`.
2. `[NES-s1-7]` Implement 2C02 PPU registers (`$2000-$2007`), VRAM/CIRAM/palette RAM, 262-line * 341-dot frame timing, NMI on scanline 241, OAM DMA (`$4014`, 513/514 cycles), and active-display `$2003`/`$2004`/`$2006`/`$2007` write corruption/counting (`video-timing`, ~270 lines). First failing test: `crates/build_nes/tests/ppu_video_timing.rs`.
3. `[NES-s1-8]` Implement 2C02 PPU background nametable + attribute rendering and 64-sprite / 8-per-scanline OAM rendering with sprite-0 hit and overflow flag (`$2002`) (~270 lines). First failing test: `crates/build_nes/tests/ppu_render_256x240.rs`.
4. `[NES-s1-9]` Implement 2A03 APU registers (`$4000-$4015`: Pulse x2, Triangle, Noise, DMC), 2P serial controller ports (`$4016`/`$4017`, bits 0 and 1), and full machine step loop (~240 lines). First failing test: `crates/build_nes/tests/apu_and_controllers.rs`.
5. `[NES-s1-10]` Add Stage 1 evidence tests (`timing`, `video-timing`, `dirty-memory`, `trap-vector`) and update the NES port contract (~120 lines). First failing test: `crates/build_nes/tests/stage1_evidence.rs`.

## Evidence

| Id | Status | Test | Measured |
| --- | --- | --- | --- |
| `cpu-reference` | pass | `crates/build_nes/tests/cpu_reference.rs::ricoh_2a03_matches_external_reference_vectors` | 185 per-instruction vectors covering all 151 official Ricoh 2A03 opcodes (exact post-state, memory, and cycles) from MOS Technology MCS6500 Programming Manual (1976) worked examples and NESdev Wiki 2A03 Instruction Reference |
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
