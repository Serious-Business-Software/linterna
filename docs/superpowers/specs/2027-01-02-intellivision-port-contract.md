# Mattel Intellivision port contract (INTELLIVISION)

Written before the code and kept true at every stage. `port_check.py` of the linterna-port-system skill reads the lists and the evidence table, so keep their shape.

## Facts

- Slug: intellivision
- Route: translator
- Output file: `<name>-<version>-<build>.rom` (Intellicart/LTO Flash! `.rom` with JLP flags + raw `.bin`/`.cfg` for `jzIntv` and JLP PCBs)
- Screen refresh: 59.92 Hz (NTSC AY-3-8900 STIC: 894,886.25 Hz CP1610 clock / 14,934 cycles per field = 59.9227 Hz)
- Target frame rate: 29.96 fps (half refresh, 1 game step every 2 fields: 29,868 gross cycles, ~27,068 usable CPU cycles after STIC BUSRQ)
- Estimated frame rate: 11.98 fps vsync-locked peak (13.52 fps continuous; 23,777 avg / 59,964 peak cycles = 5 fields for `game::Game::tick` + direct host on pure CP1610; 14.98 fps vsync / 15.83 fps continuous peak with JLP `$9F80` multiply; 6.66 fps vsync peak with `DrawList`; 19.97 fps vsync peak for a minimal 3-entity zero-alloc `IntellivisionGame` on pure CP1610, or 29.96 fps with only 4.7% peak headroom on JLP `$9F80`). **Does not fit an unchanged Linterna `Game` at 29.96 fps; see Options below before writing any port code.**
- Measured frame rate: TBD
- Boot limit in seconds: 2.0 s

The target is the screen refresh, or an even part of it, and at least half of it. A lower one needs a line here starting "Owner approved:" with the date and the owner's words.

## Limits

Each with its source (a link or a manual's page) and where a game that goes over it is stopped.

| Limit | Value | Source | Enforced by |
| --- | --- | --- | --- |
| Processor and clock | General Instrument CP1610 (16-bit word-addressed CPU, 8 x 16-bit registers `R0..R7`, no hardware multiply or divide, 1-2 bit shifts on `R0..R3` only) at 894,886.25 Hz NTSC (3.579545 MHz colorburst / 4). Instructions take 4 cycles for control/prefix ops (`SDBD`, `EIS`, `DIS`, `CLRC`, `SETC`, `HLT`), 6 to 12 cycles for ALU/memory/branch/call (register ALU 6 cyc, immediate 8 cyc, indirect mem 8-9 cyc, direct mem 10-11 cyc, branch 7/9 cyc, `JSR` 12 cyc), and up to 14 cycles with `SDBD` + indirect/immediate | Intellivision Wiki: CP1610 (`https://wiki.intellivision.us/index.php/CP1610`), Instruction Set (`https://wiki.intellivision.us/index.php/CP1610_Instruction_Set`) | `crates/build_intellivision` cycle-accurate CP1610 emulator (if port proceeds) |
| Cycles in one frame | 14,934 gross CP1610 cycles per NTSC field (262 scanlines * 57 cycles/line, 59.9227 Hz). STIC `~BUSRQ` steals ~1,400 cycles/field during active display to fetch 12 BACKTAB rows, leaving ~13,534 usable CPU cycles/field. At 29.96 fps (2 fields), **29,868 gross cycles** (at most ~4,978 instructions at 6 cycles/inst minimum) and **~27,068 usable CPU cycles** | jzIntv `stic.txt` (`http://spatula-city.org/~im14u2c/intv/jzintv-1.0-beta3/doc/programming/stic.txt`), Intellivision Wiki: STIC (`https://wiki.intellivision.us/index.php/STIC`) | Emulator frame scheduler with BUSRQ cycle stealing and `speed` test |
| Cycles and bytes in one blank period | VBlank interrupt (`~INTRM`) is asserted for 3,791 cycles at the start of VBlank. VBlank Period 1 (~2,900 cycles when display is enabled via `$0020`) allows CPU access to STIC registers (`$0000-$003F`: 24 MOB words, border, color stack, scroll); VBlank Period 2 (~3,791 cycles from VBlank start) allows CPU access to GRAM (`$3800-$39FF`, 8-bit wide). At ~16-20 cycles/word in a copy loop, Period 1 updates all 8 MOBs (24 words, ~520 cyc) plus ~10-20 dirty GRAM bytes (~350 cyc); writes outside VBlank are dropped by hardware | jzIntv `stic.txt`, Intellivision Wiki: STIC (`https://wiki.intellivision.us/index.php/STIC`) | Emulator VBlank Period 1/2 gate (`video-timing`) and `video-budget` test |
| RAM, and what is left for the game | **Console internal RAM:** 240 B 8-bit Scratchpad RAM (`$0100-$01EF`) + 352 x 16-bit words System RAM (`$0200-$035F`), of which `$0200-$02EF` (240 words) is STIC BACKTAB, leaving only 112 words (224 B) at `$02F0-$035F` for the CP1610 stack and kernel. **Real cartridge board (JLP, Left Turn Only, supported by physical JLP PCBs, LTO Flash!, and `jzIntv`):** **8,000 x 16-bit words (16,000 bytes)** of 16-bit cartridge RAM at `$8040-$9F7F`. (Alternative real board: Intellicart / Cuttle Cart 3 has 64K x 16-bit words shared between ROM and RAM via `$0040-$004F`, with no non-volatile save flash. Standard Mattel ROM carts have 0 B cart RAM. PR 103's `$9EFF` 448 KiB banked RAM does not exist on real hardware.) | Intellivision Wiki: Memory Map (`https://wiki.intellivision.us/index.php/Memory_Map`), JLP Developer's Guide / jzIntv `jlp.txt` (`http://spatula-city.org/~im14u2c/intv/`) | `crates/build_intellivision/src/fit.rs` rejects linear memory + stack + static data > 16,000 B (8,000 words); translated memory accesses trap on out-of-range offsets |
| Program size and banking | Real JLP / LTO Flash! / `jzIntv` memory map: ~34K x 16-bit words (68 KiB) flat ROM alongside JLP RAM (`$8000-$9FFF` reserved for JLP flash/RAM/accelerators within the standard 42K-word Intellivision ROM map), or up to **256K x 16-bit words (512 KiB)** using real **Mattel/ECS page-flipping** (writing `$xA5y` to `$xFFF` selects page `0..15` in 4K-word windows, supported by JLP, LTO Flash!, and `jzIntv`). PR 103's `$9EFE` ROM page register does not exist on real hardware | Intellivision Wiki: Memory Map & Page Flipping (`https://wiki.intellivision.us/index.php/Memory_Map`), jzIntv `42k.bas` / `jlp.txt` | `crates/build_intellivision/src/fit.rs` rejects ROM > 256K words (512 KiB) with exact word and page counts |
| Save memory | JLP onboard non-volatile Flash (`$8000-$803F` command registers: 96-word rows, 8 rows = 768 words / 1,536 B per erase sector; configurable sectors, no battery required; supported by JLP PCBs, LTO Flash!, and `jzIntv --jlp-savegame`). Two alternating 768-word sectors provide atomic double-buffered saves with magic, generation counter, and CRC-16 (max 1,500 B payload). Standard Mattel carts and Intellicart have no non-volatile save memory | JLP Developer's Guide / jzIntv `jlp.txt` | `crates/intellivision` save store and `fit.rs` reject save payloads > 1,500 B |
| Screen size, tiles and layers | 159x96 visible pixels (20x12 BACKTAB cards of 8x8 pixels; rightmost column clipped by STIC border; logical 160x96). 1 background layer (`$0200-$02EF`, 240 words) + 1 hardware sprite layer. 256 built-in 8x8 1bpp GROM cards (`$3000-$37FF`, including ASCII 32..95) + 64 custom 8x8 1bpp GRAM cards (`$3800-$39FF`). Fine X/Y scroll (0..7 px) via `$0030`/`$0031` | Intellivision Wiki: STIC (`https://wiki.intellivision.us/index.php/STIC`), GROM (`https://wiki.intellivision.us/index.php/GROM`) | `fit.rs` rejects tilesets exceeding 64 unique GRAM cards |
| Sprites, in all and on one line | 8 hardware MOBs (`$0000-$0017`: X, Y, A registers) total, all 8 may appear on the same scanline (no per-line sprite drop below 8). Each MOB is 8x8 or 8x16 (double-vertical-resolution), 1bpp single foreground color, with 2x X-scale, 1x/2x/4x/8x Y-scale, H/V flip, and behind-background priority. Hardware collision registers at `$0018-$001F` | Intellivision Wiki: STIC (`https://wiki.intellivision.us/index.php/STIC`) | Runtime caps at 8 MOBs and counts dropped sprites in its report (`sprite-limits`) |
| Colours and palettes | 16 fixed hardware colors (8 primary `0..7` + 8 pastel `8..15`). Each BACKTAB card is 1bpp (1 foreground + 1 background color): Color Stack mode cycles a 4-color background stack (all 16 colors) with all 256 GROM + 64 GRAM cards (pastel foregrounds `8..15` on GROM/GRAM cards have restrictions in Color Stack); FG/BG mode picks any of 16 BG and primary `0..7` FG per card but restricts GROM to cards `0..63`. Each MOB has 1 foreground color from all 16 | Intellivision Wiki: Color Stack & FG/BG (`https://wiki.intellivision.us/index.php/STIC`) | `fit.rs` and runtime quantize to the 16 STIC colors and enforce per-card 2-color limits |
| Sound channels | General Instrument AY-3-8914 PSG (`$01F0-$01FD`, mono): 3 square-wave tone channels (12-bit period, 6-bit/4-bit volume), 1 noise generator (5-bit period), mixer enable (`$01F8`), and 1 shared hardware envelope generator (16-bit period, 4-bit shape) | Intellivision Wiki: PSG (`https://wiki.intellivision.us/index.php/PSG`) | Runtime caps at 3 tone + 1 noise voices and counts dropped voices (`sound`) |
| Players | 2 hardwired Mattel Hand Controllers read from AY-3-8914 I/O ports `$01FF` (Left / Player 1) and `$01FE` (Right / Player 2), active-low 8-bit matrix | Intellivision Wiki: Hand Controller (`https://wiki.intellivision.us/index.php/Hand_Controller`) | `crates/intellivision/src/pad.rs` and `controls` test |

## Controls

Mattel Intellivision Hand Controller, read from `$01FF` (Player 1 / Left) and `$01FE` (Player 2 / Right). All 8 bits are active-low (`$FF` = idle; invert with `XORI #$FF` to obtain active-high masks). Because the 16-direction Disc, 3 side action buttons (the upper-left and upper-right physical buttons are wired together electrically as one Top button), and 12-key telephone keypad share an 8-line passive switch matrix, hardware cannot disambiguate simultaneous keypad + disc/side-button presses; the runtime decodes keypad keys when no disc/side conflict is present and cancels opposite keyboard axes safely.

Existing `crates/game/src/input.rs` bits cover the 3 side action buttons (`ACTION`, `SECONDARY`, `RUN`), `Enter` (`START`), `Clear` (`BACK`), and the 16-way Disc (`Inputs::aim` Q15 unit vector, with 8-way `PlayerInput::axis` fallback on keyboard). Two engine input constraints affect desktop mapping if the port proceeds:
- **12-key numeric keypad (`0..=9`) cannot be bound through `ActionManifest`:** `crates/runtime/src/input/map.rs` and `resolver.rs` map each action to one unique `RecordedControl::Button(bit)` (`slot.buttons |= 1 << bit`), and only 7 bits (`7..=13`) are free in `PlayerInput::buttons: u16` (`0..=6` are `ACTION..SLEEP` and `14..=15` are `BACKGROUNDED`/`RESUMED`). `ActionManifest` therefore cannot encode 10 digit keys (`Digit1`..`Digit0`) as a 4-bit code in bits `9..=12`, nor assign each digit its own bit. Full desktop keypad `0..=9` support requires either a custom `BindingResolver` / engine input extension (changing engine crates and replay schema, requiring owner approval) or restricting desktop `ActionManifest` play to the Disc, 3 side buttons, `Clear`, and `Enter`.
- **Default binding gaps and `ShiftLeft` collision:** `crates/runtime/src/bindings.rs` leaves P1 `secondary`, P2 `secondary`, P2 `back`, and P2 `run` unbound on keyboard, binds `key:ShiftLeft` to **both** P1 `action` and P1 `run`, and `legacy::default_manifest()` does not declare `RecordedControl::Aim`. A desktop Intellivision manifest must declare an explicit `RecordedControl::Aim` target for 16-way stick input and override P1 `run` to `KeyL` (removing `ShiftLeft`) so Top Action and Lower-Right Action do not fire together.

| Button | Hardware bit (active-high after `XOR $FF`) | `game::buttons` / `Inputs` | Keyboard (P1 / P2) | Gamepad (P1 / P2) |
| --- | --- | --- | --- | --- |
| 16-way Disc (N, NNE, NE, ENE, E, ESE, SE, SSE, S, SSW, SW, WSW, W, WNW, NW, NNW) | `$01FF` / `$01FE` bits `0..=4` Gray-like codes: `0x04, 0x14, 0x16, 0x06, 0x02, 0x12, 0x13, 0x03, 0x01, 0x11, 0x19, 0x09, 0x08, 0x18, 0x1C, 0x0C` | `Inputs::aim[p]` (explicit `RecordedControl::Aim` in manifest) + `PlayerInput::axis` (8-way fallback) | `KeyW`/`S`/`A`/`D` (P1), `ArrowUp`/`Down`/`Left`/`Right` (P2) | `LeftStick` (16-way via `aim`) + `DPad` (8-way) |
| Top Action (Upper-Left & Upper-Right wired together) | `$01FF` / `$01FE` mask `0xA0` (bits 5, 7) | `buttons::ACTION` | `KeyJ` / `ShiftLeft` (P1), `Slash` (P2) | `South` |
| Lower-Left Action | `$01FF` / `$01FE` mask `0x60` (bits 5, 6) | `buttons::SECONDARY` | `KeyK` (P1), `Period` (P2) via desktop manifest | `West` |
| Lower-Right Action | `$01FF` / `$01FE` mask `0xC0` (bits 6, 7) | `buttons::RUN` | `KeyL` (P1, replacing default `ShiftLeft`), `Semicolon` (P2) via desktop manifest | `LeftTrigger` |
| Keypad `1`..`9`, `0` | `$01FF` / `$01FE` 2-bit matrix codes (`1`=`0x81`, `2`=`0x41`, `3`=`0x21`, `4`=`0x82`, `5`=`0x42`, `6`=`0x22`, `7`=`0x84`, `8`=`0x44`, `9`=`0x24`, `0`=`0x48`) | Not representable in `ActionManifest` / `PlayerInput::buttons` (only 7 free bits); requires custom `BindingResolver` or engine input extension if exposed on desktop | Requires custom resolver (`Digit1`..`Digit0` P1 / `Numpad1`..`Numpad0` P2) | Unbound on standard gamepad |
| Keypad `Clear` | `$01FF` / `$01FE` mask `0x88` (bits 3, 7) | `buttons::BACK` | `Backspace` (P1), `Comma` (P2) via manifest | `Select` |
| Keypad `Enter` | `$01FF` / `$01FE` mask `0x28` (bits 3, 5) | `buttons::START` | `Space` (P1), `Enter` / `NumpadEnter` (P2) | `Start` |

## What a game cannot do here

- **Cannot run an unchanged Linterna `Game` at 29.96 fps:** See Speed Estimate below. Both full `game::Game` + `DrawList` + `alloc` (8.77 fps avg / 6.73 fps peak before STIC projection) and `game::Game::tick` + direct host calls (13.52 to 15.83 fps peak) miss the 29.96 fps budget by 1.9x to 4.5x.
- **No floating point (`f32`/`f64`):** Any reachable float Wasm operation fails the build and names the function (`floats-refused`).
- **No heap allocation (`alloc` / `dlmalloc` / `memory.grow`) or > 16,000 B linear memory:** Real JLP cartridge RAM is 8,000 x 16-bit words (16,000 bytes). PR 103's 7 Wasm pages (448 KiB) cannot run on any real Intellivision cartridge.
- **No 3D, shaders, alpha blending, rotated sprites, or > 8 MOBs:** STIC provides 8 single-color 1bpp MOBs and 240 1bpp BACKTAB cards (64 custom GRAM cards).
- **No PCM/WAV/Ogg audio:** AY-3-8914 PSG provides 3 square-wave tone channels + 1 noise channel + 1 shared envelope.
- **No saves on standard Mattel or Intellicart cartridges:** Persistent saves require JLP Flash (`$8000-$803F`).

## Speed estimate

**Plain conclusion: an unchanged Linterna `Game` does not fit the Mattel Intellivision at 29.96 fps, and even a stripped-down zero-alloc `IntellivisionGame` using `fixed::Fx` misses on pure CP1610 and has only 4.7% peak headroom on a 3-entity game with JLP hardware multiply.**

### 1. Hardware cycle budget (NTSC 29.96 fps)

One NTSC field is **14,934 gross CP1610 cycles** (894,886.25 Hz / 59.9227 Hz). STIC `~BUSRQ` steals ~1,400 cycles/field during active display to fetch 12 rows of BACKTAB, leaving **~13,534 usable CPU cycles/field**. At **29.96 fps** (half refresh, 2 fields per game step):

- **Gross budget:** **29,868 cycles** (at 6 cycles/instruction minimum, at most ~4,978 CP1610 instructions; at ~8 cycles average, ~3,730 instructions).
- **Usable CPU budget after STIC `~BUSRQ`:** **~27,068 cycles**.
- **Native CP1610 kernel + hardware overhead per 29.96 fps step:** **~1,980 cycles** (2x VBlank ISR + `$0020` display enable: 180 cyc; 8 MOBs `$0000-$0017` copy: 520 cyc; dirty BACKTAB/GROM HUD + 1-2 GRAM cards: 650 cyc; 3-channel AY-3-8914 PSG update `$01F0-$01FD`: 350 cyc; 2P `$01FF`/`$01FE` controller poll and debounce: 280 cyc).
- **Remaining budget for translated game code:** **~25,088 cycles** (~3,130 average CP1610 instructions).

### 2. Audited CP1610 cost model (static-register IR, NOT a software stack)

PR 103 used a software value stack where nearly every Wasm op was a helper call, taking ~84,000,000 cycles/tick for `astro_disc`. The model below prices the best realistic AOT design for CP1610: a **static-register 3-address IR** storing locals in JLP 16-bit RAM (`$8040-$9F7F`), caching hot `i32` pairs in `R0:R1`/`R2:R3`, folding ~50% of `local.get`/`local.set`/`i32.const` operands, and calling ROM helpers for bounds-checked JLP memory accesses (word-addressed `addr >> 1` + `$8040`) and multi-word math. Both **pure CP1610** and **CP1610 + JLP `$9F80` hardware 16x16->32 multiply** are priced.

| Wasm opcode class | CP1610 words | Pure CP1610 cycles | CP1610 + JLP `$9F80` cycles | Implementation |
| --- | --- | --- | --- | --- |
| `local.get` / `local.set` / `local.tee` | 3 avg | 21 avg (42 standalone) | 21 avg | ~50% folded; standalone 2x `MVI`(10) + 2x `MVO`(11) = 42 cyc |
| `global.get` / `global.set` | 6 | 42 | 42 | 2-word direct RAM load/store |
| `i32.const` | 3 avg | 19 avg (38 standalone) | 19 avg | ~50% folded; standalone 2x `MVII`(8) + 2x `MVO`(11) = 38 cyc |
| `i32.load` / `i32.store` | 4 / 4 | 98 / 108 | 98 / 108 | `JSR` helper + 16,000 B bounds check + `addr >> 1` + `$8040` + 2x `MVI@`/`MVO@` |
| `i32.add` / `i32.sub` | 8 | 52 | 52 | 2-word `ADD`/`SUB` with `ADCR` carry propagation |
| `i32.bit` (`and`/`or`/`xor`) | 8 | 54 | 54 | 2-word `AND`/`XOR`; `OR` requires `COMR`/`ANDR`/`COMR` (no native `OR`) |
| `i32.cmp` / `i32.eqz` | 8 | 52 | 52 | 2-word compare + branch |
| `i32.shift` / `i32.rot` | 5 | 85 | 85 | CP1610 `SLL`/`SLR`/`SAR` shifts 1-2 bits/inst on `R0..R3` only |
| `i32.mul` | 4 | 450 | 155 | Pure shift-add vs JLP `$9F80` 3x(16x16->32) partial products |
| `i32.div` / `i32.rem` | 4 | 1,100 | 1,100 | 32-bit restoring division + zero trap (JLP `$9F88` is 16/16 only) |
| `i64.const` | 6 | 38 | 38 | 4-word immediate |
| `i64.load` / `i64.store` | 4 / 4 | 145 / 155 | 145 / 155 | `JSR` helper + bounds check + 4 words |
| `i64.add` / `i64.sub` / `i64.bit` / `i64.cmp` | 4 | 110 to 120 | 110 to 120 | 4-word ROM helper |
| `i64.shift` / `i64.rot` | 4 | 110 | 110 | Dominated by `Fx::mul >> 16` (1-word shift ~80 cyc; general ~210 cyc) |
| `i64.mul` (`Fx` 32x32->64 / full 64x64) | 4 | 850 (2,400 full) | 320 | Pure shift-add vs JLP `$9F80` 4x(16x16->32) + carry accumulation |
| `i64.div` / `i64.rem` | 4 | 2,600 | 2,600 | 64-bit restoring division + zero trap |
| `i64.extend_i32_*` / `i32.wrap_i64` | 5 | 36 | 36 | Sign/zero extend high 2 words or truncate |
| `br` / `br_if` / `if` / `return` / `select` | 3 | 22 | 22 | Flag test + `B`/`BEQ`/`BNE` (7/9 cyc) |
| `call` (intra-page / cross-page) | 5 | 75 avg (65 / 105) | 75 avg | `JSR`(12) + depth guard(26) + `PSHR`/`PULR`(20) + `JR`(7) (+40 `$xFFF` page flip) |
| `memory.copy` / `memory.fill` | 4 | 180 | 180 | Bounds check + word copy/fill loop |

### 3. Compiled real-game spike (minimal 3-entity coin collector, ~1/8th of `pocket_coin`'s fuel)

A throwaway `#![no_std]` Rust 3-entity coin-collector game (not committed: 160x96 arena, player with `fixed::Fx` Q16.16 acceleration and friction exercising `i64.mul` every tick, coin pickup with PRNG respawn, patrolling hazard + stun, round timer, audio events, `"COIN 00  T30"` dirty GROM HUD, 8 MOBs, and save trigger; roughly 1/8th of PR 101 `pocket_coin`'s ~26,000 `wasmi` fuel and 1/11th of its 25,674 static ops) was compiled against `crates/fixed` and `crates/game` (`--no-default-features --target wasm32-unknown-unknown`, `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `-C link-arg=-zstack-size=1024 --cfg=linterna_no_default_font`). Basic-block instrumentation via `wasm-encoder` counted exact executed raw Wasm opcodes per class over 120 frames, alongside eager-compiled `wasmi` fuel (`CompilationMode::Eager`). On real vsync-locked STIC hardware, missing a 2-field deadline (27,068 usable cyc) drops to the next integer field multiple (3 fields = 19.97 fps, 4 fields = 14.98 fps, 5 fields = 11.98 fps, 9 fields = 6.66 fps):

| Architecture | Static ops / data / CP1610 code | 120f dynamic ops & eager `wasmi` fuel | Pure CP1610 cycles (+1,980 native) | CP1610 + JLP `$9F80` cycles (+1,980 native) | Verdict vs 29.96 fps (27,068 usable cyc) |
| --- | --- | --- | --- | --- | --- |
| **C. Full `game::Game` + `DrawList` + `alloc` (`game_step_drawlist`, 5 items, no STIC projector)** | 2,355 ops / 96 B data / 9,572 words (19.1 KiB) | 1,936.5 avg / 2,390 peak ops; 2,700 avg / 3,162 peak fuel | **92,446 avg (341.5%, 8.56 vsync / 8.77 cont. fps) / 120,560 peak (445.4%, 6.66 vsync / 6.73 cont. fps)** | **86,649 avg (320.1%, 8.56 vsync / 9.36 cont. fps) / 108,770 peak (401.8%, 6.66 vsync / 7.46 cont. fps)** | **FAIL** (3.2x to 4.5x over budget before STIC projection) |
| **B. `game::Game::tick` + bump arena + direct host (`game_step_direct`)** | 2,355 ops / 96 B data / 9,572 words (19.1 KiB) | 420.6 avg / 1,037 peak ops; 784.5 avg / 1,390 peak fuel | **23,777 avg (87.8%) / 59,964 peak (221.5%, 11.98 vsync / 13.52 cont. fps)** | **21,334 avg (78.8%) / 51,239 peak (189.3%, 14.98 vsync / 15.83 cont. fps)** | **FAIL** (coin-pickup event frame misses by 1.9x to 2.2x) |
| **A. Zero-alloc `IntellivisionGame` + `fixed::Fx` + direct host (`intv_step`, trapping allocator)** | 551 ops / 72 B data / 2,227 words (4.5 KiB) | 256.3 avg / 422 peak ops; 484.4 avg / 530 peak fuel | **16,920 avg (62.5%) / 29,258 peak (108.1%, 19.97 vsync / 27.72 cont. fps)** | **14,520 avg (53.6%) / 25,783 peak (95.3%, 29.96 fps)** | **FAIL on pure CP1610; MARGINAL (4.7% headroom) on JLP** |

- **Per-class breakdown of Option A (`intv_step`, peak coin-pickup frame f23, 422 raw ops):** 97 `local.get/set` (2,037 cyc), 139 `i32.const` (2,641 cyc), 32 `i32.load` (3,136 cyc), 13 `i32.store` (1,404 cyc), 20 `i32.add/sub` (1,040 cyc), 15 `i32.bit` (810 cyc), 17 `i32.cmp` (884 cyc), 16 `i32.shift` (1,360 cyc), 1 `i32.mul` (450 pure / 155 JLP), **5 `i32.div/rem` (5,500 cyc)**, 12 `i64.const` (456 cyc), 6 `i64.shift` (660 cyc), **6 `i64.mul` (5,100 pure / 1,920 JLP)**, 8 `i64.conv` (288 cyc), 21 `branch/ctrl` (462 cyc), 14 `call` (1,050 cyc), plus 1,980 native = **29,258 pure / 25,783 JLP cycles**.
- **Per-class breakdown of Option B (`game_step_direct`, peak coin-pickup frame f23, 1,037 raw ops):** `TickCtx::rand` + `ctx.emit` (`Vec<Event>` alloc/push) + `Inputs` copy adds 356 locals (7,476 cyc), 106 loads/stores (10,858 cyc), 17 `i32.mul` (7,650 pure / 2,635 JLP), 4 `i32.div/rem` (4,400 cyc), and 7 `i64.mul` (5,950 pure / 2,240 JLP) = **59,964 pure / 51,239 JLP cycles**.
- **Code size vs ROM:** At ~4.05 CP1610 words/op, the 2,355-op `game::Game` spike is 9,572 words (19.1 KiB) plus ~3,000 words of native kernel = 12,572 words (fits in flat 34K-word JLP ROM). Scaled to `pocket_coin` (PR 101, 25,674 static Wasm ops), code size is **~104,000 words (~208 KiB)**, which requires Mattel `$xFFF` page-flipping (40.6% of the 256K-word limit, adding +40 cycles per cross-page call).
- **Boot (`intv_init` / `game_init`):** 239 raw ops (8,639 cyc, 0.01 s) / 48 raw ops (2,336 cyc, 0.003 s), well under 2.0 s.
- **Why even Option A is not safe for real games at 29.96 fps:** Option A only updates 3 active entities (player, 1 coin, 1 hazard) and already consumes 95.3% of the usable JLP budget (108.1% pure CP1610). A multi-enemy game like PR 103's `astro_disc` (ship + drifting cores + patrolling drones + plasma bolts) runs 2x to 3x as many ops per tick and would miss 29.96 fps even on JLP.

### 4. Native vs translated work split (if the port proceeds)

- **Native CP1610 fixed ROM kernel (`$5000-$5FFF`, ~3,000 words):** `$5000` Mattel EXEC header, VBlank ISR + `$0020` display enable handshake, Period 1 8-MOB and scroll/color-stack copy, Period 2 dirty GRAM upload, dirty BACKTAB/GROM HUD writer, 3-channel AY-3-8914 PSG driver, 2P `$01FF`/`$01FE` Hand Controller poller/decoder, JLP Flash double-buffered save driver (`$8000-$803F`), bounds-checked JLP RAM helpers, `i32`/`i64` math helpers (using JLP `$9F80` if Option 2 is chosen), and Mattel `$xFFF` cross-page call trampoline.
- **Translated from Wasm (flat ROM or Mattel `$xFFF` paged 4K-word windows):** game simulation logic calling direct Intellivision host imports (`mob_set`, `hud_char`, `backtab_set`, `gram_load`, `psg_event`, `save_write`, `save_read`).

## Options for review (decision required before Stage 1)

Because an unchanged Linterna `Game` misses the 29.96 fps Intellivision budget by 1.9x to 4.5x (and even a minimal zero-alloc `fixed::Fx` game misses on pure CP1610 and has only 4.7% peak headroom on JLP), **no port code is written yet**. The four realistic choices are:

1. **Stop the Intellivision cartridge exporter port (Recommended if the goal is running real Linterna `Game` crates).** The CP1610 at 894.886 kHz (~27,068 usable cycles per 29.96 fps step, 16-bit word-addressed, 6-13 cycles/inst, no native 32-bit/64-bit math) is ~4x to 6x slower per Wasm op than the Game Boy Z80/SM83 or NES 2A03 and lacks the headroom to run translated 32-bit/64-bit Linterna `Game` logic at half refresh. Close PR 103. Optionally, if a retro Intellivision-styled desktop/headless runtime is still wanted, `crates/intellivision` (STIC/GROM/GRAM/MOB/PSG/`IntellivisionPad`) could be landed separately without a CP1610 exporter.
2. **Proceed with a JLP-only 16-bit `IntellivisionGame` trait (no `game::Game`, no `DrawList`, no `alloc`, no 32-bit `Fx` Q16.16 in hot loops, plus JLP `$9F80` hardware 16x16 multiply/divide).** Replacing `fixed::Fx` (`i64.mul`) and 32-bit `i32.div/rem` with 16-bit integer/Q8.8 math and JLP `$9F80`/`$9F88` cuts Option A's peak frame from 25,783 cycles to ~15,000 cycles (~45% headroom at 29.96 fps), bridged to `game::Game` on desktop. Trade-off: games are Intellivision-specific 16-bit Rust rather than standard `fixed::Fx` Linterna games, and require JLP hardware.
3. **Lower the target frame rate to 19.97 fps (1/3 refresh, 3 fields = 44,802 gross / ~40,602 usable cycles) with `Owner approved:`.** Allows Option A (zero-alloc `IntellivisionGame` + `fixed::Fx`) at ~28% to 36% peak headroom on a 3-entity game, though unchanged `game::Game::tick` (51k-60k peak) and `DrawList` (109k-121k peak) still miss 19.97 fps.
4. **Target 14.98 fps (1/4 refresh, 4 fields = 59,736 gross / ~54,136 usable cycles) with `Owner approved:`.** Fits Option B (`game::Game::tick` + direct host on JLP at 51,239 peak) with ~5% headroom, still fails `DrawList` (108k peak), and feels sluggish for arcade action.

## Shared code

- **Reused from `develop`:** `builders` (`Builder`, `GameInfo`, `Release`, `Need`, `Artifact`, `conformance`), `fixed` and `game` (`#![no_std]`, `default-features = false`), and approved workspace dependencies `wasmparser`, `wasmi`, `wat` (dev-only), `anyhow`, `serde`. Zero new external dependencies and zero Mattel EXEC/GROM copyright bytes (GROM font in any clean-room emulator must be clean-room authored or tested without Mattel ROM dumps).
- **CP1610 uniqueness:** No other Linterna port uses the General Instrument CP1610 or AY-3-8900 STIC; the AY-3-8914 PSG is closely related to the AY-3-8910 family if another system later uses it.

## Steps

Blocked on the owner's decision above (Options 1 to 4). If Option 2 or 3 is approved, Stage 1 (`crates/build_intellivision` honest CP1610 + STIC + JLP emulator) will be split into two pull requests of at most 10 commits each (every step under 300 engine source lines):

### Stage 1a (`feat/intellivision-s1a`, CP1610 CPU + external reference vectors)
1. `[INTELLIVISION-s1-1]` Create `crates/build_intellivision` (`--allow-new-member build_intellivision`) with CP1610 registers `R0..R7`, flags, `Bus` trait, cycle counter, and dirty-memory init (`FF`, `55`, seeded PRNG) (~180 lines). First failing test: `crates/build_intellivision/tests/dirty_memory.rs`.
2. `[INTELLIVISION-s1-2]` Implement CP1610 direct/indirect/immediate load-store (`MVI`, `MVO`, `MVII`, `MVI@`, `MVO@`, `SDBD`) and register ALU (`MOVR`, `ADDR`, `SUBR`, `CMPR`, `ANDR`, `XORR`) with documented cycle counts (~260 lines). First failing test: `crates/build_intellivision/tests/cpu_alu_and_mem.rs`.
3. `[INTELLIVISION-s1-3]` Implement CP1610 unary, shift/rotate (`SLL`, `SLR`, `SAR`, `RLC`, `RRC`, `SWAP`), stack (`PSHR`, `PULR`), branches, `J`/`JSR`/`JD`, and `EIS`/`DIS`/`SIN` interrupt/trap vectors (~260 lines). First failing test: `crates/build_intellivision/tests/cpu_control_and_traps.rs`.
4. `[INTELLIVISION-s1-4]` Verify CP1610 against checked-in General Instrument CP1610 Data Manual worked examples and `jzIntv` reference instruction traces (`cpu-reference`, ~140 lines). First failing test: `crates/build_intellivision/tests/cpu_reference.rs`.

### Stage 1b (`feat/intellivision-s1b`, STIC timing + BUSRQ, JLP cart/flash/accel, PSG, controllers, Stage 1 evidence)
1. `[INTELLIVISION-s1-5]` Implement real JLP cartridge memory map (`$8040-$9F7F` 8,000-word RAM, `$8000-$803F` flash, `$9F80-$9FFF` accelerators) and Mattel `$xFFF` page-flipping (~250 lines). First failing test: `crates/build_intellivision/tests/jlp_cartridge.rs`.
2. `[INTELLIVISION-s1-6]` Implement STIC timing (14,934 cycles/field, ~1,400-cycle `~BUSRQ` steal, VBlank Period 1/2 STIC/GRAM write gating, `$0020` display handshake; `video-timing`, ~270 lines). First failing test: `crates/build_intellivision/tests/stic_video_timing.rs`.
3. `[INTELLIVISION-s1-7]` Implement AY-3-8914 PSG (`$01F0-$01FD`) and 2P Hand Controller ports (`$01FF`, `$01FE`) plus Stage 1 evidence tests (`timing`, `video-timing`, `dirty-memory`, `trap-vector`, ~220 lines). First failing test: `crates/build_intellivision/tests/stage1_evidence.rs`.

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
