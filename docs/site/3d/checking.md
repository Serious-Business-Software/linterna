---
title: "Check a 3D game without looking"
weight: 70
description: "How an agent or a test sees a 3D scene: headless pictures from any camera, depth, normal, id, collider and navmesh passes, pixel picks, occlusion, and checks for floating, overlapping, badly framed or unreachable things."
engine_version: "%%ENGINE_VERSION%%"
---

A 3D scene can be wrong in ways that a single picture hides: a crate floating above the floor, a door behind a pillar, a ledge nobody can reach. This page is for an agent, or a test, that has to find those things with no window open.

## Work in this order

1. **Test the rules** with `Session`, exactly as in 2D (see [Test it](../build/testing.md)). Physics, characters and paths are in the state, so tests need no picture.
2. **Take a picture** after every change to the look, with `linterna::screenshot` from an example (see [Your first 3D game](first-3d-game.md#take-a-picture-of-it)). Look at it. Step the session to the moments that matter: the start, the middle of play, a crowded scene, the end.
3. **Move the camera** when something looks off. `capture` can look from anywhere, with no change to the game.
4. **Ask exact questions** with `inspect_3d` and `spatial_check` in place of judging distances by eye.

Steps 3 and 4 use the agent commands, over the [MCP server or the REPL](../agent/overview.md). A game in its own repository serves them too, through its `cargo xtask`.

## Tell the tools what is where

The tools know what is drawn. Say what is solid, and name the places that matter, in `Game::spatial_3d`:

```rust
use linterna::d3::{ColliderRole3d, SpatialWorld3d};
use linterna::fixed::Aabb3;
use linterna::prelude::*;

fn spatial_3d(player: Vec3Fx, out: &mut SpatialWorld3d) {
    let ten = Fx::from_int(10);
    let floor = Aabb3::from_center_half_extents(
        Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
        Vec3Fx::new(ten, Fx::ratio(1, 2), ten),
    );
    // Use the draw id of the item each body belongs to.
    out.push_aabb(2, ColliderRole3d::Static, floor);
    let body = Aabb3::from_center_half_extents(player, Vec3Fx::splat(Fx::ratio(1, 2)));
    out.push_aabb(3, ColliderRole3d::Dynamic, body);
    out.push_landmark("exit", WorldPos3::from_units(Fx::from_int(8), Fx::ZERO, Fx::ZERO), QuatFx::IDENTITY);
}
```

`Scene3d::describe_spatial(out)` and `FixedPhysics3d::describe_spatial(out)` fill this in for a scene and for a physics world. It is called only when a tool asks, so it costs nothing in play.

## Pictures from anywhere

`capture` takes `camera_3d` and `pass`, both optional:

```json
{"command": "capture", "session": "s1", "size": [960, 540], "camera_3d": {"orbit": {"target": [0, 1, 0], "yaw_deg": 45, "pitch_deg": -30, "distance": 12}}, "pass": "colliders"}
```

| `camera_3d` | View |
|---|---|
| `"active"` | The game's own camera |
| `{"look_at": {"eye": [x, y, z], "target": [x, y, z], "fov_deg": 50}}` | From a place to a place |
| `{"orbit": {"target": [x, y, z], "yaw_deg": 45, "pitch_deg": -30, "distance": 12}}` | Around a place. A negative pitch looks down on it, a positive one up from below |
| `{"frame_ids": [3, 7]}` | Close enough to see these draw ids whole |
| `{"bookmark": "exit"}` | From a landmark, by name |
| `"sheet_4up"` | Four views in one picture: the game's camera, top, side and three-quarter. Start here |

| `pass` | Shows |
|---|---|
| `color` | The game's picture |
| `depth`, `normal`, `wireframe` | Distance, which way surfaces face, and the triangles |
| `id` | One colour per draw id, to see what is what |
| `clusters` | The pieces that a [large model](drawing.md#large-models) is drawn from, each in a colour of its own |
| `detail_levels` | How much detail each thing is drawn with, see [below](#how-much-detail-is-drawn) |
| `colliders` | What is solid, from `spatial_3d`. Compare it with the colour picture |
| `navmesh` | Where a character can walk |

## How much detail is drawn

`detail_levels` answers why a hill looks plain, or why a scene has so many triangles. Red has all the detail that its model has, and each colour after it about half of the triangles of the one before:

| Level | Colour |
|---|---|
| 0, the full mesh | red |
| 1 | orange |
| 2 | yellow |
| 3 | light green |
| 4 | green |
| 5 | turquoise |
| 6 | light blue |
| 7 | dark blue |
| 8 | purple |
| 9 and up | pink |

- A large model that is cut into clusters has many colours at once, mostly red at the camera and further along the list in the distance. Much red far away means that the model has detail nobody sees there, or that its clusters could not be made simpler.
- A model with whole simpler versions has one colour for each of its parts.
- Grey has one version only: shapes, terrain, meshes made while the game runs, particles, splats and models packed without simpler versions.

In `clusters`, everything that is not cut into clusters is grey. A cluster keeps its colour from picture to picture. There are 64 colours, so two clusters far apart can share one.

Both show the detail for the size of the capture at full quality. A game that draws at a lower resolution or at `Quality::Reduced` draws less than they show. A see-through thing hides what is behind it there, as in the other passes. They work wherever the other passes do. In Rust they are `CapturePass3d::Clusters` and `CapturePass3d::DetailLevels`.

## Lines over the picture

`push_debug_line` draws a line in the game's own picture, for a thing that has no shape there: a collider, a path, the way an enemy looks. This draws the edges of a box around a body:

```rust
use linterna::d3::DebugLine3d;
use linterna::prelude::*;

fn outline(id: u32, center: WorldPos3, half: Vec3Fx, out: &mut DrawList3d) {
    let corner = |i: u32| {
        let side = |bit: u32, v: Fx| if i & bit == 0 { -v } else { v };
        center.offset(Vec3Fx::new(side(1, half.x), side(2, half.y), side(4, half.z)))
    };
    for i in 0..8 {
        for bit in [1, 2, 4].into_iter().filter(|bit| i & bit == 0) {
            let line = DebugLine3d {
                from: corner(i),
                to: corner(i | bit),
                color: Color::Rgba(Rgba::rgb(0, 255, 255)),
                xray: false,
            };
            out.push_debug_line(id, line);
        }
    }
}
```

- **Use the draw id of the thing the lines are about.** They then move smoothly with it between ticks, and jump when it is pushed with `push_snapped`. Lines that share an id are matched with those of the last tick in the order you push them. When their number changes, all of that id's lines jump to their new places for that tick.
- `xray: false` hides a line behind solid things. `xray: true` shows it through them.
- A line is one pixel wide at any distance, and wider and softer when the 3D picture is drawn at a lower [level of detail](drawing.md#detail-and-frame-rate-on-a-phone). Every camera draws it, over see-through things too. It has no light, shadow or fog, but the tone map changes its colour as it does any other.
- Lines need a camera, like everything in 3D, and nothing else. They show in the `color` pass only: `depth`, `normal`, `id`, `wireframe` and `inspect_3d` never see them.
- A list keeps up to `DrawList3d::MAX_DEBUG_LINES` lines, which is 262,144, and leaves out the rest. A game that draws none pays nothing for them.

Players see these lines too, so draw them only while a setting of your own is on.

## Exact questions

`inspect_3d` answers from the drawn frame. `pixels` says what is at each pixel: its draw id, place in the world, depth and normal. `targets` says how much of each draw id can be seen, and what is in front of it:

```json
{"command": "inspect_3d", "session": "s1", "size": [320, 180], "pixels": [[160, 90]], "targets": [3]}
```

A `visible_fraction` near zero for the player, with a wall first in `blockers`, is a camera problem you can now name. One call takes up to 64 pixels and 32 targets.

`spatial_check` checks placement, framing and landmark reachability:

```json
{"command": "spatial_check", "session": "s1", "checks": [{"kind": "grounding"}, {"kind": "intersections"}, {"kind": "framing", "ids": [3]}, {"kind": "reachability", "from_landmark": "spawn", "to_landmark": "exit"}]}
```

| `kind` | Finds |
|---|---|
| `grounding` | Bodies that float above what is under them, or sink into it |
| `intersections` | Bodies that overlap |
| `framing` | Draw ids that are outside the view, for a 16:9 picture whatever the game's shape |
| `reachability` | A landmark that cannot be walked to from another, by a character 1.8 tall and 0.4 in radius that climbs steps of 0.35 |
| `reachability_with_size` | Landmark reachability for a character with the given `height` and `radius`, in world units |
| `reachability_with_profile` | Landmark reachability for a character with custom dimensions, step height, and slope limit |

All three rules take `from_landmark` and `to_landmark`. For both custom rules, `height` and `radius` are positive numbers up to 32767 that remain positive at the engine's fixed-point precision. The first two rules use a maximum step height of 0.35 and maximum slope of 45 degrees. The profile rule takes `max_step` from 0 to 32767 world units and `max_slope_degrees` from 0 to 90 degrees, both inclusive. The checker rounds these limits to the engine's fixed-point precision. Zero step height permits crossings with no height jump. You can mix profiles and sizes in one request. Landmarks project to a polygon within 1.8 world units horizontally and vertically for every rule. In a 3D scene, invalid dimensions or limits return `bad_inputs`. When the game supplies walkable triangles, their geometry sets the corridor width and the slope limit filters inclined triangles. A mesh made from collider boxes uses horizontal tops and the radius sets clearance around obstacles. This approximation treats boxes below the step limit as stepable, which can miss low overhead obstacles.

```json
{"command": "spatial_check", "session": "s1", "checks": [{"kind": "reachability_with_profile", "from_landmark": "spawn", "to_landmark": "exit", "height": 2.4, "radius": 0.7, "max_step": 0.5, "max_slope_degrees": 35}]}
```

The answer has `ok` and a list of `findings` with the rule kind, a measure and a message. Findings include draw IDs where relevant. Custom reachability findings name the requested dimensions and, for a profile, its movement limits. A bare `spatial_check` runs grounding and intersections. See the [MCP tool reference](../agent/mcp-tools.md#spatial_check) for command parameters.

## When nothing shows

| What you see | Usual reason |
|---|---|
| Only the HUD | The `d3` feature is off, or `draw_3d` sets no camera |
| An empty sky | The camera looks the wrong way: it looks along `-z`, or the scene is nearer than `near` or past `far` |
| Shapes too large or small by two | A drawn box is one unit across at scale 1. Colliders take half sizes |
| No shadows | No directional light with `shadows: true`, or `cast_shadows` is off |
| A lamp shines through walls | No [`set_lamp_shadows`](lighting.md#shadows-from-lamps), `shadows: false` on the lamp, or too many lamps that matter the same |
| A lamp with shadows lights nothing | It is inside something with `cast_shadows: true`, such as its own lantern |
| Blocky shadows | A huge item casts shadows, so the one shadow map is spread thin |
| Grey, washed-out colour | Fog too thick or too near, or `ambient_intensity` too high |
| Things that streak across the screen | A draw id was reused for another thing |
| Only the HUD in a browser | A web crate of your own needs the engine's `web` crate with its `d3` feature. The one `cargo xtask release` writes has it |
