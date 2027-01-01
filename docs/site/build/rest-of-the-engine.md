---
title: "The rest of the engine"
weight: 250
description: "A map of the engine crates a game reaches through linterna (world, physics, scene, locale, game, nav, ai, ui, audio, skel, the 3D modules and more), what each added in the latest version, and the fixed-point numbers."
engine_version: "%%ENGINE_VERSION%%"
---

This page is an overview of what else the engine holds. Everything is reachable through `linterna`, which re-exports each engine crate whole for anything the prelude leaves out:

| Module | What it gives you |
|---|---|
| `linterna::fixed` | Fixed-point numbers (`Fx`), vectors and positions, angles, affine transforms, the deterministic random generator and the state hash |
| `linterna::world` | Chunked tile maps, path finding, raycasts, line of sight, noise, isometric and hex grids, Tiled and other map importers, room-template level generation (`world::rooms`) and light occluders (`world::occluders`) |
| `linterna::physics` | Rigid bodies, contacts with tile maps, joints, a character controller |
| `linterna::scene` | Node trees with transforms, components and prefabs, and nodes that follow a skeleton's bones (`scene::follow`) |
| `linterna::locale` | String tables, plurals, number formatting and text direction |
| `linterna::game` | Cameras, animation clips, particles, parallax, saves, the `Session` that runs a game, content packs (`game::content`), online play's `Netplay`, and the widget tree behind menus |
| `linterna::nav` | Navigation meshes and path finding on them, including meshes that change, and steering |
| `linterna::ai` | Behaviour trees, state machines, a blackboard and utility scoring |
| `linterna::ui` | UI layout, themes, string lookup for the widgets a game declares, and the accessibility tree (`ui::a11y`) |
| `linterna::audio` | The audio player, event-to-sound config, captions, streaming and effects (the `audio` feature, on by default) |
| `linterna::skel` | Skeletal animation: skeletons, bones and tracks (the `skel` feature, on by default) |
| `linterna::goals` | Bots and the goals runner that measure and tune a game (the `goals` feature, on by default) |
| `linterna::d3` | What a 3D game draws with: cameras, shapes, materials, lights and their shadows, terrain (the renderer needs the `d3` feature, off by default) |
| `linterna::scene3d` | 3D levels as named nodes, from JSON or code (the `d3` feature) |
| `linterna::assets3d` | Packed 3D models: meshes, materials, sockets, colliders, clips (the `d3` feature) |
| `linterna::skel3d` | 3D skeletal animation, blending, inverse kinematics, joint limits, spring bones and cloth (the `skel3d` feature) |
| `linterna::physics3d` | 3D rigid bodies, joints, casts and a character controller (the `physics3d` feature) |
| `linterna::geom3d` | The convex shapes, triangle meshes and height fields that 3D physics uses (the `physics3d` or `nav3d` feature) |
| `linterna::nav3d` | 3D navigation meshes, paths and steering (the `nav3d` feature) |
| `mods` | Sandboxed mods that run inside a game (the `mods` feature, off by default, which adds the `mods` module to the facade) |
| `linterna::runtime` | The window runner (the `window` feature, on by default), and on Android the native glue (`runtime::android_native`) |

The 3D modules have their own group of pages, [Make a 3D game](../3d/_index.md). Several of the others have a page of their own: [Tile maps](tile-maps.md), [Isometric and hex maps](iso-and-hex-maps.md), [Menus and panels](menus-and-panels.md), [AI in a game](ai-in-a-game.md), [Sound](sound.md), [Particles](particles.md), [Saves](saves.md), [Skeletal animation](skeletal-animation.md), [Normal maps and shadows](normal-maps-and-shadows.md), [Screen readers](screen-readers.md), [Procedural levels from room templates](room-templates.md), [Design by goals](design-by-goals.md) and [Mods and content packs](mods-and-content-packs.md). The Android glue is in [Android](../platforms/android.md). Online play (`netplay` and `netplay_native`) is not re-exported by `linterna`; see [Online play](online-play.md) for how a game reaches it. Several other additions have a page too, for the console and profiler ([Profiling and the console](profiling-and-console.md)), rewind and moments ([Moments and rewind](moments-and-rewind.md)), turning a bug report into a test ([Bug report to test](bug-report-to-test.md)) and asking questions of a replay ([Replay queries](replay-queries.md)); these live in `game` as `moment`, `probe`, `profile`, `query`, `regression`, `repro` and `state_diff`.

The others, such as `physics`, `scene`, `locale` and `nav`, have no guide page in these docs at %%ENGINE_VERSION%%; their public items are documented in the crates' source under `crates/`, and each crate's `tests` folder shows real use.

## Fixed-point numbers

`Angle` (in the prelude) gives fixed-point `sin`, `cos` and a unit vector with `to_vec`, and `Angle::from_degrees(90)`. Beyond that, `linterna::fixed` has these pieces for exact arithmetic that never touches a float:

- `Angle::atan2(y, x)` gives the angle of a vector (it is computed with an integer CORDIC rotation), `Fx::acos_angle` gives the angle whose cosine is a value, and `Angle::from_degrees_fx` and `to_degrees_fx` convert with fractional degrees.
- `Fx::from_decimal("1.25")` parses a decimal text exactly, rounding ties to even, with no `f64` in between. `decimal_scaled` and `decimal_product_scaled` do the same for a value scaled by a power of ten, which is how config files and goal parameters carry numbers.
- `Affine` is a 2D transform (a matrix and an offset). Build one with `Affine::from_parts`, combine with `then`, move points with `apply` and directions with `apply_vector`, and undo it with `inverse`, which is `None` when the transform has no inverse. `rotation()` and `scale()` read the parts back.
- `Sat` and the saturating `add_sat`, `sub_sat`, `mul_sat` and `div_sat` on `Fx` clamp instead of wrapping on overflow. Their `_c` forms also count each clamp in a `Sat`, so a game can tell that a number hit its limit.
