---
title: "Portrait games and phones"
weight: 70
description: "Pick a portrait virtual screen with const SCREEN: Screen, and how the runner places it on phones and desktop windows."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers games held upright on a phone. A game picks its virtual screen with `const SCREEN: Screen`. The default is `Screen::LANDSCAPE` (1280 by 720, as in [Screen space](screen-space.md)); `Screen::PORTRAIT` is 720 by 1280 for phone games held upright. Everything in screen space (draw items, widgets, toasts, captions, touch controls and pointer positions) then uses the portrait screen's pixels, with the origin still at the top left.

```rust,fragment
impl Game for MyGame {
    const SCREEN: Screen = Screen::PORTRAIT;
    // ...
}
```

`SCREEN` shapes the frame only. To keep a phone or tablet from rotating the game, also set `const ORIENTATION: Orientation = Orientation::Portrait`; desktop windows ignore it.

The runner places the screen in the window or display as a frame of the right shape. On a phone it fills the width inside the safe area and sits at the bottom, above the home indicator, so thumbs reach it; elsewhere it is centred. A portrait screen bleeds: screen items drawn past the frame show in the bars around it, so a backdrop drawn larger than the screen fills a tall phone edge to edge. Widgets and taps stay inside the frame. `DrawCtx::screen` (a `ScreenView` with `left`, `top`, `right` and `bottom` in virtual pixels) tells `draw_with` how much of the screen is visible on this device, if the game wants to fill it. `Screen::PORTRAIT` supports safe areas down to 320 by 568 points.

Make every tap target at least 44 points (`Screen::PORTRAIT.points(44)`, 100 virtual pixels) and keep it 16 points (`points(16)`, 37 pixels) in from the frame's edges, clear of rounded corners. The UI toolkit's hit areas already grow to the screen's `touch_target` (100 on the portrait screen, 48 on the landscape one) where there is room.

A desktop window for a portrait game opens tall (405 by 720 logical pixels, the screen scaled to fit the landscape window size). `game-capture` captures a portrait game at 720 by 1280 unless given another `--size`, and so does the F9 bug report screenshot. The `Screenshots` helper (`linterna::screenshot`) draws at the size you pass it, placing the game's screen in the image as a window of that size would. In tests, `Screenshots::set_device(insets, phone)` captures as a phone with insets (in drawable pixels: left, top, right, bottom). The agent interface's `capture` command also takes an explicit `size`.

A portrait game that is played by tapping and dragging sets `const TOUCH: TouchMode = TouchMode::Pointer` (or `TouchMode::PointerAndPinch`, to zoom with two fingers), and a portrait pinball table uses `TouchMode::Pinball`, whose touch zones are fixed positions on this 720 by 1280 screen. `TouchMode::Fingers` gives the game every finger. See [Touch modes](touch-modes.md). For the motion sensors and named taps, see [Tilt, shake and haptics](motion-and-haptics.md). To read the screen to a blind player, see [Screen readers](screen-readers.md).

Limits at this version: the title and pause menus of `Shell` (see [A title screen](title-screen.md)) only lay out on the landscape screen, so a portrait game cannot be played inside a `Shell`. Build the game's own menus with widgets instead, as the sample does.

`samples::portrait` is a complete example: a title menu, a round with a pause button in the top corner, and a settings dialog, with goldens on three devices in `crates/samples/tests/portrait_ui_matches_goldens.rs`. Play it with `cargo run -p samples --bin portrait`.

## Windows that change size, and folding phones

A player resizes a window, shares an iPad's screen between two apps, or opens a folding phone while a game runs. Every host follows at once: it places the game's screen in the new window and draws the state again, without a tick and without telling the game. A game that does nothing about it keeps working: the world fills the window and the screen's frame stays whole in the middle.

- **Fingers let go.** When the frame moves, held keys and buttons are released and a drag is canceled. A finger that is still on the glass does nothing until it lifts and lands again. Bending a phone moves nothing, so a finger stays down.
- **The stick and Action** of `TouchMode::Controls` sit at the bottom of the window's safe part when that is lower than the frame, so a landscape game on an upright screen has them under the thumbs. They keep clear of a side that the device covers, such as the camera strip of a closed iPhone Duo. They show in the bars beside the frame too. A layout the player chose is kept as how far each control was moved, so it returns when the window does.
- **To use the extra room**, set `Screen::LANDSCAPE.bleed(true)` and read `ctx.window_view::<Self>()` in `Game::draw_with`. It has `shown` (everything the window shows), `safe` (the part clear of the camera and the system's bars) and `fold` (the strip where the screen folds and whether it is bent, on an iPhone that folds), all in the screen's virtual pixels. `shown.is_upright()` tells the two shapes apart.
- **It is not an input.** The size, the safe part and the fold are never in a tick, the state, a recording or a hash, so a replay is the same in any window. Lay out with them only what you draw. Buttons are widgets, which stay in the frame.
- **Widgets at `Place::safe`** keep clear of the part of the frame that the device covers: the camera strip of a closed iPhone Duo on its side, and the home indicator of a phone on its side. In a landscape game on an ordinary iPhone, a widget at the bottom of `Place::safe` therefore sits above the home indicator, about 38 of the 720 pixels higher than in versions before this. Leave room for it: a row as wide as the frame does not fit beside the strip. `Place::screen` uses the whole frame. Captions keep clear too.
- **An orientation is a wish.** `Game::ORIENTATION` is ignored by an iPad, also when the game has the whole screen, and by the inner screen of an iPhone Duo, so a landscape game can be in an upright window. Look at it there: `Screenshots::set_device` and `Screenshots::set_fold` capture as such a phone.

`samples::phone` draws the window's edge, the safe part and the fold as the game is told them. This was tried on the iPhone Duo simulator and not on a phone that folds; see [Linterna on iPhone and iPad](../platforms/ios.md#what-does-not-work-yet).

The same screen and orientation settings apply on Android (see [Linterna on Android](../platforms/android.md), a preview). In the browser, the player places a portrait screen inside the page's safe area on a phone, and every touch mode works there (see [Run in the browser](../platforms/web.md)).
