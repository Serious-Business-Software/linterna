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

The same screen and orientation settings apply on Android (see [Linterna on Android](../platforms/android.md), a preview). In the browser, the player places a portrait screen inside the page's safe area on a phone, but a game in `Controls`, `DualControls` or `Pinball` touch mode has no on-screen controls there (see [Run in the browser](../platforms/web.md)).
