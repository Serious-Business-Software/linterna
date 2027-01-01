---
title: "More light in 3D"
weight: 22
description: "Up to 128 point and spot lights in a 3D scene, shadows from those lights, darker corners where surfaces meet, and light that bounces between near surfaces in their own colour: how to turn it on, what takes part, what it costs and its limits."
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

## Shadows from lamps

By themselves point and spot lights shine through walls. A second call lets them cast shadows:

```rust
use linterna::d3::Light3dKind;
use linterna::prelude::*;

fn light_the_hall(torch: WorldPos3, out: &mut DrawList3d) {
    out.set_lighting(Lighting3d::default());
    out.set_lamp_shadows(LampShadows3d::default());
    out.push(
        100,
        DrawItem3d::Light {
            kind: Light3dKind::Point { pos: torch, range: Fx::from_int(6) },
            color: Color::Yellow,
            intensity: Fx::from_int(3),
            shadows: true,
        },
    );
}
```

Only lights with `shadows: true` cast, and only things with `cast_shadows: true` are in their way. Call it on every frame, as `set_lighting`. Without `set_lighting` the scene gets `Lighting3d::LIGHTS_ONLY`. Without `set_lamp_shadows`, `shadows: true` on a point or spot light does nothing, and the scene is drawn as before, byte for byte.

**Turn off `cast_shadows` on the lantern, and on the flame.** A lamp inside something that casts is a lamp in a closed box. Things nearer to it than a hundredth of its range never cast.

**How many.** `LampShadows3d::new(4)` lets at most 4 lamps of each camera's view cast at the same time, and the default is 8. The [level of detail](drawing.md#detail-and-frame-rate-on-a-phone) can lower it:

| Level | Lamps that cast | Map of a lamp, for each side | Graphics memory |
|---|---|---|---|
| `Full` | 8 | 512 | 48 MiB |
| `High` | 8 | 256 | 12 MiB |
| `Medium`, and `Quality::Reduced` at most | 4 | 256 | 6 MiB |
| `Low` | 2 | 256 | 3 MiB |

When more lamps ask, the near, strong and far-reaching ones win. So that nothing pops, the shadow of a lamp fades out before another takes its place: a lamp that matters less than a tenth more than the best one left out has a weak shadow. The price is that lamps which matter exactly the same get none at all. Nine equal torches around the camera, all with `shadows: true`, all shine through walls. Mark only the lamps that matter, and vary their strength.

**What casts and what is shaded.** All that casts a shadow of the sun casts one here too, with one exception: clouds of splats. Shadows fall on all that the lights reach, lit particles and a `LiveSplatCloud` with `light` too. Each particle and each splat is dark or bright as a whole. A wall with `double_sided` casts from both sides. Any other casts only when its front faces the light, so give walls a thickness.

**What it costs.** Measured on an Apple M4 Pro without a window at 1920 by 1080, in a room with torches where as many cast as the level lets. This is what the shadows add to a frame, in milliseconds:

| Level | Still room, graphics | Still room, processor | 40 balls roll, graphics | 40 balls roll, processor |
|---|---|---|---|---|
| `Full` | 1.0 to 1.3 | 0.2 to 0.3 | 1.8 to 2.2 | 0.7 to 0.8 |
| `High` | 0.7 to 1.0 | 0.2 to 0.3 | 1.4 to 1.6 | 0.6 to 0.7 |
| `Medium` | 0.3 to 0.7 | 0.1 | 0.6 to 1.2 | 0.3 to 0.4 |
| `Low` | 0.1 | 0.1 | 0.3 | 0.2 |

A point light draws up to six maps and a spot light one, if its `outer_cone` is at most 60 degrees, so spots are much cheaper. A map in which nothing changed is kept for the next frame, also when the camera moves. A torch can flicker by its `intensity` or `color` and keep its maps, but one that moves or changes its `range` draws them again. Maps with characters, generated meshes, ground that players dig, blobs, billboards or models with [clusters](drawing.md#large-models) in them are drawn in every frame. Short ranges help most, since a lamp draws only what its range reaches.

To measure it yourself, run `cargo run --release -p render --features d3 --example lamp_shadows`.

## What takes part

| Kind | All 128 lights | Is darkened and lit by near surfaces | Darkens and lights near surfaces |
|---|---|---|---|
| Primitives, packed models, skinned models, generated meshes, height fields and tile extrusions, solid or cut out | Yes | Yes | Yes |
| The same, see-through | Yes | No | No |
| Billboards and lit particles | Yes | No | No |
| Unlit materials | No | No | Yes, with the colour they show |
| Splats of a `LiveSplatCloud` with `light` | Yes | No | No |
| Other splats, debug lines, sky | No | No | No |

Everything is still drawn, in the same order of depth. Fog, tone mapping, the shadow of the sun and the depth, normal, id and wireframe captures do not change.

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

**No phone has been tried yet.** In a browser, only a small scene with [shadows from lamps](#shadows-from-lamps) has been drawn, in desktop Chrome with WebGL2, and no times were measured there. Measure your own game there with [`Play::speed_test`](drawing.md#detail-and-frame-rate-on-a-phone).

## Limits

- At most 128 point and spot lights shine in one camera's view. Lights that the view does not reach are dropped first, and then the ones pushed last. The console says so once.
- Point and spot lights cast shadows only with [`set_lamp_shadows`](#shadows-from-lamps), and at most 8 in a view. Keep the `range` of the others short, or they shine through walls.
- Round things are made of flat parts, so near the edge of their lit side they can darken themselves a little.
- Shadows of lamps have hard edges, and see-through things cast none. `set_shadow_radius_texels` is for the sun.
- Only surfaces in the picture count. A wall just outside the edge, or hidden behind something, neither darkens nor lights the floor beside it, so the effect can change at the edges as the camera moves.
- Light bounces once.
- It is found at half the size of the picture, or a third at `Detail::Low`, so things a pixel or two wide do not get it.
- A device that cannot draw to a texture of four whole numbers a pixel shows all the lights without the light between surfaces, and the console says so once. OpenGL ES 3.0 and WebGL2 require that format.
- Every picture stands alone. Maps of lamps that are kept are the same as new ones, so split screen, seeking and captures show the same frame the same way.
