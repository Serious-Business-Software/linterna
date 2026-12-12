# Linterna UI toolkit contract

## Purpose and scope

Give games one toolkit for menus, HUDs, dialogs and inventories that lays out to any device, reads the same with mouse, touch, keyboard and gamepad, and replays exactly. Land the recorded types, the structural tree, the fixed rules and an executable conformance suite before the production lanes. The plain-language design, alternatives, risks and open questions are in [2026-12-07-ui-toolkit-design.md](2026-12-07-ui-toolkit-design.md); this document is what the lanes build against.

The contract covers recorded semantic UI actions in `Inputs`, the structural widget tree declared by `Game::ui`, the engine-owned `UiState` and its events, the check in `Session::step`, fixed-point layout (rows, columns, grids, stacks, scroll, anchors to the screen, the safe area and the world), the widget set (label, rich text, image, button, toggle, slider, progress bar, tabs, list, slot grid with drag and drop, tooltip, modal dialog, single-line text field), focus and navigation, prompts that follow `InputKind`, a data theme with hot reload and a high-contrast variant, localization through `crates/locale`, text scale, tweens, audio hooks, a clip side channel in the draw list, and the agent's widget query and UI inputs. Right-to-left layout, multi-line text editing, screen readers, per-player simultaneous menus, data-defined screens and porting the `Shell` are outside this contract.

## Owner's decision (2026-12-07)

The determinism boundary is a split, as the owner decided: UI state that matters to play (the open screen or menu, the focused widget, selections, slider and toggle values, the open tab, a picked-up slot, committed text, inventory contents and moves) lives in the deterministic simulation and changes only through recorded inputs. Pointer and touch are resolved to semantic UI actions at the input layer, against the device's own layout, and those actions are recorded; keyboard and gamepad navigation are recorded as semantic moves too (resolved to the widget they reach). Pure presentation (hover, pressed visuals, tweens, scroll position and animation, the drag ghost, tooltip timers, uncommitted text) stays outside the simulation. Agents drive menus through the same semantic actions via the MCP tools, plus a query that lists the current widgets with ids, roles, labels and state. Every rule below follows from this.

## Current path

- [game::input](../../../crates/game/src/input.rs) defines `Inputs` (`Copy`): four `PlayerInput` slots, an optional `MouseInput` and the optional `aim` array, with omitted-when-empty serialization. [Session::step](../../../crates/game/src/session.rs) clamps inputs and records the clamped form; [game replays](../../../crates/game/src/replay.rs) (version 1) and the Shell's [save history](../../../crates/game/src/shell/save.rs) store `Inputs`.
- [game::ui](../../../crates/game/src/ui.rs) is an immediate-mode set (button, slider, list, panel) hit-tested inside `tick` against fixed virtual-pixel rectangles; the [Shell](../../../crates/game/src/shell.rs) uses it and hashes its focus, press and hover ids. The [Controls panel](../../../crates/runtime/src/input/panel.rs) uses it host-side.
- Text: [game::text](../../../crates/game/src/text.rs) gives fixed-point metrics and greedy wrapping for packed bitmap fonts; the default font is packed at 16, 24 and 48 px, and a `DrawItem::Text` at an unpacked size is not drawn. [render::text](../../../crates/render/src/text.rs) turns layouts into quads. [NineSlice](../../../crates/game/src/nineslice.rs) splits sprite frames exactly.
- Input: the [input contract](2026-12-03-input-contract.md) runs `LiveInput::sample` before each tick, converts the pointer to Q16 virtual pixels in the letterbox (its rule 4), recognizes taps, drags and pinches, and routes committed and composing text to a focused field under `Capture::TextField` (its host interface).
- Platform: `game::platform` (`Platform`, `InputKind`, `SafeArea`) and `Game::draw_on` exist on the iOS branch (F-154 to F-161) and are assumed merged before lane U-4 starts.
- Render: the [render contract](2026-12-07-render-targets-shaders-contract.md) is in lanes R-1 to R-6; this contract relies on its `Composer` (R-2) for the clip scissor and on `HudResolution`, and on no unmerged code.
- Locale: [Catalog](../../../crates/locale/src/catalog.rs) formats keys with fallback, but `format` takes `&mut self` to record missing keys; [direction](../../../crates/locale/src/direction.rs) reports right-to-left locales.
- Games: Wickwood ([hud.rs](../../../crates/wickwood/src/hud.rs), [flow.rs](../../../crates/wickwood/src/flow.rs)) and Warren ([look.rs](../../../crates/warren/src/look.rs)) hand-place screen text and read raw button edges; the survival game's [Inventory](../../../crates/survival/src/inventory.rs) has no screen.

## Contract seam

Recorded types and the structural tree live in `game` (the simulation must check actions), in `game::input` and a new module `game::widget` (`game::ui` keeps its current meaning). Layout, theme, strings, drawing, presentation and input resolution live in a new crate `ui` (depends on `game`, `fixed` and `locale`; no GPU types). `render` gains the clip side channel. `runtime`, `web` and `agent` call the `ui` host. The `linterna` facade re-exports both. Signatures omit visibility, derives and bodies; every `game` type here is `Clone + Debug + PartialEq`, and the recorded ones are also `Copy + Eq + Serialize + Deserialize + JsonSchema`.

### Recorded types: `game::input`

```rust
/// A widget's stable name. `of` is FNV-1a 32 over the key's UTF-8 bytes, then the index's four little-endian
/// bytes, with offset basis 0x811C9DC5 and prime 0x01000193. Same value on every platform; usable in consts.
struct WidgetId(pub u32);
impl WidgetId { const fn of(key: &str, index: u32) -> WidgetId; }

/// Up to 23 bytes of UTF-8 that always end on a character boundary.
struct UiText { /* len: u8, bytes: [u8; 23] */ }
impl UiText {
    const CAPACITY: usize = 23;
    fn new(s: &str) -> Option<UiText>;                     // None when longer than 23 bytes
    fn chunks(s: &str) -> impl Iterator<Item = UiText> + '_; // greedy, splitting only between characters; "" gives one empty chunk
    fn as_str(&self) -> &str;
}

enum UiDir { Up, Down, Left, Right }

/// One semantic UI action for one tick. JSON: {"focus": 7}, {"activate": 7}, {"alternate": 7},
/// {"set": [7, 30]}, {"move": [3, 9]}, {"text": [7, "chunk", true]}, "back".
enum UiAction {
    Focus(WidgetId),
    Activate(WidgetId),
    Alternate(WidgetId),
    Set(WidgetId, i32),
    Move { from: WidgetId, to: WidgetId },
    Text { field: WidgetId, chunk: UiText, last: bool },
    Back,
}

struct Inputs {
    // ... players, mouse and aim unchanged ...
    /// The UI action for this tick; omitted from JSON when None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<UiAction>,
}
```

`Inputs` stays `Copy`. `Inputs::clamped` leaves `ui` alone; the tree check (Fixed rule 3) runs in `Session::step` right after clamping.

### Structural tree and state: `game::widget`

```rust
enum Role { Screen, Modal, Row, Column, Grid, Stack, Scroll, Label, Rich, Image, Button, Toggle, Slider,
            Progress, Tabs, List, Slot, TextField, Spacer }
enum Axis { Horizontal, Vertical }
enum Anchor { TopLeft, Top, TopRight, Left, Center, Right, BottomLeft, Bottom, BottomRight }
enum Frame { Screen, Safe, World(WorldPos) }
struct Place { pub frame: Frame, pub anchor: Anchor, pub offset: [i16; 2] }
impl Place {
    fn screen(anchor: Anchor) -> Place; fn safe(anchor: Anchor) -> Place;
    fn world(at: WorldPos, anchor: Anchor) -> Place; fn offset(self, x: i16, y: i16) -> Place;
}
enum Size { Fit, Px(u16), Fill(u8), Percent(u8) }   // Fill weight 1..=255; Percent 1..=100 of the parent's content box
enum Justify { Start, Center, End, SpaceBetween }

/// Text the host resolves; the simulation never formats it.
enum Arg { Int(i64), Text(String), Key(&'static str) }
enum TextRef { Key { key: &'static str, args: Vec<(&'static str, Arg)> }, Raw(String) }
fn t(key: &'static str) -> TextRef;
fn t_args(key: &'static str, args: Vec<(&'static str, Arg)>) -> TextRef;
impl From<String> for TextRef; impl From<&str> for TextRef;   // Raw

/// A control a prompt names: confirm, back, next tab, previous tab, or a game button bit.
enum PromptControl { Confirm, Back, NextTab, PrevTab, Button(u16) }
enum Span { Text { text: TextRef, color: Option<&'static str> }, Icon { sprite: SpriteId, frame: u16 }, Prompt(PromptControl) }

struct SlotContent { pub sprite: SpriteId, pub frame: u16, pub count: u16, pub tags: u32 }
struct SliderRange { pub min: Fx, pub max: Fx, pub step: Fx }

/// One declared widget, as the simulation, the host and tools see it.
struct Widget {
    pub id: Option<WidgetId>, pub key: &'static str, pub role: Role, pub parent: Option<usize>,
    pub label: Option<TextRef>, pub tooltip: Option<TextRef>, pub spans: Vec<Span>,
    pub enabled: bool, pub value: i32,             // toggle 0/1, slider raw Fx, tabs index, progress raw Fx 0..=65536
    pub range: Option<SliderRange>, pub tabs: u16, pub slot: Option<SlotContent>, pub accepts: u32,
    pub alternate: bool, pub max_bytes: u8, pub text: Option<String>, pub selected: bool,
    pub order: Option<u16>, pub nav: [Option<WidgetId>; 4], pub wrap: bool,
    pub place: Option<Place>, pub axis: Axis, pub columns: u16,
    pub width: Size, pub height: Size, pub min: [u16; 2], pub max: [u16; 2],
    pub padding: [u16; 4], pub gap: u16, pub justify: Justify, pub align: Anchor,
    pub class: Option<&'static str>, pub max_lines: u8, pub image: Option<(SpriteId, u16)>,
}

/// Returned by every builder method; modifiers chain on it.
struct Decl<'a> { /* private */ }
impl Decl<'_> {
    fn enabled(&mut self, on: bool) -> &mut Self; fn tooltip(&mut self, t: TextRef) -> &mut Self;
    fn order(&mut self, n: u16) -> &mut Self; fn nav(&mut self, dir: UiDir, to: WidgetId) -> &mut Self;
    fn wrap(&mut self) -> &mut Self; fn class(&mut self, c: &'static str) -> &mut Self;
    fn width(&mut self, s: Size) -> &mut Self; fn height(&mut self, s: Size) -> &mut Self;
    fn min(&mut self, w: u16, h: u16) -> &mut Self; fn max(&mut self, w: u16, h: u16) -> &mut Self;
    fn padding(&mut self, p: [u16; 4]) -> &mut Self; fn gap(&mut self, g: u16) -> &mut Self;
    fn justify(&mut self, j: Justify) -> &mut Self; fn align(&mut self, a: Anchor) -> &mut Self;
    fn max_lines(&mut self, n: u8) -> &mut Self; fn alternate(&mut self) -> &mut Self; fn selected(&mut self, on: bool) -> &mut Self;
}

struct Node<'a> { /* private */ }
impl Node<'_> {
    fn row(&mut self, f: impl FnOnce(&mut Node)) -> Decl<'_>;
    fn column(&mut self, f: impl FnOnce(&mut Node)) -> Decl<'_>;
    fn grid(&mut self, columns: u16, f: impl FnOnce(&mut Node)) -> Decl<'_>;
    fn stack(&mut self, f: impl FnOnce(&mut Node)) -> Decl<'_>;
    fn scroll(&mut self, id: WidgetId, axis: Axis, f: impl FnOnce(&mut Node)) -> Decl<'_>;
    fn list(&mut self, id: WidgetId, f: impl FnOnce(&mut Node)) -> Decl<'_>;   // a vertical scroll whose children are rows
    fn label(&mut self, text: impl Into<TextRef>) -> Decl<'_>;
    fn rich(&mut self, spans: Vec<Span>) -> Decl<'_>;
    fn image(&mut self, sprite: SpriteId, frame: u16) -> Decl<'_>;
    fn spacer(&mut self) -> Decl<'_>;
    fn button(&mut self, id: WidgetId, label: impl Into<TextRef>) -> Decl<'_>;
    fn toggle(&mut self, id: WidgetId, label: impl Into<TextRef>, on: bool) -> Decl<'_>;
    fn slider(&mut self, id: WidgetId, label: impl Into<TextRef>, value: Fx, range: SliderRange) -> Decl<'_>;
    fn progress(&mut self, value: Fx) -> Decl<'_>;                                // clamped to 0..=1
    fn tabs(&mut self, id: WidgetId, labels: &[TextRef], open: u16) -> Decl<'_>;
    fn slot(&mut self, id: WidgetId, content: Option<SlotContent>, accepts: u32) -> Decl<'_>;
    fn text_field(&mut self, id: WidgetId, value: &str, max_bytes: u8) -> Decl<'_>;   // max_bytes 1..=128
}

enum TreeWarning { DuplicateId { id: WidgetId, key: &'static str }, TooMany, TooDeep, BadValue { id: WidgetId, field: &'static str } }
enum Rejection { NoTree, Unknown, Disabled, OutOfScope, WrongRole, BadValue, SameSlot, Empty, NotAccepted }

struct UiTree { /* private */ }
impl UiTree {
    fn of<G: Game>(state: &G::State) -> UiTree;                 // a fresh tree from G::ui
    fn begin(&mut self, state: &UiState);
    fn screen(&mut self, id: WidgetId, place: Place, f: impl FnOnce(&mut Node));
    fn modal(&mut self, id: WidgetId, place: Place, f: impl FnOnce(&mut Node));
    fn capture_navigation(&mut self, on: bool);
    fn is_empty(&self) -> bool;
    fn widgets(&self) -> &[Widget];                             // tree order
    fn get(&self, id: WidgetId) -> Option<&Widget>;
    fn scope(&self) -> Option<WidgetId>;                        // the last declared modal
    fn focus(&self) -> Option<WidgetId>;                        // UiState's focus, repaired by Fixed rule 6
    fn held(&self) -> Option<WidgetId>;
    fn captures_navigation(&self) -> bool;
    fn focus_order(&self) -> Vec<WidgetId>;                     // in scope, enabled, focusable
    fn check(&self, action: UiAction) -> Result<UiAction, Rejection>;
    fn warnings(&self) -> &[TreeWarning];
    fn describe(&self) -> String;                               // one line per widget, stable text
}

/// Engine-owned UI state that a game keeps in its state and hashes.
struct UiState { /* focus: Option<WidgetId>, held: Option<WidgetId>, text: Option<(WidgetId, String)> */ }
impl UiState {
    fn focus(&self) -> Option<WidgetId>; fn held(&self) -> Option<WidgetId>;
    fn apply(&mut self, tree: &UiTree, action: Option<UiAction>, ctx: &mut TickCtx) -> Option<UiEvent>;
    fn hash_into(&self, h: &mut StateHasher);
}
// UiState is Default + Serialize + Deserialize.

enum UiEvent {
    Focused(WidgetId), Activated(WidgetId), Alternate(WidgetId),
    Changed { id: WidgetId, value: i32 },
    Picked(WidgetId), Moved { from: WidgetId, to: WidgetId }, PutDown(WidgetId),
    EditStarted(WidgetId), TextCommitted { id: WidgetId, text: String },
    Back { scope: Option<WidgetId> },
}

/// Builds the tree from the pre-tick state and applies the checked action. The usual call in `tick`.
fn ui_tick<G: Game>(state: &mut G::State, inputs: &Inputs, ctx: &mut TickCtx,
                    ui: impl FnOnce(&mut G::State) -> &mut UiState) -> Option<UiEvent>;
```

### `Game` and `Session` additions

```rust
trait Game {
    // ... existing items unchanged ...
    /// Declares the game's widgets from its state. No layout, no strings formatted, no panics on any state.
    fn ui(_state: &Self::State, _ui: &mut UiTree) {}
}

impl<G: Game> Session<G> {
    /// Why the last step's UI action was dropped, if it was.
    fn ui_rejection(&self) -> Option<Rejection>;
}
```

`Shell<G>` forwards `ui` to the inner game while it plays or replays and declares nothing otherwise (its own menus keep `game::ui`). The agent's `DynSession` gains `ui_tree() -> UiTree` and `ui_rejection()`.

### Host side: crate `ui`

```rust
enum TextScale { P100, P125, P150, P200 }
enum Contrast { Normal, High }
/// Which recorded bits drive the UI, from player one. Defaults: confirm ACTION | START, back BACK, tabs unbound.
struct UiControls { pub confirm: u16, pub back: u16, pub next_tab: u16, pub prev_tab: u16 }
/// The player's labels for each control, from the live bindings, per input kind.
struct PromptTable { /* private */ }
impl PromptTable {
    fn from_bindings(map: &ActionMap, manifest: &ActionManifest, controls: &UiControls) -> PromptTable;
    fn label(&self, control: PromptControl, kind: InputKind) -> &str;   // "Enter", "A", "Tap"
}
struct UiEnv {
    pub platform: Platform, pub text_scale: TextScale, pub contrast: Contrast, pub locale: Locale,
    pub reduce_motion: bool, pub controls: UiControls, pub prompts: PromptTable,
}
impl UiEnv { fn headless() -> UiEnv; }   // default platform, 100%, Normal, "en", motion on, default controls

/// Resolves TextRefs. Never fails; missing keys show "[missing: key]" and are reported.
struct Strings<'a> { /* catalog: Option<&'a Catalog>, locale */ }
impl<'a> Strings<'a> {
    fn new(catalog: Option<&'a Catalog>, locale: &'a Locale) -> Strings<'a>;
    fn text(&self, r: &TextRef) -> String;
    fn missing(&self) -> Vec<String>;
}

struct ThemeError { pub file: String, pub pointer: String, pub line: Option<u32>, pub column: Option<u32>, pub message: String }
// Display: "<file>:<line>:<column>: <pointer>: <message>"
struct Theme { /* private */ }
impl Theme {
    fn default() -> Theme;
    fn from_json(file: &str, json: &str, atlas: Option<&'static Atlas>) -> Result<Theme, ThemeError>;
    fn schema() -> schemars::Schema;
    fn text_px(&self, style: &str, scale: TextScale) -> u16;   // a packed size, Fixed rule 13
}

enum UiWarning {
    Tree(TreeWarning), Overflow { id: Option<WidgetId>, key: &'static str }, MissingKey(String),
    MissingSprite(String), FontSize { wanted: u16, used: u16 }, RtlUnsupported(Locale), LowResolutionText,
}

struct UiRect { pub x: Fx, pub y: Fx, pub w: Fx, pub h: Fx }   // virtual pixels, whole values
struct Hit { pub id: WidgetId, pub rect: UiRect, pub touch_rect: UiRect }
struct Layout { /* private */ }
impl Layout {
    fn rect(&self, id: WidgetId) -> Option<UiRect>;
    fn rect_at(&self, index: usize) -> UiRect;          // by tree index, for unnamed widgets
    fn clip(&self, index: usize) -> Option<UiRect>;    // the scroll viewport containing it
    fn hit(&self, p: Vec2Fx, touch: bool) -> Option<Hit>;
    fn content_size(&self, scroll: WidgetId) -> Option<[Fx; 2]>;
    fn describe(&self) -> String;
}
fn layout(tree: &UiTree, theme: &Theme, env: &UiEnv, strings: &Strings, view: &UiView, camera: Option<&Camera>)
    -> (Layout, Vec<UiWarning>);

enum Ease { Linear, In, Out, InOut, BackOut }
struct Tween { pub duration_ms: u16, pub ease: Ease }
enum UiCue { Hover(WidgetId), DragStart(WidgetId), DropRejected(WidgetId), Scroll(WidgetId) }
/// Host-owned presentation, keyed by widget id. Never serialized into state.
struct UiView { /* hover, pressed, scroll offsets, tweens, drag, edit buffers, tooltip timers */ }
impl UiView {
    fn new() -> UiView;
    fn advance(&mut self, tree: &UiTree, dt_ms: u32, env: &UiEnv);
    fn settled(&self, tree: &UiTree, layout: &Layout) -> UiView;     // what captures draw, Fixed rule 18
    fn scroll(&self, id: WidgetId) -> [Fx; 2];
}
fn draw(tree: &UiTree, layout: &Layout, theme: &Theme, env: &UiEnv, strings: &Strings, view: &UiView, out: &mut DrawList);
fn describe_ui(tree: &UiTree, layout: &Layout, strings: &Strings) -> String;   // the agent's widget query

/// What the input layer saw this tick, in Q16 virtual screen pixels (input contract rule 4).
struct UiPointer { pub pos: Option<Vec2Fx>, pub buttons: u8, pub wheel: i16 }
struct UiTouch { pub id: u64, pub phase: TouchPhase, pub pos: Vec2Fx }
struct Resolver { /* private: queue, press and drag tracking, repeat timers */ }
impl Resolver {
    fn new() -> Resolver;
    /// Resolves one due tick. Sets `inputs.ui`, clears consumed controls (Fixed rule 10), drives `view`.
    fn resolve(&mut self, tree: &UiTree, layout: &Layout, env: &UiEnv, view: &mut UiView,
               pointer: UiPointer, touches: &[UiTouch], text: &[TextEvent], inputs: &mut Inputs) -> Vec<UiCue>;
    /// Agent sugar: resolve a direction from the current focus on `layout`, as a key press would.
    fn navigate(tree: &UiTree, layout: &Layout, dir: UiDir) -> Option<UiAction>;
    fn queued(&self) -> usize;
}
```

### Render, runtime, agent and facade

```rust
// game::draw (render side channel, like materials)
impl DrawList {
    fn push_clipped(&mut self, id: u32, snap: bool, item: DrawItem, clip: ClipRect);   // screen space only
    fn clip(&self, index: usize) -> Option<ClipRect>;
}
struct ClipRect { pub x: i16, pub y: i16, pub w: u16, pub h: u16 }   // virtual pixels

// locale (additive)
impl Catalog { fn lookup(&self, locale: &Locale, key: &str, args: &Args) -> Option<Result<String, FormatError>>; }

// runtime: ui::Host wiring in both runners; theme watch polls like ConfigWatch
struct ThemeWatch { /* private */ }
impl ThemeWatch { fn new(path: PathBuf) -> ThemeWatch; fn poll(&mut self, theme: &mut Theme) -> Option<Result<(), ThemeError>>; }

// linterna
impl<G: Game> Play<G> {
    fn ui_theme(self, path: impl Into<PathBuf>) -> Self;          // watched when the file exists
    fn ui_theme_json(self, json: &'static str) -> Self;            // embedded, for web and iOS
    fn ui_strings(self, catalog: Catalog) -> Self;
    fn ui_controls(self, controls: UiControls) -> Self;
}
// linterna::prelude adds: WidgetId, UiAction, UiTree, UiState, UiEvent, ui_tick, Place, Anchor, Size, t, t_args.
// Everything else is linterna::ui and linterna::game::widget.
```

Agent JSON: `Inputs` objects accept `ui` in the recorded forms above. The agent's input parser also accepts two forms of sugar that it resolves before stepping and never records: a widget named by key, `{"activate": "inventory.slot#3"}` (key, then `#index`, default 0), and `{"navigate": "down"}`, resolved with `Resolver::navigate` on the session's headless layout. A new command `{"command": "ui", "session": "s1"}` returns `describe_ui` for the session's current state laid out with `UiEnv::headless()` or an `env` object (`text_scale`, `contrast`, `locale`, `safe_area`, `last_input`), and the tree's warnings. `step` answers gain `ui_rejected` (tick and reason) when an action was dropped.

## Fixed rules

1. **Boundary.** `Game::ui` reads only the state. The simulation sees UI only through `Inputs::ui`, `UiTree::of` and `UiState`; nothing in layout, theme, strings, environment, presentation or the renderer reaches `tick` or a hash. `Session`, replays, seeking and verification never lay out, never format a string and never read a theme.
2. **Wire form.** `ui` is omitted when `None`, so every existing replay, Shell save and agent input reads and writes unchanged and the replay version stays 1. `UiText` is valid UTF-8 of at most 23 bytes on the wire; a chunk that is not is a parse error (`bad_inputs` for agents). Unknown fields are refused as today.
3. **The check.** `Session::step` clamps, then, when `ui` is `Some`, builds `UiTree::of::<G>(state)` from the pre-tick state and replaces `ui` with `tree.check(action).ok()`, recording the rejection. The recorded input is the checked one. `check` rejects: any action when the tree is empty (`NoTree`); an id not in the tree (`Unknown`); a disabled widget or one inside a disabled container (`Disabled`); a widget outside the scope, which is the last declared modal when there is one, else the whole tree (`OutOfScope`); a role that does not take the action (`WrongRole`, table below); `Move` with `from == to` (`SameSlot`), from an empty slot (`Empty`), or to a slot whose `accepts & from.tags == 0` (`NotAccepted`); `Text` beyond the field (`BadValue` if the field's `max_bytes` is already reached by the pending text). `Set` is canonicalized, never rejected for range: toggles take `value != 0` as 1; sliders clamp to the range and snap to `min + round_half_up((v - min) / step) * step` in `i64`, with a non-positive step or reversed range rejected as `BadValue`; tabs clamp to `0..tabs`. `Back` is accepted whenever the tree is not empty.

   | Role | Focus | Activate | Alternate | Set | Move | Text |
   | --- | --- | --- | --- | --- | --- | --- |
   | Button | yes | yes | if `alternate` | no | no | no |
   | Toggle | yes | yes | no | yes | no | no |
   | Slider | yes | no | no | yes | no | no |
   | Tabs | yes | no | no | yes | no | no |
   | Slot | yes | yes | if `alternate` | no | both ends | no |
   | TextField | yes | yes | no | no | no | yes |
   | Others | no | no | no | no | no | no |
4. **Ids.** `WidgetId::of` is the FNV-1a rule above. Containers and display widgets may be unnamed (`id: None`); they cannot be acted on. A repeated id keeps the first widget; the later one and its children are left out of the tree with `DuplicateId`. Limits: 4096 widgets and depth 32; the excess is left out in tree order with one `TooMany` or `TooDeep`.
5. **Events.** `UiState::apply` turns a checked action into exactly one event and emits one simulation event through `ctx` with the widget id as `id`: `Focus` sets focus (`ui.focus`); `Activate` and `Alternate` also set focus first. Activate on a button gives `Activated` (`ui.activate`); on a toggle `Changed` to the opposite value (`ui.change`); on a slot with nothing held and content gives `Picked` and sets `held` (`ui.pick`), with something held and the target accepting gives `Moved { from: held, to }` and clears `held` (`ui.move`), else is ignored; on a text field `EditStarted`. `Set` gives `Changed` with the canonical value. `Move` gives `Moved` and clears `held`. `Back` with something held clears it and gives `PutDown`; otherwise `Back { scope }` (`ui.back`). `Text` appends the chunk to the pending text for that field (a chunk for a different field, or any other action, discards the pending text first); on `last` it gives `TextCommitted` with the text truncated to `max_bytes` at a character boundary (`ui.text`). Event values: `ui.change` carries the value, every other kind 0.
6. **Focus repair.** In `apply`, before the action, if focus is `None` or names a widget that is no longer focusable in scope, focus becomes the first widget of `focus_order()` when the tree captures navigation or a modal is open, else `None`; `held` is cleared when it no longer names a filled slot. The repair is part of the hash like any state.
7. **Focus order.** Focusable widgets in scope, enabled, sorted by `order` (unset counts as `u16::MAX`), then tree order.
8. **Layout arithmetic.** All layout is integer `Fx` in virtual pixels. Measure, then arrange. Fit sizes are the content plus padding; fixed sizes are exact; percent is `floor(parent_content * p / 100)`; the space left after fixed and fit children is split among fill children by weight with `floor`, the remaining raw units going one each to the first fill children in order; then min and max clamp. Every rectangle's left and top edge is `floor` to a whole virtual pixel and its right and bottom edge likewise, so neighbours share edges with no gap or overlap. Justify and align place children in the leftover space with `floor` halves. A grid's column width is the widest fit width in that column unless the grid's width rule gives it more.
9. **Placement.** A root's frame is the virtual screen `[0, 0, 1280, 720]`, the safe area `SafeArea::rect()`, or a world point projected through the pointer camera (render contract rule 8) and rounded down to a whole virtual pixel. The anchor point of the panel is put on the same anchor point of the frame (a world point is its own anchor for every anchor), then `offset` is added. World-placed panels are then moved the least distance that puts them inside the safe area. Modals draw over everything else in tree order; screens in tree order.
10. **Resolution and consumption.** Per due tick the host builds the tree and layout of the current (pre-tick) state, then: a pointer press on an interactive widget, or anywhere inside a modal's rectangle or the modal's scrim, is consumed, and its mouse button bit is cleared from the recorded `MouseInput` until release; a release over the pressed widget gives `Activate` (or `Alternate` for the right button when allowed); a release elsewhere gives nothing; dragging a slider gives `Set` with the value under the pointer by rule 3's snapping, at most once per tick and only when it changes; a drag from a filled slot (6 virtual pixels for a mouse, a 300 ms hold for touch) shows a ghost and gives one `Move` on release over another slot, nothing elsewhere. Touch hit areas grow to at least 48 by 48 centred on the widget, clipped so they never cover another widget's real rectangle. When the tree captures navigation, player one's axis edges (a change of sign of the recorded axis, with repeats after 18 ticks then every 6 while held), `confirm`, `back`, `next_tab` and `prev_tab` bits drive the UI and are cleared from the recorded `PlayerInput` for that tick; a direction becomes `Focus` by the rule 11 search, confirm becomes `Activate` on the focus, back becomes `Back`, the tab bits become `Set` on the first tabs widget in scope. Hover is never recorded.
11. **Directional search.** From the focused widget's rectangle centre `c`, the candidates are the other focusable widgets in scope whose centre `p` has `d = (p - c) . dir > 0`. Score is `d + 2 * |sideways offset|` in raw `i64`; the lowest wins, ties by focus order. A `nav` override for that direction wins outright when its target is focusable in scope. No candidate: the nearest ancestor marked `wrap` re-runs the search from the opposite edge of its own rectangle; otherwise no action. With no focus, any direction focuses the first of `focus_order()`.
12. **One action per tick.** The resolver keeps a queue of at most 16 actions. Before queueing, a `Focus` replaces a queued `Focus`, and a `Set` replaces a queued `Set` on the same widget; `Text` chunks are queued in order and never merged. Each due tick takes the oldest. When full, new actions are dropped with a `UiCue::DropRejected`. On blur the queue is cleared.
13. **Text sizes.** A theme style names a size in pixels at 100%. The used size is `wanted * scale` (125, 150, 200 percent, `floor`), then the largest packed size of the font at or below it, else its smallest packed size, with one `FontSize` warning when the result differs from the wanted size. Text is measured and wrapped with `game::text::layout`; rich text wraps greedily across spans at spaces, with icons and prompts as unbreakable boxes as tall as the line. A label with `max_lines` ends its last line with "..." (three full stops) cut back to fit; any widget whose content still exceeds its rectangle reports `Overflow` once per id and locale.
14. **Strings.** `Strings::text` uses `Catalog::lookup` along the locale's fallback chain; a missing key gives `[missing: key]` and a `MissingKey` warning once; a format error gives `[error: key]`. For a locale whose `locale::direction` is right to left, layout is left to right with one `RtlUnsupported`.
15. **Theme.** `from_json` validates against the schema with unknown fields refused, resolves every sprite name in the atlas, and checks every colour pair the default and high-contrast sections use for text on its fill (at least 4.5 to 1) and for the focus ring and control edges on their background (at least 3 to 1), by the WCAG relative-luminance formula in `f64`; a failure is a `ThemeError`. At startup a bad theme falls back to `Theme::default()` and reports; `ThemeWatch::poll` replaces the theme only when the new file passes and otherwise keeps the old one and returns the error. A theme change never touches the session.
16. **Not colour only.** In both default themes, each pair of a widget's states (normal and focused, on and off, selected and not, enabled and disabled) draws lists that differ in at least one item's geometry, sprite frame or text, not only in colour.
17. **Drawing.** The UI appends to the game's list after `Game::draw` (or `draw_on`), in `Space::Screen`, layers 100 to 127 (screens 100 to 109, modal scrims 110, modals 111 to 119, tooltips 126, the drag ghost 127), with draw ids from `0xF000_0000` upward in tree order and `snap` set. Items inside a scroll viewport are pushed with `push_clipped` to the viewport's rectangle. An empty tree appends nothing. Every drawing path (the window, the web player, `game-capture`, F9 reports and the agent) appends the UI from the same tree, layout and theme.
18. **Presentation and captures.** `UiView` changes only through `advance` (frame time from the host's clock) and `Resolver::resolve`. Tweens interpolate in `f32` from their trigger; reduce motion ends every tween at once. Captures draw `UiView::settled`: no hover or press, every tween at its end, each scroll offset the nearest that keeps the focused widget fully visible (else 0), no drag ghost, no tooltip; so a capture is a pure function of the state, the environment, the theme and the size.
19. **Clipping.** `DrawList::clip` is screen space only; a world item pushed with a clip ignores it. The renderer converts a clip to output pixels through the letterbox with render rule 5's edge rule and applies it as a scissor to that item; batches split where the clip changes; draw order is unchanged. A list with no clipped items draws exactly as before.
20. **Audio.** Accepted actions emit the simulation events of rule 5. `UiCue`s from the resolver go to the host's audio player by the theme's cue table and never enter `Session::events`.

## Error behavior

| Situation | Result | Report |
| --- | --- | --- |
| Action for an unknown, disabled, out-of-scope or wrong-role widget, or a game with no tree | Dropped before the tick; `None` recorded | `Session::ui_rejection`; agent `ui_rejected` with tick and reason |
| Out-of-range `Set` | Clamped and stepped; the canonical value recorded | None |
| Duplicate id, too many widgets, tree too deep | Later or excess widgets left out | `TreeWarning`, once per id |
| Malformed `ui` JSON, bad UTF-8 or a chunk over 23 bytes | Parse error | `bad_inputs` naming the field |
| Theme file invalid at startup | `Theme::default()` | Once, `file:line:column: pointer: message` |
| Theme file invalid on reload | Previous theme kept | `ThemeWatch::poll` returns the error, printed once per change |
| Sprite missing from the atlas | Flat fill in the style's colour | `MissingSprite`, once |
| Text size not packed | Nearest packed size at or below | `FontSize`, once |
| Missing string key, format error | `[missing: key]`, `[error: key]` | `MissingKey`, once |
| Text overflow | Ellipsis when `max_lines`, else drawn past the box | `Overflow`, once per id and locale |
| Right-to-left locale | Left-to-right layout | `RtlUnsupported`, once |
| Low-resolution HUD with text under 12 px on output | Drawn | `LowResolutionText`, once |
| Resolver queue full | Newest action dropped | `UiCue::DropRejected` |

No path panics on any declared tree, theme text, string or input. Layout and drawing return warnings and never an error.

## Integration and compatibility

- Additive everywhere: `Inputs::ui`, `Game::ui`, `Session::ui_rejection`, `DrawList::push_clipped`, `Catalog::lookup` and the `Play` methods are new; existing games, tests, replays, saves and agent JSON stay valid. Before U-0's first step, grep every `Inputs {` literal in frozen tests; the aim decision recorded that they all use struct update syntax, and U-0 confirms it still holds. A new field on `Inputs` is a minor version bump.
- `game::ui`, `Shell` and the Controls panel keep their current code and hashes. Porting the Shell is a later step with new fixtures (design, open question 3).
- The runners call `UiTree::of`, `layout`, `Resolver::resolve` and `draw` only when the tree is not empty, so a game without UI does no extra work and keeps byte-identical pixels.
- Platform: `UiEnv::platform` is filled from the runner's `Platform` once F-154 to F-157 are merged; before that, lanes use `Platform::default()` from a local stand-in in `ui` that is deleted when the platform API lands.
- Pointer: the resolver takes the input contract's screen-space Q16 pointer and touch contacts. `LiveInput` gains `screen_pointer()` and `touches()` (read-only views of what it already tracks) for the runners.
- Determinism checks: `crates/game`, `crates/render`, `crates/app` and `docs` are on the gate's safe list; `crates/ui`, `runtime`, `agent`, `web` and `linterna` run the determinism check. `crates/ui` is a new workspace member and needs the reviewer's `--allow-new-member` once (U-0).

## Comparison classes

- **Exact:** byte-identical. Required for every CPU output (canonical inputs, tree and layout descriptions, draw lists, hashes, events, warnings, `describe_ui`) and for same-adapter captures (repeated captures, capture against the window path, empty tree against the parent's pixels, clipped against unclipped outside the clip).
- **Structural:** two draw lists with the same items, spaces, layers, clips and order after removing colour fields. Used by rule 16 (it must fail) and by the text-scale checks.
- **Near** and **Filtered:** as in the render contract, for goldens across adapters (Metal on this Mac, lavapipe on the Linux gate). UI goldens are Near.

## Conformance gate

Classes: **CPU** needs no adapter and runs everywhere, including the cloud gate. **SW** needs a GPU adapter and runs headless on the Linux gate through lavapipe (and locally on Metal), with checked-in goldens. **Local** needs real hardware or a browser and runs on this Mac only, headless, with no windows or simulators. Each test lands in a new file in the lane named, red first, and is frozen from then on. A fixture game, `crates/ui/tests/support` (a title menu, a tactics action menu, a settings screen with toggle, slider and tabs, a 6 by 4 inventory with drag and drop, a modal confirm dialog and a name field), is the harness for most tests.

| # | Test | Asserts | Class | Lands with |
| --- | --- | --- | --- | --- |
| 1 | `ui_actions_round_trip_and_stay_optional` | Every `UiAction` form in JSON both ways; `ui` omitted when `None`; frozen replays, Shell saves and agent inputs read and write byte-identically; `Inputs` is `Copy`; `UiText::chunks` splits only between characters, at 23 bytes, and refuses bad UTF-8 | CPU, Exact | U-0 |
| 2 | `widget_ids_are_fixed_names` | `WidgetId::of` against vectors computed independently; const evaluation; same values on the Mac and Linux | CPU, Exact | U-0 |
| 3 | `trees_build_from_state_alone` | `UiTree::of` twice gives equal trees and `describe` text; duplicate ids, too many widgets and depth beyond 32 drop in tree order with one warning each | CPU, Exact | U-0 |
| 4 | `session_drops_actions_the_tree_rejects` | Each rejection of rule 3 and the role table; `Set` canonicalization at edges (half steps, reversed ranges, tabs past the end); the recorded input is the checked one; `ui_rejection` | CPU, Exact | U-0 |
| 5 | `ui_state_turns_actions_into_events` | Every row of rule 5, including pick, move, put down, text chunks assembled, interrupted and truncated at a character boundary, and the simulation events emitted | CPU, Exact | U-0 |
| 6 | `focus_repairs_deterministically` | Focus and held repair of rule 6 when widgets vanish, are disabled or a modal opens and closes; focus order of rule 7 | CPU, Exact | U-0 |
| 7 | `menus_replay_seek_fork_and_verify` | The fixture game driven through every screen: a saved replay verifies, seeking into a modal and stepping on matches, a fork diverges only after its own actions | CPU, Exact | U-0 |
| 8 | `games_without_ui_are_unchanged` | Every registered game: hashes, events, replays and draw lists identical to the parent; `ui` actions sent to them are rejected as `NoTree` | CPU, Exact | U-0 |
| 9 | `presentation_never_reaches_the_hash` | The same recorded actions under different `UiEnv`s (text scale, contrast, locale, safe area, input kind), themes and `UiView` states give identical hashes and events | CPU, Exact | U-0 (extended by U-4 in a new file) |
| 10 | `rows_columns_and_grids_split_space_exactly` | Fit, fixed, fill and percent; remainders to the first fill children; min and max; padding and gaps; justify and align; neighbours share edges | CPU, Exact | U-1 |
| 11 | `anchors_follow_screen_safe_area_and_world` | Nine anchors on each frame; safe areas of the iOS fixtures; world points through a camera and clamped into the safe area; offsets | CPU, Exact | U-1 |
| 12 | `text_measures_wraps_and_ellipsizes` | Labels against `game::text::layout`; `max_lines` with the ellipsis; overflow warnings once per id and locale | CPU, Exact | U-1 |
| 13 | `rich_text_wraps_across_spans` | Breaks between spans, icons and prompts as unbreakable boxes, colour roles kept per glyph run | CPU, Exact | U-1 |
| 14 | `scroll_extents_and_visible_rows` | Content sizes, viewport clips, which rows are visible at given offsets, and the room an overflowing area reserves for its bar (2026-12-10, owner-approved) | CPU, Exact | U-1 |
| 15 | `layouts_describe_stably` | `Layout::describe` and `describe_ui` text for every fixture screen | CPU, Exact | U-1 |
| 16 | `text_scale_grows_layout_without_overlap` | Each fixture screen at 100, 125, 150 and 200 percent: no two siblings overlap, everything stays in the safe area or scrolls, rule 13's size choice and warnings | CPU, Exact | U-2 |
| 17 | `pseudo_locale_fits_or_warns` | Every fixture string lengthened by 40%: the sample screens report no overflow, a deliberately narrow fixture reports exactly its overflow; missing keys and right-to-left warnings | CPU, Exact | U-2 |
| 18 | `themes_parse_validate_and_fall_back` | The schema; unknown fields, bad colours, missing sprites and contrast failures as `ThemeError` with file, pointer, line and column; startup fallback to the default | CPU, Exact | U-2 |
| 19 | `theme_reload_keeps_the_last_good_theme` | `ThemeWatch` on a temporary folder: a valid edit replaces, an invalid one keeps the old theme, a deletion keeps it; the session's tick and hash are unchanged | CPU | U-2 |
| 20 | `default_themes_meet_contrast_ratios` | Rule 15's ratios for every text, ring and edge pair in both default themes | CPU, Exact | U-2 |
| 21 | `states_differ_by_more_than_colour` | Rule 16 for every widget and state pair in both default themes (Structural must differ) | CPU | U-3 |
| 22 | `widgets_draw_to_stable_lists` | Draw lists of every widget in every state: ids, layers, spaces, snap and clips per rule 17 | CPU, Exact | U-3 |
| 23 | `empty_tree_draws_the_parent_pixels` | Every registered game's capture with the UI path on equals the parent's, byte for byte, on one adapter | SW, Exact | U-3 |
| 24 | `clips_cut_scrolled_lists_exactly` | Pixels outside each clip untouched, partial rows cut at the clip edge at 1280 by 720 and 1366 by 768; a list without clips draws as before | SW, Exact | U-3 (clip step) |
| 25 | `ui_screens_match_goldens` | Every fixture screen at 1280 by 720 and 640 by 360, default and high contrast, 100 and 200 percent | SW, Near | U-3 |
| 26 | `prompts_follow_bindings_and_input_kind` | `PromptTable` labels for keyboard, controller and touch from default and rebound maps; prompt spans in rich text change with `last_input` and nothing else changes | CPU, Exact | U-3 |
| 27 | `pointer_resolves_to_semantic_actions` | Click, press-and-leave, right click on alternate widgets, overlaps (topmost wins), the letterbox bars, modals blocking what is under them, consumed mouse bits until release | CPU, Exact | U-4 |
| 28 | `touch_targets_tap_hold_and_drag` | 48-pixel hit areas clipped from neighbours, tap, 300 ms hold for drag and tooltip, cancellation | CPU, Exact | U-4 |
| 29 | `drag_and_drop_records_one_move` | Mouse and touch drags record exactly one `Move` on a valid drop and nothing otherwise; the gamepad pick, move and put down; the same final state each way | CPU, Exact | U-4 |
| 30 | `directional_navigation_follows_the_fixed_search` | Rule 11 on the tactics, settings and inventory fixtures, overrides, wrap, modal trap, repeat timing | CPU, Exact | U-4 |
| 31 | `navigation_uses_the_players_bindings` | Rebinding confirm, back and directions changes UI navigation; consumed axes and bits are cleared only when the tree captures navigation | CPU, Exact | U-4 |
| 32 | `one_action_per_tick_with_a_fixed_queue` | Rule 12's merging, ordering, limit and blur; catch-up ticks drain one each; a queued action for a closed screen is rejected | CPU, Exact | U-4 |
| 33 | `text_fields_commit_in_chunks` | IME composition never recorded; a commit of 128 bytes in six chunks; physical keys consumed by the field never become buttons or axes | CPU, Exact | U-4 |
| 34 | `every_host_records_the_same_actions` | One scripted device trace through the desktop and web event paths and the agent's sugar gives identical recorded `Inputs` | CPU, Exact | U-4 |
| 35 | `tweens_follow_presentation_time_only` | Easing values at fixed times, reduce motion, appear and disappear on tree changes, no effect on hashes | CPU | U-5 |
| 36 | `captures_draw_settled_presentation` | Captures after hover, mid-tween, mid-drag and scrolled away are identical to a fresh capture; the focused row is visible | SW, Exact | U-5 |
| 37 | `presentation_cues_never_enter_events` | Hover, drag and drop-rejected cues reach a test audio sink and never `Session::events`; accepted actions emit rule 5's events | CPU, Exact | U-5 |
| 38 | `agents_list_and_drive_widgets` | The `ui` command's text with default and custom environments; `step` with recorded forms, key names and `navigate`; `ui_rejected`; save then verify | CPU, Exact | U-6 |
| 39 | `bug_reports_reproduce_the_menu` | An F9 report taken in an open modal with a slot held reproduces the `UiState` and hash when its replay is loaded | CPU | U-6 |
| 40 | `existing_games_build_and_pass_unchanged` | Starter, samples, Wickwood, Warren, Survival and Pong build and pass with no source change; the new prelude names do not collide | CPU | U-0, rerun by every lane |
| 41 | `ui_frame_budget_benchmark` | Headless tree, check, layout and draw timings for the fixture inventory at 500 widgets; reports, then budgets frozen as limits | Local, report only until frozen | U-6 |
| 42 | `web_build_resolves_like_desktop` | The web build in headless Chrome: a scripted touch and keyboard trace records the same `Inputs` as test 34 | Local | U-6 |

## Build lanes and landing order

Steps keep the 300-line limit on non-test Rust and WGSL. Every behaviour starts with a new test file seen red. The reviewer approves the new workspace member `ui` with `--allow-new-member` in U-0's first step; no new third-party crate is needed.

| Lane | Commit slices, in order | Steps | Can start after |
| --- | --- | --- | --- |
| U-0 Contract and harness | `WidgetId`, `UiText`, `UiAction` and `Inputs::ui` with serde and schema, and the `ui` crate skeleton; `game::widget` builder and `Widget` (structure only); `describe`, limits and warnings; `check` and the role table; `Game::ui`, `Session` check and `ui_rejection`, `Shell` and `DynSession` forwarding; `UiState::apply`, repair and `ui_tick`; the fixture game and facade names. Tests 1 to 9 and 40. | 7 | Owner sign-off on this contract |
| U-1 Layout (CPU) | Measure and arrange for rows and columns; grids, stacks and percent; placement and safe area; world anchors through the camera; text and rich text measurement and wrapping; scroll extents, visible rows and `describe`. Tests 10 to 15. | 6 | U-0's builder step |
| U-2 Theme, text sizes and strings | Theme schema, parsing and the default theme; states, classes, high contrast and the contrast check; the font size ladder (the packer's sizes and rule 13); `Catalog::lookup`, `Strings`, missing keys and right-to-left; `ThemeWatch`. Tests 16 to 20. | 5 | U-0; text scale tests need U-1's text step |
| U-3 Drawing and clips | Draw core: ids, layers, panels and nine-slices; label, rich text, image, button, toggle and progress; slider, tabs, list and slot; modal scrim, tooltip, focus ring and prompts; `DrawList::push_clipped` and its legacy path; the scissor in the composer. Tests 21 to 26. | 7 | U-1 and U-2's theme step; the clip scissor step after R-2's composer step |
| U-4 Input resolution | Pointer press, release and consumption; touch hit areas, hold and tooltips; slider drag and drag and drop; directional search, order and repeat; bindings, consumption of navigation and tabs; queue, merging and catch-up; text field capture and chunking. Tests 27 to 34. | 7 | U-1; the platform API merged (F-154 to F-157) for `InputKind` and `SafeArea` |
| U-5 Presentation | `UiView` hover, press and scroll with focus kept visible; tweens and easing, reduce motion, appear and disappear; settled captures; presentation cues to audio. Tests 35 to 37. | 4 | U-3 and U-4's pointer step |
| U-6 Integration | Desktop runner wiring and `Play` methods; web player wiring; `game-capture`, F9 reports and capture parity; the agent's `ui` command, step sugar and `ui_rejected`; `AGENT-INTERFACE.md` and a guide section; a sample with a tactics action menu, unit panel and confirm dialog; the sample's inventory with drag and drop; the headless benchmark. Tests 38, 39, 41 and 42. | 8 | U-3, U-4 and U-5 for the runners; the agent steps need only U-1 and U-4 |

About 44 steps. After U-0, U-1 and U-2 run in parallel; U-3 and U-4 follow U-1 in parallel; U-5 and U-6 close it out. The critical path is U-0, U-1, U-4, U-6 (28 steps), so U-1 gets the strongest implementer. Porting Wickwood's cards and prompts, the survival game's inventory screen and the tactics RPG's screens are game work that follows U-6, not part of this contract; Wickwood's prompts are the first adopter of `PromptTable`.

## Rust dependencies

- None new. Layout is written in fixed point against `game::text`; JSON and schemas use the existing `serde_json` and `schemars`; contrast math is plain `f64` in the theme check.
- Considered and not taken: `taffy` (flexbox and grid layout, float-based, more than rows, columns and grids need), `egui` and `iced` (own their input and rendering), and any IME or text-editing crate (the input contract's host text path already covers single-line fields).

## Decisions

The determinism boundary was decided by the owner on 2026-12-07, as recorded at the top of this contract. The owner approved this contract on 2026-12-07 with the recommended answer to all eleven open questions in the design, so the contract stands as written.

## Clarifications (2026-12-07, after U-0)

The coordinator approved these after U-0 landed. They settle what the contract left open, and the numbers below are now frozen: layout, describe and golden tests depend on them, so changing one is a contract change.

### Default theme metrics

All values are virtual pixels at 100% text scale on the 1280 by 720 virtual screen. They are chosen so the default text is at least 12 output pixels at a 640 by 360 output (half scale) and about 13 points on a phone held sideways.

- **Text styles.** `small` 20, `body` 24, `heading` 32, `title` 48. A label, rich text, button, toggle, slider label, tabs and text field use `body`; tooltips and slot counts use `small`. A widget whose class names a text style (`small`, `body`, `heading`, `title`) uses that style instead. Rule 13 picks the packed size.
- **Packed sizes.** The default font (Atkinson Hyperlegible) is packed at 12, 16, 20, 24, 32, 40, 48 and 64 px in an atlas 1024 wide, well inside 2048 by 2048.
- **Containers.** Screens, modals, rows, columns, grids, stacks, scrolls and lists take their padding and gap only from the widget (`padding`, `gap`, default 0). The theme never adds space to a container, so container arithmetic does not depend on the theme; the one fixed exception is the scroll bar below. Scroll bars are 6 wide (`ui::SCROLL_BAR`). Changed 2026-12-10, owner-approved (this replaces "drawn over the content inside the viewport's edge, and take no layout space"): a scroll area or list reserves its bar's room in layout, but only when its content overflows and it can scroll. Its content box (inside its padding) loses 6 across its axis, so an overflowing list's rows are 6 narrower, and the bar is drawn in that reserved column (or row, for a horizontal scroll) at the content box's far edge, inside the viewport's clip; a list whose content fits reserves nothing and its rows take the full width. Overflow is decided once, in a single pass with no feedback: the children's lengths along the axis are measured at the full width, and if they exceed the viewport the narrower content box is used whatever the children measure at it (a vertical area measures its children again at the narrower width, which can only make them longer). A horizontal scroll whose content is wider than it fits the bar into its own fit height, so its tiles keep their height.
- **Leaf controls.** Fit size is the content plus the theme padding, plus the widget's own `padding` on top, then the minimum. Theme padding is top, right, bottom, left.

| Role | Content | Theme padding | Minimum (w by h) |
| --- | --- | --- | --- |
| Label, rich text | The text, wrapped to the width it is given | 0 | none |
| Image | The sprite's frame size | 0 | none |
| Button | The label | 12, 24, 12, 24 | 96 by 48 |
| Toggle | A 32 by 32 box, a gap of 12, then the label | 8, 8, 8, 8 | 0 by 48 |
| Slider | The label above a 240 by 32 track row, with a gap of 8 | 8, 8, 8, 8 | 0 by 48 |
| Progress | 200 by 16 | 0 | none |
| Tabs | Each tab's label with 10, 20, 10, 20 around it, tabs 4 apart, and a 4 high selection bar under them | 0 | each tab 0 by 48 |
| Slot | 64 by 64, the sprite drawn at the largest whole multiple that fits | 0 | none |
| Text field | 320 wide, one `body` line tall | 12, 12, 12, 12 | 0 by 48 |
| Spacer | Nothing | 0 | none |

- **Rich text.** An icon span is a square as tall as the line. A prompt span is its label in `small`, boxed with 0, 8, 0, 8 around it, as tall as the line. Both are unbreakable.
- **Not layout.** The focus ring is 3 wide, drawn outside the widget's rectangle. A tooltip is `small` text with 8, 12, 8, 12 around it, at most 360 wide, placed 8 below its widget and moved into the safe area. The modal scrim covers the whole virtual screen. None of these take layout space.

### Host types

- **`UiEnv` and `UiView`.** Both are small structs that later lanes only add to. Tests build them from `UiEnv::headless()` and `UiView::new()`, with struct update syntax (`..`) when they change a field, so added fields never break a frozen test.
- **Safe area.** Until the iOS platform API merges, `UiEnv` has no `platform` or `prompts` field. The safe area is a plain inset in virtual pixels: `UiEnv::safe_area: Insets { top, right, bottom, left }`, zero by default. The safe-area fixtures of test 11 are defined in the test.
- **`PromptTable`.** It stays in crate `ui` as plain data: a control or action name maps to its prompt label per input kind. Its builder from `ActionMap` and `ActionManifest` lives on the host side (runtime or app), so `ui` never depends on runtime. `ActionMap` stays where it is.
- **World anchors.** `layout` takes the pointer camera as `Option<&View>` (the `game::View` the pointer camera was built from). A world point maps to the virtual screen in fixed point: x is `640 + dx * 360 / half_height` and y is `360 - dy * 360 / half_height`, where `dx` and `dy` are the point's offset from the view's centre, each floored to a whole virtual pixel. With no view, a world-anchored panel is placed against the screen frame.

### Landing order

U-2's theme step and its `Catalog::lookup` and `Strings` step land before U-1's text steps. U-1's container and placement steps do not need them. Test 9 lands as a coverage-only commit after U-2.

### Rulings on U-0 questions

1. Not every frozen `Inputs` literal used `..`: `crates/runtime/tests/input_coordinator_contract.rs` needed a protected edit adding `ui: None`.
2. `Widget::key` is the label's string key when the label is a `TextRef::Key`, else empty.
3. A slider value snapped by rule 3 that lands past `max` steps back by one `step`, so it never exceeds the range.
4. Rule 5's unnamed simulation event kinds are `ui.alternate` (Alternate), `ui.edit` (EditStarted) and `ui.put_down` (PutDown). `ui.move` carries the target slot's id. An activation rule 5 ignores gives no event but still sets focus.
5. Under rule 3, a `Text` chunk is rejected once the pending text has reached `max_bytes`. So the host side (the resolver, U-4) cuts committed text to the field's `max_bytes` at a character boundary before chunking. Rule 5's truncation still applies to a final chunk that crosses the limit.
7. Test 40's new-names check is `crates/linterna/tests/ui_names_do_not_collide.rs`. The render lane's existing `existing_games_build_and_pass_unchanged` is rerun unchanged.

### Rulings after U-1 and U-2

The coordinator accepted these as U1-4 to U1-8 implement them. U-3 and U-4 build against them.

1. **Laid-out text is public.** `Layout::text(index)` returns a `TextBox` with the packed size, the lines (tabs have one line per tab) and, for rich text, its `Run`s: each run's line, offset from the content's left edge and width in raw units, and a `RunKind` (text with its colour role, an icon, or a prompt with its label). `ELLIPSIS` ("...") and `headless_prompt` are public too. Drawing uses these rather than laying text out again.
2. **Headless prompt labels.** Until U-3's `PromptTable`, a prompt shows `headless_prompt`: Enter for confirm, Esc for back, E for next tab, Q for previous tab, the name of a `game::buttons` bit ("Action", "Start", "Back", "Secondary", "Run", "Interact", "Sleep"), else "Button N". U-3 replaces it with the player's bindings.
3. **Text sizes round up.** Text widths and heights round up to a whole virtual pixel before rule 8's floored edges, so an edge never cuts a fraction off a glyph. Rich text widths are sums of glyph advances, spaces included.
4. **Overflow.** Within one layout `Overflow` is reported once per id and key; unnamed widgets share `(None, "")` and so share one warning. Once per locale across frames is the host's to keep, since layout is a pure function. A text widget overflows when its text is wider or taller than its content box; a row or column overflows when its children and gaps exceed its length, or a child is larger than it across its axis. A scroll area's content always fits its own length. A text field's 320 is a fit width, so a field never overflows on width: its text scrolls inside.
5. **`FontSize` names the scaled size.** `wanted` is the style's size after the text scale (body at 125% gives `FontSize { wanted: 30, used: 24 }`), reported once per wanted size in a layout.
6. **The fixture's 200% tabs overflow stays.** At 200% the settings tabs report `Overflow` because three 48 px labels are wider than the fixture's 480-wide panel. Test 16 expects exactly this warning, as a check that warnings work.
7. **Rich text breaks only at spaces.** An icon or prompt with no space beside it stays on the line with its neighbouring word; a group wider than the line takes a line of its own and overflows. `max_lines` with the ellipsis applies to every text widget's main text, not only labels.
8. **Left for U-4.** `Layout::hit` (pointer and touch hit testing with rule 10's touch areas) and the input-kind part of test 9 land with U-4.

## Amendment (E5, 2026-12-12): the game's screen

The [portrait screen contract](2026-12-12-portrait-screen-contract.md) lets a game choose its virtual screen with `Game::SCREEN`. For this contract it changes four things, and none of them changes anything for a game on `Screen::LANDSCAPE` (the default): `UiEnv` gains `screen: Screen` (`headless()` gives `LANDSCAPE`); rule 9's virtual screen `[0, 0, 1280, 720]` and the world mapping's 640, 360 and 360 become the screen's size, half its size and half its height; rule 10's 48 by 48 touch area becomes `env.screen.touch_target` square; and rule 17's scrim covers the game's screen. Runners, captures and the agent fill `env.screen` from `G::SCREEN`.
