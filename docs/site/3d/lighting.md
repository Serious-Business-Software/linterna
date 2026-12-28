---
title: "More light in 3D"
weight: 22
description: "Up to 128 point and spot lights in a 3D scene, darker corners where surfaces meet, and light that bounces between near surfaces in their own colour: how to turn it on, what takes part, what it costs and its limits."
engine_version: "%%ENGINE_VERSION%%"
---

A 3D scene uses its first eight point and spot lights, and light does not travel from one surface to another. One call changes both for the scenes that want it:

```rust
use linterna::d3::Light3dKind;
use linterna::prelude::*;

fn light_the_cave(torches: &[WorldPos3], out: &mut DrawList3d) {
    out.set_lighting(Lighting3d::default());
    for (i, &pos) in torches.iter().enumerate() {
        out.push(
            100 + i as u32,
            DrawItem3d::Light {
                kind: Light3dKind::Point { pos, range: Fx::from_int(6) },
                color: Color::Yellow,
                intensity: Fx::from_int(3),
                shadows: false,
            },
        );
    }
}
```

Call it in `draw_3d` on every frame that should have it. A scene that does not call it is drawn exactly as before, byte for byte, and pays nothing: no pipeline, texture or pass is made. The setting is part of the drawing, not of the game's state, so it never changes a hash or a replay.

## The three numbers

| Field of `Lighting3d` | What it does | Default |
|---|---|---|
| `contact` | How much of the sky's light near surfaces keep out, from 0 to 1. Corners, creases and the foot of a wall get darker | 1 |
| `bounce` | How much of the light that leaves near surfaces arrives, from 0 to 1. A sunlit red wall makes the white floor beside it a little red, and a white one leaves it white | 1 |
| `reach` | How far apart two surfaces can be and still do this, in units. The effect fades from half this distance | 1 |

Set `reach` to about the size of the things that should ground each other: 1 for people and furniture in metres, more for buildings. `Lighting3d::LIGHTS_ONLY` gives the 128 lights and nothing between surfaces, which is the cheaper half.

`contact` and `bounce` do not depend on each other. With a `bounce` above `contact`, light is added without taking any away, so a closed corner can get brighter than it was. Keep them equal for a natural look. White surfaces then darken little where they meet, as in life, because they hand back most of what they keep out. Dark and coloured ones darken more. For stronger corners, lower `bounce`.

## What takes part

| Kind | All 128 lights | Is darkened and lit by near surfaces | Darkens and lights near surfaces |
|---|---|---|---|
| Primitives, packed models, skinned models, generated meshes, height fields and tile extrusions, solid or cut out | Yes | Yes | Yes |
| The same, see-through | Yes | No | No |
| Billboards and lit particles | Yes | No | No |
| Unlit materials | No | No | Yes, with the colour they show |
| Splats of a `LiveSplatCloud` with `light` | Yes | No | No |
| Other splats, debug lines, sky | No | No | No |

Everything is still drawn, in the same order of depth. Fog, tone mapping, shadows and the depth, normal, id and wireframe captures do not change.

The light that a surface hands on includes its `emissive`, so a glowing sign lights the wall right beside it. For light that travels further than `reach`, add a `Light`.

## What it costs

Measured on an Apple M4 Pro without a window, two runs of a room with 18 solid things, a cloud of 400 splats and a sun with shadows. The times are for the whole 3D frame, processor and graphics together.

| Point lights | Size | Off | Lights only | Everything |
|---|---|---|---|---|
| 8 | 1280 by 720 | 0.9 to 1.0 ms | 1.1 to 1.5 ms | 1.4 to 1.5 ms |
| 32 | 1280 by 720 | 0.9 to 1.1 ms | 1.1 ms | 1.4 ms |
| 128 | 1280 by 720 | 1.0 to 1.1 ms | 1.1 to 1.3 ms | 1.8 ms |
| 8 | 1920 by 1080 | 1.1 ms | 0.8 to 1.4 ms | 2.2 to 2.3 ms |
| 32 | 1920 by 1080 | 1.1 to 1.2 ms | 1.2 to 1.3 ms | 2.4 to 2.5 ms |
| 128 | 1920 by 1080 | 1.1 to 1.2 ms | 1.6 to 1.7 ms | 3.6 to 3.8 ms |

Off, only eight of the lights shine. What costs is how many lights reach the same place, so give each a short `range`. Light between surfaces draws every solid thing once more for each camera, and takes 11 MB of graphics memory at 1280 by 720 and 26 MB at 1920 by 1080. The lists of lights take 64 KB.

The first frame with the setting makes the pipelines for the kinds of things that your game has drawn, up to about 50, and took 41 to 43 ms in that room, against 15 to 22 ms without. Turn it on while a level loads, not in the middle of play. Pipelines stay when you turn it off, and the textures go.

Lower levels of [detail](drawing.md#detail-and-frame-rate-on-a-phone) look for near surfaces in fewer places: 36 for each pixel at `Full`, 24 at `High`, 16 at `Medium` and 8 at `Low`. `Quality::Reduced` gets 16 at most.

**No phone, browser or OpenGL ES device has been tried yet.** Measure your own game there with [`Play::speed_test`](drawing.md#detail-and-frame-rate-on-a-phone).

## Limits

- At most 128 point and spot lights shine in one camera's view. Lights that the view does not reach are dropped first, and then the ones pushed last. The console says so once.
- Point and spot lights cast no shadows, with or without this setting. Keep their `range` short, or they shine through walls.
- Only surfaces in the picture count. A wall just outside the edge, or hidden behind something, neither darkens nor lights the floor beside it, so the effect can change at the edges as the camera moves.
- Light bounces once.
- It is found at half the size of the picture, or a third at `Detail::Low`, so things a pixel or two wide do not get it.
- A device that cannot draw to a texture of four whole numbers a pixel shows all the lights without the light between surfaces, and the console says so once. OpenGL ES 3.0 and WebGL2 require that format.
- Every picture stands alone. Nothing is kept from the one before, so split screen, seeking and captures show the same frame the same way.
