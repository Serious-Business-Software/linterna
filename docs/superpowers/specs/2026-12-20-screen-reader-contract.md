# Linterna screen reader contract

## Purpose and scope

Let a blind player navigate a Linterna game's menus, settings, dialogs, and inventories, interact with game-defined focusable objects (such as map tiles or cards on a table), and follow gameplay announcements using the platform screen reader: VoiceOver on macOS and iOS, TalkBack on Android, Narrator and NVDA on Windows, Orca on Linux, and browser screen readers on web.

This contract specifies:

1. Widget semantics and optional overrides on `game::widget`, plus game-defined focusable non-UI elements (`Role::Element`).
2. Gameplay announcements (`game::a11y::Announcement` and `Game::announcements`) unified with existing captions and spatial audio (`crates/audio`).
3. Host-side semantic tree construction, action mapping, and announcement dispatch (`crates/ui::a11y`).
4. Per-platform adapters: `accesskit_winit` in `crates/runtime` for macOS, Windows, Linux, iOS, and Android, and a hidden DOM/ARIA mirror plus dual `aria-live` regions in `crates/web`.
5. Determinism, focus, localization, text direction, zero-cost-when-off, and failure invariants.
6. Numbered conformance tests and the ordered step plan (`SR-0` through `SR-9b`, split into sub-steps that fit the 300-line engine gate limit).

Out of scope for this contract: automated live screen reader testing inside the CI gate (covered instead by `docs/accessibility-checklist.md` for manual verification), full RTL visual layout reversal in `ui::layout` (already tracked by `UiWarning::RtlUnsupported`, though semantic `dir` and `lang` are exposed faithfully), multi-line text editing, braille-specific custom output formatting, and porting legacy `game::ui` or `Shell` menus.

## Existing foundation

- `crates/game/src/widget.rs`, `widget/{builder,check,describe,state,tree,values}.rs`: declarative structural `UiTree`, engine-owned `UiState` (`focus`, `held`, `text`), `UiAction` (`Focus`, `Activate`, `Alternate`, `Set`, `Move`, `Text`, `Back`), `UiEvent`, `UiTree::check`, `UiTree::scope`, `UiTree::focus_order`, and `UiTree::focus` (UI toolkit contract, Fixed rules 3, 6, 7).
- `crates/ui/src/`: host layout, theme, strings (`Strings::warnings()` and `Strings::errors()`), presentation (`UiView`), `Resolver` (16-entry action queue, rule 12), `Host`, and `describe_ui`. Attribute: `#![forbid(unsafe_code)]`.
- `crates/locale/src/`: `Locale` with BCP 47 fallback chains, `direction(&Locale)` (`Direction::Ltr` or `Direction::Rtl`), `Catalog::lookup` (read-only), CLDR cardinal plural rules, and locale integer formatting.
- `crates/audio/src/events.rs` and `crates/audio/src/captions.rs`: `EventSound::spatial_gain_pan` (`Falloff::gain` in integer Q16.16 `u128` plus `pan_from_world_x`), `SIDE_PAN = 0.34`, `Captions` (3 s wall timer, max 3 lines, `(text, side)` dedupe, `< text` / `text >`). `crates/audio` does not depend on `locale` or `ui`.
- `crates/runtime/src/game_runner.rs`: `winit = "=0.30.13"` event loop (`ApplicationHandler`), `PlayOptions` (`game_runner.rs:65-99`, constructed at three sites: `crates/runtime/src/game_runner.rs:1796`, `crates/app/src/game_cmd.rs:204`, and `crates/linterna/src/lib.rs:590`), `RunnerUi`, `Captions` (currently gated on `#[cfg(feature = "audio")]` and `audio.is_some()`), and `Play` builder in `crates/linterna/src/lib.rs`. `crates/runtime/src/captions.rs` has no `audio` dependency.
- `crates/linterna/Cargo.toml:19,47` depends on `runtime` with `default-features = false` and explicitly forwards `audio` and `gamepad`; `screen-reader` must be forwarded there too so facade games receive it by default.
- `crates/web/src/lib.rs`, `player.rs`, `registry.rs`: `wasm-bindgen = "0.2"`, `web-sys = "0.3"`, `Player<G>`, non-generic `Clone + Copy` `GameEntry`, `set_captions(bool)` backed by `Cell<bool>` defaulting to `false`. `player.rs:890-898` currently builds `ui::Host` with `None` catalog and `UiEnv::headless()`, and `crates/web/Cargo.toml` does not yet depend on `locale`.
- `crates/ios_native` and `crates/android_native`: the only two workspace crates permitted `unsafe` code (`NATIVE_CRATES` in `xtask/src/gate/checks/static_checks.rs:18-29`), both omitting `[lints] workspace = true` and setting `#![deny(unsafe_op_in_unsafe_fn)]`. Every other workspace crate uses `[lints] workspace = true` (`unsafe_code = "forbid"`).

## Crate choices, target verification, and licences

Versions, features, MSRV, and licences were checked directly against the crates.io API and `AccessKit/accesskit` source on 2026-12-20.

| Crate | Version | Licence | MSRV | Targets / Role |
| --- | --- | --- | --- | --- |
| `accesskit` | `0.25.2` | `MIT OR Apache-2.0` | `1.87` | Core schema (`Node`, `Tree`, `TreeUpdate`, `Role`, `Action`, `Live`, `ActionRequest`). Used in `crates/runtime` only (not on `wasm32`). |
| `accesskit_winit` | `0.34.3` | `Apache-2.0` | `1.87` | Adapter over `winit = "^0.30.5"` (matches workspace `winit = "=0.30.13"`). Used in `crates/runtime` only (not on `wasm32`). |
| `accesskit_macos` (via `accesskit_winit`) | `^0.27.3` | `MIT OR Apache-2.0` | `1.87` | macOS Cocoa `NSAccessibility` and `NSAccessibilityAnnouncementRequestedNotification`. |
| `accesskit_windows` (via `accesskit_winit`) | `^0.35.3` | `MIT OR Apache-2.0` | `1.87` | Windows UI Automation (UIA) and `UIA_LiveRegionChangedEventId`. |
| `accesskit_unix` (via `accesskit_winit`, `async-io` feature) | `^0.24.2` | `MIT OR Apache-2.0` | `1.87` | Linux/BSD AT-SPI2 via pure-Rust `zbus` (`^5.19`) and `atspi` (`^0.29`), emitting `ObjectEvent::Announcement`. No C `libdbus` or `libatk` required. |
| `accesskit_ios` (via `accesskit_winit`) | `^0.3.0` | `MIT OR Apache-2.0` | `1.87` | iOS UIKit `UIAccessibility` via `SubclassingAdapter` on winit's `UIView`, emitting `UIAccessibilityAnnouncementNotification` with high/low priority. Pulls `objc2 ^0.5.1`; `ios_native` uses `objc2 0.6`, permitted by `deny.toml` (`multiple-versions = "allow"`). |
| `accesskit_android` (via `accesskit_winit` feature `accesskit_android`) | `^0.10.0` | `MIT OR Apache-2.0` | `1.87` | Android TalkBack via `InjectingAdapter` on `GameActivity$InputEnabledSurfaceView` (`mSurfaceView`). `adapters/winit/Cargo.toml` enables `accesskit_android`'s `embedded-dex` feature unconditionally on Android. Uses `jni ^0.22.4`, matching `android_native` (`jni = "0.22"`). |
| Web (custom in `crates/web`) | none new | workspace `MIT OR Apache-2.0` | `1.95.0` | AccessKit has no web/WASM adapter. Covered by hidden DOM/ARIA mirror plus dual `aria-live` regions using existing `wasm-bindgen` and `web-sys`. |

Why `accesskit` and `accesskit_winit` stay out of `crates/ui` and `crates/game`:

- `crates/ui` keeps zero new third-party dependencies, compiles fast, and exposes `ui::a11y::A11yTree` directly for headless snapshot tests, the agent, and benchmarks without tying tests to AccessKit types or version bumps.
- `crates/runtime` keeps `#![forbid(unsafe_code)]`. `accesskit_winit` handles the `UIView` subclassing on iOS and the `GameActivity` JNI injection on Android internally, so neither `ios_native` nor `android_native` needs changes or new `unsafe` code. `android_native`'s existing rule (`#![deny(unsafe_op_in_unsafe_fn)]`, `NATIVE_CRATES`) stays untouched.
- `accesskit_winit`'s default features enable `winit/x11` and `winit/wayland`. `crates/runtime/Cargo.toml` uses `default-features = false` with three mutually exclusive target blocks so mobile builds never pull desktop windowing features:
  - `cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))`: `accesskit = { version = "0.25.2", optional = true }`, `accesskit_winit = { version = "0.34.3", default-features = false, features = ["rwh_06"], optional = true }`.
  - `cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "openbsd", target_os = "netbsd"))`: `accesskit = { version = "0.25.2", optional = true }`, `accesskit_winit = { version = "0.34.3", default-features = false, features = ["accesskit_unix", "async-io", "rwh_06"], optional = true }`.
  - `cfg(target_os = "android")`: `accesskit = { version = "0.25.2", optional = true }`, `accesskit_winit = { version = "0.34.3", default-features = false, features = ["accesskit_android", "rwh_06"], optional = true }`.
  - `crates/runtime/Cargo.toml`: `default = ["audio", "gamepad", "screen-reader"]` and `screen-reader = ["dep:accesskit", "dep:accesskit_winit"]`.
  - `crates/linterna/Cargo.toml`: `default` includes `"screen-reader"` and `screen-reader = ["runtime?/screen-reader"]` (because `linterna` sets `default-features = false` on `runtime`).
  - `cargo check -p runtime --no-default-features`, `cargo check -p linterna --no-default-features`, `cargo check -p runtime --target wasm32-unknown-unknown`, and `cargo check -p linterna --target wasm32-unknown-unknown` must all build without AccessKit (verify target-scoped `dep:` resolution in `SR-6a`).
- Note on `cargo-deny` and gate approval (`docs/PROCESS.md` 6.1h): `accesskit` and `accesskit_winit` are not yet in `APPROVED` in `xtask/src/gate/checks/static_checks.rs`. Step `SR-5` adds them in its own commit before `SR-6a` uses them, so the judge accepts them once `SR-5` merges into `develop`. All transitive dependencies must pass `cargo deny check` (which runs with `all-features = true` per `deny.toml:2`) under the existing allowlist (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `Unicode-3.0`, with no GPL, LGPL, or MPL). `SR-6a` verifies the full resolved dependency license graph with `cargo deny check` once `Cargo.lock` includes the new crates.
- Android packaging note: `accesskit_winit` looks up field `mSurfaceView` of type `com.google.androidgamesdk.GameActivity$InputEnabledSurfaceView` via JNI. Any Android release build with R8/ProGuard minification enabled must keep that field (recorded in `docs/accessibility-checklist.md`).

Verification caveat: `accesskit_ios` (`0.3.0`) and `accesskit_android` (`0.10.0`) were verified from crates.io metadata and upstream source. Upstream `accesskit_winit` calls `.unwrap()` on `vm.attach_current_thread` and `mSurfaceView` lookup on Android, and on main-thread/COM checks on macOS, iOS, and Windows; `crates/runtime` wraps Rust-side initialization and updates in `std::panic::catch_unwind` (see Failure behaviour).

## Determinism model

1. **Derived, never stored or hashed.** The semantic accessibility tree (`ui::a11y::A11yTree`), AccessKit `TreeUpdate`, web DOM/ARIA mirror, `Announcer` queue, cooldown timers, live-entry list, presentation-only tab-child focus, and active flag are pure host/presentation state. None of them are stored in `G::State` or `UiState`, and none enter `StateHash`.
2. **`UiTree::describe` unchanged for existing widgets and `a11y_*`.** `a11y_name`, `a11y_value`, `a11y_description`, `a11y_role`, `expanded`, and `a11y_hidden` never appear in `UiTree::describe`. Only a game that explicitly declares a `Role::Element` widget produces an `"element"` line in `UiTree::describe`; existing games declare none, so their trees, hashes, replays, and `describe` text are byte-identical.
3. **All screen-reader actions use `Inputs::ui`.** No new `UiAction` variant is added and replay format version 1 is unchanged. Every screen-reader mutation goes through `ui::Resolver::queue_a11y_action` / `queue_a11y_text` (the same 16-entry queue from UI contract Fixed rule 12), is checked by `UiTree::check` in `Session::step`, is recorded in `GameReplay::inputs`, and produces identical `UiEvent`s and `StateHash`es on replay, seek, and fork.
4. **Pure-presentation actions are never recorded.** Scroll actions (`ScrollIntoView`, `Scroll`) adjust `UiView`'s scroll offset only and never touch `Inputs::ui`.
5. **Announcements ride on existing deterministic events.** Gameplay announcements are triggered by `ctx.emit(kind, id, value)` and `ctx.emit_at(kind, id, value, pos)` (the same non-hashed event stream used by audio, captions, haptics, and achievements). No prose strings enter `Event`, `G::State`, or `StateHash`. Host-side `Announcer` resolves keys through `locale::Catalog` using `UiEnv::locale`. Changing locale, captions toggle, or screen reader state never changes `StateHash`.
6. **Re-running a replay with screen-reader actions.** A replay captured while a player drove menus, toggles, sliders, tabs, slots, text fields, modal dismiss, and `Role::Element`s via screen-reader actions verifies via `game::replay::verify`, matching every tick's `StateHash`.

## API contract

### 1. Game crate: `crates/game/src/a11y.rs` and `Game::announcements`

```rust
/// Priority for screen-reader announcements, matching ARIA live-region politeness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Politeness {
    /// Queued after current speech finishes (for example "Door unlocked").
    Polite,
    /// Interrupts current speech for urgent events (for example "Health low").
    Assertive,
}

/// Semantic role override for widgets and game-defined focusable elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum A11yRole {
    Window,
    Dialog,
    Group,
    Region,
    List,
    ListItem,
    ScrollView,
    Label,
    Heading,
    Image,
    Button,
    CheckBox,
    Slider,
    ProgressIndicator,
    TabList,
    Tab,
    Grid,
    GridCell,
    TextInput,
    Status,
    Alert,
    Generic,
}

/// Spatial cutoff on a non-audio announcement rule, in whole world units (matching `audio::spatial::Falloff`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpatialRange {
    pub inner: u32,
    pub outer: u32,
}

/// Direction relative to the listener camera for spatial cues (audio, captions, announcements).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundSide {
    Left,
    Right,
}

/// Maps a simulation event kind emitted via `ctx.emit` / `ctx.emit_at` to a localized announcement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Announcement {
    pub event: &'static str,
    pub politeness: Politeness,
    pub key: &'static str,
    pub key_left: Option<&'static str>,
    pub key_right: Option<&'static str>,
    /// `None` uses the default dedupe window (3000 ms polite, 500 ms assertive); `Some(0)` disables suppression.
    pub cooldown_ms: Option<u32>,
    pub range: Option<SpatialRange>,
}

impl Announcement {
    pub const fn polite(event: &'static str, key: &'static str) -> Self;
    pub const fn assertive(event: &'static str, key: &'static str) -> Self;
    /// Optional localized templates when the event sounds to the player's left or right.
    pub const fn sides(self, left: &'static str, right: &'static str) -> Self;
    /// Overrides the repeat-suppression window for the same `(event, text, side)`. `0` disables suppression.
    pub const fn cooldown_ms(self, ms: u32) -> Self;
    /// Drops announcements at or beyond `outer` world units from the listener (integer `u128` distance check).
    pub const fn range(self, inner: u32, outer: u32) -> Self;
}

/// Returns `Ok(side)` when `offset` (Q16.16 `[dx, dy]`) is inside `range` (or `range` is `None`), else `Err(())`.
/// Evaluation order:
/// 1. If `range` is `Some(r)`: return `Err(())` when `r.outer == 0` or `r.inner > r.outer`. Compute squared
///    distance using `dx.unsigned_abs()` and `dy.unsigned_abs()` in `u128` (never `.abs()` on `i64::MIN`);
///    return `Err(())` when `distance_sq >= (u128::from(r.outer) * 65536).pow(2)` (matches `audio::Falloff::gain`).
/// 2. If `half_width.raw() <= 0`: return `Ok(None)` (centered, no division by zero).
/// 3. Compare `i128::from(offset[0]).unsigned_abs() * 100 >= u128::from(half_width.raw().unsigned_abs()) * 34`,
///    returning `Some(SoundSide::Left)` when `offset[0] < 0`, `Some(SoundSide::Right)` when `offset[0] > 0`,
///    else `None`.
pub fn spatial_side(
    offset: [i64; 2],
    half_width: Fx,
    range: Option<SpatialRange>,
) -> Result<Option<SoundSide>, ()>;
```

Note on boundary precision: `spatial_side` uses exact integer ratio `34 / 100` in `u128`, whereas `audio::captions::SIDE_PAN` is `0.34_f32` (`0.3400000035762787`). For `EventSound`-backed rules, `Announcer` uses `audio::captions::side_for_pan` directly on `EventSound::spatial_gain_pan`'s pan so audio, captions, and audio-backed announcements agree identically. `spatial_side` is used only for non-audio `Announcement` rules that have no `EventSound`.

Addition to `Game` trait (additive, default `&[]`, matching `Game::achievements` and `Game::score_tables`):

```rust
trait Game {
    // ... existing items unchanged ...
    /// Declares event-to-announcement rules resolved by the host via `locale::Catalog`.
    /// When the same `event` appears more than once, the last entry wins.
    fn announcements() -> &'static [Announcement] { &[] }
}
```

### 2. Widget semantics and game-defined elements: `crates/game/src/widget*`

Additive fields on `Widget` (default `None` / `false`):

```rust
pub a11y_name: Option<TextRef>,        // overrides default accessible name
pub a11y_value: Option<TextRef>,       // overrides default accessible value text
pub a11y_description: Option<TextRef>, // overrides tooltip fallback as hint/description
pub a11y_role: Option<A11yRole>,       // overrides default role mapping
pub expanded: Option<bool>,            // Some(true/false) for expandable controls
pub a11y_hidden: bool,                 // omits decorative node from accessibility tree
```

New `Role` variant for game-defined focusable non-UI elements (a map tile, a card on a table, an interactive prop):

```rust
pub enum Role {
    // ... existing 19 variants unchanged ...
    Element,
}
```

Builder additions on `Node` and `Decl`, and read-only helper on `UiTree`:

```rust
impl Node<'_> {
    /// Declares a focusable non-UI element (drawn by the game, not by `ui::draw`).
    /// Accepts `Focus`, `Activate`, and (with `.alternate()`) `Alternate`.
    pub fn element(&mut self, id: WidgetId, label: impl Into<TextRef>) -> Decl<'_>;
}

impl Decl<'_> {
    pub fn a11y_name(&mut self, name: impl Into<TextRef>) -> &mut Self;
    pub fn a11y_value(&mut self, value: impl Into<TextRef>) -> &mut Self;
    pub fn a11y_description(&mut self, desc: impl Into<TextRef>) -> &mut Self;
    pub fn a11y_role(&mut self, role: A11yRole) -> &mut Self;
    pub fn expanded(&mut self, on: bool) -> &mut Self;
    pub fn a11y_hidden(&mut self, hidden: bool) -> &mut Self;
    /// Optional placement override for a `Role::Element` inside a root panel (for example `Place::world(...)`).
    /// Ignored by `ui::layout` on every role other than `Role::Element`.
    pub fn place(&mut self, place: Place) -> &mut Self;
}

impl UiTree {
    /// Whether `UiState::text` currently holds uncommitted chunks for `field`.
    pub fn has_pending_text(&self, field: WidgetId) -> bool;
}
```

Exact rules for `Role::Element`:

- Included in `focusable(role)` in `crates/game/src/widget/check.rs`.
- `UiTree::check` accepts `Focus`, `Activate`, and `Alternate` (only when `.alternate()` is set). `Set` and `Text` return `Rejection::WrongRole`. `Move` returns `Rejection::SameSlot` when `from == to` (existing check order at `check.rs:149-151`) and `Rejection::WrongRole` otherwise.
- `UiState::apply` turns `Activate` into `UiEvent::Activated(id)` (`"ui.activate"`) and `Alternate` into `UiEvent::Alternate(id)` (`"ui.alternate"`), setting focus first, identical to `Role::Button`.
- `ui::layout` rules:
  - Flow-positioned `Role::Element` (`place: None`) sizes from `width`, `height`, `min`, `max` (content size is `[0, 0]`, so callers typically pass `.width(Size::Px(w)).height(Size::Px(h))` or `.min(w, h)`).
  - Explicitly placed `Role::Element` (`place: Some(place)`) is **excluded** from parent `Row`/`Column`/`Grid`/`Stack`/`Scroll`/`List` child counts, gaps, `Justify::SpaceBetween` distribution, grid cell indices, and scroll content lengths/overflow. It is **not** clipped by an enclosing `Scroll` viewport (`layout.clip(idx)` is `None`) and `view::reveal` does **not** scroll an ancestor container to reveal it.
  - Placement for `place: Some(place)` uses Fixed rule 9, except when `place.frame` is `Frame::World(_)` and `camera` is `None`: `Layout` records `unprojected[idx] = true` (new `Layout::is_unprojected(index: usize) -> bool` helper), and `A11yTree::build` emits `bounds: None` rather than anchoring at screen top-left.
  - `Decl::place` on any role other than `Role::Element` is ignored by `ui::layout`.
- `ui::draw` skips `Role::Element` in both widget drawing (`draw.rs:178`) and the focus ring (`draw.rs:196-200`), emitting zero draw items even when focused.
- `ui::hit` excludes `Role::Element` so games keep full control over mouse and touch picking on their world canvas. Screen-reader activation calls `UiAction::Activate(id)` directly.
- `ui::describe_ui` prints `Role::Element`'s label from `widget.label` (even though `has_text` is false for `Element`).
- `UiTree::describe` prints role `"element"` for `Role::Element` and does not print any `a11y_*` fields or `expanded`.

Sensible automatic defaults (no game changes needed):

| `game::widget::Role` | Default `A11yRole` | Default `name` | Default `value` | Default actions |
| --- | --- | --- | --- | --- |
| `Screen` | `Region` | `a11y_name`, else `label`, else empty | `None` | none |
| `Modal` | `Dialog` (`modal = true`) | `a11y_name`, else `label`, else first direct or nested `Heading`/label child in DFS order, else `"Dialog"` | `None` | `Dismiss` |
| `Row`, `Column`, `Stack` | `Group` | `a11y_name`, else `label`, else empty | `None` | none |
| `Grid` | `Grid` | `a11y_name`, else `label`, else empty | `None` | none |
| `Scroll` | `ScrollView` | `a11y_name`, else `label`, else empty | `None` | `Scroll(dir)` when overflowing |
| `List` | `List` | `a11y_name`, else `label`, else empty | `None` | `Scroll(dir)` when overflowing |
| `Label` | `Heading` if `class == Some("heading" \| "title")`, else `Label` | `a11y_name`, else laid-out text | `None` | none |
| `Rich` | `Label` | `a11y_name`, else concatenated span text (prompts resolved via `PromptTable`) | `None` | none |
| `Image` | `Image` | `a11y_name`, else `label`, else `tooltip`; omitted as decorative when all three are absent | `None` | none |
| `Spacer` | omitted | empty | `None` | none |
| `Button` | `Button` | `a11y_name`, else `label`, else `tooltip`, else `"Button"` | `None` | `Focus`, `Activate`, optional `Alternate` |
| `Toggle` | `CheckBox` | `a11y_name`, else `label`, else `tooltip`, else `"Toggle"` | `a11y_value` (state conveyed by `checked`) | `Focus`, `Activate`, `SetValue` |
| `Slider` | `Slider` | `a11y_name`, else `label`, else `tooltip`, else `"Slider"` | `a11y_value`, else decimal `Fx` | `Focus`; plus `Increment`, `Decrement`, `SetValue` only when `range` is `Some` with `step > 0` and `min <= max` |
| `Progress` | `ProgressIndicator` | `a11y_name`, else `label`, else `tooltip`, else `"Progress"` | `a11y_value`, else rounded integer percentage string (for example `"60%"`) | none |
| `Tabs` | `TabList` with child `Tab` nodes (`0..tabs`) | `TabList`: `a11y_name`, else `label`, else `"Tabs"`. Each `Tab`: tab span text | `None` (`Tab.selected = w.value >= 0 && i32::from(idx) == w.value`) | `TabList`: `Increment`, `Decrement`, `SetValue` (when `tabs > 0`). Each `Tab`: `Focus`, `SelectTab(idx)` (when `tabs > 0`) |
| `Slot` | `GridCell` | `a11y_name`, else `label`, else `tooltip`, else `"Empty slot"` (when empty) or `"Slot"` (when filled) | `a11y_value`, else count when `> 1` | `Focus`; `Activate` when filled with nothing held, or when another slot is held and `w.accepts & held_tags != 0`; `Dismiss` when `held == Some(id)`; optional `Alternate` when filled and `w.alternate` is `true` (deliberately tighter than `check.rs:141` so empty slots do not advertise a dead action) |
| `TextField` | `TextInput` | `a11y_name`, else `label`, else `tooltip`, else `"Text field"` | `a11y_value`, else live edit buffer (`view.edit`, excluding uncommitted IME preedit text) if editing else `widget.text` | `Focus`, `Activate`, `SetText` |
| `Element` | `Button` (override via `.a11y_role`) | `a11y_name`, else `label`, else `tooltip`, else `"Element"` | `a11y_value` | `Focus`, `Activate`, optional `Alternate` |

Localized default fallback strings use `Strings::optional(key, &args) -> Option<String>` (a new read-only helper on `crates/ui/src/strings.rs` that never records `MissingKey` warnings). Names: `"a11y.default.dialog"` and `"a11y.default.button"` and `"a11y.default.toggle"` and `"a11y.default.slider"` and `"a11y.default.progress"` and `"a11y.default.tabs"` and `"a11y.default.slot"` and `"a11y.default.empty_slot"` and `"a11y.default.text_field"` and `"a11y.default.element"`, `"a11y.state.held"`, `"a11y.dir.left"` (default `"{text} to your left"`), `"a11y.dir.right"` (default `"{text} to your right"`). When a catalog omits them, English literals are used without warnings.

`Strings::warnings()` is intentionally unchanged (preserving frozen test `crates/ui/tests/strings_resolve_keys_and_report_missing.rs`). Callers building `A11yTree` or running `Announcer` also log `Strings::errors()` once per key.

`a11y_hidden(true)` rules:

- Ignored on a `Role::Modal` that holds scope, on the currently focused widget, and on any container that contains a focusable in-scope descendant (so modal trapping and the focus-exists-in-tree invariant can never be violated). For all other decorative nodes (such as labels, icons, images, or non-focusable groups), the node and its non-focusable subtree are omitted from the accessibility tree.

### 3. Host semantic tree: `crates/ui/src/a11y/`

```rust
const ID_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;

/// Stable non-zero accessibility node identifier, namespaced so collisions are impossible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct A11yId(pub u64);

impl A11yId {
    pub const ROOT: A11yId = A11yId(1);
    pub fn widget(id: WidgetId) -> A11yId; // (1 << 48) | u64::from(id.0)
    /// Path-based id for unnamed containers/labels using FNV-1a 64 (offset 0xCBF2_9CE4_8422_2325,
    /// prime 0x0000_0100_0000_01B3) over `parent.0.to_le_bytes()`, `role` (`game::widget::Role as u8`),
    /// and `ordinal.to_le_bytes()` (the raw child index in `UiTree` under `parent`, independent of
    /// `a11y_hidden` or empty images), masked to the low 48 bits and tagged with `2 << 48`.
    pub fn unnamed(parent: A11yId, role: u8, ordinal: u32) -> A11yId;
    pub fn tab(tabs: WidgetId, index: u16) -> A11yId; // (3 << 48) | (u64::from(tabs.0) << 16) | u64::from(index)
    pub fn announcement(seq: u64) -> A11yId; // (4 << 48) | (seq & ID_MASK)
}
```

Within each `A11yTree::build`, a build-wide `BTreeSet<A11yId>` tracks every allocated ID; if an unnamed node's hash collides with any existing node in the tree, the builder probes forward with `(hash + 1) & ID_MASK` inside the `2 << 48` namespace until unused.

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct A11yState {
    pub focused: bool,
    pub disabled: bool,
    pub checked: Option<bool>,
    pub selected: bool,
    pub expanded: Option<bool>,
    pub modal: bool,
    pub held: bool,
    pub read_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum A11yAction {
    Focus,
    Activate,
    Alternate,
    Increment,
    Decrement,
    /// Raw Q16.16 `Fx` value for sliders, `0`/`1` for toggles, index for tabs.
    SetValue(i32),
    SetText(String),
    SelectTab(u16),
    Scroll(UiDir),
    ScrollIntoView,
    Dismiss,
}

#[derive(Clone, Debug, PartialEq)]
pub struct A11yNode {
    pub id: A11yId,
    pub widget: Option<WidgetId>,
    /// Set to `Some(idx)` on `A11yRole::Tab` child nodes so focus/click know which tab index was targeted.
    pub tab_index: Option<u16>,
    pub role: A11yRole,
    pub name: String,
    pub value: Option<String>,
    /// For `Slider`: decimal value (`f64::from(raw) / 65536.0`), clamped to `min..=max` when `range` is valid
    /// (`step > 0 && min <= max`); when `range` is `None` or invalid, `numeric_min`, `numeric_max`, and
    /// `numeric_step` are `None`. For `ProgressIndicator`: clamped `0.0..=100.0` (derived from
    /// `w.value.clamp(0, Fx::ONE.raw())`), formatted rounded to the nearest integer percent for default `value`.
    pub numeric_value: Option<f64>,
    pub numeric_min: Option<f64>,
    pub numeric_max: Option<f64>,
    pub numeric_step: Option<f64>,
    pub description: Option<String>,
    pub bounds: Option<UiRect>,
    pub clip: Option<UiRect>,
    pub state: A11yState,
    pub actions: Vec<A11yAction>,
    pub children: Vec<A11yId>,
    pub live: Option<Politeness>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct A11yTree {
    pub root: A11yId,
    pub focus: A11yId,
    pub locale: String,
    pub direction: locale::Direction,
    pub nodes: Vec<A11yNode>,
    pub focus_order: Vec<A11yId>,
}

impl A11yTree {
    /// Builds the semantic tree. `tab_focus` is an optional host-side `(tabs_id, tab_idx)` presentation cursor
    /// so screen-reader focus can sit on an unselected `Tab` child without altering `UiState::focus`.
    pub fn build(
        tree: &UiTree,
        layout: &Layout,
        env: &UiEnv,
        strings: &Strings,
        view: &UiView,
        tab_focus: Option<(WidgetId, u16)>,
        live: &[LiveEntry],
    ) -> A11yTree;
    pub fn node(&self, id: A11yId) -> Option<&A11yNode>;
    pub fn focus_order(&self) -> &[A11yId];
    /// Stable indented text snapshot for exact conformance tests.
    pub fn describe(&self) -> String;
}
```

Per-tab bounding rects: `crates/ui/src/layout.rs` stores per-tab `Vec<UiRect>` for each `Role::Tabs` widget (computed once during `flow`/layout and reused by `hit::tab_at` and `A11yTree::build`), giving accurate explore-by-touch rectangles for every `Tab` child.

### 4. Announcements, captions, and spatial audio integration

Single source of truth for spatial side and earshot:

- `crates/audio/src/captions.rs`:
  - Re-exports `pub use game::a11y::SoundSide as Side;` (preserving existing `crates/audio/tests/sound_captions.rs`).
  - Exposes `pub fn side_for_pan(pan: f32) -> Option<SoundSide>` using `SIDE_PAN = 0.34`.
  - Updates `Captions::new(config)` filter to `sound.caption.is_some() || sound.caption_key.is_some()` so `caption_key`-only entries are retained for `hear_with`.
  - Adds `Captions::skip_events(&mut self, kinds: BTreeSet<String>)` and `Captions::push_line(&mut self, text: String, side: Option<SoundSide>)`.
  - Adds `Captions::hear_with(&mut self, events, positions, listener, half_width, resolve_key: impl FnMut(&str, &Event) -> Option<String>)` so `crates/audio` stays free of `locale` and `ui` dependencies while resolving `caption_key` through the host's `Strings`. Existing `Captions::hear` keeps its signature and skips entries where `sound.caption` is `None`.
- `crates/audio/src/events.rs`:
  - Makes `EventSound::spatial_gain_pan` `pub`.
  - Adds two optional serde fields on `EventSound` (preserving `deny_unknown_fields` and existing JSON configs unchanged):
    - `#[serde(default, skip_serializing_if = "Option::is_none")] pub caption_key: Option<String>` (validated non-empty when `Some`, matching `caption`; takes precedence over plain-text `caption` when `hear_with` resolves it).
    - `#[serde(default, skip_serializing_if = "Option::is_none")] pub announce: Option<Politeness>` (when `Some`, `AudioConfig::from_json` requires either `caption` or `caption_key` to be `Some`, returning a config error otherwise; runtime and web forward these events to `Announcer` using `EventSound::spatial_gain_pan` and `side_for_pan`).
- `crates/runtime/src/captions.rs`:
  - Adds a lightweight audio-free `CaptionBuffer` (3 s TTL, max 3 lines, `(text, side)` dedupe, `< text` / `text >`, matching `audio::captions::Captions`) used by both `runtime` (when `feature = "audio"` is off or `audio.is_none()`) and `web` (for silent games with no `AudioPlayer`).
- `crates/ui/src/a11y/announce.rs`:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveEntry {
    pub id: A11yId,
    pub event: String,
    pub text: String,
    pub side: Option<SoundSide>,
    pub politeness: Politeness,
    pub remaining_ms: u32,
}

pub struct AnnouncementSpec {
    pub event: String,
    pub politeness: Politeness,
    pub key: String,
    pub key_left: Option<String>,
    pub key_right: Option<String>,
    pub fallback_text: Option<String>,
    /// `None` uses default window (3000 ms polite, 500 ms assertive); `Some(0)` disables suppression.
    pub cooldown_ms: Option<u32>,
    pub range: Option<SpatialRange>,
    /// Whether accepted entries should also be buffered for visual captions when captions are on.
    /// Defaults to `true` for `AudioConfig`-derived rules with `caption` or `caption_key`, and `false` for
    /// `Game::announcements()` / `Play::announcements` unless the game explicitly opts in via `.with_caption()`
    /// (or the host merges `emit_caption = true` when overriding a captioned `AudioConfig` sound).
    pub emit_caption: bool,
}

pub struct Announcer { /* rules, pending queue (cap 16), active live entries (cap 8), per-(event, text, side) cooldowns (pruned in advance), caption buffer (cap 3, keeps newest), monotonic seq */ }

impl Announcer {
    pub const MAX_QUEUE: usize = 16;
    pub const MAX_ACTIVE: usize = 8;
    pub const DEFAULT_POLITE_DEDUPE_MS: u32 = 3000;
    pub const DEFAULT_ASSERTIVE_FLOOR_MS: u32 = 500;
    pub const LIVE_TTL_MS: u32 = 3000;

    pub fn new(rules: impl IntoIterator<Item = AnnouncementSpec>) -> Announcer;
    /// Whether `event` is governed by a rule in this announcer (used to build `Captions::skip_events`).
    pub fn handles(&self, event: &str) -> bool;
    /// Processes one tick's events with the same pre-step listener camera used by audio and captions.
    /// `half_width` is converted from `listener.half_extent_units[0]: f32` (non-finite or `<= 0.0` maps to
    /// `Fx::ZERO`, producing centered `Ok(None)` in `spatial_side`).
    /// `side_overrides[i]` is populated only when the winning rule came from `AudioConfig` (not when overridden
    /// by `Game::announcements()` or `Play::announcements` with its own `range`).
    /// When `emit_live` is `false` (caption-only mode, no active screen reader), `queue`, `active`, `seq`, and
    /// TTS cooldowns are never touched, so stale caption lines never leak into `active()` if AT attaches later.
    /// When `capture_captions` is `false`, nothing is pushed into the caption drain buffer.
    #[allow(clippy::too_many_arguments)]
    pub fn observe(
        &mut self,
        events: &[Event],
        positions: &EventPositions,
        listener: WorldPos,
        half_width: Fx,
        strings: &Strings,
        side_overrides: &[Option<Result<Option<SoundSide>, ()>>],
        emit_live: bool,
        capture_captions: bool,
    );
    /// Advances cooldowns (pruning expired entries) and live-entry lifetimes by presentation wall time `dt_ms`.
    pub fn advance(&mut self, dt_ms: u32);
    /// Currently active live entries exposed in `A11yTree` (each with a unique `A11yId::announcement(seq)`).
    pub fn active(&self) -> &[LiveEntry];
    /// Drains newly accepted base (non-directional) localized caption lines for `Captions` / `CaptionBuffer`,
    /// which format `< ` / ` >` from `side` themselves (capped at 3 newest entries if not drained sooner).
    pub fn drain_captions(&mut self) -> Vec<(String, Option<SoundSide>)>;
    pub fn clear(&mut self);
}
```

Rules for announcements:

1. **Independence from audio hardware and `audio` feature.** `runtime` and `web` build `Announcer`, `CaptionBuffer`, and compute `listener` unconditionally using `listener_camera_in` (updating `crates/web/src/player.rs:444` to match desktop `game_runner.rs:414`). Screen-reader announcements work with `LINTERNA_NO_DEVICES=1`, muted audio, `--no-default-features`, or visual captions off.
2. **Precedence, zero duplication.** For a given event kind: `Play::announcements` overrides `Game::announcements()` when both share `event`; distinct `event` kinds extend the set. Both override `AudioConfig` entries; `AudioConfig` entries with `announce: Some(_)` apply only to event kinds not already registered. Within `Game::announcements()`, the last entry for a duplicate `event` wins. Events starting with `"ui."` are ignored unless explicitly registered.
3. **Shared localization and captions.** When `caption_key` is set without `announce`, `Captions::hear_with` resolves `caption_key` via `Strings` (never firing TTS). When `announce` is `Some(_)` or an `Announcement` rule matches, `Announcer` owns the event and `Captions::skip_events` skips it; if visual captions are on and `spec.emit_caption` is `true`, `capture_captions` is `true` and `drain_captions` feeds `Captions::push_line` (or `CaptionBuffer::push_line` when `audio` is absent) with the **base non-directional text** and `side`, so `Caption::line()` adds `< ` / ` >` without producing `"< Footsteps to your left"`. Caption emission is independent of TTS `cooldown_ms` (`Captions` / `CaptionBuffer` do their own `(text, side)` dedupe). If an `AudioConfig` entry has both `caption_key` and `caption` and `caption_key` is missing from the catalog, `caption_key` renders `"[missing: key]"` (surfacing the missing translation rather than silently hiding it). When `key` is empty and `fallback_text` is `Some(s)`, `fallback_text` is used directly without catalog lookup.
4. **Spatial direction.** For `AudioConfig`-winning rules, `runtime` and `web` supply `side_overrides[i]` computed from `EventSound::spatial_gain_pan` and `audio::captions::side_for_pan`. For `Game::announcements()` / `Play::announcements` rules, `Announcer` calls `game::a11y::spatial_side`. When `side` is `Some(Left)` / `Some(Right)`, `key_left` / `key_right` is used if provided; otherwise the base text is formatted through `strings.optional("a11y.dir.left", &args_with_text)` or `"a11y.dir.right"` (placeholder `"{text}"`, fallback `"{text} to your left"` / `"{text} to your right"`).
5. **Template arguments.** `Catalog::lookup` receives `value` (`Arg::Int(event.value.into())`) and `id` (`Arg::Int(event.id.into())`).
6. **Cooldown, dedupe, and preemption.** Suppression is keyed on `(event, text, side)` so distinct messages under the same event kind (such as two different units taking damage) are not dropped, while identical repeats within the window are suppressed. `cooldown_ms: None` uses `3000` ms for polite and `500` ms for assertive; `cooldown_ms: Some(0)` disables suppression. The pending queue holds at most `MAX_QUEUE = 16` entries; when full, an assertive entry evicts the oldest polite entry (or drops if all are assertive), and a polite entry is dropped. At most `MAX_ACTIVE = 8` live nodes are kept in `A11yTree` (oldest evicted first when full).
7. **Fresh `A11yId` per announcement.** Every accepted announcement receives a new monotonic `A11yId::announcement(seq)`. On AccessKit, each live node uses `node.set_live(Live::Polite | Live::Assertive)` and puts the announcement text in `node.set_label(text)` (matching all five upstream AccessKit adapters). When `LIVE_TTL_MS` expires, the node is omitted from subsequent trees (never re-announced).

### 5. Action dispatch: `crates/ui/src/a11y/action.rs` and `Resolver`

```rust
impl Resolver {
    /// Queues a single non-text action into the Fixed rule 12 queue (cap 16).
    /// Shares the `Focus` fence rule with `Resolver::push`: a queued `Focus` is replaced in place only when no
    /// `UiAction::Text` follows that `Focus` in `self.queue`, so keyboard/mouse/gamepad/agent `Focus` can never
    /// overwrite a `SetText` clear fence. `Set` replaces a queued `Set` on the same widget.
    /// Returns `Some(UiCue::DropRejected(target_id))` directly (without pushing to `self.dropped`) when full.
    pub fn queue_a11y_action(&mut self, action: UiAction) -> Option<UiCue>;

    /// Replaces a text field's text atomically: first computes `kept` (queue length excluding already-queued
    /// `UiAction::Text` chunks for `field`) and verifies `kept + chunks.len() + usize::from(clear_pending) <= QUEUE`
    /// *before* mutating `self.queue` (so a rejected batch leaves prior queued actions untouched and returns
    /// `Some(UiCue::DropRejected(field))` directly). On accept, strips queued `Text` chunks for `field`, appends a
    /// non-coalesced tail `UiAction::Focus(field)` when `clear_pending` is true, appends `chunks`, and clears both
    /// `view.edit` and `self.editing` if currently editing `field` so committed text is never shadowed in `A11yTree`.
    pub fn queue_a11y_text(
        &mut self,
        field: WidgetId,
        chunks: &[UiAction],
        clear_pending: bool,
        view: &mut UiView,
    ) -> Option<UiCue>;

    /// Matches `Resolver::focus`: the target of the last queued `Focus`, `Activate`, or `Alternate` action,
    /// keeping echo suppression consistent with `UiState::apply`.
    pub fn pending_focus(&self) -> Option<WidgetId>;
}

/// Result of translating one `A11yAction` targeting `node`.
pub enum TranslatedAction {
    /// No recorded input (pure presentation scroll or redundant focus echo).
    None,
    /// One non-text action for `Resolver::queue_a11y_action`.
    Single(UiAction),
    /// Atomic text replacement batch (`1..=7` `UiAction::Text` chunks) for `Resolver::queue_a11y_text`.
    Text {
        field: WidgetId,
        chunks: Vec<UiAction>,
        clear_pending: bool,
    },
}

/// Maps an `A11yAction` targeting `node` to a `TranslatedAction`.
/// Updates `tab_focus` for `Tab` child focus (presentation only) and `view` for scrolling.
pub fn translate_action(
    tree: &UiTree,
    target: &A11yNode,
    action: &A11yAction,
    view: &mut UiView,
    layout: &Layout,
    pending_focus: Option<WidgetId>,
    tab_focus: &mut Option<(WidgetId, u16)>,
) -> TranslatedAction;
```

Mapping rules:

- `Focus`:
  - Effective current focus is `pending_focus.or_else(|| tree.focus())`.
  - If `let (Some(tabs_id), Some(idx)) = (target.widget, target.tab_index)`, sets `*tab_focus = Some((tabs_id, idx))` (presentation only) and returns `Single(UiAction::Focus(tabs_id))` only if `effective_focus != Some(tabs_id)`.
  - Otherwise, if `target.widget == effective_focus`, returns `None` (no echo loop). Else returns `Single(UiAction::Focus(id))`.
- `Activate`: returns `Single(UiAction::Activate(id))` for `Button`, `Toggle`, `Slot`, `TextField`, `Element`. On `Tab`, maps identically to `SelectTab(idx)`.
- `Alternate`: returns `Single(UiAction::Alternate(id))` when `widget.alternate == true` (and `widget.slot.is_some()` for `Slot`).
- `Increment` / `Decrement`:
  - For `Slider`: returns `None` if `range` is `None`, `step.raw() <= 0`, or `min > max`. Otherwise computes `widget.value.saturating_add(step)` / `saturating_sub(step)` and returns `Single(UiAction::Set(id, next))` (`UiTree::check` clamps/snaps; if `(max - min)` is not a multiple of `step`, snapping past `max` steps back one step per UI contract ruling 3).
  - For `Tabs`: returns `None` if `w.tabs == 0`. Otherwise computes `(w.value + 1)` / `(w.value - 1)` clamped to `0..=(i32::from(w.tabs) - 1)` and returns `Single(UiAction::Set(id, next))`.
- `SetValue(v)`:
  - For `Toggle`: `Single(UiAction::Set(id, i32::from(v != 0)))`.
  - For `Slider` (valid `range`): `Single(UiAction::Set(id, v))` (raw Q16.16 `Fx`; AccessKit's `ActionData::NumericValue(f)` is converted only if `f.is_finite()` via `(f * 65536.0).round().clamp(i32::MIN as f64, i32::MAX as f64) as i32`, otherwise dropped).
  - For `Tabs` (`tabs > 0`): `Single(UiAction::Set(id, v.clamp(0, i32::from(w.tabs) - 1)))`.
- `SelectTab(idx)`: returns `Single(UiAction::Set(tabs_id, i32::from(idx)))` when `w.tabs > 0`, and updates `*tab_focus = Some((tabs_id, idx))`.
- `SetText(s)`:
  - If `w.max_bytes == 0`, returns `None`.
  - Truncates `s` to `usize::from(w.max_bytes)` at a UTF-8 character boundary.
  - Builds `UiText::chunks(truncated)` (`1..=7` chunks, since `UiText::CAPACITY = 23` fits at most five 4-byte UTF-8 chars per chunk, so 128 bytes of 4-byte UTF-8 produces 7 chunks; empty string produces 1 empty chunk with `last = true`).
  - Sets `clear_pending = tree.has_pending_text(id)` (and `queue_a11y_text` strips any already-queued `Text` for `id`, appends a non-coalesced tail `Focus(id)` when `clear_pending` is true, and never lets a subsequent `Focus` overwrite a `Focus` that precedes any `Text`).
- `Dismiss`: returns `Single(UiAction::Back)` (puts down held slot first if one is held, else closes modal or emits `Back { scope }`). Always sends `UiAction::Back` even when `G::ESCAPE == EscapeKey::Quits`, so a screen reader never accidentally closes the window.
- `Scroll(dir)`: walks from `target.widget` up to the nearest ancestor `Scroll` or `List` (if `target` itself is not one) whose axis matches `dir` (axis 0 matches `Left`/`Right`, axis 1 matches `Up`/`Down`; perpendicular directions are ignored). Subtracts `40 * Fx::ONE` for `Up`/`Left`, adds `40 * Fx::ONE` for `Down`/`Right` (matching `NOTCH = 40` in `crates/ui/src/input/present.rs:12`), clamped by layout scroll bounds. Returns `None`.
- `ScrollIntoView`: calls `view::reveal_index(tree, layout, idx, base)` when `target.widget` resolves to a tree index (no-op for unnamed nodes without a widget index). Returns `None`.

### 6. `Play`, `PlayOptions`, `app`, and `web` additions

```rust
// crates/runtime/src/game_runner.rs (NOT behind #[cfg(feature = "screen-reader")], so all targets share one signature)
pub struct PlayOptions {
    // ... existing fields unchanged ...
    /// Enables the native screen-reader bridge (default `true`; stays lazy until AT attaches).
    pub screen_reader: bool,
    /// Host-side announcement specs overriding or extending `G::announcements()`.
    pub announcements: Vec<ui::a11y::AnnouncementSpec>,
}
// Updated at all three struct literal sites:
// `crates/runtime/src/game_runner.rs:1796`, `crates/app/src/game_cmd.rs:204`, `crates/linterna/src/lib.rs:590`.

// crates/linterna/src/lib.rs
impl<G: Game> Play<G> {
    /// Enables or disables the native screen-reader bridge (default `true`; lazy until AT attaches).
    pub fn screen_reader(self, on: bool) -> Self;
    /// Extends `G::announcements()` with host-side announcement specs (overriding matching `event` kinds).
    pub fn announcements(self, rules: Vec<ui::a11y::AnnouncementSpec>) -> Self;
}

// crates/web/src/registry.rs (`GameEntry` is non-generic `Clone + Copy`; use function pointers matching `SoundsFn`)
impl GameEntry {
    pub fn ui_strings(self, catalog: fn() -> locale::Catalog) -> Self;
    pub fn announcements(self, rules: fn() -> Vec<ui::a11y::AnnouncementSpec>) -> Self;
}

// crates/web/src/lib.rs (wasm32):
#[wasm_bindgen]
pub fn set_screen_reader(on: bool); // default false; mirrors set_captions(bool)
```

## Focus rules

1. **Single source of truth.** `tree.focus()` (Fixed rule 6) and `tree.focus_order()` (Fixed rule 7: in-scope enabled focusables sorted by `(order.unwrap_or(u16::MAX), tree_idx)`) govern both keyboard/gamepad navigation and the accessibility tree.
2. **Tabs expansion.** A `Role::Tabs` widget expands to `TabList` containing one `Tab` child per tab label in logical order (`0..tabs`). In `A11yTree::focus_order`, a `Tabs` widget is represented by its `Tab` children in order (not the outer `TabList`). When `UiState::focus == Some(tabs_id)`, `A11yTree::focus` points to the `tab_focus` child if it still belongs to `tabs_id`, else the active `open` tab (clamped safely when `w.value >= 0`), else the `TabList` when `tabs == 0`.
3. **Bidirectional sync without loops.** Keyboard/gamepad navigation updates `UiState::focus`, which updates `A11yTree::focus` on the next frame (clearing stale `tab_focus` when focus leaves `tabs_id`) so the screen reader tracks focus. Screen-reader focus requests compare against `pending_focus.or(tree.focus())` to suppress echo loops without dropping a legitimate return-to-previous-widget request.
4. **Modal trapping and live announcements.** While `tree.scope()` is `Some(modal_id)`, `A11yTree` exposes only `A11yId::ROOT`, the modal subtree, and active live announcement nodes. Live announcement nodes are placed as direct children of the active `Modal` node while a modal is open (so `accessibilityViewIsModal`, TalkBack, and `aria-modal="true"` do not silence them), and as children of `A11yId::ROOT` otherwise.
5. **Disabled widgets and disabled modals.** Disabled widgets remain visible in the tree with `state.disabled = true` and no interactive actions, and are excluded from `focus_order`. If the active `Modal` itself is disabled (so `focus_order` is empty), `A11yTree::focus` falls back to the modal node (or `A11yId::ROOT` if empty), never to an omitted ID.
6. **Logical order and RTL.** Nodes appear in logical tree order (with `order` respected in `focus_order`). `A11yTree::direction` reflects `locale::direction(&env.locale)` (`Ltr` or `Rtl`), and `A11yTree::locale` carries the BCP 47 tag. The web mirror sets `dir` and `lang` on its container root (initialized from `document.documentElement.lang`, else `navigator.language`, else `"en"`).
7. **Held slot.** When `tree.held()` is `Some(id)`, that slot has `state.held = true`, includes `Dismiss` in `actions`, and appends the localized `"a11y.state.held"` hint to `description` (separated by `"; "` when an existing description is present). `A11yId::ROOT` also includes `Dismiss` while `tree.held().is_some()` so a player can put down a held item regardless of which widget has focus. Empty slots with nothing held and slots whose `accepts & held_tags == 0` omit `Activate`.
8. **Custom elements.** `Role::Element` participates in `focus_order()`, modal scope, and `UiAction::Focus` / `Activate` / `Alternate` identically to buttons.

## Per-platform plan

| Platform | Screen readers | Implementation | Activation & cost when off | Bounds transform |
| --- | --- | --- | --- | --- |
| macOS | VoiceOver | `accesskit_winit` -> `accesskit_macos` (`NSAccessibility`, announcement notifications) | Lazy; adapter created with window invisible, `active = false` until `InitialTreeRequested` | Physical drawable pixels from `ScreenSetup::place(g.size)` (`accesskit_macos` converts via `to_ns_rect`) |
| Windows | Narrator, NVDA, JAWS | `accesskit_winit` -> `accesskit_windows` (UIA, `UIA_LiveRegionChangedEventId`) | Lazy; same | Physical drawable pixels from `ScreenSetup::place(g.size)` |
| Linux | Orca | `accesskit_winit` (`accesskit_unix`, `async-io`) -> AT-SPI2 over D-Bus (`ObjectEvent::Announcement`) | Lazy; same | Physical drawable pixels from `ScreenSetup::place(g.size)` |
| iOS | VoiceOver | `accesskit_winit` -> `accesskit_ios` (`SubclassingAdapter` on winit `UIView`, `UIAccessibilityAnnouncementNotification`) | Lazy; same | Physical drawable pixels from `ScreenSetup::place(g.size)` (`accesskit_ios` converts via `contentScaleFactor`) |
| Android | TalkBack | `accesskit_winit` (`accesskit_android`, `embedded-dex`) -> `InjectingAdapter` on `GameActivity$InputEnabledSurfaceView` | Lazy; recreated after `suspended()` drops `Window` on Android resume | Physical drawable pixels from `ScreenSetup::place(g.size)` |
| Web (WASM) | VoiceOver+Safari, NVDA+Firefox/Chrome, Narrator+Edge, TalkBack+Chrome | `crates/web/src/a11y.rs` + `a11y_dom.rs` hidden DOM/ARIA mirror plus dual `aria-live` regions | Off by default (`set_screen_reader(false)`); zero DOM writes and zero `A11yTree` builds until enabled | Mirror overlays `<canvas>` CSS rect (`getBoundingClientRect()`); virtual pixels scaled directly into CSS pixel dimensions of `canvas` rect |
| Headless / tests / agent | none | `ui::a11y::A11yTree` and `Announcer` directly | Only built when called | Virtual pixels |

Native event loop change in `crates/runtime/src/game_runner.rs`:

- Define `enum RunnerEvent` (`#[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))] AccessKit(accesskit_winit::Event)`, plus `impl From<accesskit_winit::Event> for RunnerEvent`), and implement `ApplicationHandler<RunnerEvent> for GameRunner<G>` with `fn user_event`. On `wasm32` and `--no-default-features`, `enum RunnerEvent {}` suffices.
- Build event loops with `EventLoop::<RunnerEvent>::with_user_event()` (and `.with_android_app(app)` on Android).
- Window creation ordering on `resumed()`:
  1. Create window with `.with_visible(false)` (`set_visible` is a no-op on Android `GameActivity`).
  2. Construct `accesskit_winit::Adapter::with_event_loop_proxy(el, &w, proxy)` inside `std::panic::catch_unwind`.
  3. On desktop, call `w.set_visible(true)` and `w.focus_window()`.
  4. Construct `Gfx::with_shaders(w, false, G::shaders(), self.quality)`.
  5. On iOS, call `ios_native::scene::set_view(h.ui_view)` only after `Gfx::with_shaders` succeeds (matching `game_runner.rs:1220`, so a `Gfx` init error never attaches an empty window, and still strictly after step 2 `Adapter::with_event_loop_proxy`).
- On Android `suspended()`, drop the adapter alongside `self.gfx = None`; on `resumed()`, create a fresh adapter for the new `Window`, while keeping a runner-level `logged_once` flag so repeated failures never spam logs.
- At the top of `window_event`, when `let Some(gfx) = self.gfx.as_ref()`, call `adapter.process_event(&gfx.window, event)` **before** early returns for `WindowEvent::Touch` (`game_runner.rs:1269`) and `WindowEvent::Resized` (`game_runner.rs:1303`).
- In `user_event`, check `event.window_id == gfx.window.id()` (dropping stale events from a previously destroyed Android window).
- On `InitialTreeRequested`, set `active = true` and push a full tree update (when `UiTree` is empty, push a minimal `Window` root node with `focus = A11yId::ROOT`). On `AccessibilityDeactivated`, set `active = false`.
- Ignore `ActionRequested` events during replay playback (`self.replay.is_some()`), while `self.console.is_open()`, while `self.suspended`, and during rewind scrubbing.
- Map `accesskit::ActionRequest` to `A11yAction`:
  - `Focus` -> `A11yAction::Focus`
  - `Click` -> `A11yAction::Activate` (or `SelectTab(idx)` on `A11yRole::Tab`)
  - `ShowContextMenu` -> `A11yAction::Alternate`
  - `Increment` / `Decrement` -> `A11yAction::Increment` / `Decrement`
  - `SetValue` with `ActionData::NumericValue(v)` -> `A11yAction::SetValue(...)` (finite check + `* 65536.0`)
  - `SetValue` with `ActionData::Value(s)` -> `A11yAction::SetText(s.into_string())`
  - `ScrollUp` / `ScrollDown` / `ScrollLeft` / `ScrollRight` -> `A11yAction::Scroll(dir)`
  - `ScrollIntoView` -> `A11yAction::ScrollIntoView`
  - `Collapse` -> `A11yAction::Dismiss` (standard `Escape` in menus continues through `UiControls::back`).
- On each frame, call `adapter.update_if_active(...)` only when `active == true` and tree/focus/bounds/live entries changed (dirty tracking avoids redundant updates).
- `Announcer::advance` runs on presentation wall time (`elapsed_ns / 1_000_000`), keeping live TTLs moving even when paused.

Web mirror plan in `crates/web/src/a11y.rs` and `crates/web/src/a11y_dom.rs`:

- Pure-Rust `AriaMirror` diff planner (`diff(&A11yTree) -> Vec<AriaOp>`) testable headlessly on the host without a browser.
- Thin `wasm32` DOM applier using `web-sys` (adding `Node`, `KeyboardEvent`, and `FocusEvent` to `crates/web/Cargo.toml`; adding `locale = { path = "../locale" }` to `crates/web/Cargo.toml`).
- Initialize web `env.locale` from `document.documentElement.lang`, else `navigator.language`, else `"en"`.
- Mirror container sits inside a focus-tracking wrapper alongside `<canvas>`. `focusin`/`focusout` on the mirror sets `mirror_focused: Cell<bool>`, OR'd into `runs(attended, focused || mirror_focused)` in `crates/web/src/player.rs` so focusing a mirror control never pauses simulation ticks.
- Mirror container uses `position: fixed; pointer-events: none; opacity: 0.001;` (never `display: none`, never `clip-path`, never off-screen coordinates) so VoiceOver and TalkBack explore-by-touch bounding rects remain intact while visuals are imperceptible and mouse clicks pass through to `<canvas>`.
- Native HTML elements are emitted for interactive controls (`<button>`, `<input type="checkbox">`, `<input type="range">`, `<input type="text">`, `<div role="tab">`, `<div role="dialog" aria-modal="true">`), inheriting native keyboard Enter/Space/checkbox/slider semantics.
- Text input guards `InputEvent::is_composing()` and `CompositionEvent` so IME preedit is never forwarded as `UiAction::Text`, and coordinates with the existing hidden `linterna-text` input (`crates/web/src/player.rs:771`) so both do not fight for focus.
- Dual live regions: `role="status" aria-live="polite" aria-atomic="true"` and `role="alert" aria-live="assertive" aria-atomic="true"`. Each accepted announcement creates one short-lived `<p>` child element (keyed by `A11yId::announcement(seq)`) inside the matching live region, removing expired `<p>` nodes after `LIVE_TTL_MS` (capped at `MAX_ACTIVE = 8`). Distinct elements ensure repeated identical messages and same-frame bursts are all spoken.
- Discoverability: `docs/GUIDE.md` provides a standard `<button>` toggle snippet outside `<canvas>` labeled `"Screen reader support"` (`aria-pressed="false"`) that toggles `set_screen_reader(on)` on/off and updates `aria-pressed`.
- `Announcer::advance` uses wall time on web even when `ns == 0` (paused) so live nodes do not stay pinned forever.

## Zero-cost when off

- When no assistive tech is active (`active == false` on native, `set_screen_reader(false)` on web):
  - `A11yTree::build` is never called.
  - No extra `Strings` instance is constructed for accessibility (beyond what `Host::layout` and `Host::draw` already construct when a game has UI).
  - If visual captions are also off, `Announcer::observe` is skipped completely (zero allocations, zero event scanning). If visual captions are on while `active == false`, `Announcer::observe` runs with `emit_live = false`, resolving localized captions only without touching `queue`, `active`, `seq`, or TTS cooldowns.
  - A headless benchmark (`crates/samples/tests/a11y_inactive_cost_benchmark.rs`) measures median frame step+layout+draw time for `Tactics` with `active == false` versus `active == true` (report-only metrics).

## Failure behaviour

All Rust code in the engine handles missing, failing, or stale accessibility APIs without panicking. Upstream third-party FFI/OS panics inside `accesskit_winit` are caught with `std::panic::catch_unwind` (with `AssertUnwindSafe`) where Rust unwinding applies; panics inside `Drop`, foreign Objective-C/JNI callbacks, or `panic = "abort"` builds cannot be caught in Rust and are mitigated by strict pre-validation of tree invariants.

| Failure | Behaviour | Logging |
| --- | --- | --- |
| `accesskit_winit::Adapter::new` panics (missing AT-SPI bus, missing Android `mSurfaceView`, COM/UIKit error) | Caught with `std::panic::catch_unwind`; adapter transitions to `Disabled` for that window; game continues normally | Logged once per runner via `eprintln!` (and `android_native::app::log_error` on Android) with platform and reason |
| `update_if_active` panics or tree invariant fails (focus ID missing from tree) | Missing focus falls back to `A11yId::ROOT` before sending; any panic transitions adapter to `Disabled` | Logged once with reason |
| `ActionRequest` targets a removed, disabled, out-of-scope, or wrong-role node | Ignored in `translate_action` or dropped by `UiTree::check` (`Session::ui_rejection`) | None (normal race) |
| Missing locale key or format error in `a11y_name`/`a11y_value`/`a11y_description`/announcement | Renders `"[missing: key]"` or `"[error: key]"` (default fallbacks use `Strings::optional` with no warning) | Missing-key warning emitted once per key; `Strings::errors()` logged once per key |
| Resolver queue full (16 entries) on `queue_a11y_action` / `queue_a11y_text` | Entire action or text batch dropped atomically (no partial `Text` chunks) | Returns `Some(UiCue::DropRejected(id))` directly |
| Web DOM unavailable or throws | Web mirror transitions permanently to `Disabled`; game continues normally | Logged once via `web_sys::console::warn_1` |
| `Announcer` pending queue full (16 entries) | Assertive evicts oldest polite; polite dropped | None |

## Conformance tests

Every new test file obeys the gate rules: single-file independence, unique temp paths using `AtomicU32` + `std::process::id()`, allowed attributes only, no `macro_rules!`, no blocking waits, and an exact sorted `#[path]`/`mod` entry in `tests/suite/main.rs` for crates that use a merged test harness (`crates/game`, `crates/ui`, `crates/audio`, `crates/web`, `crates/samples`). `crates/runtime` uses Cargo autotests and has no `tests/suite/main.rs`.

| # | Test | Asserts | Class | Step |
| --- | --- | --- | --- | --- |
| 1 | `game_a11y_announcements_and_spatial` | `Game::announcements` defaults to `&[]` (last duplicate wins); `spatial_side` checks `range` before `half_width <= 0`, uses `unsigned_abs()` in `u128`/`i128` without overflow on `i64::MIN`, handles `outer == 0` and `inner > outer` | CPU, Exact | SR-1a |
| 2 | `game_a11y_element_and_overrides` | `Role::Element` accepts `Focus`/`Activate`/optional `Alternate`, rejects `Set`/`Text` (`WrongRole`) and `Move` (`SameSlot` when `from == to`, else `WrongRole`); `a11y_*` fields and `expanded` round-trip in `UiTree`; `has_pending_text` works; `UiTree::describe` unchanged for non-`Element` widgets even with `a11y_*` set | CPU, Exact | SR-1b |
| 3 | `a11y_tree_roles_names_and_defaults` | Every `game::widget::Role` maps to its default `A11yRole`, name, value, clamped decimal `numeric_*` bounds (`None` for invalid `Slider` range), state (`focused`, `disabled`, `checked`, `selected`, `expanded`, `modal`, `held`), and actions; `a11y_*` overrides apply; `Tabs` expands to `TabList` + `Tab` children (`tabs == 0` safe, negative `value` safe); `Slot` omits `Activate` when empty/held/incompatible, restricts `Alternate` to filled slots, sets `Dismiss` on held slot and root; `a11y_hidden` ignored on focused/modal/ancestor-of-focusable nodes; `A11yId::unnamed` stays stable across hidden/conditional siblings and probes build-wide collisions; `Strings::optional` records no misses and `Strings::warnings()` stays unchanged on `FormatError`; `ar`/`he` expose `Direction::Rtl` | CPU, Exact | SR-2a1, SR-2a2 |
| 4 | `a11y_tree_focus_order_and_modal_trap` | `focus_order` matches `UiTree::focus_order` with `order` overrides and `Tab` children; opening a modal omits background screens from `root.children` and nests live nodes inside the modal; disabled modal falls back safely; disabled widgets stay visible with `disabled = true` and no actions | CPU, Exact | SR-2a2 |
| 5 | `a11y_element_layout_no_draw_no_hit` | `Role::Element` with `Place::world` gets projected safe-clamped screen bounds (`bounds: None` with no camera via `Layout::is_unprojected`), emits 0 draw items even when focused, is excluded from `ui::hit`, container gaps/`SpaceBetween`/grid counts, scroll clip, and `view::reveal`; `Decl::place` ignored on non-`Element`; `describe_ui` prints `Element` label; per-tab rects populated in `Layout` | CPU, Exact | SR-2b1, SR-2b2 |
| 6 | `audio_caption_key_and_announce` | `EventSound` parses optional `caption_key` (rejecting empty/whitespace) and `announce` (requiring `caption` or `caption_key`), rejects unknown fields, keeps legacy plain-text `caption` JSON working byte-for-byte, `side_for_pan` matches `Captions::hear`, `Captions::hear_with` resolves `caption_key`, `Captions::hear` skips `caption: None`, `skip_events`/`push_line` avoid duplicates, and `audio::captions::Side` stays exported | CPU, Exact | SR-3a |
| 7 | `a11y_announcements_priority_and_spatial` | Polite and assertive rules resolve through `Catalog` with `value`/`id` args; `side_overrides` drive spatial phrasing only for `AudioConfig`-winning rules; `(event, text, side)` cooldown keeps distinct unit messages while suppressing repeats; `Some(0)` disables cooldown; assertive preempts polite at queue cap 16; active cap 8 evicts oldest; fresh `A11yId::announcement(seq)` every time; `emit_live == false` leaves `queue`, `active`, `seq`, and TTS cooldowns untouched; `capture_captions == false` buffers nothing; `ui.*` skipped by default | CPU, Exact | SR-3b |
| 8 | `a11y_actions_map_and_suppress_echo` | `translate_action` returns `TranslatedAction` for `Focus`, `Activate`, `Alternate`, `Increment`/`Decrement` (valid/invalid slider range, `tabs == 0`), `SetValue` (toggle/slider/tabs), `SelectTab`, `SetText` (char-boundary truncation, 128-byte 4-byte UTF-8 = 7 chunks, empty string = 1 chunk, strips queued stale `Text`, tail `Focus` fence never overwritten or reordered, clears `view.edit`, atomic queue rejection at cap 16 with no duplicate `DropRejected`), `Dismiss`, `Scroll` (axis/sign/ancestor walk-up), and `ScrollIntoView`; `pending_focus` allows returning focus to previous widget while suppressing true echoes | CPU, Exact | SR-4 |
| 9 | `screen_reader_actions_replay_identically` | Driving a fixture through menus, toggles, sliders, tabs, slots (pick + move), text field, modal dismiss, and `Role::Element` using `Resolver::queue_a11y_action`/`queue_a11y_text` records `Inputs::ui`, verifies with `game::replay::verify`, and reproduces identical `StateHash`es across replay, seek, and different locales/active flags | CPU, Exact | SR-4 |
| 10 | `runtime_accesskit_bridge_and_failures` | `A11yTree` converts to valid `accesskit::TreeUpdate` (unique IDs, root exists, focus in tree, `Live::Polite`/`Assertive` label text, minimal empty-tree root); `ActionRequest` maps to `A11yAction` (finite `NumericValue * 65536.0`, `Click` on `Tab`, `ShowContextMenu`, `Collapse`); inactive adapter does not invoke builder; simulated init/update panic logs once and transitions to `Disabled`; `no-default-features` and `wasm32` compile | CPU, Exact | SR-6a |
| 11 | `web_aria_mirror_diff_and_live` | `AriaMirror::diff` emits exact ops for native elements, `aria-*` attrs, `dir`, `lang`, modal trapping, and distinct `<p>` nodes inside dual polite/assertive live regions (repeated identical strings and same-frame bursts both emit distinct elements); DOM event translation emits `UiAction`s; IME composing ignored; `mirror_focused` keeps `runs` true; disabled flag performs zero work | CPU, Exact | SR-7a |
| 12 | `tactics_and_portrait_a11y_snapshots` | Headless `A11yTree::describe` snapshots for every `Tactics` screen (unit bar, panel, world actions, bag modal, confirm dialog, focusable `Role::Element` units with distinct `board.unit` IDs) and `Portrait` screen (title, round, settings modal with toggles) asserting roles, names, values, focus order, and localized announcements via `tactics::catalog()` (unit select, advance, attack, damage, KO, heal, bag move, turn change) | CPU, Exact | SR-8 |
| 13 | `a11y_inactive_cost_benchmark` | Headless benchmark on `Tactics` comparing frame step+layout+draw time with `active == false` vs `active == true`, reporting timings | Local / CPU report | SR-9a |

## Worked example: `Tactics` (`SR-8`)

To avoid breaking frozen tests in `crates/samples/tests/tactics.rs`:

- Existing raw widget strings (`"Advance"`, `"Attack"`, `"End turn"`, `"Attack {}?"`) remain unchanged in `Tactics::ui`.
- Existing unit selection buttons keep `pick(0..3)` (`WidgetId::of("units.pick", n)`).
- Focusable board units are declared in a separate `ui.screen(BOARD_SCREEN, Place::screen(Anchor::TopLeft), ...)` placed **after** `UNITS` (so `focus_order()[0]` stays `pick(0)`), using distinct IDs `board_unit(i) = WidgetId::of("board.unit", i as u32)`, `Role::Element`, `.place(Place::world(tile_center(u.tile), Anchor::Center))`, `.width(Size::Px(90)).height(Size::Px(90))`, `.a11y_role(A11yRole::Button)`, and `.a11y_name(...)` / `.a11y_description(...)` conveying unit name, team, HP, tile coordinates, and ready/done state. Dead units (`u.hp == 0`) are omitted, matching `Tactics::draw` at `crates/samples/src/tactics.rs:457`.
- Activating an ally `board_unit(i)` selects that unit (`state.selected = Some(i)`); activating an enemy `board_unit(foe)` while the selected ally can reach it opens `Ask::Attack(foe)` (same action as `ATTACK`).
- `Tactics::announcements()` declares localized polite/assertive rules (`tactics.unit_selected`, `tactics.advance`, `tactics.attack`, `tactics.damage`, `tactics.ko`, `tactics.heal`, `tactics.item_moved`, `tactics.turn_changed`), emitted from `Tactics::on_event` / `end_turn` via `ctx.emit` / `ctx.emit_at` (never changing `Tactics::hash`). `samples::tactics::catalog() -> locale::Catalog` provides English and one second locale (including RTL test coverage).

## Build steps

Each step stays within the gate's 300-line limit on non-test engine Rust source (game crates up to 600), lands red-green tests first, appends a `docs/LOG.md` entry, and specifies the gate flags needed.

| Step | Scope | Gate flags |
| --- | --- | --- |
| `SR-0` | Write this contract after 3 rounds of adversarial review | `--no-test-reason "docs only: screen reader contract"` |
| `SR-1a` | `crates/game/src/a11y.rs` (`Politeness`, `A11yRole`, `SpatialRange`, `SoundSide`, `Announcement`, `spatial_side`) and `Game::announcements` (test #1) | none |
| `SR-1b` | `Widget` semantic fields, `Role::Element`, `Decl` modifiers (incl. `place`), `Node::element`, `UiTree::has_pending_text`, `UiTree::check`, `UiTree::describe` (`element` role only) (test #2) | none |
| `SR-2a1` | `crates/ui/src/a11y.rs` / `a11y/types.rs` (`A11yId`, `A11yState`, `A11yAction`, `A11yNode`, `A11yTree`, `describe`) and `Strings::optional` (test #3 part 1) | none |
| `SR-2a2` | `crates/ui/src/a11y/defaults.rs` (role defaults, 13 fallback keys, `Tabs`, `Slot`, `Modal` DFS heading) | none |
| `SR-2a3` | `crates/ui/src/a11y/build.rs` (`A11yTree::build`, modal trapping, `a11y_hidden`, RTL direction, build-wide collision probing) (tests #3 part 2, #4) | none |
| `SR-2b1` | Per-tab rects in `crates/ui/src/layout.rs` / `flow.rs` / `hit.rs` plus `Layout::is_unprojected` | none |
| `SR-2b2` | `Role::Element` handling in `ui::layout` (`flow`, `scroll`, `place`, `hit`, `describe_ui`), `ui::draw` (skip widget and focus ring), and `ui::view` (`reveal` and `reveal_index`) (test #5) | none |
| `SR-3a` | `crates/audio` (`pub use game::a11y::SoundSide as Side`, `side_for_pan`, `pub spatial_gain_pan`, optional `caption_key` and `announce` on `EventSound`, `Captions::new` filter, `skip_events`, `push_line`, `hear_with`) (test #6) | none |
| `SR-3b` | `crates/ui/src/a11y/announce.rs` (`Announcer`, `AnnouncementSpec`, `LiveEntry`, spatial side, `(event, text, side)` cooldown pruned in `advance`, preemption, active cap 8, `emit_live` gate, base-text caption drain capped at 3) (test #7) | none |
| `SR-4` | `crates/ui/src/a11y/action.rs` (`TranslatedAction`, `translate_action`, `Resolver::queue_a11y_action`/`queue_a11y_text`/`pending_focus`, shared `Focus` fence in `Resolver::push`, atomic non-mutating check, echo suppression, `Scroll` and `ScrollIntoView`) + replay determinism test (tests #8, #9) | none |
| `SR-5` | Approve `accesskit` and `accesskit_winit` in `xtask/src/gate/checks/static_checks.rs` (`docs/BASELINE.md` does not exist so `xtask/` is not frozen; per `PROCESS.md` 6.1h this commit must merge to `develop` before `SR-6a`) | `--no-test-reason "approve accesskit and accesskit_winit before SR-6a"` |
| `SR-6a` | `crates/runtime/Cargo.toml` (mutually exclusive target blocks, `screen-reader` feature) + `crates/runtime/src/a11y.rs` (`TreeUpdate` converter, invariants, `ActionRequest` mapper, lazy `active` gate, `catch_unwind` fallback) + `cargo deny check` verification (test #10) | `--allow-protected-edits crates/runtime/Cargo.toml` |
| `SR-6b` | `PlayOptions` (all 3 literals: `game_runner.rs`, `app/game_cmd.rs`, `linterna/src/lib.rs`), `Play::screen_reader` and `Play::announcements`, `RunnerEvent`, `From<accesskit_winit::Event>`, `with_visible(false)` / iOS `scene::set_view` after `Gfx::with_shaders`, Android resume recreation, `process_event` before early returns, `crates/linterna/Cargo.toml` forwarding | `--allow-protected-edits crates/linterna/Cargo.toml` + `--no-test-reason "event loop and PlayOptions wiring tested by compile and manual checklist"` (or unit test for `Play::screen_reader`/`Play::announcements`) |
| `SR-6c1` | `crates/runtime/src/captions.rs` (`CaptionBuffer`) + `runner_ui.rs` helper methods (`queue_a11y`, `tab_focus`, `a11y_tree`) + unit tests | none |
| `SR-6c2` | `crates/runtime/src/game_runner.rs` wiring (`Announcer`, `emit_live` vs `capture_captions`, `ActionRequested` guarded against replay/console/suspended/rewind, dirty `update_if_active`, wall-time `Announcer::advance`) | `--no-test-reason "window runner wiring; converter and CaptionBuffer unit tested in SR-6a/SR-6c1"` |
| `SR-7a` | `crates/web/src/a11y.rs` pure-Rust `AriaMirror` diff planner, distinct live-region `<p>` entries, and DOM event translator (test #11) | none |
| `SR-7b1` | `crates/web/Cargo.toml` (add `Node`, `KeyboardEvent`, `FocusEvent`, `locale`), `crates/web/src/registry.rs` (`GameEntry` function-pointer builders), `crates/web/src/player.rs` (`RunFn` + all 5 call sites updated to pass `catalog` and `announcements`) + unit test for `GameEntry` | none |
| `SR-7b2` | `crates/web/src/a11y_dom.rs` (`wasm32` DOM applier) and `crates/web/src/lib.rs` (`set_screen_reader`) | `--no-test-reason "wasm32 DOM applier verified by wasm32 compile; diff planner tested in SR-7a"` |
| `SR-7c` | `crates/web/src/player.rs` wiring (`mirror_focused` OR'd into `runs`, locale init from DOM/navigator, `listener_camera_in`, `CaptionBuffer` for silent games, wall-time `Announcer::advance`, `linterna-text` coordination) | `--no-test-reason "wasm32 player wiring verified by wasm32 compile; pure logic tested in SR-7a"` |
| `SR-8` | Worked example: `crates/samples/src/tactics.rs` (raw strings kept, `a11y_*` overrides, `Role::Element` `board.unit` elements for living units, `Tactics::announcements()`, `tactics::catalog()`) + `Tactics` and `Portrait` snapshot tests (test #12) | none |
| `SR-9a` | Headless inactive-cost benchmark `crates/samples/tests/a11y_inactive_cost_benchmark.rs` + sorted pair in `crates/samples/tests/suite/main.rs` (test #13) | `--coverage-only "inactive-cost benchmark for screen-reader API"` |
| `SR-9b` | `docs/accessibility-checklist.md` and `docs/GUIDE.md` "Screen readers" section | `--no-test-reason "docs only: accessibility checklist and guide"` |
