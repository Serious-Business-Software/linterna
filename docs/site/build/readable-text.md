---
title: "Text that reads over anything"
weight: 140
description: "Draw text with a drop shadow or an outline using DrawItem::StyledText, scaled text sizes, and font chains with fallbacks."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers drawing text that stays readable over busy backgrounds. `DrawItem::StyledText` is `DrawItem::Text` with an `effect` drawn under the letters in the same layer: `TextEffect::Shadow { color, offset: [2, 2] }` for a drop shadow, or `TextEffect::Outline { color, width: 1 }` for a rim. Offsets are in layout pixels, right and down (one layout pixel is one unit in either space), and the effect colour is any `Color`. An outline is copies of the text moved `width` pixels in each of the eight directions, so 1 or 2 reads best; wider rims show gaps at the corners.

```rust
use linterna::game::text::Align;
use linterna::game::TextEffect;
use linterna::prelude::*;

let mut out = DrawList::default();
out.push_in(
    Space::Screen,
    30,
    false,
    DrawItem::StyledText {
        pos: WorldPos::from_units(Fx::from_int(640), Fx::from_int(40)),
        text: "Level 3".to_string(),
        font: FontId::DEFAULT,
        px: 32,
        color: Color::White,
        align: Align::Center,
        max_width: None,
        layer: 0,
        effect: TextEffect::Outline { color: Color::Black, width: 1 },
    },
);
```

`pos` is the top of the text box and, by `align` (`Align::Left`, `Center` or `Right`), its left edge, centre or right edge. Text wraps at `max_width` when you give one.

The default font is Atkinson Hyperlegible, packed at 12, 16, 20, 24, 32, 40, 48 and 64 px. Text asked for at another `px` is still drawn: it uses the nearest packed size (the larger one on a tie) and is scaled to fit. `FontId::DEFAULT.measure_scaled(px, text)` gives the size a piece of text will take at any size, and `scaled_layout` its layout. `measure` and `layout` answer only for packed sizes, and give `None` for any other. Text that cannot draw at all (0 px, or a font packed at no size) prints `render: text at N px is not drawn` once.

A `FontId` is a chain: the first font draws each character it has, and a character it lacks comes from the next font in the chain. Build one with `FontId::new(&A).with_fallbacks(&[&B, &DEFAULT_FONT])`, with at most 7 fallbacks. A frame draws one chain (the one on the first text item). `FontAsset::new(json, png_bytes)` is a const that builds a font from its packed description and image. The `cargo xtask fonts` command, which packs fonts from `assets/fonts/fonts.json`, works only inside the engine's own repository; a game elsewhere uses the default font or a `FontAsset` built from a font that is already packed.
