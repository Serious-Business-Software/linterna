---
title: "Skeletal animation"
weight: 290
description: "Import Spine or DragonBones skeletons with cargo xtask assets, then play, blend and draw them with Skeleton, tracks and DrawItem::Mesh."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers characters built from bones and meshes instead of frames: import them, play animations on tracks, read bone positions and draw them. The `Skeleton` type is part of the game's state: it hashes, serializes and replays exactly, and it is in the prelude with `SkeletonId` and `TrackPlay` under the default `skel` feature. The tick-by-tick maths is integer, so a replay shows the same pose on every machine.

## Import a skeleton

Export from Spine (4.1 to 4.3 JSON) or DragonBones (5.5 `_ske.json`), then list it in `assets.json` with a `skeletons` section:

```json
{
  "skeletons": {
    "knight": { "spine": "art/knight/knight.json", "images": "art/knight/images", "scale": "0.02", "ignore": [] }
  }
}
```

Give exactly one source: `spine`, `dragonbones`, or `path` for a `.skel.json` the engine wrote earlier. The name must be a lowercase identifier. `images` is the folder with one `<name>.png` for each attachment; each is packed as `<skeleton>/<image>`. `scale` is decimal text that converts the export's units into world units. `scale` and `ignore` apply only to imports. A source file may be at most 64 MiB.

`cargo xtask assets <game>` then writes `src/skeletons/<name>.skel.json` (the engine's own format, documented in `docs/skeleton-format.md` in the engine repository) and `src/skeletons.rs`. That file holds one `LazyLock<SkeletonId>` per skeleton, named in capitals (`KNIGHT`), a `register()` function you call once at start-up, and a module per skeleton with `bone`, `slot`, `anim`, `skin`, `ik` and `event` constants. Each constant is a `LazyLock`, so dereference it: `*knight::anim::WALK`.

Something the engine cannot play yet prints `unsupported: <feature> (<item>)` and stops the import. If you can live without it, put the feature text in `ignore` and the import carries on with a warning. Examples are `"blend modes"`, `"dark colours"`, `"sequences"` and `"deforms of weighted meshes"`.

## Play animations

```rust,fragment
let mut knight = Skeleton::new(*skeletons::KNIGHT, 0, Self::TICK_RATE, ctx.tick());

// In tick: play the walk loop on track 0, blended in over 6 ticks.
knight.set(0, *knight::anim::WALK, TrackPlay { looping: true, mix_ticks: 6, ..TrackPlay::default() });
knight.update(ctx);
```

`Skeleton::new(id, instance, tick_rate, now)` makes one; `instance` tells several of the same skeleton apart, and `ctx.tick()` is `now`. Call `update(ctx)` once every tick. It moves every track on and emits events.

- `set(track, anim, play)` starts an animation on a track, mixing from what was there. `queue` adds one to play after it, and `clear(track, mix_ticks)` fades a track out. There are at most 16 tracks, and a higher track draws over a lower one.
- `TrackPlay` has `looping`, `speed`, `weight`, `blend`, `mix_ticks` and `delay`. `Blend::Add` adds only the bone timelines on top of the tracks below, for a breathing or aiming layer.
- `set_skins` picks the skins to wear, `set_attachment` and `clear_attachment` swap one slot's image, and `set_flip(x, y)` mirrors the character.
- `set_ik_target(IkId, Option<Vec2Fx>)` points an inverse kinematics chain (one or two bones) at a point in skeleton space, such as a hand reaching for a door (subtract the position you draw the skeleton at), and `None` lets go.

## Events

Animations can carry named events (a footstep, a swing). `update` calls `ctx.emit(name, instance, int)` for each, with the event's integer value. A looping track also emits `skel.loop` when it wraps, and a finished one emits `skel.complete`, both with the track number as the value. React to them in `tick` the way you do any event.

## Read the pose and draw

```rust,fragment
let pose = knight.pose();
let hand = pose.bone(*knight::bone::HAND_R);
knight.draw(&pose, state.position, Space::World, false, 10, Rgba::new(255, 255, 255, 255), &mut ids, out);
```

`pose()` returns the bone transforms. `pose.bone(id)` gives one bone, and `bounds`, `contains` and `point` answer questions such as where a sword tip is or whether a click hit the character. `scene.follow_bone(node, &pose, bone, at)` keeps a scene node on a bone, so a held item moves with the hand.

`draw(&pose, at, space, snap, layer, tint, &mut DrawIds, out)` pushes one `DrawItem::Mesh` per visible slot, with ids from `DrawIds`; `draw_bones` draws debug lines. The renderer blends vertices linearly between ticks, so the motion is smooth at any frame rate. Materials do not apply to meshes. `tint` is an `Rgba`, and white leaves the images as they are.

## Limits

A skeleton has at most 1024 bones, slots, attachments per skin, timelines and keys per timeline. A mesh has at most 4096 vertices, 8192 triangles and 4 weights per vertex. An animation may last up to 3600 seconds. IK chains have 1 or 2 bones.

A saved game finds its skeleton again by id; if that id is gone it uses the one skeleton registered under the same name. Loading fails only when no skeleton or several have that name, or when a saved animation, skin, slot or IK count no longer matches, so editing an art file does not break old saves unless it changes those counts.

## Measuring cost

`linterna skel-bench [--iterations N]` times a 41-bone character with two tracks and four 200-vertex meshes, and prints `bones`, `meshes`, `vertices_per_mesh`, `tracks`, `iterations`, `pose_geometry_us`, `update_us`, `skeleton_bytes`, `track_entry_bytes` and `saturations`. To try the feature without art of your own, `linterna repl --previews` and `linterna mcp --previews` expose the `skel_demo` preview game.
