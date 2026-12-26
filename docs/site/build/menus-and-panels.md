---
title: "Menus, panels, dialogs and inventories"
weight: 160
description: "Declare menus, panels, modal dialogs, inventories with drag and drop, and typewriter dialogue boxes with Game::ui, as replayable state that agents and bug reports see too."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers menus, panels, dialogs, inventories and dialogue boxes. `Game::ui` declares the game's widgets for the current state, the way `draw` declares what is drawn. The engine lays them out, draws them over the game (in screen space, layers 100 to 127), and turns clicks, taps, keys and gamepad presses into recorded UI actions (`Inputs::ui`). Your `tick` reads what happened with `ui_tick`, so everything that matters (the open screen, the focus, a held slot, a slider's value) is state, changed only by recorded inputs: replays, the agent and bug reports see the same menus. Hover, tweens and scrolling are presentation and never touch a hash. `crates/samples/src/tactics.rs` (`cargo run -p samples --bin tactics`) shows a unit panel, an action menu anchored to a unit on the board, a confirm dialog and an inventory with drag and drop:

```rust,fragment
fn tick(state: &mut TacticsState, inputs: &Inputs, ctx: &mut TickCtx) {
    if let Some(event) = ui_tick::<Tactics>(state, inputs, ctx, |s| &mut s.ui) {
        match event {
            UiEvent::Activated(END_TURN) => state.confirm = Some(Ask::EndTurn),
            UiEvent::Moved { from, to } => state.swap_slots(from, to),
            _ => {}
        }
    }
}

fn ui(state: &TacticsState, ui: &mut UiTree) {
    ui.begin(&state.ui);
    // A panel in the safe area's top left corner, clear of cameras and the home indicator.
    ui.screen(PANEL, Place::safe(Anchor::TopLeft).offset(16, 16), |n| {
        n.column(|n| {
            n.label(unit.name).class("heading");
            n.progress(hp_fraction).width(Size::Px(200));
        })
        .class("panel");
    });
    // A menu beside a unit on the board: anchored to the world, it follows the unit and the camera.
    ui.screen(ACTIONS, Place::world(tile_center(unit.tile), Anchor::Left).offset(40, 0), |n| {
        n.column(|n| {
            n.button(ADVANCE, "Advance").enabled(ready);
            n.button(ATTACK, "Attack").enabled(ready && in_reach);
        });
    });
    // A modal dialog: only its widgets take input while it is open, and Back closes it.
    if let Some(ask) = state.confirm {
        ui.modal(CONFIRM, Place::screen(Anchor::Center), |n| {
            n.label("End the turn?");
            n.row(|n| {
                n.button(YES, "Yes");
                n.button(NO, "No");
            });
        });
    }
}
```

- **Ids.** `WidgetId::of("bag.slot", 3)` names a widget by key and index; keep them stable across states so focus and a held slot survive. An action for an unknown, disabled or out-of-scope widget is dropped before the tick (`Session::ui_rejection` says why).
- **Text.** A `&str` or `String` label is shown as it is; `t("menu.play")` and `t_args` are looked up in the string tables given to `Play::ui_strings`, so the simulation never formats text.
- **Tabs.** `n.tabs(id, &labels, open)` reports the tab picked as `UiEvent::Changed`. A click or tap picks one, and while the tab bar has the focus, left and right step through the tabs and move on past either end (`.nav(..)` on that side keeps its own target). To change tabs from anywhere on the screen, such as with shoulder buttons, bind buttons and name them as `next_tab` and `prev_tab` in `Play::ui_controls`.
- **Slots.** `n.slot(id, content, accepts)` with `SlotContent { sprite, frame, count, tags }`: dragging with a mouse or finger, or picking up and putting down with keys or a pad, records one move (`UiEvent::Moved { from, to }`) when a slot accepts the item's tags, and `accepts` is a bit mask tested against the item's `tags`. `.alternate()` adds a right click or long press (`UiEvent::Alternate`).
- **Held buttons.** A press belongs to whoever had it first. The button that closes a menu, or picks its last choice, does not reach the game until the player lets go and presses again, and the button that opened a menu does nothing in it. The mouse buttons work the same way, so a game needs no wait of its own after a menu.
- **Theme.** `linterna::play::<G>(config).ui_theme("ui-theme.json")` draws with a JSON theme (colours, text sizes, styles per role and state, a high-contrast variant and cue sounds) and reloads it when the file is saved; an invalid edit prints its line and column and the last good theme stays. `ui_theme_json(include_str!(...))` embeds one for iOS (and Android). In the browser, give the game's entry a function that builds the theme, `GameEntry::new::<MyGame>(name, config).ui_theme(my_theme)`, and its string tables with `GameEntry::ui_strings`; the locale is the page's `lang`. `ui_controls` picks which buttons confirm, go back and change tabs.
- **Sounds.** The theme's `cues` table has four entries, `hover`, `drag_start`, `drop_rejected` and `scroll`. The default theme names them `ui.hover`, `ui.drag_start`, `ui.drop_rejected` and `ui.scroll`, and the window plays each as an event of the game's audio config (`events["ui.hover"]`, see [Sound](sound.md)); a cue the config does not map is silent. They are presentation: never in a replay.
- **Screen readers.** Every widget reaches VoiceOver, TalkBack, Narrator, NVDA, Orca and browser screen readers with a role, name, value and actions, and screen reader input is recorded like a key press. Rename or describe a widget with `.a11y_name`, `.a11y_value`, `.a11y_description`, `.a11y_role`, `.expanded` and `.a11y_hidden`, and declare a focusable thing you draw yourself (a unit on a board) with `n.element(id, label)`. See [Screen readers](screen-readers.md).
- **Fonts.** `Theme::default().with_font(font)` draws every label, button, tab, field and rich text span with a font chain (see [Readable text](readable-text.md)).
- **Tests and tools.** `UiTree::of::<G>(&state).describe()` lists the tree; `linterna::ui::layout` and `describe_ui` place it as a host does. Captures (`linterna::screenshot`, `game-capture`, F9 reports, the agent's `capture`) draw the widgets settled. A game's own clips, store screenshots and F9 reports use its theme and strings; give a `Screenshots` them with `shots.set_ui(play.ui_host())`, where `play` is the game's `linterna::play(..)`. Without that, and in `game-capture` and the agent's `capture`, they have the default theme and no string tables. The agent's `ui` command lists them and its `step` accepts `{"ui": {"activate": "menu.play"}}` and `{"ui": {"navigate": "down"}}` (see [the agent's `ui` command](../agent/commands.md#ui)).

## Typewriter text and dialogue boxes

Keep a `Typewriter::new(cps)` (in the prelude; `cps` is characters per second, 0 shows the whole line at once) in the state, call `writer.advance()` once per tick, `writer.skip()` on a confirm while `!writer.done(line, TICK_RATE)`, and `writer.restart()` with the next line once it is done. In `Game::ui`, `linterna::game::dialogue::dialogue_box(node, Some("Ferryman"), writer.visible(line, TICK_RATE), writer.done(line, TICK_RATE))` declares a `dialog` panel 90% wide with the speaker, the text so far (room for four lines, so the box keeps its size while typing) and a confirm prompt once done; put it in a `screen` at `Place::safe(Anchor::Bottom)`. It all counts in ticks, so replays type identically. The line must come from your config or state, not from `Strings`, because its length decides what a confirm does; a line that needs more than four lines is cut, so page long speeches yourself.
