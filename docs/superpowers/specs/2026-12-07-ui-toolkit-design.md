# UI toolkit: design

Task U-1. Design only; the contract is [2026-12-07-ui-toolkit-contract.md](2026-12-07-ui-toolkit-contract.md).

## What games get

Today every game hand-rolls its screens. Wickwood's [hud.rs](../../../crates/wickwood/src/hud.rs) places each line of text at fixed coordinates, draws a see-through band behind its cards and spells out "Press Space or Enter"; its [flow.rs](../../../crates/wickwood/src/flow.rs) keeps the screen in a `Mode` and reads raw button edges. Warren's [look.rs](../../../crates/warren/src/look.rs) draws three numbers in screen space. The survival game has an `Inventory` with six slots and a selected index but no screen for it. The engine's own [game::ui](../../../crates/game/src/ui.rs) is a small immediate-mode set (button, slider, list, panel) used by the [Shell](../../../crates/game/src/shell.rs) menus: it hit-tests the recorded mouse inside `tick`, so its layout has to be fixed in virtual pixels, and it has no layout, theming, localization, scrolling, drag and drop or text entry.

This design adds a UI toolkit that 2D games of every kind can build menus, HUDs and inventories with. The first heavy user is a turn-based tactics RPG (action menus beside a unit, unit panels, a turn order bar, confirmation dialogs, long item lists); the second is the survival game's inventory (a grid of slots with drag and drop, tooltips, a gamepad pick-and-place). It covers:

1. **Layout.** Rows, columns and grids that size to their content, panels anchored to the screen, to the safe area or to a point in the world, padding and gaps, fill weights, minimum and maximum sizes, all in the 1280 by 720 virtual screen that already scales with the 16:9 letterbox.
2. **Widgets.** Label, rich text (coloured spans, inline icons and input prompts), image, button, toggle, slider, progress bar, tabs, scrolling list with clipping, grid of slots with drag and drop, tooltip, modal dialog, and a single-line text field.
3. **Focus and navigation** that work the same with mouse, touch, keyboard and gamepad: an explicit focus order, geometric directional navigation with per-widget overrides, focus trapped in modals, and prompts that follow the kind of input the player used last.
4. **Theming** from a data file (colours, text sizes, spacing, nine-slice sprites per widget and state), reloaded while the game runs, with a high-contrast variant.
5. **Localization** through `crates/locale`: labels are string keys with arguments, layout grows to fit longer translations, and overflow is reported. Right-to-left is out of scope and reported, not silently wrong.
6. **Accessibility basics:** text scale up to 200%, a high-contrast theme, a focus ring that is a shape and not only a colour, state shown by shape or text as well as colour, large touch targets, and a reduce-motion setting.
7. **Animation** of widgets with tweens (appear, disappear, focus, press, value change) and **audio hooks** for hover, focus, click, change and error.

A game that does not declare any UI is unchanged: same hashes, same replays, same pixels.

## The determinism boundary (owner's decision)

This was the key question, and the owner decided it on 2026-12-07: **a split**. The design below follows that decision; the alternatives are recorded under Alternatives considered.

- **UI state that matters to play lives in the deterministic simulation** and changes only through recorded inputs. That is which screen or menu is open, the focused widget, selections, slider and toggle values, the open tab, a slot picked up with the gamepad, committed text, and inventory contents and moves. Replays, F9 bug reports, seeking, forks and agent sessions reproduce menus exactly, tick for tick.
- **Layout and hit-testing are not in the simulation.** They depend on the font sizes the player chose, the locale, the screen's safe area and the theme, all of which differ per device and per player. So pointer and touch are resolved at the input layer, before the tick, into **semantic UI actions**: focus widget X, activate X, use X's alternate action, set X to v, move slot A to slot B, commit text to field X, go back. Keyboard and gamepad navigation are resolved the same way: "down" becomes "focus the widget below", measured on the device's own layout. These actions are what get recorded.
- **Pure presentation stays outside the simulation:** hover glow, pressed visuals, tweens, scroll position and its animation, the drag ghost under a finger, tooltip timers, the text being edited before it is committed (and the IME composition), and the colours and sizes the theme picks.
- **Agents drive menus through the same semantic actions** via the MCP tools, plus a new query that lists the current widgets with their ids, roles, labels, values and state, and the rectangle each one has in a headless layout.

### How the pieces fit

The game declares its UI as a pure function of its state, `Game::ui(state, tree)`. The tree holds structure only: widget ids, roles, string keys, current values, enabled flags, focus order and layout hints. It never contains a pixel position, so building it needs no fonts, no screen and no device. The same function runs in three places:

1. **In `Session::step`, before the tick**, to check the recorded action against the tree of the current state. An action naming a widget that is not there, is disabled, is outside the open modal or has the wrong role is dropped, and the dropped form is what is recorded. Every caller (live play, agents, replay verification) goes through the same check, so the simulation only ever sees actions that made sense in that state.
2. **In the game's `tick`**, where a small engine helper turns the checked action into a `UiEvent` (activated, changed to a value, moved, text committed, back) and updates the engine-owned `UiState` (focus, the picked-up slot, a text commit in progress) that the game keeps in its state and hashes. The game owns every value: a slider's number lives where the game already keeps it, and the event says what to change.
3. **In the host, every frame**, where the `ui` crate lays the tree out with the device's environment (theme, text scale, locale, safe area, input kind), draws it into the screen draw list, and resolves the next tick's pointer, touch, keyboard and gamepad input into at most one semantic action.

A press on a button on a phone and an agent's `{"activate": "menu.play"}` produce the same recorded input, the same hash and the same events.

### Why the split and not the alternatives

- **Everything in the simulation** (today's `game::ui`, which hit-tests inside `tick`) makes layout part of the game's hash. Then a player's text-scale setting, a German translation or an iPhone's notch would change what a click hits and break replays across devices, and the layout code (text measurement, wrapping, anchoring) would have to be hashed and frozen. It also forces hit-testing to run on the state's tick rather than on what the player saw.
- **Everything in presentation** (an outside menu layer that calls the game) cannot be replayed or driven by agents, breaks bug reports for anything that happens in a menu, and would make rollback lose menu choices. The owner rejected it because agents must be able to drive menu state for testing.
- **The split** keeps the recorded stream small and meaningful (one action names a widget), makes recordings independent of devices and settings, and leaves the parts that need floats, wall-clock time and per-device fonts where floats and wall-clock time are already allowed.

### Replays, bug reports, rollback and agents

- **Replays and seeking** need nothing new: the actions are part of `Inputs`, and `UiState` is part of the game's state. A replay made on a phone at 200% text in Portuguese verifies on the Linux gate in English.
- **Bug reports** (F9) record the run's inputs and so reproduce the menu, the focus and the selections exactly. They do not reproduce presentation (hover, scroll position, a tween halfway through); the report's screenshot still shows what the player saw, and its README says so.
- **Rollback** later re-simulates from recorded inputs, which now include menu choices, and rewinds `UiState` with the rest of the state. Presentation keyed by widget id simply follows the corrected tree.
- **Agents** get a `ui` command that lists the widgets of a session's current state, laid out headlessly with a chosen environment, and `step` accepts UI actions per tick. For convenience the agent may name widgets by key (`"inventory.slot#3"`) and may send `{"navigate": "down"}`; the agent host resolves both against its headless layout before stepping, exactly as a device host would, and only the resolved action is recorded.

### Hit-testing in fixed point

Layout and hit-testing are integer arithmetic on `Fx` virtual pixels, the same units `Space::Screen` and the input contract's pointer conversion (rule 4) already use, and text is measured with the engine's fixed-point text metrics ([game::text](../../../crates/game/src/text.rs)). Hit-testing does not have to be deterministic, because only its result is recorded, but fixed point makes it exact on every platform anyway. A test, an agent and a phone with the same environment get the same rectangles to the raw unit, so a recorded failure can be explained by re-running the layout, and layout tests compare exact text. Floats appear only in the renderer, as today.

### One action per tick

`Inputs` is `Copy`, and existing code copies it freely (`state.previous = *inputs` in the Shell, recorded logs, agent buffers). To stay additive, the new field is `ui: Option<UiAction>` with a `Copy` action: one semantic action per tick. At 60 ticks per second a person never produces more than one meaningful UI action per tick; the host queues extras for the following ticks and merges what can be merged (a second focus replaces the first; a slider drag keeps only its latest value). Committed text, which is not `Copy`, travels in chunks of up to 23 bytes over consecutive ticks and is assembled in `UiState`; a field holds at most 128 bytes, so a full commit takes at most six ticks. Open question 1 asks the owner to confirm this over a `Vec` of actions.

### Controls the UI consumes

When a press lands on an interactive widget, or anywhere inside a modal, the input layer clears that mouse button from the recorded `MouseInput` until it is released, so a click on "End turn" is not also a click on the map. When the tree says it captures navigation (a menu screen or any modal), the directional edges and the confirm and back buttons player one used for the UI are cleared from the recorded `PlayerInput` for that tick, so confirming "Attack" is not also a jump. Games that draw a HUD without capturing navigation keep every input. Open question 2.

## Immediate declaration, retained presentation

The tree is **rebuilt from state every frame and every checked tick**, like `Game::draw`. There is no widget object for a game to keep in sync with its state, nothing to serialize and no ownership puzzle: the game's state is the single source of truth, and the tree is a view of it. The engine **retains presentation** (hover, scroll offsets, tween progress, a drag in flight, an edit buffer) in a host-owned `UiView`, keyed by stable widget ids, and compares one frame's tree with the last to start appear and disappear tweens.

Alternatives considered: a **retained widget tree** that the game mutates (the usual desktop toolkit) duplicates state between the game and the widgets, and every mutation would have to be a recorded input or it would escape the simulation. **Classic immediate mode** with interaction returned from the declaration call (egui, Dear ImGui, today's `game::ui`) needs the layout inside the call that decides the interaction, which is exactly the coupling the owner's decision removes; it also makes the game declare everything twice, once in `tick` and once in `draw`, which today's `Shell` does. The declarative tree with retained presentation is what Bevy's and Godot's newer UI approaches converge on, and here it costs nothing extra because games already rebuild their draw lists every frame.

## How a game declares UI

**A Rust builder in `Game::ui`, plus a theme data file.** Ids are names: `WidgetId::of("menu.attack", 0)` is a 32-bit FNV-1a hash of the key and an index, the same on every platform, and the tree keeps the key, so tools and agents see readable names. Two widgets with the same id in one tree is a reported mistake (the second is dropped), not undefined behaviour.

```rust
const ATTACK: WidgetId = WidgetId::of("action.attack", 0);
const WAIT: WidgetId = WidgetId::of("action.wait", 0);
fn slot(i: u32) -> WidgetId { WidgetId::of("inventory.slot", i) }

impl Game for Tactics {
    // ... init, tick, hash, draw, view as before ...
    fn ui(state: &State, ui: &mut UiTree) {
        ui.begin(&state.ui);
        if let Some(unit) = state.selected_unit() {
            ui.screen(WidgetId::of("action", 0), Place::world(unit.pos, Anchor::Left).offset(24, 0), |n| {
                n.column(|n| {
                    n.button(ATTACK, t("action.attack")).enabled(unit.can_attack());
                    n.button(WAIT, t("action.wait"));
                }).class("menu");
            });
            ui.capture_navigation(true);
        }
        if state.bag_open {
            ui.modal(WidgetId::of("bag", 0), Place::screen(Anchor::Center), |n| {
                n.grid(6, |n| {
                    for (i, item) in state.bag.slots().iter().enumerate() {
                        n.slot(slot(i as u32), item.map(|it| it.slot_content()), ANY_ITEM)
                            .tooltip(item.map_or(t("bag.empty"), |it| it.name_key()));
                    }
                });
            });
        }
    }
}
```

In `tick`, the game turns the checked action into an event:

```rust
fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
    match ui_tick::<Tactics>(state, inputs, ctx, |s| &mut s.ui) {
        Some(UiEvent::Activated(ATTACK)) => state.begin_targeting(),
        Some(UiEvent::Activated(WAIT)) => state.end_unit_turn(),
        Some(UiEvent::Moved { from, to }) => state.bag.swap(index_of(from), index_of(to)),
        Some(UiEvent::Back(_)) => state.bag_open = false,
        _ => {}
    }
    // ... the rest of the turn ...
}
```

Data-defined screens (a layout file mapped onto the same builder) are left for later; a theme file already covers what designers change most often. Open question 7.

## Layout

Each widget is a box. Containers are **row**, **column**, **grid** (fixed column count), **stack** (children on top of each other) and **scroll** (one axis, clipped). Each box has a width and a height rule: **fit** its content, a fixed number of virtual pixels, a **fill** weight of the space left, or a percentage of its parent, each with an optional minimum and maximum; plus padding, a gap between children and an alignment. Layout runs in two passes, measure then arrange, in integer `Fx`. Space left over after a fill split goes one raw unit at a time to the first children, so sizes always add up exactly, and every edge is snapped to a whole virtual pixel so text and nine-slice edges stay crisp.

Root panels are placed by an **anchor** (one of nine points: corners, edge midpoints, centre) against a **frame**: the whole virtual screen, the **safe area** (the screen inset by the device's `SafeArea`, which is zero on desktop and the web), or a **world point** projected through the pointer camera (for a tactics action menu beside a unit or a health bar over it). World-anchored panels follow the camera in presentation and are clamped to stay inside the safe area.

The UI lays out in the 1280 by 720 virtual screen, so it scales with the existing 16:9 letterbox at any window size, and with `Resolution::Fixed` it draws at native resolution when the render plan asks for `HudResolution::Native` (crisp text over pixel art). With `HudResolution::Fixed`, the UI is drawn into the low-resolution scene; text at 16 px is then too small at 320 by 180, so the toolkit warns once.

## Widgets

| Widget | Recorded actions | Notes |
| --- | --- | --- |
| Label | none | Localized text, wrapping, an optional line limit with an ellipsis |
| Rich text | none | Spans with a colour role, inline sprites and input prompts (a glyph for "confirm" that follows the input kind) |
| Image | none | A sprite frame, or a nine-slice panel |
| Button | focus, activate, alternate | Alternate is right click, the secondary button or a long press, when the button allows it |
| Toggle | focus, activate (flips), set 0 or 1 | On and off differ by a check mark, not only colour |
| Slider | focus, set (stepped and clamped) | Left and right move one step; a pointer drag sets the value it points at |
| Progress bar | none | A value from 0 to 1, with an optional label |
| Tabs | focus, set the open tab | The game's configured tab buttons switch tabs from anywhere on the screen |
| List | rows are widgets | Rows scroll and clip; the focused row stays visible |
| Slot | focus, activate, alternate, move | Grids of slots carry an item (sprite, frame, count) and accept items by tag; drag and drop with a pointer, pick and place with keys or a gamepad |
| Tooltip | none | Any widget can have one; shown on hover after a delay, on focus with keys or a gamepad, and on a held touch |
| Modal dialog | back | Traps focus and pointer input; back closes it if the game agrees |
| Text field | focus, activate (edit), text | Single line, at most 128 bytes, edited in the host with the platform's IME |

**Drag and drop.** With a mouse, pressing on a slot that holds an item and moving past 6 virtual pixels starts a drag; with touch, a press held for 300 ms does. The item follows the pointer as a ghost, which is presentation. Releasing over a slot that accepts the item records one `Move { from, to }`; releasing anywhere else records nothing. With keys or a gamepad, activating a filled slot picks it up (recorded, so `UiState` shows the held slot and replays reproduce it); activating another slot records the move; back puts it down.

**Text entry** is feasible and in scope as single-line fields (names, seeds, search). The input contract already routes committed and composing text to a focused field and keeps it from becoming game actions. The edit buffer and the IME composition stay in the host; only the commit (Enter, or leaving the field) is recorded, as text chunks. Multi-line editing, selection with the mouse and clipboard are left out. Open question 5.

## Focus and navigation

- **Focus is simulation state** in `UiState`. Hovering never moves it; a click, tap or activation does. When the focused widget disappears, focus moves to the first focusable widget of the top scope (the open modal, else the whole tree), deterministically, inside `ui_tick`.
- **Explicit order.** Focus order is tree order unless a widget sets `order`. "Next" and "previous" (Tab and Shift+Tab, or the game's chosen shoulder buttons) follow it, wrapping.
- **Directional navigation** is measured on the device's layout: from the focused widget, candidates whose centre lies in the pressed direction are scored by the distance along that direction plus twice the sideways offset, ties broken by focus order. A widget can override any direction with `nav(Dir, id)`. With no candidate, a container marked `wrap` wraps; otherwise focus stays. A held direction repeats after 18 ticks, then every 6.
- **The same bindings.** The UI reads navigation from player one's resolved input (the axes, confirm as `ACTION` or `START` by default, back as `BACK`), so rebinding in the Controls panel rebinds the menus too. A game can change which bits mean confirm, back, next tab and previous tab.
- **Prompts follow `InputKind`.** A prompt span names a control ("confirm", "back", or any action name) and is drawn as the key, the pad button glyph, or "Tap", taken from the current bindings and `Platform::last_input`. That is how Wickwood's "Press Space or Enter" becomes correct on a gamepad and on a phone without the game knowing.
- **Touch** gets hit areas of at least 48 by 48 virtual pixels (centred on the widget, never overlapping a neighbour's real rectangle), tap to activate, hold to drag or to show a tooltip.

## Theming

A theme is a JSON file with a schema, like the game config: named colours (`Rgba`), text styles (role to font size), a spacing scale, and per-widget styles for each state (normal, hovered, focused, pressed, disabled, selected, checked) with a fill, an optional nine-slice sprite by name from the game's atlas, a border, the text colour and padding. Widgets pick a style by role and an optional class (`"menu"`, `"danger"`). A `high_contrast` section overrides any value. The engine ships a default theme that every widget looks reasonable in, so a game can start with no theme at all.

`linterna::play(config).ui_theme(path)` watches the file the way `config_file` and `shader_dir` do, polled every 30 frames. A theme only changes pixels, so a reload never restarts the session; a theme that does not load keeps the previous one and prints the problem with the JSON pointer and line. A missing sprite falls back to a flat fill with one warning.

## Localization

Labels are `TextRef`s: a string key with arguments, resolved through a `locale::Catalog` for the player's locale in the host, or raw text for numbers and names. The simulation never formats a string. Layout measures the translated text, so rows and columns grow with longer translations; labels wrap, or truncate with an ellipsis when given a line limit; anything still too big is reported as an overflow warning with the widget id and locale, which tests can assert is empty. A pseudo-locale that lengthens every string by 40% runs in the conformance suite against the sample screens. Missing keys show as `[missing: key]`, as the catalog already does, and are reported.

Right-to-left text is **out of scope** for this contract: `locale::direction` already knows which locales are right to left, and for those the toolkit lays out left to right and warns once. Mirrored layout and bidirectional text shaping are a later contract (open question 4). The default font has Latin glyphs only; other scripts need packed fonts, which the font packer already supports.

## Accessibility basics

- **Text scale** of 100%, 125%, 150% and 200%, chosen by the player (a host setting, never hashed). Fonts are bitmap atlases at fixed sizes, so each text style maps to the nearest packed size; the default font is packed at more sizes (open question 6). Layout grows with the text; the conformance suite checks that sample screens at 200% have no overlapping siblings.
- **High contrast** switches to the theme's high-contrast section. The default themes are checked for a contrast ratio of at least 4.5 to 1 for text and 3 to 1 for the focus ring and control edges.
- **No colour-only meaning.** Focus is a ring (a shape), checked toggles have a mark, selected rows have a bar, disabled widgets are drawn dimmed and with a different border, errors carry an icon. A conformance test compares the draw lists of each pair of states and fails if they differ only in colour.
- **Reduce motion** skips tweens and smooth scrolling.
- **Touch targets** of at least 48 virtual pixels.
- Screen readers are out of scope; the widget query that agents use (roles, labels, values, states) is the data a future screen-reader bridge would need.

## Animation and audio

Tweens animate presentation properties (opacity, offset, scale, colour) of a widget on appear, disappear, focus, press and value change, with a duration and an easing from a fixed set (linear, ease in, ease out, ease in-out, back-out). They run on presentation time, the host's frame clock, and never touch the simulation. A value that the game changes over ticks (a progress bar filling) is smoothed by a value tween. **Captures draw settled presentation**: no hover, every tween at its end, scroll offsets at the position that keeps focus visible. So a capture is still a pure function of the state, the environment and the size, as the render contract requires.

Audio has two kinds of hooks. **Accepted actions** emit ordinary simulation events from `ui_tick` (`ui.focus`, `ui.activate`, `ui.change`, `ui.move`, `ui.back`) with the widget id, so they play through the game's audio config, replay with sound, and appear in agent event lists. **Presentation cues** (hover, a drag starting, a rejected drop) go straight to the audio player from the host as named cues mapped in the theme, and never enter the event list.

## Rendering

The UI draws ordinary `DrawItem`s (fills, sprite rects for nine-slices, styled text, sprites) into `Space::Screen`, appended to the game's list after `draw`, in layers 100 to 127 (games keep layers below 100 for their own HUD), with draw ids from a reserved range and `snap` set, since tweens do the moving. Every path that draws a game (the window, the web player, `game-capture`, F9 reports and the agent) appends the same UI, so captures match the window. A game with no tree appends nothing, so its pixels stay byte-identical.

Scrolling lists need **clipping**, which the renderer does not have. The contract adds a clip side channel to `DrawList` (a screen-space rectangle per item, recorded like materials), applied as a scissor in the screen pass. It is one render step on top of the render lanes' composer (R-2). Until it lands, lists hide rows that are not completely inside the viewport, which works but looks coarse.

## Performance

Building the tree and laying it out happen once per frame in the host, plus a structure-only build in `Session::step` on ticks that carry an action. Budgets, measured with a headless benchmark and then frozen: a 500-widget inventory screen builds and lays out in under 0.3 ms on this Mac; the structure-only check of one action under 0.05 ms; drawing it adds under 0.2 ms of CPU. Limits: 4096 widgets and depth 32 per tree, extra widgets dropped with one warning.

## Alternatives considered

- **UI fully in the simulation, hit-tested in `tick`** (today's `game::ui`). Rejected: layout becomes part of the hash, so device settings, translations and safe areas change gameplay, and text layout code would be frozen forever.
- **UI fully in presentation.** Rejected by the owner: agents could not drive menus, and replays and bug reports would lose everything that happens in them.
- **Recording raw pointer positions and hit-testing in the simulation against a canonical layout** (fixed 1280 by 720, default theme, 100% text, English). Deterministic, but the canonical layout is not what the player saw: at 200% text or in German a click would hit the wrong widget.
- **A `Vec<UiAction>` per tick.** Simpler queueing, but `Inputs` stops being `Copy`, which breaks the Shell, recorded logs and frozen tests. Rejected for one `Copy` action per tick (open question 1).
- **A retained widget tree or classic immediate mode.** See above.
- **Adopting an existing Rust UI crate** (egui, iced, taffy for layout only). egui and iced own input and rendering and are float-based; taffy is a good flexbox engine but float-based too, and the layout needed here (rows, columns, grids, anchors) is small enough to write in fixed point and test exactly. No new dependency.
- **Data files only for UI declaration.** Rejected for now: menus depend on game state in ways a data format would have to grow an expression language for. The theme is data; screens are Rust.

## Risks

- **The tree runs in `Session::step`.** A slow or panicking `Game::ui` slows or breaks every tick that carries an action. Mitigated by keeping the structure build cheap (no layout, no strings formatted), the budget above and the limits; `Game::ui` is held to the same rules as `draw` (no panics on any state).
- **Layout differs between what the host showed and the state the tick runs.** With catch-up ticks, a queued action can arrive after the screen changed; the check then drops it. Deterministic, and a player cannot notice one dropped tap in a catch-up burst, but a test covers it.
- **Directional navigation feels wrong on odd layouts.** Mitigated by explicit `nav` overrides and fixtures of the tactics and inventory layouts.
- **Bitmap fonts limit text scaling.** More packed sizes grow the atlas; the size is measured in the theme lane and kept under 2048 by 2048 for WebGL2.
- **One action per tick** could feel slow in a pathological case (typing a long name at once takes six ticks, a tenth of a second). Acceptable.
- **The platform API is not merged yet.** `InputKind`, `SafeArea` and `Game::draw_on` are on the iOS branch (F-154 to F-161). The UI lanes that read them wait for that merge; the earlier lanes do not need them.
- **Scope creep.** The widget list is fixed by this contract; new widgets are additive contract changes.

## Open questions for the owner

All eleven were approved on 2026-12-07 with the recommended answers; see the Decisions section of the contract.

1. **One UI action per tick.** `Inputs` gains `ui: Option<UiAction>` (a `Copy` enum), and text commits travel in 23-byte chunks over several ticks, so `Inputs` stays `Copy` and every existing replay, save and agent input reads and writes unchanged. Or break `Copy` for a `Vec<UiAction>`? Recommended: one per tick.
2. **Consume what the UI uses.** Clear the mouse button of a press that lands on a widget or a modal, and the navigation edges and confirm and back bits when the tree captures navigation, from the recorded input. Or record both and let games ignore the duplicates? Recommended: consume, so a click on a menu is never also a click in the game.
3. **The Shell's menus.** Leave `Shell` and the old `game::ui` as they are in this contract and port the Shell in a later step with new save fixtures, or port it now? Recommended: later. Porting changes the Shell's hashes and the frozen save fixtures, and the toolkit should prove itself on the tactics RPG first.
4. **Right-to-left.** Out of scope now, laid out left to right with a warning? Recommended: yes, with a later contract for mirroring and bidirectional text when a right-to-left locale is planned.
5. **Text entry scope.** Single-line fields of at most 128 bytes, edited in the host, recorded on commit only? Recommended: yes. In-progress text is not play state, and recording every keystroke would put the IME's behaviour into replays.
6. **More packed sizes of the default font** (12, 14, 16, 20, 24, 32, 40, 48 and 64 px) so text scale has real sizes to pick from? Recommended: yes, measured against a 2048 by 2048 atlas cap.
7. **Screens from data files.** Rust builder only for now, with the theme as data? Recommended: yes; revisit when a designer needs to edit screens without code.
8. **Per-player UI** for split-screen menus (four players choosing characters at once). The recorded action is player one's only in this contract, with a player field addable later without breaking files. Recommended: later.
9. **A new `ui` crate.** The recorded types and the structural tree go in `game` (the simulation needs them); layout, theme, drawing and input resolution go in a new `crates/ui`, a new workspace member that needs the reviewer's `--allow-new-member` once. Or a module inside `game`? Recommended: the new crate, so `game` stays free of layout and theme code.
10. **Sounds of accepted actions as simulation events.** `ui_tick` emits `ui.activate` and friends so clicks replay with sound and show in agent event lists, while hover sounds stay presentation. Recommended: yes.
11. **A confirm press that completes a text reveal.** In a dialog that types its text out (presentation), the first confirm finishes the reveal in the host and is not recorded; only the next one activates. Recommended: yes, the usual feel, and the recorded stream still says exactly what happened in the game.
