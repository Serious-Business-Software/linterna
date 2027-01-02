---
title: "Scenes and levels"
weight: 50
description: "Keep a level as JSON with named nodes, prefabs, landmarks and models, or block one out in code from rooms, corridors, stairs and ramps, then draw it and describe it to agents."
engine_version: "%%ENGINE_VERSION%%"
---

`linterna::scene3d`, part of the `d3` feature, holds a level as a tree of named nodes. A level can be a JSON file that an agent reads and edits, or it can be built in code. Either way the same scene draws itself and tells the [checking tools](checking.md) where things are.

## A level as JSON

```rust
use linterna::prelude::*;
use linterna::scene3d::{Scene3d, Scene3dDoc};

const LEVEL: &str = r#"{
  "nodes": {
    "sun": {
      "rot_deg": ["-50", "30", "0"],
      "payload": { "kind": "Light", "light": { "kind": "Directional" }, "color": [255, 240, 220, 255], "intensity": "3", "shadows": true }
    },
    "floor": {
      "pos": ["0", "-0.5", "0"],
      "scale": ["20", "1", "20"],
      "payload": { "kind": "Primitive", "shape": "Box" },
      "material": { "base_color": [120, 140, 120, 255] },
      "collider": "Static"
    },
    "table": {
      "pos": ["3", "0.5", "-2"],
      "payload": { "kind": "Primitive", "shape": "Box", "size": ["2", "1", "1"] },
      "material": { "base_color": [150, 100, 70, 255], "roughness": 210 },
      "collider": "Static"
    },
    "lamp": {
      "parent": "table",
      "pos": ["0", "0.75", "0"],
      "payload": { "kind": "Primitive", "shape": "Sphere", "size": ["0.5", "0.5", "0.5"] },
      "material": { "base_color": [255, 220, 150, 255], "shading": "Unlit" }
    },
    "spawn": { "pos": ["0", "0", "4"], "payload": { "kind": "Landmark" } },
    "overview": {
      "pos": ["0", "12", "14"],
      "rot_deg": ["-40", "0", "0"],
      "payload": { "kind": "CameraBookmark", "fov_deg": "50" }
    }
  }
}"#;

let doc = Scene3dDoc::from_json_str(LEVEL).unwrap();
let mut scene = Scene3d::from_doc(&doc, linterna::game::ContentSet::empty_ref()).unwrap();

// Nodes are found by name, and children move with their parent.
let table = scene.node_by_name("table").unwrap();
let mut place = scene.node(table).unwrap().transform;
place.pos = place.pos + Vec3Fx::X;
scene.set_transform(table, place).unwrap();
let lamp = scene.node_by_name("lamp").unwrap();
let (pos, _, _) = scene.world_pose(lamp).unwrap();
assert_eq!(WorldPos3::ORIGIN.delta_to(pos).x, Fx::from_int(4));

let mut out = DrawList3d::new();
scene.draw(&mut out);
assert_eq!(out.items().len(), 4);
```

Numbers are whole numbers or text, such as `"0.75"`, never JSON decimals: text is read exactly. An unknown field is an error, so a typing mistake does not pass silently. Names are unique and have no `/` or `~`.

| `payload` kind | What it is |
|---|---|
| `Primitive` | A [shape](drawing.md#shapes), with an optional `size` |
| `Model` | A packed model by `id`. Draw with `draw_models` |
| `SplatCloud` | A packed [Gaussian splat cloud](splats.md#put-a-cloud-in-a-level) by `id`. Draw with `draw_splats` |
| `Light` | `Directional`, `Point { range }` or `Spot { range, angle_deg }`, shining along the node's `-z`. `shadows` works for the sun. For the others, also call [`set_lamp_shadows`](lighting.md#shadows-from-lamps) |
| `CameraBookmark` | A named camera. `scene.camera_bookmarks()` returns them all |
| `Landmark` | A named place, for spawn points, goals and agents |
| `Billboard` | A sprite by atlas name, with an optional `size` |
| `Blob` | A [blob made of balls and capsules](blobs.md#place-a-blob-in-a-level) |
| `PrefabRef` | Another scene file at `path`, with `overrides` that change single values by JSON pointer |

A node with no payload is a plain group for others to hang from. `collider` is `Static`, `Dynamic`, `Trigger` or `None`. It describes the node to the checking tools; physics bodies are yours to make (see below).

Put a `Scene3dDoc` in your `Config` and the level is in the game's JSON config, so an agent can open the game with a changed level and no build. Prefab paths are looked up in the `ContentSet` you pass, which is also how a mod or a content pack brings its own.

## Draw it

`scene.draw(out)` pushes shapes, lights, resolved billboards and blobs, using the node's number as the draw id. Your own ids must stay clear of them: count from 10000, for example. `scene.draw_models(out, lookup)` does the same and the models too, where `lookup` turns a model's `id` into its constant from `models.rs`.

To add packed splat clouds, call `scene.draw_splats(out, lookup)` after `draw` or `draw_models`. It appends the resolved clouds with the same node IDs and world transforms used by other draw methods.

For billboards, call `scene.set_billboard_atlas(Some(&ATLAS))` with your game's packed atlas. A billboard draws frame zero, turns around its upright axis to face the camera, and uses a cutout mask so it can cast shadows. Its width and height default to one world unit each, multiplied by the node's world X and Y scale. An optional material's base colour tints it. A sprite name absent from the atlas is skipped.

Call `scene.bind_named_models(&[("beacon", &model)])` once after loading, with the decoded model. The scene then knows the model's colliders and has a node for each of its sockets, so `scene.reparent(sword, scene.socket_node(rack, "slot"))` hangs one thing on another.

If things in the scene move, keep the `Scene3d` in your state and hash it with `scene.hash_into(h)`. If it never changes, build it in `init` all the same and hash only what does change.

## Block out a level in code

`BlockoutBuilder` spawns the parts most levels start with, with colliders on them:

```rust
use linterna::prelude::*;
use linterna::scene3d::{BlockoutBuilder, Scene3d, Scene3dError};

fn blockout() -> Result<Scene3d, Scene3dError> {
    let mut scene = Scene3d::new(WorldPos3::ORIGIN);
    let int = Fx::from_int;
    let v = |x, y, z| Vec3Fx::new(int(x), int(y), int(z));
    let wall = Fx::ratio(1, 4);
    let mut hall = BlockoutBuilder::new(&mut scene, "hall");
    hall.room_shell(v(0, 2, 0), v(12, 4, 12), wall)?;
    hall.pillar_row(v(-3, 0, -3), v(3, 0, 0), 3, v(1, 4, 1))?;
    // Eight steps up along +x, each 0.25 high and 0.5 deep.
    hall.stair_run(v(0, 0, 3), Vec3Fx::X, 8, int(2), Fx::ratio(1, 4), Fx::ratio(1, 2))?;
    Ok(scene)
}

let scene = blockout().unwrap();
assert!(scene.ids().count() > 12);
```

There are also `corridor`, `ramp` and `doorway_wall`, and `with_material` sets the look of what comes next. Steps of 0.25 suit a character whose `max_step_height` is 0.35.

## Physics for a scene

Make a static body for each node that needs one, from the pose the scene gives:

```rust
use linterna::physics3d::{Body3dDef, BodyKind3d, FixedPhysics3d, Physics3dBackend, Pose3, Velocity3};
use linterna::scene3d::Scene3d;

fn add_floor(scene: &Scene3d, world: &mut FixedPhysics3d) {
    let Some(id) = scene.node_by_name("floor") else { return };
    let Some((position, rotation, _scale)) = scene.world_pose(id) else { return };
    let _body = world.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 { position, rotation },
        velocity: Velocity3::default(),
    });
    // Then add a Box3 collider with half of the scale, as on the physics page.
}
```

[Physics and characters](physics.md) has the rest.
