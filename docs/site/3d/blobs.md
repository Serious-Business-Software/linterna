---
title: "Slimes and other soft bodies"
weight: 31
description: "Balls and capsules that melt into one skin while they move: a slime in a few lines, how to shoot at it, how it splits and melts together, what it costs, and its limits."
engine_version: "%%ENGINE_VERSION%%"
---

A `Blob3` is a list of up to 32 balls and capsules with one skin around all of them. Where two come near, they melt together, and where they part, the skin tears. Use it for a slime, lava, a ghost, or a creature made of a few thick limbs.

You move the balls, in any way you like: with springs, with physics bodies, or along the bones of a skeleton. The engine makes the skin.

## A slime

Keep the balls in your state, and make the blob from them whenever you need it:

```rust
use linterna::prelude::*;

/// The skin of some balls, given as places from the middle and radii.
fn skin(balls: &[(Vec3Fx, Fx)]) -> Blob3 {
    let mut blob = Blob3::new(Fx::ratio(1, 2));
    for &(at, radius) in balls {
        blob.ball(at, radius, 0).expect("at most 32 balls");
    }
    blob
}

fn draw_slime(middle: WorldPos3, balls: &[(Vec3Fx, Fx)], out: &mut DrawList3d) {
    let slime = DrawItem3d::Blob {
        pose: Pose3d { pos: middle, rot: QuatFx::IDENTITY },
        blob: skin(balls),
        colors: vec![Color::Green],
        material: Material3d::pbr(Color::White),
        cells: 32,
        cast_shadows: true,
    };
    out.push(7, slime);
}
```

- **`Blob3::new(blend)`** says from how far apart two surfaces reach for each other, in metres. Zero leaves a crease between them.
- **Places are from the middle of the blob**, before it is turned. `pose` puts it into the world and turns it.
- **`capsule(from, to, radius, material)`** is a thick line, for a limb or a tail.
- **`colors`** has a colour for each material number, times that of `material`. Where two materials meet, the skin changes colour within about a cell.
- **`cells`** is how fine the skin is along the longest side of the blob: 32 for a creature near the camera, 16 for a small one. It has 4 to 48, whatever you write.

The `slime` sample hops, splits where you shoot it, and melts together again. It is in `crates/samples/src/slime.rs` in the engine checkout:

```sh
cargo run -p samples --features d3 --bin slime
```

## Place a blob in a level

Use a `Blob` payload in a [scene file](scenes.md), then call `scene.draw(out)`. Each part has a local `from` and positive `radius`, in world units before scaling. Add `to` for a capsule. This example gives one ball and one capsule a shared material.

```json
{
  "nodes": {
    "pool": {
      "pos": ["2", "0", "0"],
      "material": { "base_color": [40, 150, 100, 255] },
      "payload": {
        "kind": "Blob",
        "blend": "0.25",
        "parts": [
          { "from": ["0", "0", "0"], "radius": "0.5" },
          { "from": ["0", "0", "0"], "to": ["1", "0", "0"], "radius": "0.25" }
        ]
      }
    }
  }
}
```

A node takes 1 to 32 parts. `blend` defaults to zero and can be any nonnegative distance. `cells` defaults to 32 and accepts 4 through 48. `cast_shadows` defaults to `true`. The node and its parents need positive uniform scales so the parts stay round. The combined scale, scaled endpoints, capsule spans, radii, blend and the expanded bounds before and after rotation must fit in fixed point. A radius must still be positive after scaling. Invalid geometry fails to load. If a later transform makes the geometry invalid, drawing skips the blob until the geometry is valid again.

Each part uses the node's material. An optional scene collider describes a separate box to the checking tools. For moving parts or several colours, build the blob in code as above.

## Shoot at it

The blob answers in fixed point, the same on every device, so ask it in `tick`:

```rust
use linterna::fixed::{Ray3, RayHit3};
use linterna::prelude::*;

/// Where a shot from `eye` meets a slime, if it does. All places are in metres in the world.
fn shot(slime: &Blob3, middle: Vec3Fx, eye: Vec3Fx, way: Vec3Fx) -> Option<RayHit3> {
    let ray = Ray3::new(eye - middle, way, Fx::from_int(40))?;
    slime.raycast(ray)
}
```

The ray starts from the middle of the blob, like its parts, so `point` is from there too. If you turn the blob with `pose`, turn the start and the way of the ray back first. `distance` tells how far any place is from the skin, below zero inside, and `bounds` gives a box around it all.

A blob is no collider. In a physics world, give each ball a body with an ordinary sphere or capsule. The skin between them is for looks and for rays.

## Let it split and melt together

Two blobs never melt into each other. To split a slime, make two blobs of its balls, and to join two, put all balls into one.

Between two ticks the engine moves each part from where it was to where it is, by its place in the list, so keep the order. When the number of parts changes, nobody can say which became which, and the blob shows as it is now at once. That is one tick, and hard to see. The same happens when you swap two parts that are not alike, but smoothly and wrongly, so avoid it.

## What it costs

A blob whose shapes are the same as in the last picture costs almost nothing, also while it moves and turns as a whole. When a shape changed, its skin is made and sent to the graphics card again.

Measured on an M4 Pro that was busy with other work, as medians. No phone has been measured yet:

| | |
|---|---|
| A blob of 10 balls that moves within itself, 32 cells, all of it | about 0.7 ms a picture |
| The skin alone, 8 balls and 32 cells | about 0.5 ms |
| The skin alone, 32 balls and 32 cells | about 1.5 ms |
| The skin alone, 32 balls and 48 cells | about 4 ms |

All blobs of a picture share a number of cells, so that a crowd of them does not stop a game. A blob with 32 cells takes 32 by 32 by 32 of them. At full detail there are 262,144, enough for eight such blobs, and [less at lower detail](drawing.md#detail-and-frame-rate-on-a-phone). Past that, the farthest blobs get half the cells along a side, and then a quarter. Those out of view count as the farthest. The rule looks at the draw list and never at a clock, so a picture is the same on every machine.

## Limits

- 32 parts. `ball` and `capsule` give back a `BlobFull3` error past that.
- A part thinner than about two cells can go missing. A long tail on a small body makes the cells of the whole blob larger, since they are measured along its longest side.
- It has one colour for each material, and no textures.
- See-through blobs work, with `AlphaMode3d::Blend` in the material. Each is sorted as one thing, and like all see-through things it casts no shadow.
- The picture needs the `d3` feature and a target that draws 3D, like every other 3D item. Rays and distances work everywhere.
- Not tried on a phone or in a browser yet.
