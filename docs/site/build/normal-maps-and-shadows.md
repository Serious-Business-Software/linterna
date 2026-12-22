---
title: "Normal maps and shadows"
weight: 280
description: "Give sprites relief that lights shade with normal maps, and make lights cast shadows from occluders and tile maps."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers two ways to make lights look solid: normal maps, which let a light shade the bumps of a sprite, and shadows, which let walls block a light. Both build on the point lights described in [Light and background](light-and-background.md), and both are presentation only: they never change a hash or a replay.

## Normal maps

A normal map is an image the same size as a sprite whose colours say which way each pixel faces. A lit sprite with one shows bricks, cracks and folds that catch the light. Add the map in `assets.json` (see [Sprites](sprites.md)): a PNG takes `"normal": "art/wall_n.png"`, and an Aseprite file takes `normal_layers` naming the layers that hold the normals. Draw the sprite as usual; nothing in `draw` changes.

Only `DrawItem::Sprite`, `SpriteRect` and `SpriteEx` are shaded this way. Every other item is lit flat. A texel whose normal faces straight out looks the same as a sprite with no map, so a map only has to describe what is not flat. A normal map frame whose size differs from the image's is silently not used, so check the sizes when a map seems to do nothing. An item drawn over a mapped sprite with `BlendMode::Alpha` hides the relief beneath it.

How strongly a light shows relief depends on how high it sits above the ground. `RenderPlan::light_height(Fx)` sets that height in `Game::render`, from 1/16 to 4 (default 1/2). A low light skims the surface and shows every bump; a high one lights it evenly. Each pixel's brightness is multiplied by the normal's angle to the light divided by that height, limited to 0 through 2.

```rust,fragment
fn render(state: &State, plan: &mut RenderPlan) {
    plan.light_height(Fx(Fx::ONE.raw() / 4));
}
```

`RenderPlan::ambient_scale(AmbientScale::Perceptual)` is the other lighting control. It makes the ambient level feel evenly spaced; see [Light and background](light-and-background.md). `AmbientScale` is in `linterna::game::render`, not in the prelude.

## Shadows

Give a light `shadows` and walls stop it. `DrawItem::LightEx` is a `Light` with a `shadows` field, and `DrawItem::Occluder { origin, shape }` is a wall that casts them. An occluder is not drawn; it only blocks light, so draw the wall's own sprite as well. `OccluderShape` is in the prelude and is one of:

- `OccluderShape::rect(half)`, a box with the given half size around `origin`.
- `OccluderShape::Polygon`, a closed shape given as points relative to `origin`.
- `OccluderShape::Segments`, loose wall segments, for thin walls that have no inside.

For a tile map, do not push one occluder per tile. `world::draw_tile_occluders(map, min, max, id, out)` draws the outline of the solid tiles in a rectangle as one run of edges, so a room of walls costs only its boundary, and `world::draw_tile_occluders_where` takes your own test for which tiles are solid. `world::tile_occluder_segments` and `tile_occluder_segments_where` return the segments instead of drawing them. One call scans at most 1,048,576 tiles (1024 by 1024); a larger rectangle returns `DrawError::InvalidBounds`, so draw a map in screen-sized pieces.

Shadows have limits to plan around:

- At most 16 shadow-casting lights are drawn per frame, counting only lights with an edge in reach. A light past the limit still lights, without shadows.
- At most 2048 occluder edges are used per frame. A frame over that draws all of its lights unshadowed, so keep tile outlines to what is on screen.
- Each shadowed light costs two extra render passes. A few well-placed shadows look better than many.
- `Quality::Full` has a soft penumbra at the edge of a shadow. `Quality::Reduced`, the default on WebGL2, iOS and Android, has hard edges only. See [Split screen, render targets, shaders and post effects](split-screen-and-shaders.md).
