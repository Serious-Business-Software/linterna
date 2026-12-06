# Track C: Input and audio Implementation Plan

**Goal:** Add recorded world-space mouse input, desktop gamepad support, data-driven key/button rebinding, and a presentation-only audio crate (WAV/OGG, buses, world-X panning, event-to-sound config, desktop/web/null backends), wired into `crates/app` and `crates/web` and proved on Pong without changing Pong's hashes.

**Architecture:** `game::Inputs` gains an optional `MouseInput` (`WorldPos`, button bitset, wheel delta) omitted when `None` so existing replays stay byte-identical. `render::present::Camera` gains `screen_to_world`. `crates/app` adds shared `bindings` and `input_state` modules plus desktop `gamepad` polling (`gilrs`). A new `crates/audio` crate handles WAV/OGG decoding (`hound`, `lewton`), pure-Rust bus mixing and stereo panning, event-to-sound config, and `NullBackend` / `DesktopBackend` (`cpal`) / `WebBackend` (`web-sys`). Both `crates/app` and `crates/web` wire `InputState` and `AudioPlayer`, and Pong gets embedded WAV assets plus `crates/pong/audio.json` with zero edits to `crates/pong/src/`.

**Spec:** `docs/superpowers/specs/2026-12-01-input-audio-design.md`

## Global Constraints

- `#![forbid(unsafe_code)]` in every crate; Rust edition 2024, toolchain 1.95.0.
- No floats in `fixed`, `sim`, `game`, `pong`, or `agent`. Floats live only in `render`, `audio`, `app`, and `web`.
- Existing test `.rs` files are immutable; every new test goes in a new file under `crates/*/tests/`.
- Inside `crates/*/tests/`, non-`.rs` data fixtures must use only allowed extensions (`.json`, `.txt`, `.png`, `.wgsl`, `.csv`). Any binary `.wav` game assets live outside `tests/` (for example `crates/pong/assets/`).
- No `[lib]`, `[[test]]`, `[[bench]]`, or `[target...]` sections in any new crate's `Cargo.toml` (`crates/audio/Cargo.toml`).
- At most 300 changed non-test source lines (`crates/*/src/**`, `xtask/src/**`, `**/*.wgsl`) per commit.
- Test-first: each task's new test(s) must fail on the parent commit (missing symbol or assertion) and pass after implementation.
- Before every commit: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo fmt --check` pass.
- Commits are named `[C-N] <imperative summary>`, one task per commit.
- Pong's 3600-tick bot match hash (`125a5681757a3348`) and replay compatibility stay byte-for-byte unchanged.

## New External Crates (Owner Approval Required Before Phase 2)

Do not add any of these crates until approved by the owner:

1. **`gilrs` (`0.11`)** (Apache-2.0 OR MIT): desktop gamepad polling in `crates/app` under the existing `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` table.
2. **`cpal` (`0.18`)** (Apache-2.0): cross-platform desktop audio output in `crates/audio` (compiles cleanly with a null host on `wasm32-unknown-unknown`).
3. **`hound` (`3.5`)** (Apache-2.0, zero dependencies): WAV decoding in `crates/audio`.
4. **`lewton` (`0.10`)** (MIT OR Apache-2.0, `#![forbid(unsafe_code)]`): pure-Rust OGG Vorbis decoding in `crates/audio` (avoids `MPL-2.0` from `symphonia`, which is outside `deny.toml`).

`web-sys` and `wasm-bindgen` are already in `APPROVED`.

---

### Task 1: Recorded mouse input in `game` and `Camera::screen_to_world` in `render`

Estimated changed source lines: ~110.

**Files:**
- Modify: `crates/game/src/serde_pos.rs`
- Modify: `crates/game/src/input.rs`
- Modify: `crates/game/src/lib.rs`
- Modify: `crates/render/src/present.rs`
- Modify: `crates/app/src/mcp.rs` (note optional `mouse` field in `INSTRUCTIONS`)
- Modify: `docs/AGENT-INTERFACE.md` (prose note on optional `mouse` field; do not alter any JSON example block)
- Create tests: `crates/game/tests/mouse_input.rs`, `crates/render/tests/screen_to_world.rs`, `crates/agent/tests/mouse_inputs_parse.rs`

**Public types and signatures:**
- `crates/game/src/serde_pos.rs`:
  - `#[derive(schemars::JsonSchema)] pub struct WorldPosSchema { pub chunk: [i32; 2], pub local: [i32; 2] }`
  - `Repr` gains `#[serde(deny_unknown_fields)]`.
- `crates/game/src/input.rs` (re-exported from `crates/game/src/lib.rs`):
  - `pub mod buttons`: keep `ACTION = 1`, `START = 2`, `BACK = 4`; add `pub const SECONDARY: u16 = 8; pub const RUN: u16 = 16; pub const INTERACT: u16 = 32;`
  - `pub mod mouse_buttons`: `pub const LEFT: u8 = 1; pub const RIGHT: u8 = 2; pub const MIDDLE: u8 = 4;`
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)] #[serde(default, deny_unknown_fields)] pub struct MouseInput { #[serde(with = "crate::serde_pos")] #[schemars(with = "crate::serde_pos::WorldPosSchema")] pub pos: WorldPos, pub buttons: u8, pub wheel: i16 }`
  - `impl MouseInput { pub fn clamped(self) -> MouseInput }` (rebases `pos`).
  - `Inputs`: add `#[serde(default, skip_serializing_if = "Option::is_none")] pub mouse: Option<MouseInput>`; `Inputs::clamped` maps `mouse` through `MouseInput::clamped`.
- `crates/render/src/present.rs`:
  - `impl Camera { pub fn screen_to_world(&self, pixel: [f32; 2], size: [u32; 2]) -> Option<WorldPos> }`

**Failing tests to write first (and assertions):**
1. `crates/game/tests/mouse_input.rs` (fails to compile on parent: `MouseInput` and `mouse_buttons` missing):
   - `mouse_round_trips_and_defaults_omit_field`:
     - `serde_json::to_value(Inputs::default())` has no `"mouse"` key.
     - `Inputs` with `mouse: Some(MouseInput { pos: WorldPos::from_units(Fx::from_int(3), Fx::from_int(-2)), buttons: mouse_buttons::LEFT | mouse_buttons::RIGHT, wheel: -3 })` serializes with `"mouse"` and deserializes equal.
     - Partial JSON `{"players": [{}], "mouse": {"buttons": 1}}` deserializes with `pos == WorldPos::default()`, `buttons == 1`, `wheel == 0`.
     - `Inputs::clamped` rebases `WorldPos { chunk: [0, 0], local: [Fx::from_int(1025), Fx::from_int(-1)] }` to `chunk == [1, -1]` and `local == [Fx::from_int(1), Fx::from_int(1023)]`.
     - Existing JSON with only `"players"` deserializes with `mouse == None` and re-serializes without `"mouse"`.
   - `session_records_and_verifies_mouse_inputs`:
     - Steps a toy `Session` for 5 ticks with distinct `MouseInput` values per tick, serializes `session.record()` to JSON, loads via `load_game_replay`, asserts `replay.inputs[t].mouse` equals each tick's clamped mouse input, and asserts `verify(&replay)` is `Ok(None)`.
   - `unknown_mouse_field_is_rejected`:
     - Deserializing `{"players": [{}], "mouse": {"bttons": 1}}` returns `Err` whose message contains `"bttons"`.
2. `crates/render/tests/screen_to_world.rs` (fails to compile on parent: `Camera::screen_to_world` missing):
   - `screen_to_world_maps_center_and_corners`:
     - Camera centered at `(10, -5)` with `half_extent_units: [16.0, 9.0]`, viewport `[1280, 720]`: `[640.0, 360.0]` equals `camera.center`; `[1280.0, 0.0]` equals `camera.center.offset((16, 9))`; `[0.0, 720.0]` equals `camera.center.offset((-16, -9))`; `relative_units` round-trip error is at most `1.0 / 65536.0`.
   - `screen_to_world_crosses_chunk_boundaries`:
     - Camera at chunk `[0, 0]`, local `(0.5, 0.5)` with `half_extent_units: [16.0, 9.0]`: pixel `[0.0, 360.0]` produces `chunk == [-1, 0]` and rebased `local[0]` equal to `1024 - 15.5`.
   - `screen_to_world_rejects_zero_viewport_or_non_finite`:
     - `[0, 720]`, `[1280, 0]`, `[f32::NAN, 0.0]`, and `[f32::INFINITY, 0.0]` all return `None`.
3. `crates/agent/tests/mouse_inputs_parse.rs` (fails by assertion on parent: `"mouse"` rejected as unknown field):
   - `agent_step_accepts_mouse_and_rejects_unknown_mouse_field`:
     - `parse_command` parses a `step` command containing `"mouse": {"pos": {"chunk": [0, 0], "local": [65536, -65536]}, "buttons": 1, "wheel": 2}` and produces rebased `pos` (`chunk == [0, -1]`).
     - A `step` command with `"mouse": {"wheeel": 1}` returns `ErrorCode::BadInputs` with message containing `"wheeel"`.

**Commit:** `[C-1] Add recorded mouse input and camera screen_to_world`

---

### Task 2: Data-driven key and button rebinding (`app::bindings`)

Estimated changed source lines: ~220.

**Files:**
- Modify: `crates/app/Cargo.toml` (add `serde = { version = "1", features = ["derive"] }` and `thiserror = "2"`, both already approved)
- Modify: `crates/app/src/lib.rs` (`pub mod bindings;`)
- Create: `crates/app/src/bindings.rs`
- Create test: `crates/app/tests/bindings.rs`

**Public types and signatures:**
- `crates/app/src/bindings.rs`:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)] #[serde(rename_all = "snake_case")] pub enum Action { MoveLeft, MoveRight, MoveDown, MoveUp, Action, Start, Back, Secondary, Run, Interact }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)] pub enum MouseButton { Left, Right, Middle }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)] pub enum PadButton { South, East, West, North, DPadUp, DPadDown, DPadLeft, DPadRight, LeftBumper, RightBumper, LeftTrigger, RightTrigger, Start, Select, LeftThumb, RightThumb }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)] pub enum InputSource { Key(winit::keyboard::KeyCode), Mouse(MouseButton), Pad(PadButton) }`
    - `pub fn parse(token: &str) -> Result<InputSource, BindingsError>`
    - `pub fn format(self) -> String`
  - `#[derive(thiserror::Error, Debug)] pub enum BindingsError { Io(#[from] std::io::Error), Parse(String), InvalidPlayer { player: usize }, InvalidSource { player: usize, action: Action, token: String }, InvalidDeadzone(f32) }`
  - `#[derive(Clone, Debug, PartialEq)] pub struct ActionMap`
    - `impl Default for ActionMap` (Player 0: WASD, Space = Start, KeyJ + Mouse::Left = Action, Mouse::Right = Secondary, KeyE = Interact, ShiftLeft = Run, Backspace = Back, plus gamepad defaults; Player 1: Arrows, Enter + NumpadEnter = Start, Slash = Action, plus gamepad defaults; `deadzone = 0.25`)
    - `pub fn from_json(text: &str) -> Result<ActionMap, BindingsError>`
    - `pub fn from_file(path: &std::path::Path) -> Result<ActionMap, BindingsError>`
    - `pub fn to_json(&self) -> Result<String, BindingsError>`
    - `pub fn deadzone(&self) -> f32`
    - `pub fn sources(&self, player: usize, action: Action) -> &[InputSource]`
    - `pub fn rebind(&mut self, player: usize, action: Action, sources: Vec<InputSource>) -> Result<(), BindingsError>`

**Failing tests to write first (`crates/app/tests/bindings.rs`, fails to compile on parent: `app::bindings` missing):**
- `default_bindings_match_pong_controls`:
  - Asserts player 0 `MoveUp` contains `Key(KeyW)`, `MoveDown` contains `Key(KeyS)`, `Start` contains `Key(Space)`; player 1 `MoveUp` contains `Key(ArrowUp)`, `MoveDown` contains `Key(ArrowDown)`, `Start` contains both `Key(Enter)` and `Key(NumpadEnter)`.
- `config_json_round_trips_and_overrides_bindings`:
  - Loads JSON binding `KeyI`/`KeyK` for player 0 `move_up`/`move_down`, `mouse:Left` and `pad:South` for `action`, and `deadzone: 0.3`.
  - Asserts `deadzone() == 0.3`, `sources(0, Action::MoveUp) == &[InputSource::Key(KeyCode::KeyI)]`, `sources(0, Action::Action)` contains `Mouse(Left)` and `Pad(South)`, and `ActionMap::from_json(&map.to_json().unwrap()).unwrap() == map`.
- `rebind_replaces_action_sources_and_rejects_out_of_range_player`:
  - Calls `rebind(0, Action::MoveUp, vec![InputSource::Key(KeyCode::KeyU)])`, asserts updated sources; asserts `rebind(4, Action::MoveUp, vec![])` returns `Err(BindingsError::InvalidPlayer { player: 4 })`.
- `malformed_tokens_unknown_fields_and_bad_deadzone_error`:
  - Asserts `from_json` fails for `"key:NotAKey"`, `"extra": 1`, `"players": []`, 5 players, `deadzone: 1.5`, and `deadzone: -0.1`, with error messages naming the invalid token or field.

**Commit:** `[C-2] Add data-driven key and button action bindings`

---

### Task 3: Unified `InputState` combining keyboard, mouse, and gamepads

Estimated changed source lines: ~160.

**Files:**
- Create: `crates/app/src/input_state.rs`
- Modify: `crates/app/src/lib.rs` (`pub mod input_state;`)
- Create test: `crates/app/tests/input_state.rs`

**Public types and signatures:**
- `crates/app/src/input_state.rs`:
  - `#[derive(Clone, Copy, Debug, Default, PartialEq)] pub struct PadState { pub buttons: u16, pub left_stick: [f32; 2] }`
    - `pub fn set_button(&mut self, button: PadButton, down: bool)`
    - `pub fn is_down(&self, button: PadButton) -> bool`
  - `#[derive(Clone, Debug)] pub struct InputState`
    - `pub fn new(map: ActionMap) -> InputState`
    - `pub fn set_map(&mut self, map: ActionMap)`
    - `pub fn map(&self) -> &ActionMap`
    - `pub fn set_key(&mut self, code: KeyCode, down: bool)`
    - `pub fn set_cursor_px(&mut self, px: [f32; 2])`
    - `pub fn set_mouse_button(&mut self, button: MouseButton, down: bool)`
    - `pub fn add_wheel_lines(&mut self, lines: f32)`
    - `pub fn add_wheel_pixels(&mut self, pixels: f32)`
    - `pub fn set_pad_button(&mut self, player: usize, button: PadButton, down: bool)`
    - `pub fn set_pad_stick(&mut self, player: usize, axis: [f32; 2])`
    - `pub fn clear_pad(&mut self, player: usize)`
    - `pub fn clear_focus(&mut self)`
    - `pub fn take_tick_inputs(&mut self, camera: &Camera, viewport: [u32; 2]) -> Inputs`

**Failing tests to write first (`crates/app/tests/input_state.rs`, fails to compile on parent: `app::input_state` missing):**
- `keyboard_and_rebound_keys_drive_players`:
  - With default map, holding `KeyW` + `ArrowDown` sets `players[0].axis[1] == 1` and `players[1].axis[1] == -1`; holding `KeyW` + `KeyS` together cancels to `0`.
  - After `set_map` rebinding player 0 `MoveUp` to `KeyI`, `KeyW` yields `0` and `KeyI` yields `1`.
- `mouse_world_pos_buttons_and_single_tick_wheel`:
  - Before any mouse event, `take_tick_inputs` returns `mouse == None`.
  - After `set_cursor_px([1280.0, 0.0])`, `set_mouse_button(MouseButton::Left, true)`, and `add_wheel_lines(2.0)`, the first `take_tick_inputs` returns `mouse == Some(MouseInput { pos == camera.center.offset((16, 9)), buttons == mouse_buttons::LEFT, wheel == 2 })` and sets `players[0].buttons & buttons::ACTION != 0`.
  - The immediate second `take_tick_inputs` keeps `pos` and `buttons` and has `wheel == 0`.
- `pixel_wheel_accumulates_fractions_across_events`:
  - Calling `add_wheel_pixels(10.0)` gives `wheel == 0` on tick 1; a second `add_wheel_pixels(10.0)` gives `wheel == 1` on tick 2 (leaving `4.0 / 16.0` remainder).
- `gamepad_stick_deadzone_and_button_mapping`:
  - Stick `[0.1, -0.2]` below `0.25` deadzone gives `[0, 0]`; stick `[-0.8, 0.9]` gives `[-1, 1]`; `PadButton::South` sets `buttons::ACTION` for that player slot only; `clear_pad(0)` resets slot 0 to idle.
- `clear_focus_releases_keys_and_mouse_buttons_not_pads`:
  - Holding `KeyW`, `MouseButton::Left`, wheel fraction, and `PadButton::South` on player 0, then calling `clear_focus()`: asserts keyboard axis is `0`, `mouse.buttons == 0`, `wheel == 0`, while player 0's pad button remains held until released or `clear_pad`.

**Commit:** `[C-3] Add unified InputState for keyboard, mouse and gamepads`

---

### Task 4: Desktop gamepad polling (`app::gamepad` with `gilrs`)

Estimated changed source lines: ~150. Requires owner approval for `gilrs` 0.11.

**Files:**
- Modify: `xtask/src/gate/checks/static_checks.rs` (add `gilrs` to `APPROVED`)
- Modify: `crates/app/Cargo.toml` (add `gilrs = "0.11"` under the existing `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` section)
- Create: `crates/app/src/gamepad.rs`
- Modify: `crates/app/src/lib.rs` (`pub mod gamepad;`)
- Create test: `crates/app/tests/gamepad.rs`

**Public types and signatures:**
- `crates/app/src/gamepad.rs`:
  - `#[derive(Clone, Debug, Default, PartialEq, Eq)] pub struct GamepadSlots`
    - `pub fn new() -> GamepadSlots`
    - `pub fn connect(&mut self, id: u64) -> Option<usize>`
    - `pub fn disconnect(&mut self, id: u64) -> Option<usize>`
    - `pub fn slot_of(&self, id: u64) -> Option<usize>`
    - `pub fn connected_count(&self) -> usize`
  - `#[cfg(not(target_arch = "wasm32"))] pub fn map_gilrs_button(button: gilrs::Button) -> Option<PadButton>`
  - `#[cfg(not(target_arch = "wasm32"))] pub struct GamepadPoller`
    - `pub fn try_new() -> GamepadPoller`
    - `pub fn poll(&mut self, input: &mut InputState)`
    - `pub fn is_available(&self) -> bool`

**Failing tests to write first (`crates/app/tests/gamepad.rs`, fails to compile on parent: `app::gamepad` missing):**
- `slots_assign_lowest_free_and_reuse_on_disconnect`:
  - Connects ids `10, 20, 30, 40` -> slots `Some(0), Some(1), Some(2), Some(3)`; 5th id `50` -> `None`; `disconnect(20)` -> `Some(1)`; `connect(50)` -> `Some(1)`; duplicate `connect(10)` -> `Some(0)`.
- `gilrs_button_mapping_covers_standard_buttons`:
  - Asserts `South`, `East`, `West`, `North`, `DPadUp`, `DPadDown`, `DPadLeft`, `DPadRight`, `LeftTrigger`, `RightTrigger`, `LeftTrigger2`, `RightTrigger2`, `Start`, `Select`, `LeftThumb`, `RightThumb` map to the expected `PadButton` variants, and `Unknown` returns `None`.
- `poller_initializes_and_polls_without_panicking_headless`:
  - Calls `GamepadPoller::try_new()` and `poll(&mut InputState::new(ActionMap::default()))` and asserts it succeeds without panicking even with no controllers attached.

**Commit:** `[C-4] Add desktop gamepad polling with gilrs`

---

### Task 5: New `audio` crate: WAV/OGG decoding and stereo bus mixer

Estimated changed source lines: ~240. Requires owner approval for `cpal` 0.18, `hound` 3.5, `lewton` 0.10, and `--allow-new-member audio` when gated.

**Files:**
- Modify: `xtask/src/gate/checks/static_checks.rs` (add `cpal hound lewton` to `APPROVED`)
- Create: `crates/audio/Cargo.toml` (dependencies: `game`, `serde`, `serde_json`, `thiserror`, `hound = "3.5"`, `lewton = "0.10"`, `cpal = "0.18"`, `wasm-bindgen = "0.2"`, `web-sys = { version = "0.3", features = ["AudioContext", "AudioContextState", "AudioBuffer", "AudioBufferSourceNode", "AudioDestinationNode", "AudioNode", "AudioParam", "GainNode", "StereoPannerNode"] }`; `publish = false`; `[lints] workspace = true`; no `[lib]`, `[[test]]`, or `[target...]` sections)
- Create: `crates/audio/src/lib.rs`, `crates/audio/src/sound.rs`, `crates/audio/src/mixer.rs`
- Create tests: `crates/audio/tests/decode.rs`, `crates/audio/tests/mixer.rs`, `crates/audio/tests/data/beep_ogg.txt` (hex-encoded valid tiny OGG Vorbis fixture, using allowed `.txt` extension)

**Public types and signatures:**
- `crates/audio/src/sound.rs`:
  - `#[derive(thiserror::Error, Debug)] pub enum AudioError { Io(#[from] std::io::Error), Decode(String), UnknownSound(String), Config(String), Device(String) }`
  - `#[derive(Clone, Debug)] pub struct SoundData { pub sample_rate: u32, pub channels: u16, pub samples: Arc<[f32]> }`
    - `pub fn frames(&self) -> usize`
    - `pub fn from_mono(sample_rate: u32, samples: Vec<f32>) -> Result<SoundData, AudioError>`
  - `pub fn decode_wav(bytes: &[u8]) -> Result<SoundData, AudioError>`
  - `pub fn decode_ogg(bytes: &[u8]) -> Result<SoundData, AudioError>`
  - `pub fn decode_bytes(bytes: &[u8]) -> Result<SoundData, AudioError>`
  - `pub fn load_file(path: &std::path::Path) -> Result<SoundData, AudioError>`
- `crates/audio/src/mixer.rs`:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum Bus { Master, Music, Sfx }`
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub struct BusVolumes { pub master: f32, pub music: f32, pub sfx: f32 }`
    - `pub fn set(&mut self, bus: Bus, volume: f32)`
    - `pub fn get(&self, bus: Bus) -> f32`
    - `pub fn effective(&self, bus: Bus) -> f32`
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub struct PlayParams { pub bus: Bus, pub volume: f32, pub pan: f32, pub looping: bool }`
  - `pub fn pan_from_world_x(sound_x: f32, listener_x: f32, half_width: f32) -> f32`
  - `pub fn pan_gains(pan: f32) -> [f32; 2]`
  - `pub struct Mixer`
    - `pub fn new(sample_rate: u32) -> Mixer`
    - `pub fn play_one_shot(&mut self, sound: Arc<SoundData>, params: PlayParams)`
    - `pub fn play_music(&mut self, sound: Arc<SoundData>, volume: f32)`
    - `pub fn stop_music(&mut self)`
    - `pub fn set_volume(&mut self, bus: Bus, volume: f32)`
    - `pub fn volume(&self, bus: Bus) -> f32`
    - `pub fn active_voices(&self) -> usize`
    - `pub fn render_stereo(&mut self, out: &mut [f32])`

**Failing tests to write first (fails on parent: `audio` crate missing):**
1. `crates/audio/tests/decode.rs`:
   - `decodes_16bit_pcm_and_float_wav`: encodes a 16-bit PCM mono WAV and a 32-bit float stereo WAV in memory, decodes via `decode_bytes`, asserts exact `sample_rate`, `channels`, `frames()`, and sample accuracy within `1e-3`.
   - `decodes_ogg_vorbis`: parses hex bytes from `tests/data/beep_ogg.txt`, decodes via `decode_bytes` and `decode_ogg`, asserts `sample_rate > 0`, `channels >= 1`, `frames() > 0`, and all samples finite.
   - `rejects_corrupt_or_unknown_audio_bytes`: asserts empty bytes, `b"NOTAUDIO"`, truncated `b"RIFF"`, and truncated `b"OggS"` all return `Err(AudioError::Decode(_))`.
2. `crates/audio/tests/mixer.rs`:
   - `pan_from_world_x_and_equal_power_gains`: asserts `pan_from_world_x(0.0, 0.0, 16.0) == 0.0`, `(-16.0, 0.0, 16.0) == -1.0`, `(32.0, 0.0, 16.0) == 1.0`, `(5.0, 0.0, 0.0) == 0.0`, `(f32::NAN, 0.0, 16.0) == 0.0`; asserts `pan_gains(-1.0)` is within `1e-5` of `[1.0, 0.0]`, `pan_gains(1.0)` near `[0.0, 1.0]`, `pan_gains(0.0)` near `[0.7071, 0.7071]`.
   - `mixer_one_shot_finishes_and_pans_left_and_right`: plays a constant `1.0` mono buffer panned `-1.0` (left > `0.9`, right < `1e-5`), then panned `+1.0` (right > `0.9`, left < `1e-5`), and verifies `active_voices() == 0` and silence after the sound finishes.
   - `mixer_bus_volumes_scale_sfx_and_music_independently`: sets `Master = 0.5`, `Sfx = 0.5`, `Music = 0.0`; verifies music is silent while SFX renders at `0.25` effective gain; sets `Music = 1.0` and verifies `play_music` loops past 3x buffer length until `stop_music()` silences it.

**Commit:** `[C-5] Add the audio crate with WAV/OGG decoding and stereo bus mixer`

---

### Task 6: `AudioBackend` trait, `NullBackend`, and config-driven event audio (`AudioConfig`, `AudioPlayer`)

Estimated changed source lines: ~230.

**Files:**
- Create: `crates/audio/src/backend.rs`, `crates/audio/src/events.rs`
- Modify: `crates/audio/src/lib.rs` (re-export `AudioBackend`, `PlayedCommand`, `NullBackend`, `AudioConfig`, `EventSound`, `MusicConfig`, `AudioPlayer`)
- Create test: `crates/audio/tests/events.rs`

**Public types and signatures:**
- `crates/audio/src/backend.rs`:
  - `#[derive(Clone, Debug, PartialEq)] pub struct PlayedCommand { pub sound: String, pub bus: Bus, pub volume: f32, pub pan: f32, pub looping: bool }`
  - `pub trait AudioBackend`:
    - `fn play_one_shot(&mut self, name: &str, sound: &Arc<SoundData>, params: PlayParams);`
    - `fn play_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32);`
    - `fn stop_music(&mut self);`
    - `fn set_volume(&mut self, bus: Bus, volume: f32);`
    - `fn volume(&self, bus: Bus) -> f32;`
    - `fn unlock(&mut self) {}`
  - `impl AudioBackend for Box<dyn AudioBackend>`
  - `pub struct NullBackend`
    - `pub fn silent() -> NullBackend`
    - `pub fn recording() -> NullBackend`
    - `pub fn recorded(&self) -> &[PlayedCommand]`
    - `pub fn clear_recorded(&mut self)`
    - `pub fn music_playing(&self) -> Option<&str>`
- `crates/audio/src/events.rs`:
  - `#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] #[serde(default, deny_unknown_fields)] pub struct VolumeConfig { pub master: f32, pub music: f32, pub sfx: f32 }`
  - `#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] #[serde(deny_unknown_fields)] pub struct EventSound { pub sound: String, #[serde(default = "default_sfx")] pub bus: Bus, #[serde(default = "default_one")] pub volume: f32, #[serde(default)] pub pan_by_id: BTreeMap<u32, f32> }`
  - `#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] #[serde(deny_unknown_fields)] pub struct MusicConfig { pub sound: String, #[serde(default = "default_one")] pub volume: f32 }`
  - `#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)] #[serde(default, deny_unknown_fields)] pub struct AudioConfig { pub volumes: VolumeConfig, pub sounds: BTreeMap<String, String>, pub music: Option<MusicConfig>, pub events: BTreeMap<String, EventSound> }`
    - `pub fn from_json(text: &str) -> Result<AudioConfig, AudioError>`
    - `pub fn from_file(path: &std::path::Path) -> Result<AudioConfig, AudioError>`
  - `pub struct AudioPlayer<B: AudioBackend>`
    - `pub fn new(backend: B, config: AudioConfig) -> AudioPlayer<B>`
    - `pub fn load_sound_bytes(&mut self, name: &str, bytes: &[u8]) -> Result<(), AudioError>`
    - `pub fn load_sounds_from_dir(&mut self, dir: &std::path::Path) -> Result<(), AudioError>`
    - `pub fn start_configured_music(&mut self)`
    - `pub fn stop_music(&mut self)`
    - `pub fn handle_events(&mut self, events: &[game::Event], listener_x: f32, half_width: f32)`
    - `pub fn handle_events_with_pos(&mut self, events: &[game::Event], listener_x: f32, half_width: f32, world_x: impl Fn(&game::Event) -> Option<f32>)`
    - `pub fn handle_event_records(&mut self, events: &[game::replay::EventRecord], listener_x: f32, half_width: f32)`
    - `pub fn set_volume(&mut self, bus: Bus, volume: f32)`
    - `pub fn volume(&self, bus: Bus) -> f32`
    - `pub fn unlock(&mut self)`
    - `pub fn backend(&self) -> &B`
    - `pub fn backend_mut(&mut self) -> &mut B`

**Failing tests to write first (`crates/audio/tests/events.rs`, fails to compile on parent: `AudioConfig`/`AudioPlayer`/`NullBackend` missing):**
- `config_validates_missing_sound_references_and_unknown_fields`:
  - Asserts `AudioConfig::from_json` rejects an event referencing an undeclared sound, a `music` entry referencing an undeclared sound, an out-of-range volume (`1.5`), and an unknown field.
- `events_trigger_configured_sounds_with_pan_by_id_and_override_pos`:
  - Loads a WAV into `AudioPlayer::new(NullBackend::recording(), config)` and feeds `Event { kind: "paddle_hit", id: 0, value: 0 }` and `id: 1` at `listener_x = 0.0, half_width = 16.0`.
  - Asserts `recorded()` has two commands with `sound == "paddle_hit"`, `bus == Bus::Sfx`, `pan` equal to `-15.0 / 16.0` and `+15.0 / 16.0`.
  - Calls `handle_events_with_pos` returning `Some(8.0)` and asserts `pan == 0.5`.
- `replay_event_records_reproduce_identical_audio`:
  - Converts the events to `EventRecord`s and feeds them to `handle_event_records`; asserts recorded commands match `handle_events` exactly.
- `unmapped_events_are_ignored_and_music_starts_on_music_bus`:
  - Feeds `Event { kind: "other", id: 0, value: 0 }` -> zero recorded commands.
  - Calls `start_configured_music()` -> records looping command on `Bus::Music` and `backend().music_playing() == Some("theme")`; `stop_music()` clears `music_playing()` to `None`.

**Commit:** `[C-6] Add AudioBackend trait, NullBackend and config-driven event audio`

---

### Task 7: Desktop (`cpal`) and Web (Web Audio) backends

Estimated changed source lines: ~220.

**Files:**
- Create: `crates/audio/src/desktop.rs` (compiled with `#[cfg(not(target_arch = "wasm32"))]`)
- Create: `crates/audio/src/web.rs` (compiled with `#[cfg(target_arch = "wasm32")]`)
- Modify: `crates/audio/src/lib.rs` (declare modules and export `DesktopBackend` on native, `WebBackend` on wasm, plus `try_open_backend` and `open_default_backend`)
- Create test: `crates/audio/tests/backend_fallback.rs`

**Public types and signatures:**
- `crates/audio/src/desktop.rs` (`#[cfg(not(target_arch = "wasm32"))]`):
  - `pub struct DesktopBackend` implementing `AudioBackend`
    - `pub fn try_new() -> Result<DesktopBackend, AudioError>`
- `crates/audio/src/web.rs` (`#[cfg(target_arch = "wasm32")]`):
  - `pub struct WebBackend` implementing `AudioBackend`
    - `pub fn try_new() -> Result<WebBackend, AudioError>`
- `crates/audio/src/lib.rs`:
  - `pub fn try_open_backend() -> Result<Box<dyn AudioBackend>, AudioError>`
  - `pub fn open_default_backend() -> Box<dyn AudioBackend>` (returns `NullBackend::silent()` with a stderr warning if no device is available)

**Failing tests to write first (`crates/audio/tests/backend_fallback.rs`, fails to compile on parent: `open_default_backend` missing):**
- `open_default_backend_works_with_or_without_audio_device`:
  - Calls `let mut backend = audio::open_default_backend();`.
  - Sets `Bus::Master = 0.8`, `Bus::Music = 0.5`, `Bus::Sfx = 0.75` and asserts `backend.volume(..)` matches each value within `1e-5`.
  - Plays a valid short mono `SoundData` via `play_one_shot`, calls `play_music`, `unlock`, and `stop_music`, asserting clean completion with no panic on headless or audio-equipped machines.
- Also run `cargo check --target wasm32-unknown-unknown -p audio` to verify `WebBackend` compiles cleanly for wasm32.

**Commit:** `[C-7] Add desktop cpal and web Web Audio backends`

---

### Task 8: Pong audio assets and desktop runner wiring (`crates/app`)

Estimated changed source lines: ~190.

**Files:**
- Create: `crates/pong/audio.json`, `crates/pong/assets/paddle_hit.wav`, `crates/pong/assets/score.wav`, `crates/pong/assets/win.wav` (tiny valid PCM WAV assets; `crates/pong/src/*` is NOT touched)
- Modify: `crates/app/Cargo.toml` (add `audio = { path = "../audio" }`)
- Modify: `crates/app/src/cli.rs` (add `--bindings <path>`, `--audio <path>`, `--mute` to `PlayArgs`)
- Modify: `crates/app/src/game_cmd.rs` (thread optional `bindings`, `audio`, `mute` through `GameCommand::Play`)
- Modify: `crates/app/src/registry.rs` (add `pong_audio_player`, pass Pong's audio player into `play_with`)
- Modify: `crates/app/src/game_runner.rs` (add `PlayOptions`, `play_with`, wire `InputState`, `GamepadPoller`, mouse `CursorMoved`/`MouseInput`/`MouseWheel`, and `AudioPlayer` fed from `session.events()` each tick; keep `play(session, exit_after_frames)` unchanged)
- Create tests: `crates/app/tests/pong_audio_proof.rs`, `crates/app/tests/play_cli_options.rs`

**Public types and signatures:**
- `crates/app/src/cli.rs`:
  - `PlayArgs` adds `#[arg(long)] pub bindings: Option<PathBuf>`, `#[arg(long)] pub audio: Option<PathBuf>`, `#[arg(long)] pub mute: bool`.
- `crates/app/src/game_runner.rs`:
  - `pub struct PlayOptions { pub exit_after_frames: Option<u32>, pub bindings: ActionMap, pub audio: Option<AudioPlayer<Box<dyn AudioBackend>>> }`
  - `pub fn play_with<G: Game>(session: Session<G>, opts: PlayOptions) -> anyhow::Result<()>`
  - `pub fn play<G: Game>(session: Session<G>, exit_after_frames: Option<u32>) -> anyhow::Result<()>` (unchanged signature, delegates to `play_with`).
- `crates/app/src/registry.rs`:
  - `pub fn pong_audio_player<B: audio::AudioBackend>(backend: B) -> anyhow::Result<audio::AudioPlayer<B>>`

**Failing tests to write first (fail to compile on parent: `pong_audio_player` and `PlayArgs` fields missing):**
1. `crates/app/tests/pong_audio_proof.rs`:
   - `pong_events_drive_panned_paddle_and_score_sounds_without_changing_hash`:
     - Opens a Pong session with `/p1="bot"`, `/p2="bot"`, seed `1`, steps 3600 ticks, and feeds each tick's `session.events()` into `pong_audio_player(NullBackend::recording())` with `listener_x = 0.0, half_width = 16.0`.
     - Asserts `session.hash().to_hex() == "125a5681757a3348"`.
     - Asserts `recorded` contains at least one `"paddle_hit"` with `pan < -0.5` (left paddle), at least one `"paddle_hit"` with `pan > 0.5` (right paddle), and at least one `"score"` sound on `Bus::Sfx`.
   - `replaying_a_pong_replay_reproduces_identical_audio`:
     - Serializes `session.record()` to JSON, reloads via `load_game_replay`, feeds every tick's `EventRecord` slice into a fresh `pong_audio_player(NullBackend::recording())`, and asserts the recorded command list equals the live run's list exactly.
2. `crates/app/tests/play_cli_options.rs`:
   - `play_accepts_bindings_audio_and_mute_flags`:
     - Parses `["linterna", "play", "pong", "--bindings", "b.json", "--audio", "a.json", "--mute"]` via `Tool::try_parse_from` and asserts `bindings == Some("b.json")`, `audio == Some("a.json")`, and `mute == true`.

**Commit:** `[C-8] Wire mouse, gamepad, bindings and Pong audio into desktop runner`

---

### Task 9: Web player input (mouse + key rebinding) and Web Audio wiring (`crates/web`)

Estimated changed source lines: ~140.

**Files:**
- Modify: `crates/web/Cargo.toml` (add `audio = { path = "../audio" }`)
- Modify: `crates/web/src/lib.rs` (export `set_bindings` wasm function and `parse_bindings_json` native-testable helper)
- Modify: `crates/web/src/player.rs` (replace `GameKeys` with `InputState`, handle `CursorMoved`/`MouseInput`/`MouseWheel`/`KeyboardInput`/`Focused(false)`, compute world-space mouse via `camera.screen_to_world`, attach `pong_audio_player(audio::open_default_backend())`, unlock `AudioContext` on user input, feed `session.events()` into `AudioPlayer` each tick)
- Create test: `crates/web/tests/input_audio_web.rs`

**Public types and signatures:**
- `crates/web/src/lib.rs`:
  - `pub fn parse_bindings_json(json: &str) -> Result<app::bindings::ActionMap, String>`
  - `#[wasm_bindgen] pub fn set_bindings(json: &str) -> Result<(), wasm_bindgen::JsValue>`

**Failing tests to write first (`crates/web/tests/input_audio_web.rs`, fails to compile on parent: `parse_bindings_json` missing):**
- `web_bindings_json_parses_and_rejects_invalid`:
  - Calls `web::parse_bindings_json` with valid JSON rebinding player 0 `move_up` to `key:KeyI` and asserts `Ok(map)` with `map.sources(0, Action::MoveUp) == &[InputSource::Key(KeyCode::KeyI)]`.
  - Calls `web::parse_bindings_json` with invalid token `"key:Bogus"` and asserts `Err` mentioning `"Bogus"`.
- `web_pong_hash_is_unchanged`:
  - Asserts `web::pong_bot_hash(3600) == "125a5681757a3348"`.
- Existing `xtask/tests/web_wasm_check.rs` verifies `cargo check --target wasm32-unknown-unknown -p web` passes with the new input and Web Audio code.

**Commit:** `[C-9] Wire mouse, key rebinding and Web Audio into the web player`

---

### Task 10: Update `docs/LOG.md`

**Files:**
- Modify: `docs/LOG.md` (append Track C entry summarizing commits `[C-1]` through `[C-9]`, failing-first tests, and verification results).

**Commit:** `[C-10] Log Track C input and audio`
