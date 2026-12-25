# Adjustable touch controls

Lane B of the [phone roadmap](2026-12-25-phone-roadmap.md). A player can move and resize each on-screen control, fade them, swap them for left-handed play and go back to the default, and `Controls`, `DualControls` and `Pinball` work in a phone's browser.

## What is there now

- `runtime::input::TouchPad` turns fingers into player one's default keys, with positions fixed in constants. The phone runner feeds it. The browser player does not: it turns touches into gestures and gives them to UI widgets.
- `ControlsSettings`, `ControlsStore` (`FileStore`, and `web::settings::controls_store`) and `ControlsPanel` exist and are tested, but no runner uses them. This lane does not connect them: see Saving.
- A game never learns where a control is. `DualControls` and `Pinball` games draw their art at the numbers in the docs.

## Rules

1. **Presentation only.** The layout decides which key a finger presses and what is drawn. It never reaches a tick, a recording, a state or a hash.
2. **The default is exact.** With no saved change, every touch gives the key it gives today and the same circles are drawn, on every screen size. A control with no saved change keeps today's exact rule, including the Start zone that goes on above the frame, the exact middle of an odd width and the order of the checks on a tiny screen. A test compares the new pad with a copy of today's rules over a grid of points, screens and bars.
3. **One place for the numbers.** `game::touch_controls` holds each mode's default spots and works out the adjusted ones in whole virtual pixels. The pad, the editor and the game all read that.
4. **A game that draws its own buttons opts in.** `Game::TOUCH_ADJUST` is true by default for `Controls` and false for every other mode. A `DualControls` or `Pinball` game that draws at the spots it is given sets it to true. Otherwise its zones stay where they are, because its art would not follow. A `Controls` game can set it to false. `Shell` forwards it. It needs nothing more: it draws the game only while playing, with the whole context, and its menus and replays have no use for the game's buttons.
5. **A control cannot be lost.** A moved control's centre is kept at least 40 units inside the visible screen every time the layout is worked out, so a layout saved on one screen still works on another.

## Contract

### `game::touch_controls`

- `TouchControl`: `Stick`, `Action`, `Secondary`, `Start`, `Pause`, `Launch`, `Nudge`.
- `TouchSpot { at: [i32; 2], half: [i32; 2], size: u16 }`: the centre and how far the touch area reaches, in `Space::Screen` pixels, and the size in percent.
- `TouchLayout`: what the player changed. For each control a shift from its default and a size (50 to 200 percent), one opacity (20 to 100 percent) and `swapped`. `Default` is today's layout. Shifts are kept against the unswapped default, so swapping twice changes nothing.
- `TouchControls::resolve(mode, screen, view, layout)`: the spots now. `spot(control)` is `None` for a control the mode does not have. It also carries `opacity` and `swapped`.
- `DrawCtx::touch: Option<TouchControls>`, filled by the runners, and `DrawCtx::touch_controls::<G>()`, which falls back to `G`'s default spots so a capture or a desktop draws them too. It is on `DrawCtx` and not on `Platform`, because an existing test names every field of `Platform`; such a game draws in `draw_with`.
- `TickCtx::adjust_touch_controls()` asks the host to open the adjusting screen, for a button in a game's own settings. It is an event, like `Rumble`, so it is output and never state. It does nothing without touch controls, with `TOUCH_ADJUST` false, headless or in a replay.

### Which finger presses what, once adjusted

- `Controls`: Start's box, then Action's circle, then the stick's own circle wherever it is, then the stick on the half of the screen its spot is in, and Action on the other half. So a player never finds a dead area, and no part of a drawn stick presses Action. The stick still floats to where the thumb lands. Its spot is where it is drawn at rest and which half it owns. Size scales the circle, the knob's reach and the dead zones.
- `DualControls`: Pause's circle, then Action's and Secondary's, then the pad's own circle, then the strip at the top middle (Pause; it does not move), then the halves as above. The ring that anchors the pad follows its spot and size. Action has no fixed place today; its default spot is 88 units in from the right edge at y 610, directly under Secondary, for games that ask.
- `Pinball`: Pause, Launch and Nudge move, resize and swap. The flippers stay the left and right halves, because the left thumb works the left flipper for everyone.

### Saving

Each game has a small document of its own beside the key bindings: `touch.json` in the game's data folder, and the entry `linterna.touch.<game name>` in the browser. It is not a part of the `ControlsSettings` document, because reading that one drops every entry it does not understand and saving writes back only what was read. In a browser all games of a site share it, so saving a layout could delete another game's keys, and a game on an older engine would delete the layout. Damage is reported on the console and gives the default for the damaged part. It is read once at the start and written on Done, and when the app leaves the foreground while adjusting.

### The adjusting screen

- It opens when the player holds Start (`Controls`) or Pause (the other two) for two seconds with no other finger down, or when the game asks. The hold needs nothing from the game, so every `Controls` game has it. The game sees the press while it is held, so it may start or pause first; the docs say so. Launch is left out because it is held to pull the plunger.
- Both ways need the touch controls to be on the screen and live play: a replay, a browser moment and a desktop without touch ignore them.
- While it is up the game gets no input and no ticks. These two runners never play an online match (the online windows have loops of their own and no touch controls yet), so `NETPLAY` makes no difference.
- Opening lifts every finger from the pad, the pointer, the gestures and the widgets and ends that frame's ticks. While it is open the held input is cleared every frame and only the editor gets the touches. After Done a finger that is still down is ignored until it lifts, so nothing done in the editor reaches the game.
- Every control shows as a see-through disc with its name. Drag one to move it; touching one selects it. The panel in the middle has Smaller, Bigger, Fainter, Clearer, Swap sides, Reset and Done, each at least 44 points tall on the smallest supported phone. A control under the panel can be reached by dragging the panel's title bar away. The whole panel is kept inside the visible screen on every frame, and Escape and Back act as Done.
- The words come from the game's string tables under `linterna.touch.*` when they have them, else they are English.
- The discs show whatever the game draws. A game that draws its own buttons is also drawn again after each change: the runner rebuilds the current lists, copies them over the previous ones, leaves the render plans alone and draws at the newest tick, so nothing blends between two positions.

### Browser

- In the three control modes a finger that lands on a UI widget is the widget's, as today. While a modal is up or a tree takes navigation, every finger is the widgets', because the pad's keys would move the focus and confirm. Any other finger also goes to the pad, and in `DualControls` to the pointer. Touches still reach gestures, so nothing that works today stops.
- In a 3D game with a locked look, only a finger that lands on a drawn control is the pad's. Every other finger turns the view, as today.
- Hiding the page cancels every touch in every mode, so no key stays held.
- The controls show from the first frame on a phone, after the first touch elsewhere, and hide when a gamepad button is pressed. The canvas takes `touch-action: none` in these modes.
- `Platform::touch` and `Platform::last_input` are filled in, because a game that draws its own buttons decides by them. A phone starts with touch as the last input, as the app does.

## Steps

| Step | What | First failing test |
| --- | --- | --- |
| TC-1 | `game::touch_controls`, `DrawCtx::touch` | `crates/game/tests/touch_controls_layout.rs` |
| TC-2 | `TouchPad` draws from a `TouchLayout`, with the default unchanged | `crates/runtime/tests/input_touch_pad_drawn.rs` |
| TC-3 | Fingers follow the layout, with the default unchanged | `crates/runtime/tests/input_touch_pad_adjusted.rs` |
| TC-4 | The saved document and its stores | `crates/runtime/tests/input_touch_saved.rs` |
| TC-5 | The adjusting screen as plain code: drags and buttons | `crates/runtime/tests/touch_editor.rs` |
| TC-6 | What the adjusting screen looks like | `crates/runtime/tests/touch_editor_drawn.rs` |
| TC-7 | `Game::TOUCH_ADJUST`, `TickCtx::adjust_touch_controls` and `Shell` | `crates/game/tests/touch_adjust_api.rs` |
| TC-8 | `TouchDesk`: pad, hold, editor and store together, as plain code | `crates/runtime/tests/touch_desk.rs` |
| TC-9 | The phone runner uses it, the docs | `crates/runtime/tests/touch_desk_play.rs` |
| TC-10 | `ui::Host::takes_touch` and the finger routing for the browser as plain code | `crates/web/tests/touch_controls_web.rs` |
| TC-11 | The browser player uses it, the docs | tested in a browser; a native test covers the modes that take `touch-action` |

Shared files (`game_runner.rs`, `player.rs`, `touch.rs`) get only calls into `TouchDesk` and the routing module.

## How it is checked

- Plain code tests for each step, all four screens (landscape, portrait, a phone with side bars, a small one).
- A recording made with an adjusted layout is ordinary key presses and verifies.
- In the built-in browser at a phone size, sound off: each of the three modes presses its keys, the screen opens by holding, a moved control still works after a reload.
- Only a real phone can show how the sizes feel under a thumb, whether the two second hold is found by accident, the notch side after a rotation, and Safari's own edge gestures.

## Review

One adversarial round (2026-12-25) found nine major and three minor problems and no blockers. All are fixed above: `Shell`, input that piled up while ticks were stopped, the needless `NETPLAY` exception, taps beside a menu button, the far side of a moved stick, exactness on odd screens, saves that could delete other games' settings, the locked look, drawing without ticks, leaving the screen, keys held when a page hides, and steps that were too large.
