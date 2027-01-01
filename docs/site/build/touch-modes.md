---
title: "Touch modes"
weight: 310
description: "Choose what fingers do with const TOUCH: TouchMode (Controls, DualControls, Pinball, Pointer, PointerAndPinch or Fingers), what each mode presses on iPhone, iPad and Android, and what the browser does."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers what touches on the screen do in a game on a phone or tablet. A game picks one of six modes with `const TOUCH: TouchMode` on `Game` (the type is in the prelude). The default is `TouchMode::Controls`. Like `ORIENTATION` and `SCREEN`, the choice never reaches a tick or a hash: touch becomes ordinary key presses or mouse input before the game sees it, so recordings and replays hold the same inputs as on a desktop.

```rust,fragment
impl Game for MyGame {
    const TOUCH: TouchMode = TouchMode::Pointer;
    // ...
}
```

| Mode | Fingers become | Drawn by | For |
|---|---|---|---|
| `Controls` | a stick (A, D, W, S), Action (J) and Start (Space) | the engine, as circles | the default for any game with keyboard or pad controls |
| `DualControls` | a 4-way stick (A, D, W, S), Action (J), Secondary (K) and Pause (P) | your game | arcade games with two buttons |
| `Pinball` | two flippers (J, K), Launch (Space), Nudge (W) and Pause (P) | your game | a portrait pinball table |
| `Pointer` | the mouse pointer and the left button | nothing | cards, boards, drag and drop |
| `PointerAndPinch` | as `Pointer`, and two fingers turn the mouse wheel | nothing | maps and boards that zoom |
| `Fingers` | as `Pointer`, and every finger is in `Inputs::fingers` | your game | two thumbs, and anything played with several fingers |

The keys are the default key bindings of player one, so a game that reads `Inputs` buttons and axes works unchanged. These are the keys the engine presses whatever the game's bindings say, so a game that rebinds them away from the defaults loses touch control. K and P, which `DualControls` and `Pinball` press, are not bound by default: bind `key:KeyK` and `key:KeyP` in a game that uses those modes.

## Controls

The default. On a phone the controls show from the first frame and are hidden once a gamepad button is pressed; on a desktop with a touch screen they show on the first touch. They are not drawn while a dialog is open or a menu captures navigation (`ui.capture_navigation(true)`), because every finger is then the menu's. Several fingers work at once.

- A finger that lands on the left half of the screen becomes a floating stick centred where it landed. Moving it more than 24 virtual pixels sideways, or 48 up or down, holds A or D, or W or S. Only one stick at a time.
- A finger on the right half holds Action (J).
- A finger near the top middle (within 90 units of the centre line and above y 110) holds Start (Space), so keep that spot free in your HUD.

The engine draws a stick and two buttons as screen-space circles. Positions are in the game's virtual screen (1280 by 720 by default), so they follow `const SCREEN` and the safe area.

## DualControls

A two-button arcade layout with no engine drawing at all: the engine only turns touches into keys, and your `draw_on` draws the buttons, so you can use your own art. Check `Platform::mobile` and `Platform::prefers_touch_prompts` there to know when to draw them. It also reports the first finger as the pointer, so a touch on your own menu button works as a click.

- Left half: a stick that snaps to one direction at a time (A, D, W or S), with a dead zone of 28 units and a bias that keeps a thumb near a diagonal from turning by accident. A touch on or around a D-pad drawn with its centre 90 units in from the left edge of the visible screen and at y 544 (anywhere from 10 to 148 units from that centre) anchors the stick there, so a tap on an arm presses at once. A touch elsewhere on the left half starts a floating stick.
- Right half: Action (J) by default, and Secondary (K) on a circle of radius 82 centred 88 units in from the right edge of the visible screen at y 446.
- Pause (P) on a circle of radius 82 centred 88 units in from the right edge at y 124, or on the top middle (within 140 units of the centre line and above y 76).

Draw your D-pad, buttons and pause icon at these positions, or ask `DrawCtx::touch_controls` for them (see [Let players move the controls](#let-players-move-the-controls)). The screen is 1280 by 720.

## Pinball

A multi-touch layout for a portrait table. The zones are fixed positions on a 720 by 1280 screen, so a `Pinball` game must use `Screen::PORTRAIT`; on any other screen size they do not line up. Nothing is drawn by the engine.

- Pause (P): a circle of radius 50 at (668, 146).
- Launch (Space): a circle of radius 56 at (646, 1212), held to pull the plunger.
- Nudge (W): a box 120 wide and 84 tall centred at (324, 1238).
- Everywhere else: the left half is the left flipper (J) and the right half is the right flipper (K). Pause, Launch and Nudge win over the flippers where they overlap.

A finger takes the role of the zone it is in now, so a thumb can slide from a flipper onto the next zone, and a held Launch or Nudge lets go when the finger slides off it.

## Pointer

For a game played with the mouse. No controls are drawn or pressed. The first finger down moves the pointer to the touch and holds the left mouse button until it lifts, so `Inputs::mouse` reads the same with a finger as with a mouse, and the game's own hit testing, buttons and drag and drop all work.

- Other fingers are ignored while one is down. A second finger does not take over the pointer.
- A tap that lands and lifts inside one frame still presses for that frame: the release waits for the next frame.
- The finger lifts when the app loses focus, goes to the background, the page is hidden or the system cancels the touch.
- There is no hover, since a finger has no pointer position while it is up. A game that needs a hover state must show it for the pressed finger only.

## PointerAndPinch

One finger works as in `Pointer`. Two fingers turn the mouse wheel: moving them apart turns it up (`mouse.wheel` above 0) and moving them together turns it down, so a game that already zooms with the wheel zooms with a pinch and needs no new code. The pointer sits midway between the fingers, so a game can zoom around it.

```rust,fragment
const TOUCH: TouchMode = TouchMode::PointerAndPinch;

// In tick:
if let Some(mouse) = inputs.mouse {
    state.zoom = (state.zoom + i32::from(mouse.wheel)).clamp(0, 8);
}
```

- A notch is a change of a quarter in the distance between the fingers, so doubling it is three notches, on any screen size. A fast pinch can give several notches in one tick, so read the number and not only its sign.
- Moving the fingers back gives the same number of notches the other way.
- Two fingers that land in the same frame never press. If the first finger landed earlier, its press ends as a canceled touch does: in `Space::Screen`, `Inputs::mouse` is `None` on that tick. In world space the button just comes up, so do nothing that cannot be undone on a release alone.
- After a pinch, no finger presses until every finger has lifted, so the finger left behind never taps.
- Pick `Pointer` for a game where a second finger may rest on the screen during a drag, since here it ends the drag.

On a Mac, a trackpad pinch turns the wheel at about the same rate in every game, whatever its touch mode, which makes a pinch easy to try without a phone. In a desktop browser it does not reach the game.

## Fingers

The first finger works as in `Pointer`, and up to five fingers are in `inputs.fingers`, an array of `Option<Finger>`. A finger keeps its place in the array from landing to lifting, and `pos` is in screen space, whatever `Game::mouse_space` says. `Touches` compares each tick with the last and says which fingers landed, are held or lifted.

```rust
use linterna::prelude::*;

#[derive(Clone, Default, serde::Serialize)]
struct State {
    touches: Touches,
    jumps: u32,
    aim: [i16; 2],
}

fn tick(state: &mut State, inputs: &Inputs) {
    state.touches.tick(&inputs.fingers);
    // A button the game draws itself, 200 by 150 with its top left corner at (1040, 540).
    if state.touches.landed().any(|t| t.is_in([1040, 540], [200, 150])) {
        state.jumps += 1;
    }
    // A thumb that landed on the left half aims by how far it has moved since.
    if let Some(thumb) = state.touches.held().find(|t| t.start[0] < 640) {
        state.aim = thumb.travel();
    }
}
```

- Only the first finger presses widgets, and while it holds one it is not in `fingers`. Draw your own buttons for the others, as above.
- Keep `Touches` in the state and hash it with `h.write(&state.touches)`.
- When the system takes a touch away, as for a swipe from the edge, the finger lifts. A paused browser page lets go of every finger.
- A mouse is not a finger: on a desktop `fingers` is empty, so read the mouse or the keys as well.
- Online play does not carry fingers.
- It has been tried with five fingers on one iPhone 17 Pro, and not on an iPad, on Android or in a phone's browser. `samples::phone` draws each finger with its place's number, to check one (see [Tilt, shake and haptics](motion-and-haptics.md#check-a-real-phone)).

## Let players move the controls

Hands and phones differ, so a player can move and resize each control, fade them, swap them left to right for left-handed play, and go back to the default. The choice is kept on the device. It only decides which key a finger presses and what is drawn: it never reaches a tick, a recording or a hash, so a replay is watched with the default controls and is the same whatever layout it was played with. A player who changes nothing keeps the positions on this page exactly.

- **To open the screen**, hold Start (in `Controls`) or Pause (in `DualControls` and `Pinball`) for two seconds with no other finger down. The game sees that press while it is held, so it may start or pause first.
- **On the screen**, drag a control to move it. Smaller and Bigger change the control touched last, from 50 to 200 percent. Fainter and Clearer change how strongly all of them are drawn, from 20 to 100 percent. Drag the panel by its title to reach a control under it. Done saves, and so do Escape and Android's Back.
- **In another window**, such as an opened folding phone, each control is as far from its usual place as the player put it, and is kept inside what the window shows.
- **While it is open** the game gets no input and no ticks, and turning the phone is not added up for later.

To open it from your own settings menu, call `ctx.adjust_touch_controls()` in the tick where the player picks it. It is an output like `ctx.rumble`, so it changes no state. Nothing happens without touch controls on the screen, in a replay or in a headless run.

`Game::TOUCH_ADJUST` says whether a player may do this. It is true for `Controls`, because the engine draws those, and false for every other mode, because your art would stay behind when the touch zones move. To allow it in `DualControls` or `Pinball`, draw each button where `DrawCtx::touch_controls` says it is, and set the constant:

```rust,fragment
const TOUCH: TouchMode = TouchMode::DualControls;
const TOUCH_ADJUST: bool = true;

fn draw_with(state: &State, ctx: &DrawCtx, out: &mut DrawList) {
    let controls = ctx.touch_controls::<Self>();
    if let Some(pause) = controls.spot(TouchControl::Pause) {
        // pause.at is the centre and pause.half the reach of the touch area, in screen pixels.
        // pause.scaled(40) is 40 pixels at the player's size, and controls.opacity is a percentage.
        draw_pause_icon(out, pause.at, pause.scaled(40), controls.opacity);
    }
}
```

`touch_controls` gives the default positions when nothing was changed, on a desktop and in a capture, so this is also the easy way to put your art on the right spots. In `DualControls`, Action answers on the whole right half until the player changes something; its spot is 88 units in from the right edge at y 610, under Secondary. In `Pinball` the flippers always stay the left and right halves.

The words on the screen are English unless your string tables have `linterna.touch.title`, `smaller`, `bigger`, `swap`, `fainter`, `clearer`, `reset` and `done`, and the controls' names `stick`, `action`, `secondary`, `start`, `pause`, `launch` and `nudge`, all under `linterna.touch.`.

## Where each mode works

| | iPhone and iPad | Android | Browser |
|---|---|---|---|
| `Controls` | yes | yes | yes |
| `DualControls` | yes | yes | yes |
| `Pinball` | yes | yes | yes |
| `Pointer` | yes | yes | yes |
| `PointerAndPinch` | yes | yes | yes |
| `Fingers` | yes | yes | yes |

The iPhone, iPad and Android apps share one runner, so they behave the same (see [Linterna on iPhone and iPad](../platforms/ios.md) and [Linterna on Android](../platforms/android.md)). Android is a preview.

A finger that lands on a widget is the widget's until it lifts and presses no control, so menus and panels work with a tap in every mode with controls. While a modal is open or a menu captures navigation, every finger is the widgets'.

In a browser the controls show from the first frame on a phone and after the first touch elsewhere, and hide once a gamepad is used. A few things differ from the apps:

- In a 3D game whose view turns with the pointer, only a finger that lands on a drawn control presses it. Every other finger turns the view, so there is no floating stick.
- The canvas takes `touch-action: none` in every mode, so taps and drags on it never zoom or scroll the page. A page that puts a game among other content needs room beside the canvas to scroll by. The browser's own mouse events that follow a touch are dropped, so a tap is never counted twice.

The layout a player adjusts is kept in `localStorage` as `linterna.touch.<game>`. Online matches in the browser have no touch controls. See [Run in the browser](../platforms/web.md).

## Limits

- Touch is sampled once a frame (about 16 ms), so a tap that lifts within one frame is only guaranteed in `Pointer`, `PointerAndPinch` and `Fingers` modes, where its release is held back a frame. A key that a touch control presses and releases inside one frame can be missed.
- Only one stick works at a time, and only its own half can start it: the left one, unless the player moved it or swapped the sides.
- A game cannot choose other positions itself. Only the player moves the controls; a game picks a mode, or leaves controls out and takes touches as UI widgets or with `Fingers`.
- Pinball needs the 720 by 1280 portrait screen (see [Portrait games and phones](portrait-and-phones.md)).
- A game cannot change its touch mode while it runs.
