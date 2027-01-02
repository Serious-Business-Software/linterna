---
title: "Draw in 3D"
weight: 20
description: "The whole 3D drawing API: units and axes, cameras, shapes, materials, lights, sky, fog, tone mapping, terrain, billboards, transparency, post effects, how motion is smoothed, and the limits."
engine_version: "%%ENGINE_VERSION%%"
---

`Game::draw_3d` fills a `DrawList3d` from the state, the way `draw` fills a `DrawList` in 2D. It needs the `d3` feature (see [Your first 3D game](first-3d-game.md)). Everything here is in `linterna::d3`, and the most used types are in the prelude too.

## Units and axes

- `+y` is up, `+x` is right, and a camera with no rotation looks along `-z`.
- Lengths are `Fx`. A place is a `WorldPos3`, an offset is a `Vec3Fx`, a rotation is a `QuatFx` and an angle is an `Angle`.
- `WorldPos3::from_units(x, y, z)` makes a place, `pos.offset(v)` moves it and `a.delta_to(b)` gives the offset from `a` to `b`. A `WorldPos3` keeps a chunk and an offset in it, so a world can be far larger than the 32767 units one `Fx` holds.
- `QuatFx::from_axis_angle(axis, angle)` and `QuatFx::look_rotation(forward, up)` make rotations. `a.mul(b)` applies `b`, then `a`.

## Cameras

```rust
use linterna::prelude::*;

fn camera(player: WorldPos3) -> Camera3d {
    Camera3d::look_at(
        player.offset(Vec3Fx::new(Fx::ZERO, Fx::from_int(4), Fx::from_int(8))),
        player,
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(55),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(200),
        },
    )
}

fn draw_3d(player: WorldPos3, out: &mut DrawList3d) {
    out.set_camera(camera(player));
}
```

- `Projection3d::Orthographic { half_height, near, far }` gives a flat, isometric look.
- `fov_y` is the vertical field of view. A portrait screen sees less to the sides, so use a wider one there.
- `out.add_camera(camera)` adds another, up to four in all, for split screen or a minimap. Set its `viewport`, such as `Viewport::LEFT_HALF`.
- Cameras are blended between ticks like everything else, so a cut to another view takes one tick.

## Shapes

`DrawItem3d::Primitive` draws a shape with no model file. Every shape is one unit across and centred on its pose; `scale` makes it any size.

| `Primitive3d` | At scale 1 |
|---|---|
| `Box` | 1 by 1 by 1 |
| `Sphere` | Diameter 1 |
| `Cylinder` | Diameter 1, height 1, along y |
| `Cone` | Base diameter 1, height 1, point up |
| `Capsule { half_height, radius }` | Its own size, along y. The same numbers as a physics capsule |
| `Ramp` | 1 by 1 by 1, with the high side at `-z` |
| `Plane` | 1 by 1, flat at y = 0, facing up |

A lot can be made from these. The whole of a game's art can be shapes with good colours, light and fog.

```rust
use linterna::prelude::*;

fn pillar(id: u32, pos: WorldPos3, out: &mut DrawList3d) {
    out.push(
        id,
        DrawItem3d::Primitive {
            pose: Pose3d { pos, rot: QuatFx::IDENTITY },
            scale: Vec3Fx::new(Fx::ONE, Fx::from_int(4), Fx::ONE),
            shape: Primitive3d::Cylinder,
            material: Material3d { roughness: 220, ..Material3d::pbr(Color::Rgba(Rgba::rgb(190, 180, 165))) },
            cast_shadows: true,
        },
    );
}
```

## Materials

`Material3d::pbr(color)` is a plain lit surface. Change its fields for the rest:

| Field | What it does |
|---|---|
| `shading` | `Pbr` for physically based light, `Toon` for three bands of light and a bright rim, `Unlit` for the plain colour with fog |
| `base_color` | The surface's colour |
| `metallic` | 0 (default) to 255. Metal takes its colour into its highlights, and mirrors the sky when it is smooth |
| `roughness` | 0 (mirror sharp) to 255 (chalk). Default 180 |
| `emissive`, `emissive_strength` | Light the surface gives off, added after lighting. It does not light other things, except near ones when the scene has [bounced light](lighting.md); add a light for that. A strength of 2 or more on a light colour also gives a small glow |
| `alpha_mode` | `Opaque`, `Mask { cutoff }` for holes with hard edges, `Blend` for see-through |
| `double_sided` | Draws the back of each face too |

`Blend` items are drawn after the opaque ones, sorted back to front by their centres. Large ones that cross each other can show in the wrong order, so keep them small or apart.

## Lights

```rust
use linterna::d3::Light3dKind;
use linterna::prelude::*;

fn lights(lamp: WorldPos3, out: &mut DrawList3d) {
    let warm = Color::Rgba(Rgba::rgb(255, 226, 190));
    out.push(
        1,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 3)),
            },
            color: warm,
            intensity: Fx::from_int(3),
            shadows: true,
        },
    );
    out.push(
        2,
        DrawItem3d::Light {
            kind: Light3dKind::Point { pos: lamp, range: Fx::from_int(6) },
            color: warm,
            intensity: Fx::from_int(4),
            shadows: false,
        },
    );
}
```

- One directional light works: the first one pushed. `direction` is the way the light travels, so a sun overhead points down.
- Only that light casts shadows by itself. [Point and spot lights](lighting.md#shadows-from-lamps) do when you ask. One shadow map covers every item with `cast_shadows: true`, so turn it off on huge ground and far scenery to keep the rest sharp.
- `out.set_shadow_radius_texels(4)` softens the edges of its shadows. The radius is in texels of the shadow map, up to 16, and 0, the default, keeps the edges as they were. Any other radius reads the shadow map 32 times for each pixel in place of 4. Its cost on a phone has not been measured.
- The first eight `Point` and `Spot` lights are used. Push the ones that matter first, for instance sorted by distance to the player. For up to 128, see [More light in 3D](lighting.md).
- With no lights at all, the scene gets a soft default light, so shapes are never black while you start out.

## Sky, fog and tone

`out.set_environment(Environment3d { .. })` sets what surrounds the scene:

- `sky`: `Sky3d::Solid(color)`, or `Sky3d::Gradient { zenith, horizon, nadir }`. The gradient lights the scene softly too.
- `ambient_intensity`: how strong that soft light is. Default one half. It also sets how strongly `Pbr` materials reflect the sky: from none at 0 to fully at one half and above. They reflect only the sky, never other things in the scene, and sprites and `Toon` or `Unlit` shapes reflect nothing.
- `fog`: `Some(Fog3d { color, density, start_dist, height_falloff })`. `density` is per unit of distance past `start_dist`, so `Fx::ratio(1, 60)` is a haze and `Fx::ratio(1, 8)` is thick. A `height_falloff` above zero thins the fog higher up. Give it the horizon's colour and the far edge of the world disappears.
- `tonemap`: `Agx` (default) keeps bright colours soft, `Aces` has more contrast, `None` shows colours as you wrote them, which suits `Unlit` and flat looks.

`Agx` and `Aces` also smooth jagged edges and put a glow a few pixels wide around colours brighter than the screen can show. Smoothing softens pixel art sprites slightly. `None` always draws without the built-in glow or smoothing. At `Medium` and `Low` detail the built-in glow is off.

Use `out.set_effects(linterna::d3::Effects3d { smoothing: false, ..Default::default() })` to disable FXAA while keeping the tone map. You can also set `glow: false` or `sky_reflections: false` independently. The settings apply to every 3D camera in the current frame. Turning off sky reflections keeps the visible sky, diffuse sky light and highlights from scene lights. For a wide glow, add the `Bloom` post pass.

## Terrain

`DrawItem3d::TileExtrusion` raises a grid of cells to whole steps, for tactics boards and voxel-like ground. `DrawItem3d::HeightField` is a smooth surface through a grid of heights:

```rust
use linterna::d3::HeightFieldSpec;
use linterna::prelude::*;

fn hills(heights: &[Fx], revision: u64, out: &mut DrawList3d) {
    out.push(
        10,
        DrawItem3d::HeightField {
            spec: HeightFieldSpec {
                revision,
                origin: WorldPos3::ORIGIN,
                cols: 64,
                rows: 64,
                cell_size: Fx::ONE,
                heights: heights.to_vec(),
                material: Material3d::pbr(Color::Rgba(Rgba::rgb(110, 140, 90))),
            },
            cast_shadows: false,
        },
    );
}
```

To use the same grid for collision, see [Physics height fields](physics.md#bodies-shapes-and-joints).

The mesh is kept between frames by the item's id and `revision`. Raise `revision` when the heights change, and only then: the same number shows the old ground, and a new one every tick builds the mesh every tick. Terrain does not use a material's `emissive`.

## 2D sprites in a 3D world

`DrawItem3d::Billboard` stands a sprite from your atlas in the scene, for a 2.5D game. `mode` is `Spherical` (always faces the camera), `CylindricalY` (turns around its upright axis, right for characters and trees) or `Fixed(rotation)`. `size` is in world units. `AlphaMode3d::Mask { cutoff: 128 }` gives sprites correct depth and shadows with sharp edges. `crates/samples/src/tactics_25d.rs` is a whole game made this way.

## Particles

`Emitter3d` keeps an effect such as fire, smoke or rain in your state and draws all of it with one `DrawItem3d::Particles`. See [Particles in 3D](particles.md).

## Gaussian splats

`DrawItem3d::SplatCloud` draws a real place or thing made from photographs, which `cargo xtask assets` packs from a `.ply` file. `DrawItem3d::LiveSplatCloud` draws one that the lights of the scene fall on, or that a skeleton moves. See [Gaussian splats](splats.md).

## Shapes made in code

`DrawItem3d::GeneratedMesh` draws a shape that your game builds from positions and triangles while it runs, and changes when it likes, and `DrawItem3d::RiggedMesh` one that a skeleton bends. See [Meshes made while the game runs](generated-meshes.md). For ground that players dig there is `DrawItem3d::Field`, see [Ground that players dig](digging.md). For balls that melt into one skin, such as a slime, there is `DrawItem3d::Blob`, see [Slimes and other soft bodies](blobs.md).

## Debug lines

`out.push_debug_line(id, DebugLine3d { from, to, color, xray })` draws a line one pixel wide, to see a collider, a path or a ray while you work. See [Lines over the picture](checking.md#lines-over-the-picture).

## Pointers and looking around

`Game::pointer_3d` says what a mouse or finger means in 3D:

- `Some(PointerMode3d::ViewPlane { viewport })`: the pointer's place on the screen. Turn it into a ray in `tick` with `camera.view_plane_ray(mouse.pos, max_distance)`, which gives the ray's origin and direction to test against the world.
- `Some(PointerMode3d::LockedLook)`: the pointer is captured and turns the view, for a first-person game. Keep a `LookTracker` in the state and call `step` once a tick: it returns the change in yaw and pitch from the mouse and the right stick together.

Both go through the recorded inputs, so a replay looks the same way the player did.

## Post effects and the HUD

The 2D parts of the frame still work. Items pushed in `draw` go over the 3D picture, and post passes from `Game::render` apply to it: `Bloom` spreads a wide glow from bright colours, `Grade` sets exposure, contrast and tint, and a pass can be your own WGSL shader. See [Split screen, render targets, shaders and post effects](../build/split-screen-and-shaders.md).

## Smooth motion

The game ticks at its own rate and the screen may be faster. The renderer blends the place, turn and size of every item, and the place of every light and camera, between the last two ticks. It finds an item's last place by its id and kind:

- Give a thing the same id every tick.
- Never reuse an id for another thing in the next tick, or the new one slides in from the old one's place.
- For a jump that should not slide, such as a teleport, use `out.push_snapped(id, item)` in that tick.

## Detail and frame rate on a phone

A 3D frame is drawn at one of four levels of detail. The engine starts at `Full`, on every platform:

| Level | Pixels along each side | Shadow map | Glow of `Agx` and `Aces` | Particles drawn | Most splats of a cloud | Blob cells |
|---|---|---|---|---|---|---|
| `Full` | 100% | 2048 | yes | 100% | 1,000,000 | 262,144 |
| `High` | 85% | 1024 | yes | 100% | 400,000 | 131,072 |
| `Medium` | 70% | 1024 | no | 60% | 200,000 | 65,536 |
| `Low` | 50% | 512 | no | 35% | 100,000 | 32,768 |

The 3D picture is enlarged to the screen, and the HUD and other 2D parts are always drawn at full size.

The engine lowers the level by itself when a phone asks for it:

- **Hot** (iOS says serious, Android severe): one level at once, another each 15 seconds while it stays hot, down to `Medium`, and at most 60 frames a second.
- **Critically hot**: `Low` at once, and 30 frames a second.
- **Low Power Mode or Battery Saver**: at most `High` and 60 frames a second.

It goes up one level after a minute under hot. If the phone gets hot again soon after, the next wait is twice as long, up to 8 minutes, so the picture does not swing between two levels. Computers and browsers report no heat and stay at `Full`.

A game says what it wants with `Game::drawing`, read from the state every frame:

```rust
use linterna::game::drawing::{DetailChoice, Drawing, FrameRate};
use linterna::game::render::Detail;

struct State {
    detail_setting: Detail,
    in_menu: bool,
}

// `Game::drawing`, in your `impl Game`.
fn drawing(state: &State) -> Drawing {
    Drawing {
        // The player's own setting: never better than this, and less when the phone is hot.
        detail: DetailChoice::AtMost(state.detail_setting),
        frame_rate: match state.in_menu {
            true => FrameRate::Standard,
            false => FrameRate::Fastest,
        },
    }
}
```

- `DetailChoice::Auto` (the default) leaves it to the engine. `Always(level)` turns the engine's choice off, and then the phone's system slows a hot phone down instead.
- `FrameRate::Standard` (the default) is 60 frames a second on phones and tablets, even on a 120 Hz screen: twice the frames is nearly twice the GPU's work, which costs battery and heats the phone. `FrameRate::Fastest` draws as many as the screen shows, up to 120, while the phone is not hot or saving power. Ask for it only where it shows, such as fast play, and go back to `Standard` in menus. An iPhone app also needs `frame-rate = "fastest"` under `[package.metadata.linterna]` (see [Linterna on iPhone and iPad](../platforms/ios.md)).

Ticks keep the game's own rate whatever is drawn. At 120 frames a second a game that ticks 60 times a second has one frame between two ticks, placed halfway (see [Smooth motion](#smooth-motion)). Detail, frame rate, heat and power saving never reach a tick or a replay.

The levels and waiting times were chosen before any phone had got hot in a test. To measure your own game, see `docs/speed-test.md` in the engine's repository.

## Drawing less on a slow device

The engine looks at heat and battery, not at how long frames take. A game that wants to draw less where the device is slow asks for the times, and finds them in both drawing functions:

```rust
use linterna::game::progress::DrawCtx;

/// The share of the grass to draw, from 1 down to a quarter.
fn grass(ctx: &DrawCtx) -> f32 {
    let Some(gpu) = ctx.cost.and_then(|cost| cost.gpu_ms()) else {
        return 1.0;
    };
    // All of it up to 8 ms of the graphics card, then less and less.
    (1.0 - (gpu - 8.0) / 8.0).clamp(0.25, 1.0)
}
```

Set `const FRAME_COST: bool = true` in your `impl Game`, and call it from `draw_3d_with` or `draw_with`.

- `cost.frame_ms()` is the time from one drawn frame to the next. The screen and the frame rate you asked for set its least value: at 60 frames a second it is about 16.7 ms however little there is to draw, and twice that while a hot phone is held to 30.
- `cost.gpu_ms()` is the time the graphics card worked on a frame. It is `None` in a browser, on phones and computers whose graphics card cannot be asked, and while a game draws only plain 2D. A graphics card that has little to do often runs slower to save power, so a small number can rise without more to draw.
- Both are smoothed over about 16 frames, and one long frame changes them little. Nothing is there for the first 15 frames.
- **Draw less gradually, as above.** Do not switch at one number. Drawing remembers nothing, so with half the grass the time falls below the number, all of it comes back, and the picture flips between the two.
- Change how much is drawn, not the camera: sounds are heard from where it is.

**It cannot reach the game's rules.** No two devices agree on these times, so a tick that read them would break replays and saves. Only the drawing functions get them. They cannot change the state, and `FrameCost` can be neither copied nor saved, so no state can hold it. Do not carry the number out through a global variable, which Rust cannot forbid.

`ctx.cost` is `None` wherever a picture must come out the same again: in captures, screenshots, clips, bug reports, replays, the speed test and one-bit games, and while a developer rewinds with F6. Online matches do not have it either.

| Where | `frame_ms` | `gpu_ms` |
|---|---|---|
| Computers, iPhone and Android | yes | where the graphics card can be asked |
| Browser | yes | never |
| Playdate and other one-bit games | never, `ctx.cost` is `None` | never |

A game that does not ask pays nothing. For one that does, the graphics card notes the time twice in each frame, and the engine reads it some frames later.

## Large models

You have nothing to set for either of these:

- **What a camera cannot see is not drawn.** Each item, and each part of a model, is tested against each camera's view. Something out of view that casts a shadow into it is still drawn into the shadow map. The picture is the same as without the test. It covers every kind of 3D item, meshes made while the game runs too.
- **A large model has different detail in different places.** `cargo xtask assets` cuts each part of 20,000 triangles or more into clusters of up to 128, and makes simpler clusters for groups of them, again and again. For each camera the engine picks the simplest clusters whose surface is off by at most a pixel, or 1.7 pixels at `Quality::Reduced`. Neighbours always fit together, so there are no gaps at any distance. The choice depends only on the frame, so captures, replays and split screens always show the same picture.

A ground of a million triangles can so be one model, from the grass at the player's feet to the hills. Run `cargo xtask assets <game>` to give it to a model that you packed before. Models packed before look as they did.

Measured on a computer with no graphics card, where the processor draws the picture, at 1280 by 720. The first number is with every item drawn and one version of each whole part, as before 0.19.0:

| Scene | Triangles | Draw calls | A frame |
|---|---|---|---|
| A ground of 1,036,800 triangles, on foot | 1,036,800, now 144,480 | 1, now 141 | 39 ms, now 26 ms |
| The same from the air | 1,036,800, now 141,088 | 1, now 158 | 47 ms, now 29 ms |
| A boulder of 2,073,600 triangles, close | 2,073,600, now 124,984 | 1, now 317 | 53 ms, now 25 ms |
| The same, far away | 518,400, now 15,906 | 1, now 50 | 35 ms, now 8 ms |
| 2,000 boulders all around, of 10,000 triangles each | 5,010,000, now 818,750 | 2,000, now 509 | 116 ms, now 52 ms |
| The same, all in view | 5,000,000, now 2,500,000 | 2,000 both | 242 ms, now 129 ms |

To pick the clusters of that ground took 0.2 ms of the processor for each camera. Its file is 15.7 MiB in place of 14.2, its triangles take 23.7 MiB of graphics memory in place of 20.8, and packing it took 4.3 seconds in place of 10.5. Phones, browsers and graphics cards have not been measured. More draw calls cost more there, so measure your own game.

To see the clusters and how much detail each place gets, capture the [`clusters` and `detail_levels` passes](checking.md#how-much-detail-is-drawn).

Not covered:

- A part with bones, morphs or a see-through material has whole simpler versions, not clusters. Those of a part with bones or morphs are drawn from where they are off by a pixel, also when its joints are bent by up to about 60 degrees. Vertices on a seam between textures or on a hard edge stay, so a character with few seams gets much simpler. A cluster model with a see-through `material_override` is drawn in full. A [mesh made while the game runs](generated-meshes.md) has no simpler versions.
- A model is loaded whole unless you [stream it](#stream-a-huge-model), and its simpler clusters need graphics memory too. A model that would be too large for the format gets fewer versions, and the step says so.
- A pack holds about 5.5 million triangles. Cut something larger into several models.
- What is far from the camera has the same simple shape in the shadow map, so a long shadow from a far thing onto near ground can be a little plainer.
- The shadow map of the sun takes a packed model for as large as its `scale`, not as its triangles. A ground that is one large model has shadows on it, but its own hills cast none far from its origin. Turn its `cast_shadows` off.

### Stream a huge model

A model that is too large to keep in graphics memory can be loaded piece by piece, as the cameras come near. Ask for it in `assets.json`, then run `cargo xtask assets <game>`:

```json
{
  "models": {
    "valley": { "path": "art/valley.glb", "stream": true }
  }
}
```

You draw the model as any other. A coarse mesh of all of it is always there. In each frame the engine asks which finer pieces the cameras need, loads up to four of those that are missing, and draws the rest coarser until they are there. So there is never a hole, but after a sudden jump you can see the detail arrive. What was not needed for 300 frames is dropped.

All streamed models together get 64 MiB of graphics memory for their pieces. A game can choose another amount, up to 4096, with every list it draws:

```rust
use linterna::prelude::*;

fn draw_the_valley(out: &mut DrawList3d) {
    out.set_streaming_memory(256);
}
```

When it is too little, the pieces in view that matter most come first and the others stay coarser. Changing the number loads everything again, so choose it once.

A picture that an agent or a test captures waits until all that it needs is loaded and uses nothing else, so the same scene always gives the same picture. `Renderer3d::streaming()` tells how many pieces were needed, fit and are loaded.

Measured with a ground of 4,147,200 triangles on an M4 Pro, at 1280 by 720, running over it on foot:

| | Loaded whole | Streamed |
|---|---|---|
| Graphics memory for its triangles | 158 MiB | 0.3 MiB, and up to 64 MiB of pieces |
| The first frame | 421 ms | 24 ms |
| A later frame, in the middle | 2.7 ms | 3.2 ms |
| Its file | 62 MiB | 105 MiB |

With 64 MiB, everything that fits was there after 89 frames. To measure it yourself, run `cargo run --release -p render --features d3 --example streaming`.

What it does not do:

- It saves graphics memory and the time to unpack a model, not the download. Packed models are part of the program. A program on a computer reads each piece from its file when it is first needed. A browser downloads all of it before the game starts, and keeps it in memory.
- Only still, solid parts of 20,000 triangles or more are streamed. Parts with bones, morphs or see-through materials, smaller parts and all textures are loaded whole. The step warns you when `"stream"` changes nothing.
- With a see-through `material_override` a streamed part is drawn as its coarse mesh, also close by. The wireframe picture shows that mesh too.
- It does not go together with `"lods": false`, with shares of triangles in `"lods"`, or with `"keep_edges"`.
- It has not been tried on a phone, in a browser or with OpenGL ES yet.

## Limits

| | |
|---|---|
| Directional lights | 1, with one shadow map |
| Point and spot lights | 8 per frame, or up to 128 for each camera with [more light](lighting.md). Up to 8 cast shadows, [if you ask](lighting.md#shadows-from-lamps) |
| Cameras | 4 |
| Bones | 64 per skinned part of a mesh. Packing cuts a model into such parts, so its skeleton can have more |
| Morph targets | The 8 strongest per mesh are drawn, of up to 256 |
| Anti-aliasing | Edge smoothing on the finished picture (FXAA), with `Agx` and `Aces`. Things thinner than a pixel can still flicker |
| Reflections | The sky only |
| Things out of view | Left out for each camera by themselves. Things hidden behind others are still drawn |
| Shapes | Round shapes have 24 sides |

Every item in view is one draw call, or two when it casts a shadow, and a [large model](#large-models) is several. Build a big static thing as one model, a `HeightField` or a `TileExtrusion` in place of hundreds of boxes, and turn off `cast_shadows` where nobody would notice.
