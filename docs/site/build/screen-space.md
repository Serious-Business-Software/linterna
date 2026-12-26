---
title: "Screen space"
weight: 60
description: "Draw scores, menus and other items on a fixed virtual screen with out.push_in(Space::Screen, ...) instead of in the world."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers drawing items on a fixed screen instead of in the world. `out.push(...)` places an item in the world, under the game's `View`. `out.push_in(Space::Screen, ...)` places it on a fixed virtual screen instead, for scores and menus that stay put while the camera moves.

The default screen is 1280 by 720 units with one unit per virtual pixel (`linterna::game::SCREEN_SIZE` holds those numbers). A portrait game uses 720 by 1280, set with `Game::SCREEN`; see [Portrait games and phones](portrait-and-phones.md). The origin is at the top left and y points down (the world's y points up). The screen is scaled to the window with letterboxing, and screen items draw above every world item. To draw in the bars beside it on a wide phone, set `Screen::LANDSCAPE.bleed(true)` and lay out with `ctx.window_view::<Self>()` (see [Portrait games and phones](portrait-and-phones.md)).

Lights and the ambient level do not affect screen items (see [Light and background](light-and-background.md)). There is no per-item "unlit" flag: something that must stay fully lit on a dark field (a pickup, a HUD) goes in screen space, converting its world position to the screen yourself if it moves with the world.

```rust
use linterna::prelude::*;

let mut out = DrawList::default();
let coins = 12;
// A score 64 pixels from the left and 40 down from the top.
out.push_in(
    Space::Screen,
    20,
    false,
    DrawItem::Number {
        pos: WorldPos::from_units(Fx::from_int(64), Fx::from_int(40)),
        value: coins,
        digit_height: Fx::from_int(32),
        color: Color::White,
    },
);
```

The number after the space is the item's id. Keep it the same for the same thing from one tick to the next, so the renderer can pair the item with its previous position and interpolate between ticks, and use each id once per kind of item and space. The `bool` after it is `snap`: `true` means "do not interpolate from the previous position", which is right for an item that just appeared or jumped.

Screen items take custom `Color::Rgba` colours and blend modes like world items do (see [Colour and see-through shapes](colour-and-alpha.md)).
