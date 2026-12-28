---
title: "Gaussian splats"
weight: 27
description: "Bring a real place or thing into a 3D game from photographs: pack a .ply file of Gaussian splats, draw it among everything else, and what it costs."
engine_version: "%%ENGINE_VERSION%%"
---

A cloud of Gaussian splats is a real place or thing made from photographs. It is hundreds of thousands of soft, coloured, see-through ellipses, and shows leaves, hair, dust and reflections that are hard to model. Many tools and phone apps make one from a video, and save it as a `.ply` file.

It is good for scenery you look at: a garden, a statue, a room, a view through a window. It is not good for things that change, since its light is part of the picture: a lamp in your game does not light it, and nothing casts a shadow on it. Nothing in it is solid either, so add [colliders](physics.md) for what a player can touch.

## Pack a file

List it in the game's `assets.json`, by a name of your own:

```json
{
  "splats": {
    "garden": "scans/garden.ply",
    "statue": { "path": "scans/statue.ply", "max_splats": 100000, "scale": 1.5, "up": "-y" }
  }
}
```

```sh
cargo xtask assets <game>
```

This writes `packed/splats/*.l3d` and `src/splats.rs`, which has a constant for each cloud (`GARDEN`, `STATUE`) and `SPLATS`, the pack. Commit them and add `pub mod splats;` to `src/lib.rs`. The `.ply` files are large, and the game does not need them once they are packed.

| Setting | What it does | Unless you set it |
|---|---|---|
| `max_splats` | The most splats to keep, up to 1,000,000. Those that cover the most stay | 200,000 |
| `scale` | How many units of your game one unit of the file is | 1.0 |
| `up` | The axis of the file that points up: `"-y"`, `"y"` or `"z"` | `"-y"`, which most training tools write |

The step prints a warning when it leaves splats out: over `max_splats`, too faint to see, or with numbers that make no sense.

A packed splat takes 16 bytes before compression, and one in a `.ply` file 248. Colour that changes with the direction you look from (`f_rest`) is left out, so mirrors and wet floors look duller than in a splat viewer.

It reads the `.ply` that 3D Gaussian splatting tools write: binary little endian or text, with `x y z`, `f_dc_0` to `f_dc_2`, `opacity`, `scale_0` to `scale_2` and `rot_0` to `rot_3`. It refuses big endian files, compressed `.ply`, `.splat` and `.spz` files, and a `.ply` with a plain mesh or points, and says so.

## Draw a cloud

```rust
use linterna::prelude::*;

fn garden(id: u32, cloud: SplatCloud3dId, pos: WorldPos3, out: &mut DrawList3d) {
    out.push(
        id,
        DrawItem3d::SplatCloud {
            pose: Pose3d { pos, rot: QuatFx::IDENTITY },
            scale: Vec3Fx::ONE,
            cloud,
            tint: Color::White,
            cast_shadows: false,
        },
    );
}
```

Call it in `draw_3d` with a constant from `src/splats.rs`, such as `splats::GARDEN`. A cloud moves, turns and scales like a model, and is smoothed between ticks. `tint` multiplies its colours, and an alpha below 255 fades the whole cloud.

The colours of a splat file are finished colours, as in a photograph. Tone mapping changes them once more, so for a scene that is mostly splats use `Tonemap3d::None`:

```rust
use linterna::game::d3::{Environment3d, Tonemap3d};
use linterna::prelude::*;

let mut out = DrawList3d::new();
out.set_environment(Environment3d { tonemap: Tonemap3d::None, ..Environment3d::default() });
```

**Among other things.** Solid things hide the splats behind them, and splats cover the solid things behind them. Glass, particles and sprites inside a cloud cover only the splats behind them, and two clouds can reach into each other. Debug lines are drawn last. Fog covers splats like everything else.

**Shadows.** With `cast_shadows` the sun casts a cloud's shadow on the rest of the scene, from its largest 50,000 splats or so, wherever the camera is. Leave it off for a whole landscape: the shadow map stretches over everything that casts, so one huge cloud makes every shadow coarse.

**Split screen.** Each camera sorts the splats for itself, so every player sees the right order, and each costs as much as the first.

**Checking it.** `inspect_3d`, the framing and visibility checks and the depth, normal, id and wireframe [captures](checking.md) include clouds. Splats that hide less than three tenths of what is behind them are not in those captures.

## What it costs

How large splats are on the screen matters most: each pixel is painted once for every splat over it. A cloud that fills the screen from close by costs far more than the same cloud across a room.

A lower [level of detail](drawing.md#detail-and-frame-rate-on-a-phone) draws fewer splats of each cloud, the largest first and each a little larger:

| Level | The most splats of one cloud |
|---|---|
| `Full` | 1,000,000 |
| `High` | 400,000 |
| `Medium` | 200,000 |
| `Low` | 100,000 |

A cloud is sorted again only when the camera or the cloud turns, or other parts of it come into the picture. A camera that stands still costs almost nothing on the processor. On an Intel i5-13500 server:

| Splats | Sorting, while the camera turns | While it stands still | Packed file |
|---|---|---|---|
| 100,000 | 0.5 ms | under 0.01 ms | 0.5 MB |
| 200,000 | 0.9 ms | under 0.01 ms | 1.1 MB |
| 400,000 | 2.0 ms | 0.01 ms | 2.2 MB |
| 1,000,000 | 6.0 ms | 0.04 ms | 5.5 MB |

The files in that table hold a very even cloud made by code, and a real scan packs less well: count on up to 16 bytes a splat.

**No phone, browser or graphics card has been measured yet.** Start with the 200,000 splats you get when you set nothing, or 100,000 for a phone, and measure your own game with [`Play::speed_test`](drawing.md#detail-and-frame-rate-on-a-phone).

A cloud takes 16 bytes a splat in graphics memory and about as much again in the game's memory for sorting.

## Limits

- The importer has been tried only with files made by code, not with a real scan.
- No light, shadow or reflection in the game falls on a cloud.
- Colour that changes with the direction you look from is left out.
- A cloud is one solid thing: it cannot bend, and no bones move it.
- Splats are sorted by their middles, so large ones that cross each other can swap places as the camera turns.
- A cloud is cut at 32 places at most for the see-through things inside it. With more, some show in front of splats they are behind.
- The `.ply` can be up to 1 GB, and its splats up to 16,384 units from the origin after `scale`.
- A `.scene3d.json` level has no node for a cloud. Push it in `draw_3d`.
