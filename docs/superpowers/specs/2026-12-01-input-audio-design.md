# Track C: Input and audio: design

Status: Phase 1 design for owner review, 2026-12-01.

## Intent

Linterna already simulates games deterministically on desktop and in the browser, with keyboard-only controls (W/S, Up/Down, Space, Enter) and complete silence. Real games, starting with the upcoming survival game, need world-space mouse aiming and clicking, desktop gamepads, rebindable controls loaded from config, and presentation-only audio that replays reproduce automatically without touching simulation state or hashes.

## Goals

1. **Recorded mouse input:** capture cursor position in world space via the camera, mouse buttons, and scroll wheel ticks, and record them in `game::Inputs` so replays stay byte-for-byte deterministic.
2. **Full backward compatibility:** every existing replay loads, verifies, and round-trips byte for byte, and every existing immutable test continues to compile and pass untouched.
3. **Desktop gamepad support:** poll connected controllers on native targets, assign up to four player slots deterministically, apply stick deadzones, and fall back cleanly when no gamepad device or driver is present.
4. **Data-driven key and button rebinding:** load an action map from JSON config that binds keyboard keys, mouse buttons, and gamepad buttons to engine inputs per player, shared by both desktop (`crates/app`) and web (`crates/web`).
5. **Presentation-only audio crate (`crates/audio`):** decode WAV and OGG Vorbis, play one-shots and looped music, control volume per bus (`master`, `music`, `sfx`), and pan stereo output by world X.
6. **Event-driven audio:** map simulation `Event` kinds to sounds in config, so playing a game live or replaying a `GameReplay` produces the same sounds without adding any audio state to the simulation or its hash.
7. **Three audio backends:** desktop (`cpal`), web (Web Audio via `web-sys`), and headless (`NullBackend`, silent for tests/MCP/mute and recording for assertions).
8. **Proof on Pong:** Pong plays paddle-hit and score sounds driven by its existing `paddle_hit` and `score` events, with left/right stereo panning, without modifying `crates/pong/src/` or changing any Pong hash.

## Non-goals

- In-game keybinding UI or audio settings menu (config files and CLI/JS hooks are in scope; UI widgets belong to the UI track).
- 3D spatial audio or HRTF (world-X stereo panning is sufficient now and does not block 3D distance/azimuth later).
- Browser Gamepad API polling (the brief asks for gamepad support on the desktop; `InputState` keeps `PadButton` platform-independent so browser gamepad polling can plug in later without refactoring).
- Streaming large audio files from disk (decoded PCM buffers in `Arc<[f32]>` keep mixing simple and identical across desktop and web).
- Changing Pong's rules, events, or state hashes.

## Design details

### 1. Mouse input in `game` and `render`

#### Where mouse state lives on `game::Inputs`

Six immutable test files construct `PlayerInput { axis: ..., buttons: ... }` as a struct literal (`crates/game/tests/core.rs`, `session.rs`, `session_clone.rs`, `inputs_read.rs`, `crates/agent/tests/engine_replays.rs`, `crates/pong/tests/rules.rs`). Adding fields to `PlayerInput` would break compilation of those tests. In contrast, `Inputs` is never constructed as a struct literal outside `crates/game/src/input.rs`, and `crates/game/tests/inputs_read.rs::writing_is_unchanged` asserts that serializing `Inputs::default()` with a player axis produces `{"players": [...]}` with no extra keys.

Therefore:
- `PlayerInput` keeps its exact two fields (`axis: [i8; 2]` and `buttons: u16`) and `#[serde(default, deny_unknown_fields)]`.
- `game::buttons` keeps `ACTION = 1`, `START = 2`, `BACK = 4` and adds `SECONDARY = 8`, `RUN = 16`, `INTERACT = 32` as `pub const u16` values so rebinding can target more than three actions.
- `game::mouse_buttons` defines `LEFT = 1`, `RIGHT = 2`, `MIDDLE = 4` (`u8`).
- `game::MouseInput` is a new `Copy` struct with `#[serde(default, deny_unknown_fields)]`:
  - `pos: WorldPos` (serialized via `crate::serde_pos`, schema via `serde_pos::WorldPosSchema`, integer chunk + Q16.16 local, zero floats);
  - `buttons: u8` (bitmask from `mouse_buttons`);
  - `wheel: i16` (signed integer wheel notch delta for this tick: positive up, negative down).
- `Inputs` adds:
  ```rust
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub mouse: Option<MouseInput>,
  ```
- Compatibility properties:
  - Existing replays have no `"mouse"` field; `#[serde(default)]` reads them as `mouse: None`.
  - When `mouse` is `None`, `skip_serializing_if` omits `"mouse"`, so existing replays and `Inputs::default()` serialize byte for byte identically to before.
  - When `mouse` is `Some(m)`, `"mouse"` is written and read back cleanly in `GameReplay`, and `Inputs::clamped` rebases `m.pos` so canonical chunk/local coordinates always enter `Game::tick` and `Session`.
  - Both `Inputs` and `MouseInput` keep `deny_unknown_fields`, so misspelt fields remain `bad_inputs` errors naming the bad field.
  - `Option<MouseInput>` derives `JsonSchema` with `WorldPosSchema`, producing object subschemas that pass `mcp_schema_shape` and `mcp_output_conformance`.

#### Screen-to-world conversion on `render::present::Camera`

`Camera::screen_to_world(&self, pixel: [f32; 2], size: [u32; 2]) -> Option<WorldPos>` lives in `crates/render/src/present.rs`, matching `sprite.wgsl` and `SpriteRenderer::draw`:
- Physical pixel `(0, 0)` is top-left (NDC `(-1, +1)`); `(width, height)` is bottom-right (NDC `(+1, -1)`).
- Relative offset in world units:
  - `rel_x = ((pixel[0] / width) * 2.0 - 1.0) * half_extent_units[0]`
  - `rel_y = (1.0 - (pixel[1] / height) * 2.0) * half_extent_units[1]`
- Convert `rel_x * 65536.0` and `rel_y * 65536.0` in `f64` (rounded and clamped to `i32::MIN..=i32::MAX`) to `Vec2Fx` and return `Some(self.center.offset(delta))`, which automatically rebases across chunk boundaries.
- Return `None` if either viewport side is zero or any coordinate/extent is non-finite.

Floats stay strictly inside `render` (presentation); the simulation receives only integer `WorldPos`.

### 2. Rebindable action map and unified `InputState`

`crates/app/src/game_keys.rs` stays untouched so the immutable `crates/app/tests/game_keys.rs` keeps passing. Two new modules in `crates/app` (shared by `crates/web`, which already depends on `app`) replace `GameKeys` in the desktop and web runners:

1. **`app::bindings`**:
   - Platform-independent `Action` (`move_left`, `move_right`, `move_down`, `move_up`, `action`, `start`, `back`, `secondary`, `run`, `interact`), `MouseButton` (`Left`, `Right`, `Middle`), `PadButton` (16 standard buttons), and `InputSource` (`Key(KeyCode)`, `Mouse(MouseButton)`, `Pad(PadButton)`).
   - Human-readable JSON config format (`#[serde(deny_unknown_fields)]`), with 1 to 4 player entries and a configurable `deadzone` (default `0.25`, validated in `0.0..1.0`):
     ```json
     {
       "deadzone": 0.25,
       "players": [
         {
           "move_up": ["key:KeyW", "pad:DPadUp"],
           "move_down": ["key:KeyS", "pad:DPadDown"],
           "move_left": ["key:KeyA", "pad:DPadLeft"],
           "move_right": ["key:KeyD", "pad:DPadRight"],
           "action": ["key:KeyJ", "mouse:Left", "pad:South"],
           "secondary": ["mouse:Right", "pad:West"],
           "start": ["key:Space", "pad:Start"],
           "back": ["key:Backspace", "pad:Select"],
           "run": ["key:ShiftLeft", "pad:LeftTrigger"],
           "interact": ["key:KeyE", "pad:East"]
         },
         {
           "move_up": ["key:ArrowUp", "pad:DPadUp"],
           "move_down": ["key:ArrowDown", "pad:DPadDown"],
           "move_left": ["key:ArrowLeft", "pad:DPadLeft"],
           "move_right": ["key:ArrowRight", "pad:DPadRight"],
           "action": ["key:Slash", "pad:South"],
           "start": ["key:Enter", "key:NumpadEnter", "pad:Start"]
         }
       ]
     }
     ```
   - `ActionMap::default()` matches Pong's existing keyboard controls while adding sensible defaults for extra actions, mouse buttons, and gamepads.
   - Desktop CLI (`PlayArgs`) adds `--bindings <path>`; web adds `set_bindings(json)` while keeping `start(canvas_id, game, seed, sets)` unchanged.

2. **`app::input_state`**:
   - Holds the active `ActionMap`, held keyboard `KeyCode`s, mouse state (`cursor_px`, `mouse_buttons`, fractional `wheel_frac`, `mouse_seen`), and per-player `PadState` (`[PadState; 4]`).
   - `mouse_seen` starts `false`, so keyboard-only or automated runs keep `Inputs.mouse == None`. Once any cursor, mouse button, or wheel event arrives, `take_tick_inputs(&camera, viewport)` sets `Inputs.mouse = Some(MouseInput { pos, buttons, wheel })`.
   - Scroll wheel deltas (`MouseScrollDelta::LineDelta` and `PixelDelta / 16.0`) accumulate in a presentation-side `f32` and drain integer ticks on `take_tick_inputs`, so multi-tick frames deliver the wheel delta on the first tick and `0` on catch-up ticks.
   - Digital axes cancel opposite keys cleanly (`i8::from(pos) - i8::from(neg)`). Analog gamepad stick values beyond `deadzone` contribute `-1` or `+1` when digital input on that axis is zero (or sum clamped to `-1..=1`).
   - `clear_focus()` releases all held keys, mouse buttons, and pending wheel fractions on `WindowEvent::Focused(false)`.

3. **`app::gamepad` (desktop only for `gilrs`)**:
   - `GamepadSlots` is a pure, platform-independent 4-slot allocator (`connect`, `disconnect`, `slot_of`) tested without hardware.
   - `GamepadPoller` (behind `#[cfg(not(target_arch = "wasm32"))]`) wraps `Option<gilrs::Gilrs>`. If `Gilrs::new()` fails (for example in a headless container), it logs to stderr and becomes a no-op rather than failing startup.
   - Disconnecting a pad frees its slot and calls `InputState::clear_pad(slot)` so no stuck inputs survive a disconnect.

### 3. Audio crate (`crates/audio`)

Audio is strictly presentation-only. Neither `fixed`, `sim`, `game`, `pong`, nor `agent` depends on `audio`.

#### Architecture

1. **Decoding (`crates/audio/src/sound.rs`)**:
   - `SoundData { sample_rate: u32, channels: u16, samples: Arc<[f32]> }` holds interleaved normalized `f32` samples (mono or stereo; >2 channels downmixed to stereo on load).
   - `decode_wav` uses `hound` (8/16/24/32-bit int and 32-bit float PCM).
   - `decode_ogg` uses `lewton` (pure-Rust OGG Vorbis, `#![forbid(unsafe_code)]`, MIT/Apache-2.0).
   - `decode_bytes` detects `RIFF` (WAV) vs `OggS` (OGG) headers and works identically on desktop and wasm32. `load_file` reads from disk on desktop.

2. **Software mixer and panning (`crates/audio/src/mixer.rs`)**:
   - Three buses: `Bus::Master`, `Bus::Music`, `Bus::Sfx`, with volumes clamped to `0.0..=1.0` (NaN maps to `0.0`). Effective gain is `master * bus`.
   - Positional panning by world X:
     - `pan_from_world_x(sound_x, listener_x, half_width) = ((sound_x - listener_x) / half_width).clamp(-1.0, 1.0)` (returns `0.0` if inputs are non-finite or `half_width <= 0.0`).
     - Equal-power stereo gains: `angle = (pan + 1.0) * FRAC_PI_4`, `[angle.cos(), angle.sin()]`.
   - `Mixer` mixes up to 64 simultaneous one-shot voices plus one looped music voice, with linear resampling from each sound's sample rate to the device sample rate, equal-power panning, and final clipping to `-1.0..=1.0`. Because `Mixer::render_stereo` is pure Rust, all mixing, looping, bus scaling, and panning math is verified headlessly in unit tests.

3. **Backends (`backend.rs`, `desktop.rs`, `web.rs`)**:
   - `AudioBackend` trait: `play_one_shot`, `play_music`, `stop_music`, `set_volume`, `volume`, `unlock`.
   - `NullBackend`:
     - `NullBackend::silent()` does zero heap allocation on playback (used for tests, MCP, headless runs, `--mute`, and fallback when no audio device exists).
     - `NullBackend::recording()` logs `PlayedCommand { sound, bus, volume, pan, looping }` so tests can assert exact triggered sounds and pans.
   - `DesktopBackend` (`#[cfg(not(target_arch = "wasm32"))]`, `cpal` 0.18): opens the default output device and drives `Mixer::render_stereo` from the output callback using `try_lock` (never blocks the audio thread; outputs silence if briefly contended). Supports `f32`, `i16`, and `u16` output formats.
   - `WebBackend` (`#[cfg(target_arch = "wasm32")]`, `web-sys`): builds a Web Audio graph (`AudioBufferSourceNode -> per-sound GainNode -> StereoPannerNode -> sfx/music GainNode -> master GainNode -> destination`), decodes WAV/OGG via the shared `SoundData` decoder into `AudioBuffer`, and resumes a suspended `AudioContext` on `unlock()` after the first user interaction.
   - `open_default_backend()` tries the platform backend and falls back cleanly to `NullBackend::silent()` if no audio device is present.

4. **Event-to-sound config (`crates/audio/src/events.rs`)**:
   - `AudioConfig` (JSON, `#[serde(default, deny_unknown_fields)]`) declares:
     - `volumes`: `{ master, music, sfx }` (default `1.0`);
     - `sounds`: map from logical sound name to asset file path;
     - `music`: optional `{ sound, volume }` track started on playback;
     - `events`: map from `Event.kind` to `{ sound, bus, volume, pan_by_id }`, where `pan_by_id` maps `Event.id` to a static world X coordinate (for games like Pong where paddle/goal positions are known by id).
   - `AudioPlayer<B: AudioBackend>` loads sounds (from bytes or a directory), handles live `&[game::Event]` via `handle_events` or `handle_events_with_pos` (allowing future games to supply a dynamic world X lookup per event), and handles `&[game::replay::EventRecord]` via `handle_event_records`, so replays produce the exact same audio as live play.

### 4. Proof: Pong audio without changing Pong hashes

- Add `crates/pong/audio.json` and tiny synthesized PCM WAV assets (`crates/pong/assets/paddle_hit.wav`, `score.wav`, `win.wav`).
- Map `"paddle_hit"` to `paddle_hit.wav` with `pan_by_id: { "0": -15.0, "1": 15.0 }` (left and right paddle X coordinates in Pong's arena of half-width 16) and `"score"` to `score.wav` with `pan_by_id: { "0": 16.0, "1": -16.0 }`.
- Zero lines change in `crates/pong/src/`. Both `crates/app` and `crates/web` embed `crates/pong/audio.json` and the WAVs with `include_bytes!` and feed `session.events()` into `AudioPlayer` after each tick.
- A dedicated proof test runs a 3600-tick Pong bot match, confirms the hash is still `125a5681757a3348`, asserts panned `paddle_hit` and `score` sounds are triggered, saves and reloads the `GameReplay`, and confirms replaying its `EventRecord`s triggers the exact same sequence of audio commands.

## Approaches considered

| Area | Chosen | Alternative considered | Why chosen |
|---|---|---|---|
| Mouse field placement | `Option<MouseInput>` on `Inputs` with `skip_serializing_if` | Adding fields to `PlayerInput` | Adding fields to `PlayerInput` breaks 6 immutable tests that use `PlayerInput { axis, buttons }` struct literals, and fails `writing_is_unchanged`. Putting `Option<MouseInput>` on `Inputs` preserves byte-for-byte replay compatibility and compiles every immutable test. |
| Audio engine | Small in-house `Mixer` + `cpal` (desktop) + `web-sys` Web Audio (web) + `hound`/`lewton` | `rodio` (default features) or `symphonia` | `rodio`'s default decoder `symphonia` is `MPL-2.0`, which is not in `deny.toml`'s license allowlist. A small `Mixer` with `cpal`, `hound`, and `lewton` keeps all licenses within `deny.toml`, avoids target-specific tables in `crates/audio/Cargo.toml`, shares decoding between desktop and web, and makes mixing 100% unit-testable without hardware. |
| Pong event panning | Static `pan_by_id` in `AudioConfig` plus optional `world_x` closure in `AudioPlayer` | Modifying Pong's `Event` payloads | Keeps `crates/pong/src/` untouched so Pong hashes and existing replay event records never change, while still supporting dynamic entity positions for upcoming games. |

## New external crates (for owner approval)

None of these crates are added in Phase 1. They will be added to `APPROVED` in `xtask/src/gate/checks/static_checks.rs` and the relevant crate manifests only after owner approval:

| Crate | Version | License | Where used | Why |
|---|---|---|---|---|
| `gilrs` | `0.11` | `Apache-2.0 OR MIT` | `crates/app` (existing `not(wasm32)` deps table) | Cross-platform desktop gamepad input (macOS, Linux, Windows). |
| `cpal` | `0.18` | `Apache-2.0` | `crates/audio` | Cross-platform desktop audio output stream (CoreAudio via `objc2` on macOS, ALSA on Linux, WASAPI on Windows; compiles with a null host on `wasm32-unknown-unknown` without target-specific manifest tables). |
| `hound` | `3.5` | `Apache-2.0` | `crates/audio` | Zero-dependency WAV decoding (8/16/24/32-bit PCM and 32-bit IEEE float) for desktop and web. |
| `lewton` | `0.10` | `MIT OR Apache-2.0` | `crates/audio` | Pure-Rust `#![forbid(unsafe_code)]` OGG Vorbis decoding whose transitive dependencies (`ogg` BSD-3-Clause, `tinyvec` Zlib/Apache-2.0/MIT) all fit `deny.toml`'s license allowlist. |

Note: `web-sys` and `wasm-bindgen` are already in `APPROVED`; `crates/audio` will enable the Web Audio feature flags on `web-sys`.

## Acceptance criteria

1. Mouse world position, buttons, and wheel enter `game::Inputs` as deterministic integer/fixed-point values via `Camera::screen_to_world`, round-trip through `GameReplay`, and verify byte for byte.
2. Existing replays without `"mouse"` load, round-trip byte for byte, and verify cleanly; all immutable tests pass unchanged.
3. Desktop gamepads connect/disconnect across 4 player slots with deadzoned sticks and mapped buttons, and fail gracefully when no gamepad hardware exists.
4. Key, mouse, and gamepad bindings load from JSON config (`--bindings` on desktop, `set_bindings` on web) and work identically in both `crates/app` and `crates/web`.
5. `crates/audio` loads WAV and OGG files, mixes one-shots and looped music across `master`/`music`/`sfx` buses with world-X stereo panning, and provides desktop (`cpal`), web (Web Audio), and headless (`NullBackend`) backends.
6. Pong triggers panned `paddle_hit` and `score` sounds from its existing events (both live and from a reloaded `GameReplay`) while keeping its 3600-tick bot hash at `125a5681757a3348`.
7. `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`, and `cargo check --target wasm32-unknown-unknown -p web` all pass.
