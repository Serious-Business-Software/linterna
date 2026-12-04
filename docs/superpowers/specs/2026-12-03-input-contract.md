# Linterna input contract

## Purpose and scope

Input is Linterna's first contract-first system. Land the Rust traits, shared types, behavior rules, and executable conformance suite before starting production adapters. A game can swap a device backend or binding resolver once the replacement passes the same suite. Live play, agent runs, replay verification, and seeking all give the simulation the same kind of per-tick value, `game::Inputs`.

Games supply named actions and axes with default bindings. Players can replace, unbind, and reset bindings in settings. Keyboard, mouse, and multiple gamepads can serve up to four local players. Pads support best-effort rumble output. Web touch supplies tap, drag, and pinch bindings, with the same event seam available for future mobile hosts. Focused UI fields receive Unicode text and composition events.

The first contract uses the existing per-player budget of two ternary axes and 16 button bits, plus the shared mouse. A game can name a bit `jump` or `interact` and bind it to several controls. Drag and pinch can drive named axes, and tap can drive named buttons. Additional simultaneous axes, continuous analog values, and recorded touch coordinates would require a future wire-format proposal.

## Current path

- [Game input](../../../crates/game/src/input.rs) defines four `PlayerInput` slots, named constants for existing button bits, and optional `MouseInput` with a fixed-point position, button bits, and integer wheel notches.
- [Runtime bindings](../../../crates/runtime/src/bindings.rs) already load, edit, and serialize per-player JSON mappings using a fixed `Action` enum. [InputState](../../../crates/runtime/src/input_state.rs) combines held keys, mouse, pad buttons, and a hardwired left stick, then samples with a camera, viewport, and `Game::mouse_space`. Both the [desktop runner](../../../crates/runtime/src/game_runner.rs) and [web player](../../../crates/web/src/player.rs) call it before each tick.
- Desktop gets physical key and mouse events from winit, and [GamepadPoller](../../../crates/runtime/src/gamepad.rs) drains gilrs through `GamepadSource`, assigning pads to the lowest free player slots. Web uses winit key and mouse events and can replace its in-memory map via `set_bindings`. Its live loop has no pad or touch collection today.
- [Session::step](../../../crates/game/src/session.rs) clamps inputs before ticking and records the same values with hashes and events. The version 1 [game replay](../../../crates/game/src/replay.rs) stores them and feeds them back through `Session::step` during verification. Seeking uses its recorded history. The older [scenario replay](../../../crates/replay/src/lib.rs) records `[i8; 2]` separately.
- [Shell settings](../../../crates/game/src/shell.rs) are currently audio sliders. The Shell consumes recorded player 1 navigation and a screen-space mouse, and preserves menu history in [replay-based saves](../../../crates/game/src/shell/save.rs). The desktop runner adds Escape to player 1 Back.

## Contract seam

Use a shared adapter boundary in `runtime::input`. The adapter translates platform reports into ordered host events. The shared input state owns held controls, assignment, gesture recognition, capture, and mouse projection. A replaceable resolver reads a tick snapshot and a validated map. Shared code packs and clamps the result before the runner calls `Session::step`.

Keeping names in the map lets games rebind independently of the wire format. Recording named maps or raw device reports per tick would add schema and replay dependencies on binding definitions. Use the existing slots as the game ABI and pass each game's manifest in through its runner registration.

### Host interface

Signatures omit visibility, derives, and bodies. `KeyCode` is an engine-owned physical key enum using the existing config token names. Reuse `MouseButton` and `PadButton`. `PadAxis` covers both sticks and the two analog triggers.

```rust
type PadId = u64;
type ContactId = u64;

enum TouchPhase { Start, Move, End, Cancel }

/// Normalized controls. Pixels are relative to the drawable and keys are non-repeat edges.
enum DeviceEvent {
    Key(KeyCode, bool),
    Pointer([f32; 2]),
    PointerLeft,
    MouseButton(MouseButton, bool),
    WheelLines(f32),
    WheelPixels(f32),
    PadConnected(PadId),
    PadDisconnected(PadId),
    PadButton(PadId, PadButton, bool),
    PadAxis(PadId, PadAxis, f32),
    Touch { id: ContactId, phase: TouchPhase, px: [f32; 2] },
    Focus(bool),
}

enum TextEvent { Preedit(String), Commit(String) }
enum Capture { Play, TextField, Rebind }

/// One ordered host stream with a separate payload for focused text fields.
enum HostEvent {
    Device(DeviceEvent),
    Text(TextEvent),
    Capture(Capture),
    Viewport([u32; 2]),
}

struct Rumble { low: u16, high: u16, duration_ms: u16 }
enum RumbleError { Unsupported, Disconnected, Unavailable }

trait InputBackend {
    /// Append queued events in delivery order, including changes found by polling.
    fn drain(&mut self, out: &mut Vec<HostEvent>);

    /// Submit a best-effort effect. A zero duration requests a stop.
    fn rumble(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError>;
}
```

A backend may combine window callbacks and polled pads behind one queue. IDs are opaque for one connection or contact lifetime. The host supplies capture and viewport changes in stream order. Use an inert backend when devices are unavailable. Text widgets handle editing and selection in the host. While a field owns keyboard focus, the host routes its committed and composing text to that field, deduplicates platform text and IME commits, and suppresses physical keys for game actions. Entering capture releases captured keys. Leaving capture requires a fresh press. The rebinding panel observes the normalized stream before game filtering and consumes gameplay controls during capture. Blur clears held state, pending text, wheel, and gestures.

### Binding interface

```rust
type ActionName = String;
enum AxisSlot { X, Y }

/// A stable game ABI target. A button index is in 0..16.
enum RecordedControl { Button(u8), Axis(AxisSlot) }

enum DigitalSource { Key(KeyCode), Mouse(MouseButton), Pad(PadButton), Tap }
enum AxisSource { Pad(PadAxis), DragX, DragY, Pinch }

struct SignedAxis { source: AxisSource, inverted: bool }

enum Binding {
    Button(Vec<DigitalSource>),
    Axis {
        negative: Vec<DigitalSource>,
        positive: Vec<DigitalSource>,
        analog: Vec<SignedAxis>,
    },
}

type PlayerBindings = BTreeMap<ActionName, Binding>;

/// One manifest per game, keyed in settings by Game::NAME.
struct ActionManifest {
    targets: BTreeMap<ActionName, RecordedControl>,
    defaults: [PlayerBindings; 4],
    stick_deadzone: f32,
}

/// Per-game settings payload. Empty bindings are explicit unbinds.
struct BindingProfile { version: u32, overrides: [PlayerBindings; 4] }

/// Validated target and effective bindings for each populated entry.
struct ActionMap { /* private */ }

impl ActionMap {
    fn from_profile(
        manifest: &ActionManifest,
        overrides: &[PlayerBindings; 4],
    ) -> Result<Self, BindingsError>;

    fn bindings(&self, player: usize)
        -> impl Iterator<Item = (RecordedControl, &Binding)> + '_;
    fn binding(&self, player: usize, name: &str) -> Option<&Binding>;
}

/// Read-only sample after capture, assignment, and source quantization.
struct Controls { /* private */ }

impl Controls {
    fn down(&self, player: usize, source: &DigitalSource) -> bool;
    fn direction(&self, player: usize, source: &AxisSource) -> i8;
}

trait BindingResolver {
    /// Resolve one snapshot into the four existing recorded player slots.
    fn resolve(&self, map: &ActionMap, controls: &Controls) -> [PlayerInput; 4];
}

/// Fixed coordinator used by both runners. Owns the current viewport and map.
/// Uses the render projection Camera for pre-tick mouse mapping.
struct LiveInput { /* private */ }

impl LiveInput {
    fn new(map: ActionMap, viewport: [u32; 2]) -> Self;
    fn ingest(&mut self, events: &[HostEvent]);
    fn set_map(&mut self, map: ActionMap);
    fn take_text(&mut self, out: &mut Vec<TextEvent>);
    fn pad_for_player(&self, player: usize) -> Option<PadId>;
    fn sample(&mut self, resolver: &dyn BindingResolver, camera: &Camera, space: Space) -> Inputs;
}

/// Shared recognizer. Reset cancels all contacts and updates the projection.
struct Gestures { /* private */ }
struct GestureSample { tap: bool, drag: [i8; 2], pinch: i8 }

impl Gestures {
    fn new(viewport: [u32; 2]) -> Self;
    fn reset(&mut self, viewport: [u32; 2]);
    fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]);
    fn sample(&mut self) -> GestureSample;
}
```

Validate unique targets, button bounds, source kinds, known names, and a finite deadzone in `[0, 1)`. The default deadzone is 0.25. A missing override inherits the default. A present binding replaces its full source list or axis binding. An empty binding explicitly unbinds the action, and reset removes the override. Binding order and duplicates have no effect. Multiple buttons can intentionally share a physical control. Keyboard, mouse, and gesture sources are shared and only drive slots where they are bound. Each pad can drive one slot.

### Fixed sampling and recording rules

1. Process device events in delivery order, then sample exactly once per due tick. Pending frame events apply to the first due tick. Held levels persist across catch-up ticks, and wheel notches and gesture pulses drain once. Frames with zero ticks retain pending one-shot input. Equal ordered event batches per tick, maps, and camera/viewport/capture context produce equal `Inputs`.
2. Assign each pad the lowest free slot on connect. Sort initial or simultaneous snapshot discoveries by backend ID before emitting connects. Keep assigned pads in place until disconnect. Queue excess pads in connection order. Clear a freed slot before promoting the oldest waiting pad. Ignore late events from disconnected IDs and require fresh reports from promoted pads. On blur, preserve assignment while dropping control events and clearing levels. On refocus, refresh live axes and require fresh button presses.
3. Share axis quantization across backends. Pad axes use positive right/up and positive trigger travel. Clamp finite samples to `[-1, 1]`, treat non-finite samples as zero, and emit a direction only when magnitude strictly exceeds the deadzone. OR the digital sources for each side of an axis and subtract negative from positive. Add the signs of distinct analog bindings, applying inversion, then clamp the total once to `-1..=1`. OR an action's sources to set its target bit. Pad assignments, floats, and action names stay in the host.
4. Reuse the current mouse conversion. Convert pixel wheel deltas at 16 pixels per notch, saturate the pending amount to the `i16` range after each add, and truncate toward zero at sampling, retaining the fraction. Ignore non-finite cursor and wheel reports. For world space, use the pre-tick camera's `screen_to_world` and its center fallback. For screen space, use the current Q16 letterbox conversion, with `(-1, -1)` in the bars and no pointer on exit or at zero drawable size. Cursor exit releases buttons. Rebase positions and preserve `mouse: None` for runs without mouse reports.
5. Recognize gestures from ordered touch contacts projected to Q16 virtual screen pixels. Start only inside the letterbox. Use Euclidean distance in that space. A lone contact ending at most 12 sampled ticks after its start and staying within 8 pixels of its origin emits one tap. Exceeding 8 pixels latches drag until lift, with X/Y signs where the component displacement exceeds 8 pixels (positive up). A second contact takes over as pinch and suppresses tap and drag until both lift. While the pair is active, sample the net distance change from the start or last pulse. Emit its sign when the magnitude reaches 8 pixels and move the baseline. Ignore extra contacts. Cancel or viewport resize clears contacts and pending gestures. Repeated taps between ticks coalesce into one sample.
6. Assemble `Inputs` in shared code and keep `Session::step` as the final canonicalization point for live, agent, and replay callers. The simulation reads only this value. Route rumble from host cues or post-tick game events to the pad currently assigned to the target slot. Stop on blur and clear pending output on disconnect. Playback and headless runs issue no rumble. Output success or failure has no effect on a tick or its hash.

## Integration and compatibility

- Keep `game::Inputs`, `PlayerInput`, and `MouseInput` as-is. Preserve existing button assignments for existing games, strict unknown-field validation, reads of one to four players and old mouse positions, and the existing writer shape. Keep game replay version 1, agent input JSON, and Shell save history. Replay and seek run directly from recorded `Inputs`, independent of bindings and devices. The scenario runner and its replay format keep their current path.
- Adapt `runtime::InputState` around the shared state and default resolver. Keep its existing entry points and the app reexports during migration. Move the existing slot policy behind the shared seam and wrap the gilrs event source. Keep the runner's tick scheduling and camera selection. Seed game manifests with the current defaults, including D-pad and left stick. Preserve legacy desktop `--bindings` and browser `set_bindings` JSON as session-only full-map imports. Fold the old movement directions into named X/Y bindings and add the formerly implicit left stick. Omitted legacy buttons stay unbound.
- In `crates/web/src/player.rs`, route winit keyboard/mouse and browser pad snapshots to the same queue. Use one touch path with cancellation and suppression of compatibility mouse events. Scale canvas-local CSS coordinates to drawable pixels before queueing touch. Use a DOM field for browser text, and keep the canvas audio-unlock listeners. A move of focus from canvas to an owned text field uses text capture. Page blur or hide clears all input.
- Put a host-owned Controls panel alongside the Shell's volume settings and add a host Controls button when Shell reports its Settings phase. Bare web players open the panel from a host control beside the canvas. Pause tick dispatch while the panel is open, discard elapsed paused time, and consume the controls that open, edit, or close it. Keep its state and edits outside `Shell::tick`, replay history, and `game::Settings`. Keep Shell navigation on the existing X/Y, START and BACK targets, with Escape as the existing desktop fallback. Use versioned settings keyed by `Game::NAME` and player slot. Store overrides in a desktop settings JSON file with atomic replacement and browser local storage. Share a settings codec with in-memory read and write fixtures. Decode entries independently so malformed bindings fall back to their defaults and report diagnostics. Apply validated edits at the next tick boundary after a successful save. A failed save leaves the previous effective map in place. Launch-time imports override saved settings for the session, and explicit panel edits update the running map and saved entries. Store physical binding tokens, without transient device IDs.

## Conformance gate

Land reusable suites for backend and resolver implementations plus shared recording and settings tests. The backend harness drives a fake native event source or browser snapshot source through the adapter. The resolver harness uses `Controls` built by the fixture runner and hand-written expected player slots. End-to-end fixtures compare complete `Inputs` through the fixed coordinator and run without hardware or wall-clock time. Freeze serialized pre-cutover game replays and Shell saves with their baseline hashes. A scripted backend and test resolver exercise the harness at the gate. Each production or third-party implementation registers against the same tests for its supported devices, with an explicit unsupported-output case for rumble.

- `same_batches_yield_same_inputs` checks duplicate runs and equivalent desktop and web traces against the same recorded inputs.
- `catch_up_keeps_levels_and_drains_impulses_once` checks idle frames, held bindings, tap pulses, and fractional wheel carry.
- `named_bindings_resolve_to_declared_slots` checks independent game manifests, source OR, opposing controls, and inverted axes.
- `quantization_has_fixed_boundaries` checks the exact deadzone, overrange and non-finite values, wheel saturation, and canonical pointer positions.
- `mouse_uses_tick_camera_and_shell_letterbox` checks world mapping, screen bars, pointer exit, and absent mouse input.
- `rebind_persists_unbind_and_reset` checks next-tick application and save/reload of replacement, explicit unbind, and restored default.
- `invalid_profile_or_failed_write_keeps_working_bindings` checks invalid entries fall back individually and failed edits preserve the active map.
- `legacy_bindings_keep_default_stick_and_empty_actions` checks full-map import parity for existing desktop and web JSON.
- `two_pads_drive_two_players` checks stable slots and simultaneous keyboard, mouse, and pad bindings.
- `disconnect_releases_only_its_slot` checks no panic, stale events ignored, and clean promotion with five pads.
- `focus_loss_drops_held_controls` checks no delayed presses, text, or gestures, including axis resampling and fresh button events on refocus.
- `touch_tap_drag_and_pinch_are_exclusive` checks thresholds, coordinate scaling, one-shot pulses, contact cancellation, and no duplicate mouse click.
- `text_never_becomes_a_game_action` checks composed Unicode and physical keys consumed by a field never emit buttons or axes.
- `rumble_is_output_only` checks targeting, unsupported or disconnected pads, and identical inputs and hashes with or without an output sink.
- `legacy_replay_and_shell_save_verify` checks frozen fixtures, including omitted mouse and short player arrays, against their recorded hashes.
- `new_replay_ignores_live_profile` checks recorded rebinding and gesture results verify and seek after devices or preferences change.

## Build lanes and landing order

The gate lands first in small commits for the types and fixed coordinator interfaces, baseline and golden fixtures, and the executable suite with test implementations and in-memory settings. Freeze the APIs and expected outputs at the gate. Keep each commit to about 300 changed source lines including tests, splitting by feature or fixture when needed. Each row lists commit slices in dependency order within its lane.

| Lane | Commit slices | Can start after |
| --- | --- | --- |
| Shared state and resolver | Validated maps and legacy imports. Held controls and axis rules. Canonical mouse and tick assembly. | Gate |
| Desktop devices | winit key/mouse translation. gilrs lifecycle and axes. Force feedback. | Gate |
| Web pads and window devices | winit key/mouse translation and focus. Gamepad API snapshots and hotplug. Best-effort rumble. | Gate |
| Touch | Shared contact and gesture rules. Web canvas capture, cancellation, and scaling. | Gate |
| Text | Desktop commit and preedit. Web DOM field and composition. | Gate |
| Controls settings | Profile codec and storage adapters. Rebinding panel with reset and capture. | Gate |
| Runner cutover | Desktop runner and Shell wiring. Web player wiring and legacy entry points. Cross-platform fixture and replay checks. | Shared state plus the relevant lanes for each runner |

The six feature lanes work against the gate's fixtures in parallel. Keep desktop and web adapter modules separate until cutover owns the runner entry points. Once shared state is ready, cut over desktop and web as each platform's relevant lanes land. Run the full conformance and replay suites after both cutovers. Add a mobile adapter when a mobile host exists, using the same touch and text tests.

## Rust dependencies

- Wrap winit for physical keys, mouse, and native text where IME events are supported. Its touch events are an option for mobile hosts. Use the existing winit integration for window ownership. [winit window events](https://docs.rs/winit/latest/x86_64-apple-darwin/winit/event/enum.WindowEvent.html)
- Keep gilrs for native standard pad mapping, hotplug, and force feedback. Make adapter filters explicit and cover the existing left-stick behavior with fixtures so driver filtering and the resolver's deadzone are visible. [gilrs builder](https://docs.rs/gilrs/latest/gilrs/struct.GilrsBuilder.html), [gilrs force feedback](https://docs.rs/gilrs/0.11.2/gilrs/ff/index.html)
- Reuse `web-sys` for browser pad snapshots, canvas pointer capture, and DOM text fields. Detect haptic support at runtime and use the unsupported result when the actuator is absent. Keep browser-specific APIs inside the adapter. [Navigator](https://docs.rs/web-sys/latest/web_sys/struct.Navigator.html), [PointerEvent](https://docs.rs/web-sys/latest/web_sys/struct.PointerEvent.html), [Gamepad](https://docs.rs/web-sys/latest/web_sys/struct.Gamepad.html), [HtmlInputElement](https://docs.rs/web-sys/latest/web_sys/struct.HtmlInputElement.html)
- Borrow the typed button/axis bindings and many-to-one mapping from `leafwing-input-manager`. Keep Linterna's small resolver and existing dependencies so sampling and serialization stay under the shared contract. [Leafwing InputMap](https://docs.rs/leafwing-input-manager/latest/leafwing_input_manager/input_map/struct.InputMap.html)

## Owner decisions (2026-12-03)

1. Add an aim stick now. Each `PlayerInput` gains an optional analog `aim: Option<[i16; 2]>` (Q15-style signed components, positive right/up, `None` when no aim source is bound or active). It serializes only when present, so existing replay v1 files, agent JSON and Shell saves read and write unchanged, and old games that never read it are unaffected. Bindings gain an `Aim` target fed by a pad stick (`AimSource::Pad`; mouse aiming stays in the recorded mouse position, since only the game knows where its player is); quantization clamps, applies the deadzone radially, and rounds to `i16` deterministically. Add the conformance test `aim_stick_round_trips_and_stays_optional`, covering deadzone, clamping, absent aim in legacy fixtures, and replay/seek of recorded aim. The survival game uses it for gamepad aiming.
   Compatibility representation for I-0: frozen tests construct `PlayerInput` with complete struct literals. Every existing test literal for `Inputs` uses struct update syntax, so `Inputs::aim(player)` reads one slot from an additive `Inputs::aim: [Option<[i16; 2]>; 4]` array. In JSON the top-level `aim` array is omitted when all four slots are empty. `Binding::Aim` accepts a matching pad axis pair. `Inputs::clamped` canonicalizes aim before recording: `-32768` becomes `-32767` and `[0, 0]` becomes `None`. Components are clamped independently (a square, not a circle); games that want a circular range normalize the vector themselves. The `LiveInputState` and `GestureRecognizer` traits and `LiveInput::with_state`/`with_recognizer` are gate scaffolding so the conformance suite can drive reference implementations; the runner cutover lane seals them (crate-private or removed) once the shared-state lane's implementation is the default, and `LiveInput::new` must not reach a runner before then. `Controls::aim` exposes a sampled source, and `BindingResolver::resolve_aim` supplies the optional recorded slots.
2. Keep lowest-free-slot pad assignment for the first release. Manual reassignment in the Controls panel is a later, additive feature and does not change this contract.
