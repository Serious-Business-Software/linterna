---
title: "Meshes made while the game runs"
weight: 28
description: "Build a 3D shape in code from positions, triangles and colours, draw it like a packed model, change it at any time, bend it with a skeleton, and what it costs."
engine_version: "%%ENGINE_VERSION%%"
---

A game can make its own 3D shapes while it runs: ground that players dig, a rope, a ship's hull from a slider, a level from a seed. Fill a `MeshData3d` with numbers, turn it into a `GeneratedMesh3d`, and push it in `draw_3d`. It is drawn like a packed model, with the same light, shadows, fog and materials.

Use something ready where it fits. A box or a ball is a `Primitive`, a thing cut from simple solids is [a mesh from shapes](#a-mesh-from-shapes), ground over a grid of heights is a [`HeightField`](drawing.md#terrain), and a shape that never changes is better as a [`.glb` model](models-and-animation.md), which gets simpler versions for the distance.

## Make a mesh

```rust
use linterna::prelude::*;

/// A strip of `steps` squares that rises and falls, `wave` high.
fn ribbon(steps: u32, wave: Fx) -> GeneratedMesh3d {
    let mut data = MeshData3d::default();
    for i in 0..=steps {
        let x = Fx::from_int(i as i32);
        let y = if i % 2 == 0 { Fx::ZERO } else { wave };
        data.positions.push(Vec3Fx::new(x, y, Fx::ONE));
        data.positions.push(Vec3Fx::new(x, y, Fx::ZERO));
    }
    for i in 0..steps {
        let near = i * 2;
        data.indices.extend([near, near + 2, near + 1]);
        data.indices.extend([near + 1, near + 2, near + 3]);
    }
    GeneratedMesh3d::new(data).expect("a ribbon of a few squares")
}

fn draw_ribbon(mesh: &GeneratedMesh3d, pos: WorldPos3, out: &mut DrawList3d) {
    out.push(
        40,
        DrawItem3d::GeneratedMesh {
            pose: Pose3d { pos, rot: QuatFx::IDENTITY },
            scale: Vec3Fx::ONE,
            mesh: mesh.clone(),
            material: Material3d::pbr(Color::Red),
            textures: None,
            cast_shadows: true,
        },
    );
}
```

| Field of `MeshData3d` | What it holds | When you leave it empty |
|---|---|---|
| `positions` | Where each corner is | Nothing is drawn |
| `indices` | Three positions for each triangle, counted from 0, counter-clockwise seen from the front | Nothing is drawn |
| `normals` | Which way the surface faces at each position, of any length but zero | Smooth ones, made from the triangles |
| `colors` | A colour for each position, multiplied by the material's | White |
| `uvs` | Where each position is in the textures, from 0 to 1 | No place in them |

For a hard edge, as on a box, give each face positions of its own. Triangles that share a position are shaded smoothly across it.

`GeneratedMesh3d::new` checks the numbers and gives back a `MeshError3d` that says what is wrong: an index without a position, lists of different lengths, too many positions. When the numbers come from a player, a file or a mod, handle that error instead of using `expect`.

## A mesh from shapes

A [`Shape3`](digging.md#shapes) is a solid made of balls, blocks, cylinders and what you cut from them. `to_mesh` turns one into a mesh, so an arch takes a few lines and no 3D program:

```rust
use linterna::prelude::*;

fn arch() -> GeneratedMesh3d {
    let m = Fx::from_int;
    let v = |x, y, z| Vec3Fx::new(m(x), m(y), m(z));
    let on_its_side = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(90));
    let wall = Shape3::block(v(3, 2, 1), Fx::ZERO).at(v(0, 2, 0));
    let bow = Shape3::cylinder(m(2), m(2)).turned(on_its_side).at(v(0, 1, 0));
    let door = Shape3::block(v(2, 1, 2), Fx::ZERO);
    let shape = wall.subtract(bow, Fx::ZERO).subtract(door, Fx::ZERO);

    let mesh = shape.to_mesh(CellSize3::Eighth, Edges3::Sharp).expect("an arch has an end");
    let look = FieldLook3d::colors(&[Color::White]);
    GeneratedMesh3d::new(MeshData3d::from_shape(&mesh, &look)).expect("a small mesh")
}
```

- **The cells decide the detail.** A part thinner than about two cells can go missing. The smallest cell is an eighth of a metre, so make a small thing larger and draw it with a smaller `scale`.
- **`Edges3::Sharp`** keeps edges and corners where they are, and shades surfaces apart that meet at more than about 40 degrees. **`Edges3::Round`** cuts them off within a cell and shades everything smoothly, for hills and creatures.
- **Colours** come from `made_of(number)` on the parts, by their place in `FieldLook3d::colors`. The roughness of the look is not used here. Set it on the material.
- **To make it solid**, give the same mesh to a collider: `TriMesh3::build(mesh.points, mesh.triangles)`. Use it for a still body, and balls, boxes and hulls for things that fall.
- **A shape without an end** (`ground`, `hills`) is refused. Cut a piece out with `intersect` and a block. So is one that takes more than 256 cells along a side. The `ShapeError3` says which.
- **Make it once.** On a busy M4 Pro in a release build, a cube of 2 metres took 3 ms, a gear with 3,072 points 35 ms, and a ball with 271,280 points 2.4 seconds. A debug build is many times slower. The result is the same on every device, so keep the mesh out of the state and out of saves, for example in a `LazyLock`.

`crates/samples/src/gatehouse.rs` in the engine checkout makes an arch, a gate, two gears and the hills behind them this way:

```sh
cargo run -p samples --features d3 --bin gatehouse
```

## Keep it, change it, drop it

- **Keep it.** Store the mesh in your state and give a `clone` to each draw item. A clone shares the numbers, however large. Draw one mesh in as many places as you like, and it is uploaded once.
- **Change it.** A mesh never changes. Make another and draw that one. It shows in the same frame, and there is nothing to raise or mark. The place, turn and size are smoothed between ticks, and the shape changes at once.
- **Drop it.** Stop drawing it. Its graphics memory is released after two frames in a row without it.

Do not call `GeneratedMesh3d::new` in `draw_3d` for a shape that stays the same. An equal mesh is recognised and not uploaded again, but making it and comparing it takes time.

**Saves and replays.** A mesh can be saved with the state and hashed: `h.write(&state.mesh)` in `hash` takes the same short time whatever its size. A saved mesh is every number in it, so when a mesh follows from something small, such as a seed or a list of dug holes, save that and make the mesh again.

## A mesh with a skeleton

`RiggedMesh3d` joins a `GeneratedMesh3d` and a `SkinWeights3d` for each of its positions, which says what bones move it and how much. `DrawItem3d::RiggedMesh` draws it in any pose. Use it for a creature that grows, armour that a player assembles, or a character from an editor in your game. A character that never changes is better as a [packed model](models-and-animation.md).

```rust
use linterna::fixed::Affine3;
use linterna::prelude::*;
use linterna::skel3d::{Bone3dId, BoneData3d, Skeleton3d, SkeletonData3d};

/// Two bones, one standing on the other.
fn arm() -> SkeletonData3d {
    let bone = |parent, up| BoneData3d {
        name: String::new(),
        parent,
        rest_pos: Vec3Fx::new(Fx::ZERO, up, Fx::ZERO),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    let bones = vec![bone(None, Fx::ZERO), bone(Some(Bone3dId(0)), Fx::ONE)];
    let rig = SkeletonData3d::new(bones).and_then(SkeletonData3d::bound_at_rest);
    rig.expect("two bones in a row")
}

/// Bends a mesh that was made around those bones, two units high.
fn skinned(mesh: GeneratedMesh3d) -> RiggedMesh3d {
    let weights = |p: &Vec3Fx| SkinWeights3d::between(0, 1, p.y - Fx::ratio(1, 2));
    let skin = mesh.data().positions.iter().map(weights).collect();
    RiggedMesh3d::new(mesh, skin).expect("weights for each position")
}

fn draw_arm(rig: &SkeletonData3d, bend: Angle, body: &RiggedMesh3d, out: &mut DrawList3d) {
    let mut arm = Skeleton3d::new();
    let mut pose = arm.evaluate(rig);
    pose.local[1].rot = QuatFx::from_axis_angle(Vec3Fx::Z, bend);
    arm.set_pose_override(Some(pose));
    let item = DrawItem3d::RiggedMesh {
        pose: Pose3d { pos: WorldPos3::ORIGIN, rot: QuatFx::IDENTITY },
        scale: Vec3Fx::ONE,
        mesh: body.clone(),
        skin_pose: arm.skin_pose(rig, out),
        material: Material3d::pbr(Color::White),
        textures: None,
        cast_shadows: true,
    };
    out.push(41, item);
}
```

- **Another body.** Draw another `RiggedMesh3d` with the same `skin_pose`. It shows in the same frame, and the motion goes on smoothly as long as the pose has as many bones as before. The skeleton and its clips are your own state and do not notice.
- **The skeleton** can be made in code as here, or be that of a packed model: `hero.skin_pose(rig, out)` gives its pose with every clip, layer and [inverse kinematics](models-and-animation.md#feet-on-the-ground-eyes-on-a-target). `bound_at_rest` fits a skeleton to a mesh made around its pose at rest. List parents before their children. Otherwise `SkeletonData3d::new` sorts them, and `rig.mapped_bone(i)` gives the new number of bone `i`.
- **Weights** count in proportion, so they need not add up to 1. Up to four bones move a position. A bone that the pose does not have leaves its positions where the mesh was made.
- **What `new` refuses**, with a `SkinError3d` that says where: a number of weights other than that of positions, weights below 0 or all 0, and more than 64 different bones in one mesh. The skeleton can have more: split the mesh into several, each on its own bones.
- **Saves, hashes, textures and graphics memory** work as for a mesh without bones.

Making one takes about 0.4 ms for 10,000 positions and 4 ms for 100,000, besides the mesh itself, and a position takes 44 bytes of graphics memory. A new pose uploads only the matrices: a frame with 400 of them, each with 21 bones, took 2.6 to 3.1 ms on a busy M4 Pro, as did 400 meshes without bones.

`crates/samples/src/eel.rs` in the engine checkout is an eel that eats and grows. Its body is a new mesh at each tick while it digests, on a skeleton that swims on:

```sh
cargo run -p samples --features d3 --bin eel
```

## Textures

A mesh borrows the textures of a packed model:

```rust
use linterna::d3::PackedTextures3d;
use linterna::prelude::*;

fn textured(crate_model: Mesh3dId, mesh: GeneratedMesh3d) -> DrawItem3d {
    DrawItem3d::GeneratedMesh {
        pose: Pose3d { pos: WorldPos3::ORIGIN, rot: QuatFx::IDENTITY },
        scale: Vec3Fx::ONE,
        mesh,
        material: Material3d::pbr(Color::White),
        textures: Some(PackedTextures3d { model: crate_model, submesh: 0 }),
        cast_shadows: true,
    }
}
```

`submesh` is the part of the model whose textures to use, and `uvs` says where in them each position is. Normal maps work too. Colour, roughness and the rest come from `material`, not from the model. If the model has no such part, the mesh is drawn without textures and the console says so once.

## What it costs

Measured on an Apple M4 Pro, without a window. Making is `GeneratedMesh3d::new`. Uploading is how much longer the first frame with a new mesh takes than the next one.

| Positions | Making | Uploading | Graphics memory |
|---|---|---|---|
| 1,024 | 0.05 ms | under 1 ms | 0.04 MB |
| 10,000 | 0.5 ms | 0.5 to 2 ms | 0.4 MB |
| 100,000 | 5 to 6 ms | 5 to 9 ms | 5.6 MB |
| 1,048,576 | 58 to 73 ms | 65 to 87 ms | 59 MB |

So a mesh of a few thousand positions can change every tick, and one of 100,000 cannot without dropping frames. Cut large ground into pieces and make again only the piece that changed.

A mesh that stays the same costs what a packed model does: a frame with 4,000 different small meshes, each casting a shadow, took 17 to 26 ms, and one with 4,000 packed models 19 to 26 ms. Each one is a draw call of its own, so join small things that never move apart into one mesh. Many new meshes in one frame are slow: 1,000 took 36 to 55 ms, so spread them over several frames.

A position takes 32 bytes, and an index 2, or 4 in a mesh with more than 65,535 positions. A mesh that changes every frame has up to three versions in graphics memory at a time.

**No phone, browser or OpenGL ES device has been tried yet.** Measure your own game there with [`Play::speed_test`](drawing.md#detail-and-frame-rate-on-a-phone).

## Limits

- A mesh has at most 1,048,576 positions and 6,291,456 indices. `new` refuses more.
- There is no limit on how many meshes a frame has, only on all 3D things that one camera draws: 1,048,576 where a buffer can have 256 MB, as on most devices. Past it the game stops with a message, and nothing goes missing without one.
- Vertex colours are kept in 8 bits of linear light, so very dark ones show steps. Put darkness into the material's `base_color` instead.
- A flat sheet casts a shadow of the sun only when its front faces the sun, also with `double_sided`, as packed models do. Lamps cast shadows from both sides of a `double_sided` sheet. For a sheet that must shade the sun from both sides, add the triangles again the other way round.
- A see-through mesh is sorted as one thing, by its place, and its own triangles are drawn in the order you give them.
- There are no simpler versions for the distance and no morphs, with a skeleton or without. A mesh out of view costs nothing to draw, so cut a large ground into pieces.
- A bone that is stretched more one way than another shades its surface a little wrong, as in packed models.
- Nothing in a mesh is solid, and colliders do not follow its bones. Add [colliders](physics.md) for what a player can touch.
- A `.scene3d.json` level has no node for it. Push it in `draw_3d`.
