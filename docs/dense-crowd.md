# 22 dense characters in a stadium

How Linterna draws a crowd of dense, moving characters, what that costs, how to measure the same in Unreal, and what to improve next. Measured on 1 January 2027 on a Mac with an Apple M4 Pro (14 cores, 24 GB, macOS 27) at the commits of task DC.

No target device has been chosen yet. Until one is, the target is 60 frames a second, 16.7 ms, on that computer. It is already met everywhere below, at 4K too, so what follows is about room for denser characters, weaker devices and more effects.

## Measure it

```sh
cargo run --release -p render --features d3 --example dense_crowd
cargo run --release -p render --features d3 --example dense_crowd -- player.glb --size 3840x2160 --pictures /tmp/crowd
```

It opens no window. Without a model it makes a body of 150,000 and one of 300,000 triangles, so anyone can run it. Its first lines say what each option does. Packs are kept in `target/dense-crowd`: use `--fresh` after a change to the packer. Compare two builds by running them in turn on a quiet computer, because the graphics chip changes its speed.

The scene: two teams of eleven that run, each in a tick of its own; a field with lines; four stands of 72,000 triangles; a sun with shadows; six point lights. The views are behind the play (48 degrees high, as in the football game), from the sideline (32) and close (36). `full` packs hold the full mesh only. `levels` packs are what `cargo xtask assets` makes. Poses are worked out before, so the processor's time is for listing and submitting a frame, not for animation.

## What the renderer has

| | Now | Where |
|---|---|---|
| Culling | On the processor: each part of each item against each view, moving parts by the box of their bones, and casters against the shadow's view. Clusters by their box. Nothing is culled because it is hidden or faces away | `render/src/d3/sight.rs`, `render_core/src/view3d.rs` |
| Submission | One `draw_indexed` for each part. No instancing and no indirect draws | `render/src/d3/mod.rs` |
| Skinning | In the vertex shader, again in each pass. 64 bones a part, larger skeletons are cut. Morphs are blended on the processor | `render/src/d3/skin.rs`, `skin.wgsl` |
| Levels of detail | Rigid parts of 20,000 triangles or more: clusters of 128 that fit at any mix, picked on the processor for an error of a pixel. Others: up to five whole versions. Shadows use the camera's choice | `render_core/src/clusters3d.rs`, `render/src/d3/cuts.rs`, `LodView` in `render/src/d3/models.rs`, `devtools/src/models3d_levels.rs` |
| Streaming | Geometry of rigid cluster models, when asked for. Textures are loaded whole, with all their sizes | `render/src/d3/streaming.rs`, `upload.rs` |
| Shadows | One map for the sun, 2048 wide at most, no cascades. Up to 8 lamps with maps of 512 | `render/src/d3/detail.rs`, `lamps.rs` |
| Light | Forward. A sun and 8 lights, or 128 in cells with `set_lighting`, with near light at half size | `render/src/d3/near.rs` |
| Edges | FXAA. No samples, no history | `render/src/d3/tonemap.wgsl` |

`ModelAsset3d::encode_l3d` writes the older format, which has one level only. The football game packs its players that way in its `build.rs`, so it draws them in full at any distance. That is the `full` rows.

## Before

Milliseconds of the graphics chip, the middle of 240 frames. "Game's player" is the pack that the football game ships, with one of its fourteen shirts: 151,105 triangles in the file, 123,000 drawn, in 23 parts. "Runner" is a generated character of 300,000 triangles in one part. The bodies are those the benchmark makes.

| 1920 by 1080 | Behind the play | Sideline | Close | Processor |
|---|---|---|---|---|
| Game's player, full | 3.13 | 3.42 | 2.97 | 0.9 to 1.2 |
| Game's player, levels | 2.53 | 2.74 | 2.47 | 1.4 to 1.6 |
| Runner, full | 4.53 | 4.94 | 5.01 | 0.3 to 0.4 |
| Runner, levels | 2.29 | 2.35 | 3.82 | 0.3 to 0.4 |
| Body of 150,000, full | 2.30 | 2.41 | 2.51 | 0.3 |
| Body of 150,000, levels | 1.33 | 1.23 | 2.27 | 0.3 |
| Body of 300,000, full | 3.66 | 4.05 | 3.72 | 0.3 |
| Body of 300,000, levels | 1.59 | 1.44 | 3.15 | 0.3 |

| 3840 by 2160 | Behind the play | Sideline | Close |
|---|---|---|---|
| Game's player, full | 5.90 | 6.08 | 5.66 |
| Game's player, levels | 5.19 | 5.33 | 5.28 |
| Runner, full | 7.86 | 7.87 | 9.06 |
| Runner, levels | 5.47 | 5.31 | 7.80 |
| Body of 300,000, full | 6.50 | 6.72 | 7.15 |
| Body of 300,000, levels | 5.15 | 5.12 | 6.81 |

| Memory, MiB | Vertices | Indices | Textures | Peak of the process |
|---|---|---|---|---|
| Game's player, full | 9.9 | 1.4 | 73.5 | 804 |
| Game's player, levels | 6.0 | 1.3 | 47.1 | 922 |
| Runner, full | 11.1 | 3.4 | 170.7 | 1,272 |
| Runner, levels | 6.8 | 6.3 | 24.0 | 815 |

The peak includes reading and unpacking the model and the 60 lists of poses.

What this says:

- The time goes to triangles, in the camera's view and again in the shadow map: about 0.2 to 0.3 ms for each million.
- The simpler versions of moving parts were the weak spot. They were chosen by the size of a part, not by what they change. Two vertices with different bones could not be joined, so the runner never got below 97,054 triangles, and that only from 70 units. Versions could also be further off than they claimed when a joint was bent: 12 mm in place of 6 on a test arm.
- The processor is not the limit. It grows with parts, not triangles: the game's player has 23.

## The first improvement

Moving parts now get versions whose error is measured against the full mesh, in place, in look and in what turning bones would pull apart. Each is drawn from where its error is a pixel. Of up to 13 candidates the packer keeps the four with which the fewest triangles are drawn. Nothing in the renderer changed, and packs need to be made again.

Old and new packs in turn, three rounds of 120 frames, 1920 by 1080, the middle round. Other work ran on the computer, so compare the two columns with each other and not with the table above.

| | Triangles, millions | In shadows | Graphics ms |
|---|---|---|---|
| Runner, behind the play | 2.77, now 1.32 | 3.00, now 1.33 | 2.31, now 1.73 |
| Runner, sideline | 3.32, now 1.02 | 3.30, now 1.00 | 2.36, now 1.50 |
| Runner, close | 3.35, now 2.59 | 4.05, now 2.94 | 4.05, now 3.59 |
| Body of 300,000, behind the play | 1.40, now 0.41 | 1.40, now 0.37 | 1.89, now 1.41 |
| Body of 300,000, sideline | 1.20, now 0.43 | 1.18, now 0.41 | 1.64, now 1.35 |
| Body of 300,000, close | 3.30, now 0.85 | 3.84, now 0.88 | 3.64, now 2.08 |
| Game's player, behind the play | 1.86, now 1.83 | 1.98, now 1.95 | 2.54, now 2.53 |
| Game's player, sideline | 2.20, now 2.14 | 2.18, now 2.12 | 2.74, now 2.73 |
| Game's player, close | 1.21, now 1.33 | 1.63, now 1.76 | 2.48, now 2.60 |

**The game's own player gains nothing in time.** Its parts are full of seams between pieces of texture and hard edges, whose vertices stay. Close up it costs 5% more, because the old version was drawn too near: against the full mesh that picture went from 42.7 dB to 51.1.

At 4K the times moved by up to a quarter between rounds. The dense models were 2 to 27% faster there and the game's player about the same.

Pictures of all four models in the three views, against the full mesh: at least 47.2 dB, and at most 0.07% of the pixels differ by more than 24 of 255. They were looked at side by side and nothing is missing or torn. They are still pictures of one tick: the change from one version to the next has not been watched in motion.

Costs: the runner takes 9 seconds to pack in place of 6, and its indices 7.5 MiB in place of 6.3.

## The same in Unreal

Not measured: the Epic Games Launcher is on the computer but no Unreal Engine. Nothing below has been run.

1. Install Unreal Engine 5.9 from the launcher. It asks to accept Epic's license. Write down the exact version. Nanite on a Mac needs an M2 or later and the SM6 renderer, and [Epic calls it beta](https://dev.epicgames.com/documentation/en-us/unreal-engine/macos-development-requirements-for-unreal-engine). The source of 5.9 has no rule against skeletal meshes there: the Mac's SM6 platform has Nanite on, and skinned meshes have a switch of their own. That was read, not run.
2. Make a blank C++ or Blueprint game project without starter content. Import the same `.glb` files (`player.glb` of the game and `running-v3.glb`) with their skeletons, clips and textures.
3. Build the scene below. Unreal counts in centimetres with Z up, so a place `(x, y, z)` here is `(-100 z, 100 x, 100 y)` there.
4. In `Config/DefaultEngine.ini`, for all runs:

```ini
[/Script/Engine.RendererSettings]
r.DynamicGlobalIlluminationMethod=0
r.ReflectionMethod=0
r.AntiAliasingMethod=1
r.DefaultFeature.AutoExposure=False
r.DefaultFeature.MotionBlur=False
r.DefaultFeature.Bloom=False
r.DefaultFeature.AmbientOcclusion=False

[SystemSettings]
r.VSync=0
t.MaxFPS=0
r.ScreenPercentage=100
r.Skinning.DefaultAnimationMinScreenSize=0
r.DynamicRes.OperationMode=0
r.Shadow.CSM.MaxCascades=1
r.Shadow.MaxCSMResolution=2048
```

5. Measure three ways, each in a packaged Test build:

| Run | Also set | Compare with |
|---|---|---|
| A | `r.ForwardShading=True`, `r.Nanite=0`, `r.Shadow.Virtual.Enable=0`, one level of detail for each mesh | `full` |
| B | As A, with five levels made by Unreal at 100, 50, 25, 12.5 and 6.25% and its own screen sizes | `levels` |
| C | SM6 on, `r.ForwardShading=False`, `r.Nanite=1`, `r.Nanite.AllowSkinnedMeshes=1`, `r.SkinnedMesh.RenderNanite=1`, Nanite on for the players and the stands. Once with `r.Shadow.Virtual.Enable=0`, once with 1 | `levels`, and the clusters of step 4 in the plan |

Nanite does not work with forward shading, so C also changes how light is done. Say so beside its numbers. `r.Skinning.DefaultAnimationMinScreenSize` is 0.1 otherwise, which stops the animation of small characters. Use the Nanite view that shows skinning to check that the players really are drawn that way.

6. Start each run with `-windowed -ResX=1920 -ResY=1080 -csvGpuStats -csvCaptureFrames=600`, and again with 3840 by 2160. The file is in `Saved/Profiling/CSV`. Drop the first 120 frames and take the middle and the 95th percentile of `FrameTime`, `RenderThreadTime` and `GPUTime`. Use `stat unit` to check that the window has the size asked for, and `/usr/bin/time -l` around the app for the peak of its memory.
7. Run `dense_crowd` right before and after, on the same power supply, with nothing else open.

The scene:

- Team one faces away from the first camera and team two towards it. Places of team one in Linterna's units: `(-2.8, 1)`, `(-1.4, 1)`, `(0, 1)`, `(1.4, 1)`, `(2.8, 1)`, `(-17, 2)`, `(17, 2)`, `(-9, 4)`, `(9, 4)`, `(-2.5, 7)`, `(2.5, 7)` as `(x, z)`. Team two has the same with both signs turned.
- Player `i` starts its run clip `7 i` ticks of 1/60 s in.
- A sun along `(0.49, -1, 0.41)`, which is a pitch of -57.4 and a yaw of 129.9 degrees in Unreal, the only light with shadows. Six point lights at `x` -46 and 46, `y` 27.5, `z` -50, 0 and 50, with a range of 94.
- A field of 160 by 200 and 21 lines of 48.8 by 0.12, one each 5 units. Four stands of 72,000 triangles without shadows, from `stands()` in the example. Export them, or use any mesh of steps with as many triangles, and say which.
- Cameras, with the width that Unreal asks for at 16 to 9:

| View | Eye | Looks at | Height | Width |
|---|---|---|---|---|
| Behind the play | `(0, 5.2, 16)` | `(0, 0.5, -2)` | 48 | 76.7 |
| Sideline | `(-34, 11, 2)` | `(0, 1, 0)` | 32 | 54.0 |
| Close | `(1.2, 1.7, 4.6)` | `(0.2, 1.2, 0)` | 36 | 60.0 |

## How Unreal 5.9 does it

Read on 1 January 2027 in the [public source](https://github.com/UnrealEngine/UnrealEngine), branch `release`, to understand it. **No Unreal code goes into Linterna.** Nothing is copied, translated or adapted from it: what is built here is our own design in Rust and WGSL, from ideas and from what this benchmark measures. Keep to that in every step below, and keep notes in our own words.

- **Where a cluster is.** Each cluster lists the bones it uses, 16 at most. Its box at rest is moved by each of those bones, and the box around all the results is tested against the view and last frame's depth. With more bones than that it falls back to the box of the whole character. Groups higher up do the same with a list of their own.
- **How simple it may be.** That is picked with the sphere and the error at rest, moved with the character as a whole but not by its bones.
- **What bones do to the error.** They are not in it. Bones and weights count for nothing when a cluster is made simpler: a vertex takes them from the nearest old one. So a bent joint can be further off than the error says.
- **Facing away.** No test of a whole cluster for that was found in its culling shader.

Linterna can be stricter at no cost while drawing, because the packer already measures what bones pull apart.

## What to do next

By what it gains for the work. Each is measured with this benchmark, old and new in turn, and with pictures against `full`.

1. **Versions of moving parts by measured error.** Done, above.
2. **Shadows that pick their own version.** One texel of the sun's map covers some centimetres, and the map draws versions that are right to the millimetre. Close up the runners are 2.94 million triangles there. With the simplest version of each it would be 0.35, which at 0.2 to 0.3 ms for a million saves 0.5 to 0.8 ms of 3.6. Watch for a part that shadows itself wrongly. Move: shadow triangles and graphics time of the close rows.
3. **The football game packs with `cargo xtask assets` or `cook_model_to_l3d2`.** No engine work: 3.13 to 2.53 ms behind the play and 73.5 to 47.1 MiB of textures, at 0.3 to 0.4 ms more of the processor. Move: the game's player, `full` to `levels`.
4. **Clusters for moving parts**, as Nanite has. This is what is left for close views, where half the triangles face away or are outside the picture. To stay right on a moving body:
   - Bones move vertices, and neighbours share the vertices of their border, so a border that is the same at rest is the same in any pose. There are no cracks.
   - The error of a group has to hold in any pose. `models3d_bend.rs` measures that now.
   - The box of a cluster has to follow its bones: one box for each bone that it uses, around the vertices that this bone moves, as `PartMoves` does for whole parts. That is tighter than moving one box by every bone. Leave out a test for facing away at first.
   - A group is picked by its measured error times the largest scale of its bones, at the nearest point of its moved box. All clusters of a group have to use the same box and error for this, or they no longer fit together.

   A first try added up the errors of groups of groups, and claimed about five times too much by the last. Measure each group against the full mesh. Expect up to half the camera's triangles in the close rows. It makes more draws, so it needs step 6.
5. **Skin once a frame.** A compute pass writes the moved vertices, and the camera, the shadow and each lamp read them. It gains more with each pass that is added, and little with two. Move: graphics time with lamp shadows on. Not for WebGL2, which has no compute.
6. **Lists of draws made by the graphics chip**, with culling of what is hidden by last frame's depth. The processor takes 0.3 to 1.6 ms now, so this is for hundreds of characters or for step 4. Move: processor time with 23 parts a player.
7. **Seams that become simpler from both sides.** Tried: 4 and 11% fewer triangles for the game's player than the versions above in two views and 7% more close up, no time that could be told from noise, and worse versions of the runner at middle distance. Better first: fewer seams and parts in the models.

Not about time here, but missing next to Unreal: shadow cascades (sharper shadows on a large field), smoothing over time (steadier edges) and streaming of textures (memory with many different players).
