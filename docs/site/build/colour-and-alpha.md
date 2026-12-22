---
title: "Colour and see-through shapes"
weight: 80
description: "The Color palette, Color::Rgba for any colour with alpha, DrawItem::Fill for see-through shapes, and blend modes."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers colours and shapes you can see through. `Color` names the engine's palette: `White`, `Gray`, `Red`, `Orange`, `Yellow`, `Green`, `Cyan`, `Blue`, `Purple`, `Pink`, `Black` and `Dim` (a dark slate), plus `Clear`, which is invisible and never drawn. It also has `Color::Rgba(Rgba)`, which holds any other colour, one you can see through included. `Rgba` is sRGB bytes with straight, not premultiplied, alpha, 255 opaque and 0 invisible: `Color::Rgba(Rgba::new(20, 30, 60, 160))`, or `Color::Black.with_alpha(128)` from a palette colour. A `Rgba` converts into a `Color` with `.into()`, a `Color` converts into an opaque `Rgba` with `.into()`, and `color.rgba()` gives any `Color` as an `Rgba`. A custom colour with alpha 0 draws nothing, like `Clear`.

Any draw item that takes a `Color` takes a custom one: `Rect`, `Circle`, `RectEx`, `Number`, sprite `tint`, text and text effect colours, and lights (a light's alpha scales its strength). A few items (`Fill`, `Polygon`, `Polyline`, `Target`) take an `Rgba` directly. In JSON a palette colour is its name (`"Red"`) and any other colour is a string, `"#rrggbb"` or `"#rrggbbaa"`.

`DrawItem::Fill` draws a rectangle or an ellipse (`FillShape::Rect` or `FillShape::Ellipse`, with a smooth edge) in an `Rgba`, in the world or on the screen. `center` and `half` (half the width and height) place it. It is ordered by `layer` with sprites and text (lowest first, then in list order), so a dimmed band can sit between the level and the words over it:

```rust
use linterna::game::FillShape;
use linterna::prelude::*;

let mut out = DrawList::default();
out.push_in(
    Space::Screen,
    9000,
    true,
    DrawItem::Fill {
        center: WorldPos::from_units(Fx::from_int(640), Fx::from_int(360)),
        half: Vec2Fx::new(Fx::from_int(640), Fx::from_int(110)),
        shape: FillShape::Rect,
        color: Color::Black.with_alpha(150),
        layer: 5,
    },
);
```

The plain shapes (`Rect`, `Circle`) are layer 0. They take any `Color`, so they can be see-through too, but use `Fill` when you want a layer or a choice between a rectangle and an ellipse.

## Blend modes

An item normally draws over what is behind it (`BlendMode::Alpha`). To draw it another way, push it with `push_blended`, giving a `linterna::game::BlendMode`: `Add` brightens (glows, sparks, fire), `Multiply` darkens (shadows, tinted glass), `Screen` brightens more gently than `Add`, and `Alpha` is the default:

```rust,fragment
out.push_blended(Space::World, 12, false, DrawItem::Circle { center: state.torch, radius: Fx::ONE, color: Color::Orange }, BlendMode::Add);
```

An item drawn with a material keeps `Alpha`. `push_blended` and `push_flashed` (see [Sprites](sprites.md)) are separate calls, so one item cannot have both.

What you draw is not part of the state hash.
