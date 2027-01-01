---
title: "Gaussian splats"
weight: 27
description: "Bring a real place or thing into a 3D game from photographs: pack a .ply file of Gaussian splats, draw it among everything else, light it, bend it with a skeleton, and what it costs."
engine_version: "%%ENGINE_VERSION%%"
---

A cloud of Gaussian splats is a real place or thing made from photographs. It is hundreds of thousands of soft, coloured, see-through ellipses, and shows leaves, hair, dust and reflections that are hard to model. Many tools and phone apps make one from a video, and save it as a `.ply` file.

It is good for scenery you look at: a garden, a statue, a room, a view through a window. By itself it keeps the light of its photographs: a lamp in your game does not light it, and nothing casts a shadow on it. You can ask for both, see [Light on a cloud](#light-on-a-cloud), and a scan of a person or an animal can [follow a skeleton](#a-cloud-that-follows-a-skeleton). Nothing in it is solid, so add [colliders](physics.md) for what a player can touch.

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
| `turn` | Degrees to turn it by about the axis that points up, after `up` and `scale` | 0 |
| `move` | Units to move it by, as `[x, y, z]`, after `turn` | `[0, 0, 0]` |
| `lit` | Works out which way each splat faces, for a cloud that takes the light of the game | `false` |
| `skin` | The name of an entry of `models`, whose skeleton moves the cloud | None |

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

### Put a cloud in a level

A `SplatCloud` payload places a packed cloud on a [scene node](scenes.md).

```json
{
  "nodes": {
    "sculpture": {
      "pos": ["2", "0", "-3"],
      "payload": { "kind": "SplatCloud", "id": "statue" }
    }
  }
}
```

The node inherits its parent's transform. Set `tint` in the payload to four RGBA bytes to multiply the cloud's colours, or use the default white. Set `cast_shadows` to `true` to cast shadows.

Call `draw_splats` alongside your usual scene drawing. Resolve each payload's `id` to the corresponding packed cloud. The example below takes the generated `splats::STATUE` constant as `statue`.

```rust
use linterna::prelude::*;
use linterna::scene3d::Scene3d;

fn draw_level(scene: &Scene3d, statue: SplatCloud3dId, out: &mut DrawList3d) {
    scene.draw(out);
    scene.draw_splats(out, |id| (id == "statue").then_some(statue));
}
```

The lookup returns `None` for an unknown asset, and the scene skips that cloud. For a cloud that takes scene lights or follows bones, use the [lighting](#light-on-a-cloud) or [skinning](#a-cloud-that-follows-a-skeleton) API.

## Light on a cloud

Set `"lit": true` for it in `assets.json`, pack again, and draw it with `DrawItem3d::LiveSplatCloud`:

```rust
use linterna::prelude::*;

fn statue(id: u32, cloud: SplatCloud3dId, pos: WorldPos3, out: &mut DrawList3d) {
    out.push(
        id,
        DrawItem3d::LiveSplatCloud {
            pose: Pose3d { pos, rot: QuatFx::IDENTITY },
            scale: Vec3Fx::ONE,
            cloud,
            tint: Color::White,
            light: Some(SplatLight3d::default()),
            skin_pose: Default::default(),
            cast_shadows: true,
        },
    );
}
```

The sun and its shadows, the sky, and the first 8 point and spot lights fall on it, or up to 128 in each view with [`Lighting3d`](lighting.md). It is as bright as a rough mesh of the same colour beside it.

**The light of the photographs stays.** A scan has the light and the shadows of its photographs in its colours. Nothing can take them out again, and the light of the game multiplies them: a side that was dark in the photographs stays dark under your lamp. A scan made under flat, even light, such as an overcast sky, works best. Two numbers of `SplatLight3d` balance the two. `baked` is how much of the photographs shows by itself, 0 unless you set it, and more than 1 glows. `strength` is how strong the light of the scene is, 1 unless you set it.

**Which way a splat faces.** A splat is a flat ellipse, and faces along its thinnest side. With `lit` the packer smooths this over the splats near it. Without `lit` a cloud still takes light, but looks speckled. Round splats face no way, so they take the mean of the light from all sides: hair, leaves and smoke look soft. A splat is lit on the side that you see, so a thin sheet seen from behind is lit from behind.

**Shine.** A cloud is matt unless something says otherwise. `gloss` of `SplatLight3d` gives it highlights from the sun, point and spot lights and a reflection of the sky, about as a mesh of the same material has them:

```rust
use linterna::prelude::*;

/// Wet stone: the same all over the cloud.
fn wet() -> SplatLight3d {
    SplatLight3d {
        gloss: SplatGloss3d::Even { roughness: Fx::ratio(35, 100), metallic: Fx::ZERO },
        ..SplatLight3d::default()
    }
}
```

Some training tools write a `roughness` and a `metallic` for each splat into the `.ply`. Set `"gloss": true` for the cloud in `assets.json` to keep them. `SplatGloss3d::Packed`, the default, then uses them, and `Matt` leaves them out. The packer refuses the setting for a file that has neither. If the numbers are not from 0 to 1, it takes them for trained numbers before a sigmoid and prints that.

Below a roughness of 0.3 a cloud stays at 0.3, because its splats do not face evenly enough for a sharp reflection. Round splats stay matt. A scan already has the highlights of its photographs in its colours, and the new ones come on top.

Point and spot lights have shadows on it with [`set_lamp_shadows`](lighting.md#shadows-from-lamps), but a cloud casts none from them. The light between near surfaces of `Lighting3d` leaves clouds out.

## A cloud that follows a skeleton

A scan of a character can move with the skeleton of a model of it. You need that model, a `.glb` with a skin, of the same shape and in the same pose as the scan. It can be rough, since the game does not have to draw it.

```json
{
  "models": { "hero": "models/hero.glb" },
  "splats": {
    "hero_scan": { "path": "scans/hero.ply", "scale": 1.5, "turn": 90, "move": [0, 0.1, 0], "lit": true, "skin": "hero" }
  }
}
```

Lay the scan over the model with `scale`, `turn` and `move`. The packer then gives each splat the bones of the nearest point of the model, up to four. When more than one splat in ten lies away from the model, it prints a warning with the box of each, which shows how far off they are. Draw both once, side by side and then in one place, to check.

Animate a `Skeleton3d` with the model's rig as in [Animate a character](models-and-animation.md#animate-a-character), and hand its pose to the cloud in place of the mesh:

```rust
use linterna::prelude::*;
use linterna::skel3d::{Skeleton3d, SkeletonData3d};

fn hero(hero: &Skeleton3d, rig: &SkeletonData3d, cloud: SplatCloud3dId, pose: Pose3d, out: &mut DrawList3d) {
    let skin_pose = hero.skin_pose(rig, out);
    out.push(
        20,
        DrawItem3d::LiveSplatCloud {
            pose,
            scale: Vec3Fx::ONE,
            cloud,
            tint: Color::White,
            light: Some(SplatLight3d::default()),
            skin_pose,
            cast_shadows: true,
        },
    );
}
```

Its order, its shadow, its light and the captures all follow the pose, and it is smoothed between ticks. Light and skeleton do not need each other: `light: None` keeps the light of the photographs, and an empty `skin_pose` shows the cloud as it was scanned. Several characters can share one cloud, each with its own pose.

The boxes that `inspect_3d` and the framing and visibility checks use are those of the cloud as it was scanned, whatever its pose.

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

Light and bones cost more, and only for the clouds that use them. The time for a whole frame of 640 by 360 with 200,000 splats, a sun, a lamp and a still camera, on the same server. It has no graphics card, so its processor also paints the pixels, and only the differences say something:

| Cloud | A frame |
|---|---|
| `SplatCloud` | 102 to 114 ms |
| `LiveSplatCloud`, lit | 141 to 159 ms |
| `LiveSplatCloud`, posed | 129 to 138 ms |
| `LiveSplatCloud`, lit and posed | 164 to 173 ms |

A posed cloud is posed and sorted again in each frame in which its pose changes. Posing took 2.4 ms of that for 200,000 splats, so give a character 50,000 or fewer. `cargo run --release -p render --features d3 --example splats_lit_posed` measures this on your machine.

**No phone, browser or graphics card has been measured yet.** Start with the 200,000 splats you get when you set nothing, or 100,000 for a phone, and measure your own game with [`Play::speed_test`](drawing.md#detail-and-frame-rate-on-a-phone).

A cloud takes 16 bytes a splat in graphics memory and about as much again in the game's memory for sorting. One that is drawn lit or posed takes 16 more in graphics memory, and each pose as much as sorting does. In the packed file, before compression, `lit` adds 3 bytes a splat and `skin` 8.

## Limits

- The importer has been tried only with files made by code, not with a real scan.
- A `SplatCloud` takes no light or shadow of the game, only a `LiveSplatCloud` does. Reflections and the light between near surfaces leave both out.
- The light of the photographs cannot be taken out of the colours.
- A lit cloud has no setting for the glow of a part, and shines no sharper than at a roughness of 0.3. Shine has been tried only with clouds made by code, and not on a phone or in a browser.
- Colour that changes with the direction you look from is left out.
- A cloud bends only with the skeleton of a packed model of the same thing, of up to 256 bones. Morph targets do not move it.
- Where a scan bends far, its splats spread, and gaps can show at the outside of a joint.
- 0.18.0 cannot load clouds. An engine that loads clouds but does not know `lit` and `skin` passes over them, and shows the cloud as it was scanned.
- Splats are sorted by their middles, so large ones that cross each other can swap places as the camera turns.
- A cloud is cut at 32 places at most for the see-through things inside it. With more, some show in front of splats they are behind.
- The `.ply` can be up to 1 GB, and its splats up to 16,384 units from the origin after `scale`.
