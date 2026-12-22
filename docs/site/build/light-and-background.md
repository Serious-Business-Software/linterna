---
title: "Light and background"
weight: 40
description: "Set the scene's background colour and ambient light level with two Game methods, add point lights with DrawItem::Light, and choose how ambient maps to brightness."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers the scene's base look: the background colour, the ambient light level and point lights. Two optional `Game` methods set the first two. `background` is the colour wherever nothing is drawn (`None`, the default, keeps the renderer's own). `ambient` is the world's base light level, from 0 (dark) to 255 (full daylight, the default). Both read the state, so they can change as the game goes on:

```rust,fragment
fn background(_state: &State) -> Option<Color> {
    Some(Color::Black)
}

fn ambient(_state: &State) -> u8 {
    40
}
```

With a low ambient level, `DrawItem::Light` brightens the world around a point. `intensity` 255 is full strength, and the light fades smoothly to nothing at `radius` (in world units). `color` tints the light and may be any `Color`; with a custom `Color::Rgba`, its alpha scales the light's strength. Lights add up, to at most full daylight. A light with `intensity` 0, a `radius` of 0 or less, or the colour `Color::Clear` (or a custom colour with alpha 0) draws nothing. Give each light a stable id like any other item:

```rust,fragment
out.push(
    10,
    false,
    DrawItem::Light {
        center: state.player,
        radius: Fx::from_int(5),
        color: Color::Yellow,
        intensity: 200,
    },
);
```

What lights do and do not touch:

- Lights only matter below full daylight. At the default ambient level of 255 the world is already fully lit, so a light changes nothing.
- Lights and the ambient level affect world items only. Items drawn in screen space (see [Screen space](screen-space.md)) keep their own colours, and lights are ignored there. Something that must stay bright on a dark field, such as a HUD or a pickup, goes in screen space.
- Each camera and each render target can set its own ambient level with `.ambient(n)` on its description, instead of the game's. See [Split screen, render targets, shaders and post effects](split-screen-and-shaders.md). Lights apply per camera and per target.

## Ambient scale and light height

`RenderPlan::ambient_scale(AmbientScale::Perceptual)` changes how the ambient level maps to brightness. It is in `linterna::game::render`, not in the prelude. The default, `Linear`, treats the level as a straight multiplier of the sRGB colours, so ambient 64 shows as sRGB 137; `Perceptual` shows 64 as 64, which matches how a darkness slider feels. `RenderPlan::light_height(Fx)` sets how high lights sit above the ground for normal-mapped sprites (1/16 to 4, default 1/2); see [Normal maps and shadows](normal-maps-and-shadows.md), which also covers lights that cast shadows.

The light pass is plain presentation: it never changes a hash or a replay.
