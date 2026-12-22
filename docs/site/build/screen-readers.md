---
title: "Screen readers"
weight: 300
description: "Make a game's menus, dialogs and board pieces readable by VoiceOver, TalkBack, Narrator, NVDA, Orca and browser screen readers, with widget roles and names, focusable elements and spoken announcements."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers screen reader support: how a blind player can move through a game's menus and dialogs, act on them, hear what happens in play, and how you test it. The engine builds an accessibility tree from the widgets your `Game::ui` declares, and hands it to the platform's screen reader. You get a role, a name, a value and the right actions for every widget with no extra code, and you add names, board pieces and spoken announcements where the defaults are not enough.

The tree and everything around it are presentation. They are never stored in the game's state, never enter a state hash and never reach `UiTree::describe`. Actions that come from a screen reader (activate a button, move a slider, switch a tab, pick up or put down a slot, commit text, dismiss a modal) go through the same recorded path as a key, a click or a gamepad press (`Inputs::ui`), so a run played with a screen reader records, verifies and replays like any other. While no assistive technology is attached, the tree is never built.

## What is covered

- **Menus, panels, dialogs, inventories and text fields** declared in `Game::ui` (see [Menus, panels, dialogs and inventories](menus-and-panels.md)). Every widget gets a role, a name, a value, numeric bounds for sliders and progress bars, a state (`focused`, `disabled`, `checked`, `selected`, `expanded`, `modal`, `held`) and the actions that make sense for it.
- **Things the game draws itself** (a unit on a board, a card on a table), declared as focusable elements, below.
- **Spoken announcements** for things that happen in play, below.
- **Not covered: the shell's own menus.** The title, pause, settings and end screens of `game::Shell` (see [A title screen](title-screen.md)) use the older immediate-mode UI and declare no widgets, so a screen reader cannot read or press them. While the wrapped game plays, its own `Game::ui` widgets are in the tree. A game that must be playable with a screen reader builds its own menus with `Game::ui`.
- **Not covered: the picture.** Nothing describes the canvas itself. The game says what matters through widget names, elements and announcements.

## Where it works

| Platform | Screen reader | How |
|---|---|---|
| macOS | VoiceOver | AccessKit, through winit |
| Windows | Narrator, NVDA | AccessKit (UI Automation) |
| Linux | Orca | AccessKit (AT-SPI2) |
| iOS | VoiceOver | AccessKit, through winit |
| Android | TalkBack | AccessKit, through winit |
| Browser | VoiceOver, NVDA, Narrator, TalkBack | a hidden DOM mirror with ARIA, off until the page turns it on |

On the desktop and phones the support is the default-on `screen-reader` Cargo feature of `runtime` and of the `linterna` facade (`accesskit` 0.25 and `accesskit_winit` 0.34). It does nothing until a screen reader attaches. Every call into the operating system is guarded: when an API is missing or fails, the engine logs one message and the game keeps running. `linterna::play(config).screen_reader(false)` turns the native bridge off. Building without the `screen-reader` feature leaves it out entirely.

The automated tests build and check the tree headlessly. They cannot run a live screen reader, so none of the platform rows above is checked by a machine. `docs/accessibility-checklist.md` in the engine repository lists the manual checks to run on each platform before you ship, and you should run them on a real device.

## What you get with no code

Every widget role has a default accessible role and name. A button is named by its label, then its tooltip, then a fallback word ("Button"); a modal by its label, else its first heading, else "Dialog"; a slider and a progress bar carry their value and range; a tab list exposes one tab per entry, with the selected one marked; an empty slot reads "Empty slot". A label with the class `heading` or `title` is a heading, and an image with no label, tooltip or `a11y_name` is left out as decoration.

Focus follows the game's own focus, so keyboard, gamepad and screen reader navigation stay in step. While a modal is open the tree holds only the modal, so a screen reader cannot wander into the screen behind it, and a dismiss action closes it, as Back does. Activating a slot picks an item up or puts it down, as a key does.

Fallback words come from the string tables when the game has them, under the keys `a11y.default.dialog`, `a11y.default.button`, `a11y.default.toggle`, `a11y.default.slider`, `a11y.default.progress`, `a11y.default.tabs`, `a11y.default.slot`, `a11y.default.empty_slot`, `a11y.default.text_field`, `a11y.default.element` and `a11y.state.held`. A table that lacks them silently falls back to the English words, so you can translate them when you translate the rest.

## Names, values and roles

Override what the defaults say with these methods on a widget declaration. Each takes text that goes through the string tables like any label, so a `t("key")` is localized:

```rust,fragment
ui.screen(HUD, Place::safe(Anchor::TopLeft), |n| {
    // The bar is drawn as a bar, but a screen reader should hear a sentence.
    n.progress(hp_fraction)
        .a11y_name(t("hud.hp"))
        .a11y_value(t_args("hud.hp_value", &[("hp", hp), ("max", max_hp)]));
    // A button that opens a drawer says whether it is open.
    n.button(DRAWER, "Log").expanded(open).a11y_description(t("hud.log_hint"));
});
```

- `.a11y_name(text)` replaces the accessible name.
- `.a11y_value(text)` replaces the accessible value text (a slider otherwise reads its number).
- `.a11y_description(text)` adds a longer hint, read after the name.
- `.a11y_role(role)` picks another role, from `linterna::game::a11y::A11yRole` (`Window`, `Dialog`, `Group`, `Region`, `List`, `ListItem`, `ScrollView`, `Label`, `Heading`, `Image`, `Button`, `CheckBox`, `Slider`, `ProgressIndicator`, `TabList`, `Tab`, `Grid`, `GridCell`, `TextInput`, `Status`, `Alert`, `Generic`).
- `.expanded(true)` or `.expanded(false)` marks an expandable control open or closed.
- `.a11y_hidden(true)` leaves a decorative widget out. It is ignored for a modal, for the focused widget and for any ancestor of a focusable widget, so you cannot hide something the player can reach.

None of these changes layout, drawing or a hash.

## Board pieces and other things you draw yourself

A map tile, a unit or a card on a table is not a widget, but a player still needs to reach it. Declare it as a focusable element:

```rust,fragment
ui.screen(BOARD_SCREEN, Place::screen(Anchor::TopLeft), |n| {
    for (i, unit) in state.units.iter().enumerate().filter(|(_, u)| u.hp > 0) {
        n.element(board_unit(i), unit.name)
            .place(Place::world(tile_center(unit.tile), Anchor::Center))
            .width(Size::Px(90))
            .height(Size::Px(90))
            .a11y_name(format!("{} ({})", unit.name, unit.team))
            .a11y_description(format!("HP {} of {}", unit.hp, unit.max_hp));
    }
});
```

An element has an id and a label like a button, and its default role is a button. It takes `Focus` and `Activate`, and `Alternate` when you add `.alternate()`, and your `ui_tick` sees the same `UiEvent::Activated` it would for a button. It takes part in focus order and in a modal's focus trap. It draws nothing (not even a focus ring) and the pointer never hits it, so mouse and touch picking stay in your own code. Give it a size with `width` and `height` (its content size is zero), and with `.place(Place::world(..))` it sits over the thing it stands for, so a screen reader highlights the right spot. A placed element does not count in a row, column, grid or scroll around it and is not clipped by a scroll area. Without a camera to project a world placement, its bounds are left out rather than put at the top left corner. `crates/samples/src/tactics.rs` (`BOARD_SCREEN` and `board_unit`) is a full example, run with `cargo run -p samples --bin tactics`.

## Announcements

Menus are read when the player moves to them. Things that happen in play (a unit is hurt, a door opens, a timer is low) are spoken as announcements. A rule maps an event your tick already emits (`ctx.emit(kind, id, value)` or `ctx.emit_at(kind, id, value, position)`) to a string key:

```rust,fragment
use linterna::game::a11y::Announcement;

const ANNOUNCEMENTS: &[Announcement] = &[
    Announcement::polite("unit.selected", "unit.selected"),
    Announcement::assertive("unit.ko", "unit.ko"),
    Announcement::polite("door.opens", "door.opens")
        .sides("door.opens.left", "door.opens.right")
        .range(0, 12)
        .cooldown_ms(1500),
];

impl Game for MyGame {
    // ...
    fn announcements() -> &'static [Announcement] {
        ANNOUNCEMENTS
    }
}
```

The event name is the first argument and the string key the second. The text comes from the game's string tables (`Play::ui_strings`, below), in the player's locale, with the event's `value` and `id` available as `{value}` and `{id}`: `"unit.ko": "Unit {id} defeated"`. No prose enters the simulation: the event is the only thing that crosses.

- `Announcement::polite` waits for the screen reader to finish what it is saying. `Announcement::assertive` interrupts it, for things the player must hear now.
- `.sides(left_key, right_key)` uses another string when the event happened to the player's left or right. Without it, the engine says the text followed by "to your left" or "to your right" (the strings `a11y.dir.left` and `a11y.dir.right`, with `{text}` for the base sentence, which you can translate). The side is known only for an event emitted with `emit_at`, and it is relative to the camera: a position more than about a third of the half screen width from the centre counts as a side.
- `.range(inner, outer)` drops the announcement when the event is `outer` world units or more from the listener. A range with `outer` of 0, or with `inner` above `outer`, drops every announcement of the rule.
- `.cooldown_ms(ms)` sets how long an identical announcement (same event, text and side) is suppressed. The default is 3000 ms for a polite rule and 500 ms for an assertive one; 0 turns suppression off.
- `.with_caption()` also shows the plain sentence as a visual caption when captions are on (see [Sound](sound.md)), so sighted deaf players get it too.

A rule for an event that appears twice in the list keeps the last. At most 16 announcements wait in the queue (a new assertive one pushes out a waiting polite one when the queue is full), 8 are live at once, and each stays live for 3 seconds. Announcements speak whether or not the game has an audio device, and with sound muted.

A sound can announce itself. In the audio config, an event with a `caption` or a `caption_key` may also set `"announce": "polite"` or `"announce": "assertive"`, and `caption_key` names a string-table key to caption with. `announce` without a caption or a caption key is an error when the config loads. When the same event has several rules, the audio config comes first, then `Game::announcements`, then `Play::announcements`, each replacing the one before. An event that an announcement rule handles is not also captioned by the audio player, so the player never reads the same line twice.

## Turning it on

On the desktop and phones nothing is needed. To give the game its string tables, or change the rules, when you start it:

```rust,fragment
use linterna::game::a11y::Politeness;
use linterna::ui::a11y::AnnouncementSpec;

linterna::play::<MyGame>(config)
    .ui_strings(catalog())
    // Adds a rule for "alarm" (and replaces any rule for the same event) in this build.
    .announcements(vec![AnnouncementSpec {
        event: "alarm".into(),
        politeness: Politeness::Assertive,
        key: "alarm".into(),
        key_left: None,
        key_right: None,
        fallback_text: Some("Alarm".into()),
        cooldown_ms: None,
        range: None,
        emit_caption: false,
    }])
    .run()
```

`fallback_text` is spoken when `key` is empty. `Play::screen_reader(false)` turns the bridge off.

### In the browser

A browser game is a canvas, so it needs a hidden copy of the tree made of real page elements. The mirror is off until the page turns it on, because it costs frame time that a sighted player does not need to pay. The module exports `set_screen_reader(on)`. Put a normal button outside the canvas so a screen reader user can find it and turn support on at once:

```html
<button id="sr-toggle" type="button" aria-pressed="false">Screen reader support</button>
<script type="module">
  import init, { set_screen_reader } from "./linterna_web.js";
  await init();
  const button = document.getElementById("sr-toggle");
  button.addEventListener("click", () => {
    const on = button.getAttribute("aria-pressed") !== "true";
    button.setAttribute("aria-pressed", String(on));
    set_screen_reader(on);
  });
</script>
```

The engine's own pages do not include this button, so add it to yours. With support on, the player makes a fixed, see-through overlay over the canvas (`position: fixed; pointer-events: none; opacity: 0.001`) holding a real `<button>`, `<input type="checkbox">`, `<input type="range">` or `<input type="text">` where the role has one, and `div`s with ARIA roles (`dialog`, `tablist`, `tab`, `grid`, `progressbar` and so on), with `aria-label`, `aria-checked`, `aria-expanded`, `aria-valuenow`, `aria-modal`, `aria-disabled` and the rest. Clicks pass straight through the overlay to the canvas. Announcements go into two live regions, `role="status"` for polite ones and `role="alert"` for assertive ones; each announcement is its own node, so repeated and same-frame messages are all spoken, and a node is removed after 3 seconds. Turning support off removes the overlay and the live nodes.

In the page, focus on a mirror control keeps an attended game running, and while support is on, text typed into the page is not sent to the game's own text fields; text typed into a mirrored text field is sent only when an input method composition (Japanese, Chinese, Korean) ends. If the browser refuses to build the mirror, the engine logs one warning and the game goes on without it.

Register your game's string tables and extra rules on its entry, since the browser has no `Play` builder:

```rust,fragment
web::register(
    web::GameEntry::new::<MyGame>("my_game", include_str!("../my_game.json"))
        .ui_strings(catalog)
        .announcements(extra_rules),
);
```

`ui_strings` takes a `fn() -> linterna::locale::Catalog` and `announcements` a `fn() -> Vec<AnnouncementSpec>`; both are optional. The browser's locale is the page's `<html lang>`, else `navigator.language`, else `en`.

## Languages and right to left text

Names, values, descriptions and announcements all resolve through the string tables, in the player's locale. The tree records the locale and its text direction: on the web the overlay's `lang` and `dir` attributes are set to match, so a screen reader picks the right voice and reading order, and Arabic and Hebrew locales report right to left.

That is the semantic side only. The engine does not mirror the visual layout for right to left locales yet (the UI reports a `UiWarning::RtlUnsupported` for them), so a game for such a locale still lays out its own screens.

## Test it

The tree is built from a state with no screen reader and no window, so tests can check it. Build the tree as a host does and look at `describe()`, the focus order and single nodes:

```rust,fragment
use linterna::locale::Locale;
use linterna::prelude::*;
use linterna::ui::a11y::{A11yId, A11yRole, A11yTree};
use linterna::ui::{Strings, Theme, UiEnv, UiView, layout};

fn tree_of(state: &MyState) -> A11yTree {
    let locale = Locale::parse("en").unwrap();
    let strings = Strings::new(None, &locale);
    let env = UiEnv::headless();
    let view = UiView::new();
    let ui = UiTree::of::<MyGame>(state);
    let (laid, _) = layout(&ui, &Theme::default(), &env, &strings, &view, None);
    A11yTree::build(&ui, &laid, &env, &strings, &view, None, &[])
}

#[test]
fn the_start_button_is_named() {
    let tree = tree_of(&initial_state());
    let play = tree.node(A11yId::widget(PLAY)).unwrap();
    assert_eq!(play.role, A11yRole::Button);
    assert_eq!(play.name, "Play");
    assert_eq!(tree.focus_order()[0], A11yId::widget(PLAY));
}
```

For announcements, build an `Announcer` from your rules (`Announcer::new(MyGame::announcements().iter().map(AnnouncementSpec::from))`), step the session with a `UiAction`, pass its events to `announcer.observe(..)` and read `announcer.active()`. `crates/samples/tests/tactics_and_portrait_a11y_snapshots.rs` does this with English and Arabic tables, checks a right to left tree and checks that board elements and announcements read as expected. To check that screen reader input replays, step a session with `Inputs { ui: Some(UiAction::Activate(id)), ..Inputs::default() }`, record it and verify the replay as in [Testing a game](testing.md).

For the real thing, run the manual checklist in `docs/accessibility-checklist.md` on each platform you ship. Its shared checks are: the screen reader off costs nothing; every control reads with a sensible role, name, value and state; focus follows between the game and the reader; every action works through the reader; a modal traps focus and still announces; assertive announcements interrupt polite ones; captions and announcements do not double up; a right to left locale reads cleanly; muting audio does not silence announcements; and a missing platform API logs once and does not crash. On Android, a release build with R8 or ProGuard needs a keep rule so the screen reader can find the activity's surface view:

```text
-keepclassmembers class com.google.androidgamesdk.GameActivity {
    protected com.google.androidgamesdk.GameActivity$InputEnabledSurfaceView mSurfaceView;
}
```

## Limits

- Only widgets declared in `Game::ui` and focusable elements are exposed. The shell's own menus and anything you draw without declaring it are invisible to a screen reader.
- Visual layout does not flip for right to left locales.
- No live screen reader runs in the gate. Treat every platform as untested until you have run the checklist on it. The Android support in particular depends on the keep rule above and has not been checked on a real device by the engine's own tests.
- The browser's own on-canvas controls (online play, the moment link button, the rewind bar) are not in the tree.
