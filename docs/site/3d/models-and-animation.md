---
title: "Models and animation"
weight: 30
description: "Bring in .glb models with cargo xtask assets, draw them, play and blend skeletal clips, use blend spaces, root motion, animation graphs, inverse kinematics, joint limits, spring bones, cloth, morphs, equipment and sockets."
engine_version: "%%ENGINE_VERSION%%"
---

Models come in as binary glTF (`.glb`), the format Blender and most tools export. The asset step turns each into a packed file with exact fixed-point data, so animation and colliders are the same on every device.

## Pack a model

List it in the game's `assets.json`, by a name of your own:

```json
{
  "models": {
    "beacon": "art/beacon.glb",
    "hero": {
      "path": "art/hero.glb",
      "events": { "run": [{ "time": "0.12", "name": "step" }] }
    }
  }
}
```

```sh
cargo xtask assets <game>
```

This writes `packed/models/*.l3d` and `src/models.rs`, which has a constant for each model (`BEACON`, `HERO`) and `MODELS`, the pack. Commit them and add `pub mod models;` to `src/lib.rs`. Models go beside the `images` and `sprites` a game already has.

`events` puts a named moment on a clip, in seconds, written as text. `"strict_extensions": true` makes the step fail on a glTF extension it only partly supports, in place of a warning.

A packed model is much smaller than its `.glb`: textures and triangles are compressed. Models packed for a phone or a computer carry the smaller sizes of their textures with them. Models packed for the browser do not, to keep the download small, and the engine makes those sizes when it loads the model. A part of 500 triangles or more also gets simpler versions, with half and a quarter of the triangles, that are drawn when it is small on the screen. From 4,000 triangles there is one with an eighth, and from 8,000 one with a sixteenth. A part of 20,000 or more that does not move with bones or morphs is cut into [clusters](drawing.md#large-models) instead, so that its near side has all its detail and its far side less. Three settings change what is packed, beside `path`:

- `"lods": false` keeps only the full version, and `"lods": [1.0, 0.4]` chooses the shares of triangles yourself. Either one also turns clusters off for that model.
- `"stream": true` loads large still parts piece by piece as the cameras come near. See [Stream a huge model](drawing.md#stream-a-huge-model).
- `"max_texture_size": 1024` shrinks larger textures.

None of them changes the rig, the clips or the colliders, so a replay plays the same. Files packed by an engine before 0.17.0 still load: run the step again to make them smaller.

`cargo xtask release` packs the textures again for the platform it builds, in the form its graphics hardware reads directly: one for iPhone and Android, one for the Mac, Linux and Windows. The browser gets the files in `packed/models`. You have nothing to set.

A material in a `.glb` can have a base colour and an emissive colour beside its textures. If those look too dark, call `out.set_linear_model_factors(true)` on the frame's `DrawList3d`: it reads them as linear light, as the file means them. It is off by default and covers every packed model in the frame. Textures and a `material_override` look the same either way.

What the step reads from a `.glb`:

- Meshes with several materials, PNG textures up to 4096 pixels, vertex normals and tangents (made for you when missing).
- Skeletons of up to 65,536 bones, animation clips, and up to 256 morph targets. The graphics card takes 64 bones at a time, so packing cuts a mesh that uses more into parts, and each part is one more thing to draw. Give a mesh with more than 256 bones its normals, or the cuts can show in its shading.
- glTF's forward is `+z`; the engine's is `-z`. Models are turned to face `-z` unless the asset's or scene's extras say `"renderForward": "-Z"`.
- A node named `socket:<name>` is a socket: a place to attach things.
- A mesh node whose name ends in `-col`, `-convex`, `-trimesh` or `-trigger` is a collider, not something to draw.

## Draw a model

```rust
use linterna::prelude::*;

fn beacon(id: u32, mesh: Mesh3dId, pos: WorldPos3, out: &mut DrawList3d) {
    out.push(
        id,
        DrawItem3d::Mesh {
            pose: Pose3d { pos, rot: QuatFx::IDENTITY },
            scale: Vec3Fx::ONE,
            mesh,
            submesh: None,
            material_override: None,
            cast_shadows: true,
        },
    );
}
```

Pass `models::BEACON` as the mesh. `material_override` draws the whole model in one material, for a hit flash or a ghost.

## Animate a character

Turn on the `skel3d` feature. A `SkeletonData3d` is the rig, read from the packed model once. A `Skeleton3d` is what one character is doing, and belongs in your state: it saves, hashes and replays.

```rust
use linterna::assets3d::L3dSimBundle;
use linterna::prelude::*;
use linterna::skel3d::{FiredEvent3d, Skeleton3d, SkeletonData3d};

fn rig(blob: &[u8]) -> Result<SkeletonData3d, ConfigError> {
    let wrong = |problem: String| ConfigError::Invalid { field: "models".into(), problem };
    let model = L3dSimBundle::decode(blob).map_err(|e| wrong(e.to_string()))?;
    SkeletonData3d::from_sim(&model).map_err(|e| wrong(e.to_string()))
}

fn start(rig: &SkeletonData3d) -> Skeleton3d {
    let mut hero = Skeleton3d::new();
    if let Some(idle) = rig.clip_id("idle") {
        hero.anim.play(0, idle, true);
    }
    hero
}

fn tick(hero: &mut Skeleton3d, rig: &SkeletonData3d, started_running: bool) -> usize {
    if started_running && let Some(run) = rig.clip_id("run") {
        // Blend over 10 ticks.
        hero.anim.crossfade(0, run, 10, true);
    }
    let mut events: Vec<FiredEvent3d> = Vec::new();
    hero.step(rig, 60, &mut events);
    events.len()
}

fn draw(hero: &Skeleton3d, rig: &SkeletonData3d, mesh: Mesh3dId, root: Pose3d, out: &mut DrawList3d) {
    hero.draw(20, root, Vec3Fx::ONE, mesh, rig, out);
}
```

The packed bytes are `models::MODELS.blobs[usize::from(models::HERO.index)]`. Decode in `init`, not in `tick`. `L3dSimBundle` holds only what a tick needs: the rig, clips, colliders and sockets. To read triangles or textures yourself, `ModelAsset3d::decode_l3d` returns the whole model at full detail. Its normals, morph targets and compressed textures are close to the source, not exact, so read them for tools and drawing and take gameplay data from the bundle. Call `crossfade` only when the clip changes, since each call starts the clip from its beginning. Hash the character with `hero.hash_into(h)`.

- **Layers.** Each track is a layer. Play an upper-body clip on track 1 and give it a bone mask with `anim.set_track_mask`, or name its bones with `anim.set_track_bones` if the skeleton has more than 64. `anim.set_layer_blend(track, LayerBlend3d::Additive, weight)` adds a clip on top, for breathing or recoil.
- **Morphs.** `hero.set_morph(index, weight)` holds a morph target, such as a smile, over what the clip does.
- **Equipment.** Parts that a model's extras group as `renderEquipment` can be shown or hidden with `set_equipment_group` and `set_equipment_sets`.
- **A scan on the same bones.** `hero.skin_pose(rig, out)` hands the pose to a [cloud of Gaussian splats](splats.md#a-cloud-that-follows-a-skeleton) that was packed with the model.
- **A body made in code.** The same pose bends a [mesh that your game made](generated-meshes.md#a-mesh-with-a-skeleton), which can be another one at any tick.
- **Sockets.** `hero.socket_world_pose(rig, root, "hand_r")` gives the place of a socket in the world this tick, for a sword or a muzzle flash.

## Blend spaces, root motion and animation graphs

When a character speeds up from a walk into a run or strafes at an angle, switching between two clips is not enough. A blend space mixes two or three clips continuously from one or two fixed-point values, a `SyncClock3d` keeps clips of different lengths in step so the feet do not cross or slide, and root motion moves the character by the displacement authored on its root bone while stripping that motion from the pose so the character does not move twice.

```rust
use linterna::prelude::*;
use linterna::skel3d::{
    AnimCondition3d, AnimController3d, AnimGraph3d, AnimGraphState3d, AnimNodeId, AnimParams3d,
    AnimSource3d, AnimStateDef3d, AnimTransition3d, BlendPoint1d, BlendPoint2d, BlendSpace1d,
    BlendSpace2d, FiredEvent3d, Param3dId, RootMotion3d, RootMotionConfig3d, Skel3dError,
    Skeleton3d, SkeletonData3d, SyncEventMode3d,
};

/// Build the graph once beside the rig.
fn locomotion_graph(rig: &SkeletonData3d) -> Result<AnimController3d, Skel3dError> {
    let clip = |name| rig.clip_id(name).unwrap_or_default();
    let markers: Vec<_> = ["left_foot", "right_foot"]
        .into_iter()
        .filter_map(|name| rig.event_id(name))
        .collect();
    let (speed, strafe, forward) = (Param3dId(0), Param3dId(1), Param3dId(2));

    let speed_blend = BlendSpace1d::new([
        BlendPoint1d::new(clip("walk"), Fx::ratio(8, 10)),
        BlendPoint1d::new(clip("run"), Fx::from_int(2)),
    ])?;
    let strafe_blend = BlendSpace2d::new([
        BlendPoint2d::new(clip("idle"), Vec2Fx::ZERO),
        BlendPoint2d::new(clip("walk"), Vec2Fx::new(Fx::ZERO, Fx::ONE)),
        BlendPoint2d::new(clip("strafe_l"), Vec2Fx::new(Fx::from_int(-1), Fx::ZERO)),
        BlendPoint2d::new(clip("strafe_r"), Vec2Fx::new(Fx::ONE, Fx::ZERO)),
    ])?;

    let pelvis = rig.bone_id("pelvis").unwrap_or_default();
    let graph = AnimGraph3d {
        params: vec!["speed".into(), "strafe".into(), "forward".into()],
        triggers: vec![],
        states: vec![
            AnimStateDef3d {
                name: "idle".into(),
                source: AnimSource3d::Clip { clip: clip("idle"), looped: true, speed: Fx::ONE },
            },
            AnimStateDef3d {
                name: "move".into(),
                source: AnimSource3d::Blend1d { space: speed_blend, param: speed, markers: markers.clone() },
            },
            AnimStateDef3d {
                name: "strafe".into(),
                source: AnimSource3d::Blend2d {
                    space: strafe_blend,
                    param_x: strafe,
                    param_y: forward,
                    markers,
                },
            },
        ],
        transitions: vec![
            AnimTransition3d {
                from: AnimNodeId(0),
                to: AnimNodeId(1),
                condition: AnimCondition3d::Greater { param: speed, value: Fx::ratio(1, 10) },
                mix_ticks: 6,
                sync_phase: false,
            },
            AnimTransition3d {
                from: AnimNodeId(1),
                to: AnimNodeId(2),
                condition: AnimCondition3d::AtLeast { param: strafe, value: Fx::ratio(1, 4) },
                mix_ticks: 6,
                sync_phase: true,
            },
        ],
        initial: AnimNodeId(0),
        root_motion: Some(RootMotionConfig3d::horizontal(pelvis)),
        event_mode: SyncEventMode3d::Leader,
    };
    graph.compile(rig)
}

/// Step the graph, apply root motion and compose upper-body tracks from `hero.anim`.
fn step_locomotion(
    hero: &mut Skeleton3d,
    rig: &SkeletonData3d,
    ctrl: &AnimController3d,
    graph: &mut AnimGraphState3d,
    params: &mut AnimParams3d,
    root: Pose3d,
) -> (Pose3d, RootMotion3d) {
    let mut events: Vec<FiredEvent3d> = Vec::new();
    let motion = graph.step(ctrl, rig, params, 60, &mut events);
    let next_root = motion.apply_to_pose(root);
    hero.step(rig, 60, &mut events);
    let mut pose = graph.evaluate(ctrl, rig, params);
    hero.anim.apply_onto(rig, &mut pose);
    hero.set_pose_override(Some(pose));
    (next_root, motion)
}
```

- **1D and 2D blend spaces.** `BlendSpace1d::weights` returns one or two clips whose Q16.16 weights sum to `Fx::ONE`. `BlendSpace2d::weights` triangulates the sample points in integer arithmetic and returns up to three barycentric weights, clamping outside the hull to the nearest boundary edge; `weights_polar(direction, speed)` takes a heading and a speed instead of `(strafe, forward)`.
- **Keeping strides in step.** `SyncClock3d` advances one shared Q0.32 cycle phase at the weighted duration of the active clips, so a 1.0 s walk and a 0.6 s run stay aligned instead of cancelling each other out. Naming ordered footstep events as `markers` warps each clip piecewise-linearly between contacts even when clips start at different parts of the stride. `SyncEventMode3d::Leader` fires events only from the highest-weight clip so footsteps do not double up.
- **Root motion.** `RootMotionConfig3d::horizontal(pelvis)` extracts horizontal translation and yaw (using `RootRotation3d::YawOnly` so pelvis lean and vertical bob stay on the pose), handles loop wraps without a backward jump, and strips the extracted displacement from the evaluated root bone. Call `extract_clip_root_motion` or `extract_sync_root_motion` directly when driving a `SyncClock3d` without a graph.
- **Plain-data graphs.** `AnimGraph3d` contains no closures, so it saves and loads cleanly as JSON (with fixed-point values in raw Q16.16 units, where 65536 is 1.0) and compiles its transitions onto `ai::StateMachine`. Save `AnimGraphState3d` and `AnimParams3d` in your state and hash the runtime with `graph.hash_into(h)`. Upper-body bone masks and additive layers on `hero.anim` compose on top through `hero.anim.apply_onto(rig, &mut pose)`, followed by inverse kinematics, springs, cloth and joint limits as below. `stride.rs` in the samples puts all of these together on `hero_actor`.

```json
{
  "params": ["speed"],
  "triggers": [],
  "states": [
    {
      "name": "idle",
      "source": { "Clip": { "clip": 0, "looped": true, "speed": 65536 } }
    },
    {
      "name": "move",
      "source": {
        "Blend1d": {
          "space": {
            "points": [
              { "clip": 1, "position": 52428, "speed": 65536 },
              { "clip": 2, "position": 131072, "speed": 65536 }
            ]
          },
          "param": 0,
          "markers": [0, 1]
        }
      }
    }
  ],
  "transitions": [
    {
      "from": 0,
      "to": 1,
      "condition": { "Greater": { "param": 0, "value": 6553 } },
      "mix_ticks": 6,
      "sync_phase": false
    },
    {
      "from": 1,
      "to": 0,
      "condition": { "AtMost": { "param": 0, "value": 3276 } },
      "mix_ticks": 6,
      "sync_phase": false
    }
  ],
  "initial": 0,
  "root_motion": {
    "bone": 0,
    "extract_xz": true,
    "extract_y": false,
    "extract_rotation": "YawOnly",
    "strip_from_pose": true
  },
  "event_mode": "Leader"
}
```

## Feet on the ground, eyes on a target

Inverse kinematics changes a pose after the clips have made it:

```rust
use linterna::prelude::*;
use linterna::skel3d::{LookAtIk3d, Skeleton3d, SkeletonData3d, TwoBoneIk3d};

/// `foot` and `eye` are places in the character's own space, not the world's.
fn adjust(hero: &mut Skeleton3d, rig: &SkeletonData3d, foot: Vec3Fx, eye: Vec3Fx) {
    let mut pose = hero.evaluate(rig);
    if let (Some(upper), Some(lower), Some(effector)) =
        (rig.bone_id("thigh_l"), rig.bone_id("shin_l"), rig.bone_id("foot_l"))
    {
        let knee_points_to = Vec3Fx::new(foot.x, Fx::ratio(1, 2), Fx::from_int(-1));
        pose.apply_two_bone_ik(
            rig,
            &TwoBoneIk3d {
                upper,
                lower,
                effector,
                target_local: foot,
                pole_local: knee_points_to,
                weight: Fx::ONE,
            },
        );
    }
    if let Some(bone) = rig.bone_id("head") {
        pose.apply_look_at_ik(
            rig,
            &LookAtIk3d {
                bone,
                target_local: eye,
                max_angle: Angle::from_degrees(45),
                weight: Fx::ratio(3, 5),
            },
        );
    }
    hero.set_pose_override(Some(pose));
}
```

Call it after `step`, which clears the last override. Turn a world place into the character's space with `root.rot.conjugate().rotate(root.pos.delta_to(place))`. Find the ground under a foot with a [physics ray](physics.md#ask-the-world). `arena_3d.rs` in the samples does both.

## Joints that stop

A joint limit says how far a bone may turn, counted from the pose in which it was modelled, its rest. An elbow or a knee is a `hinge`: it turns about one axis, between two angles. A shoulder or a neck is a `cone`: it leans up to one angle from its axis and turns about its own length up to another. A bone without a limit is free. Axes are directions in the bone's own space, and angles are in degrees.

```rust
use linterna::prelude::*;
use linterna::skel3d::{JointLimit3d, JointLimits3d, Skel3dError, SkeletonData3d};

/// Make them once, beside the rig.
fn joints(rig: &SkeletonData3d) -> Result<JointLimits3d, Skel3dError> {
    let limits = [
        ("shin_l", JointLimit3d::hinge(Vec3Fx::X, -140, 0)),
        // The same 80 degrees forward, back, out and in.
        ("thigh_l", JointLimit3d::cone(Vec3Fx::Y, 80, 30)),
        // 66 degrees up and down, but only 30 to the sides, which here are along x.
        ("hand_l", JointLimit3d::oval(Vec3Fx::Y, 66, Vec3Fx::X, 30, 10)),
        ("forearm_l", JointLimit3d::hinge(Vec3Fx::X, 0, 150)),
    ];
    let named = limits.into_iter().filter_map(|(name, limit)| Some((rig.bone_id(name)?, limit)));
    let mut limits = JointLimits3d::new(rig, named)?;
    if let Some(elbow) = rig.bone_id("forearm_l") {
        // This arm was modelled with a bent elbow. Count from where the forearm goes on along the upper arm.
        limits = limits.straight_along(rig, elbow, Vec3Fx::ZERO)?;
    }
    Ok(limits)
}
```

- **A joint that was modelled bent.** The numbers in an anatomy book count from a straight joint. `straight_along(rig, bone, way)` makes a limit count from where the bone points along `way`, a direction in its parent's space. `ZERO` is the way the parent runs. `counted_from(bone, rotation)` takes a rotation instead. The rest pose may then be outside of the limit.
- **Which way is up.** A hinge turns by the right hand about its axis. The left and the right arm of a model often have axes that point opposite ways, so one of them needs the axis turned round, or `-150, 0`.
- **A cone is round.** It lets a thigh swing back and out as far as forward. Move its middle with `limit.centered_on(direction)`, which also suits a shoulder that was modelled with its arm held out, or give it two widths with `oval`.

Use the limits in two places:

- `pose.apply_two_bone_ik_within(rig, &ik, &limits)` in place of `apply_two_bone_ik` reaches for the target with an elbow and a shoulder that respect them. When a limit is in the way, the hand stops short. The pole still decides which way the elbow points, so give one that the shoulder can follow.
- `limits.clamp(rig, &mut pose)` brings every bone back within its limit. Call it last. It changes no bone that is within its limit already.

## Hair, tails and coats that swing

A spring bone follows its animation late, swings past it and comes to rest. Put one on each bone of a ponytail, a tail, an antenna or the hem of a coat, and leave their clips still or nearly so.

```rust
use linterna::prelude::*;
use linterna::skel3d::{
    JointLimits3d, Skel3dError, Skeleton3d, SkeletonData3d, SpringBone3d, SpringRig3d, SpringState3d,
};

/// Make it once, beside the rig. 60 is the game's tick rate.
fn hair(rig: &SkeletonData3d) -> Result<SpringRig3d, Skel3dError> {
    let bones = ["hair_1", "hair_2", "hair_3"].into_iter().filter_map(|name| rig.bone_id(name));
    let springs = bones.map(|bone| SpringBone3d {
        hertz: Fx::from_int(2),
        damping: Fx::ratio(2, 5),
        gravity: Fx::from_int(5),
        ..SpringBone3d::new(bone)
    });
    SpringRig3d::new(rig, 60, springs)
}

/// After `hero.step`. `swing` is in your state, one for each character.
fn follow(
    hero: &mut Skeleton3d,
    rig: &SkeletonData3d,
    (hair, limits): (&SpringRig3d, &JointLimits3d),
    swing: &mut SpringState3d,
    root: Pose3d,
) {
    let mut pose = hero.evaluate(rig);
    // Inverse kinematics goes here.
    hair.step(swing, root, &mut pose);
    limits.clamp(rig, &mut pose);
    hero.set_pose_override(Some(pose));
}
```

Keep to that order in every tick: clips, inverse kinematics, springs, limits. `root` is the place that you give to `draw`.

| Setting | What it does |
| --- | --- |
| `hertz` | how stiff it is: how often it swings in a second. 1 to 2 for long hair, 4 and more for something firm. At most a quarter of the tick rate, and never above 20 |
| `damping` | how soon it stops. It does not swing past from 1 on |
| `gravity` | pulls the end down in the world, in units per second squared |
| `max_angle` | how far it may get from its animated direction |
| `drag` | how much of the movement and turning of the whole character, `root`, it feels, from 0 to 1. Lower it when a fast character's hair lies flat |
| `parent_drag` | how much of the movement of the bones above it, within the character, it feels, from 0 to 1. It starts at 1. |
| `max_twist` | how far its turn about its own length may get from the animated one. It starts at 0, so the bone twists as its clip does. |
| `tail` | where the bone ends. `ZERO` takes the first child's place, so give it for a bone with several, like a hand |

Any value is safe: those outside their range are brought into it. Save `SpringState3d` with your state and hash it with `swing.hash_into(h)`.

- **A new clip** needs nothing. The bones swing over from where they are.
- **A teleport:** call `swing.teleport(root)` with the new place, or the hair trails across the map.
- **A character that appears** or changes completely: call `swing.reset()`, and everything starts at rest.

**Hands and fingers.** A spring feels every bone above it, whatever its `drag` is. In a punch the hand crosses a body's length in a few ticks, and loose fingers fly to their `max_angle`. Lower `parent_drag` for them: at 0 a finger goes along with the hand and only comes late in its own curl. A hand looks loose at about 2 swings a second, and fingers want 8 or more. Put a hinge on each finger joint as well, since a spring swings to every side.

A bone that swung past its limit stays there until its spring comes back. If that shows, lower `max_angle`. A spring costs about 0.4 microseconds a tick on a recent Mac, so dozens of chains are fine.

### Keep a coat out of the legs

Put balls and capsules on the bones of the body, and say which springs they push:

```rust
use linterna::prelude::*;
use linterna::skel3d::{Skel3dError, SkeletonData3d, SpringCollider3d, SpringFeel3d, SpringRig3d};

/// `coat` are springs on the bones `coat_1` to `coat_3`.
fn over_the_legs(rig: &SkeletonData3d, coat: SpringRig3d) -> Result<SpringRig3d, Skel3dError> {
    let knee = Vec3Fx::new(Fx::ZERO, Fx::ratio(42, 100), Fx::ZERO);
    let thighs = ["thigh_l", "thigh_r"].into_iter().filter_map(|name| rig.bone_id(name));
    let thighs = thighs.map(|bone| SpringCollider3d::capsule(bone, Vec3Fx::ZERO, knee, Fx::ratio(9, 100)));
    let links = ["coat_1", "coat_2", "coat_3"].into_iter().filter_map(|name| rig.bone_id(name));
    let links = links.map(|bone| SpringFeel3d {
        radius: Fx::ratio(2, 100),
        groups: 1,
        wind: Fx::ONE,
        ..SpringFeel3d::new(bone)
    });
    coat.with_colliders(rig, thighs)?.feeling(rig, links)
}
```

`from`, `to` and `radius` are in the space of the collider's bone. `groups` has a bit for each of 32 groups. A collider is in the first unless you call `in_groups`, and a spring feels none until you give it some. The step stays the same.

- **The whole bone is kept out,** as thick as `radius` from its start to its end. What hangs between two rows of bones is not: an arm that is thinner than the gap can still poke through there. Put the rows closer together or make `radius` larger.
- **`max_angle` and joint limits come last.** Where they want a bone inside of a collider, it is inside. Give cloth that lies on a body a wide `max_angle`, or soft limits, below.
- **A bone that starts in a collider** stays partly in it, but goes no deeper than its start.
- **Springs do not push each other.** Two layers of a coat can cross, and cloth does not collide with cloth.
- **Fast colliders can pass.** One that moves less than its radius and that of the end in a tick always pushes the cloth ahead. From twice that on it can go through without a touch. At 60 ticks a second and a radius of 0.1 those are 6 and 12 units a second, so give a fist that punches through a curtain a thick collider.
- **Colliders follow the clips and inverse kinematics,** not the springs. One on a bone that swings stays where the clip has that bone.

A spring that touches one of 4 colliders costs about 0.8 to 1.2 microseconds a tick, and with 16 about 0.9 to 1.4. One that is too far away to touch costs under 0.01 for each spring that could feel it.

### Soft limits, and the arms of others

Cones that keep a coat in shape can also hold it in a leg. `with_soft_limits` lets the limits of the springs that you name give way there, by as little as gets the bone out. The step has to know the joint limits for that, so give them to `step_in` and leave out your own call of `clamp`. `step_in` also takes colliders in the world, for a sword or for another character:

```rust
use linterna::prelude::*;
use linterna::skel3d::{JointLimits3d, Pose3dEval, SkeletonData3d, SpringRig3d, SpringState3d, SpringWorld3d, WorldCollider3d};

struct Body {
    rig: SkeletonData3d,
    springs: SpringRig3d, // made with `.with_soft_limits(coat_bones)?`
    limits: JointLimits3d,
}

/// `fighter` has its pose of this tick already, with its springs and limits.
fn swing(hero: &Body, state: &mut SpringState3d, root: Pose3d, pose: &mut Pose3dEval, fighter: (&Body, Pose3d, &Pose3dEval)) {
    let (other, there, posed) = fighter;
    let arms: Vec<WorldCollider3d> = other.springs.colliders_in_world(&other.rig, there, posed).collect();
    let world = SpringWorld3d { limits: Some((&hero.rig, &hero.limits)), colliders: &arms, ..SpringWorld3d::default() };
    hero.springs.step_in(state, root, pose, &world);
}
```

Colliders in the world are for one tick and are not saved with the springs. They push the springs that share a group with them, as the character's own do. The same call also makes a coat follow a limb that swings on springs: step the limb first, and give the coat its colliders.

### Wind

`step_in_wind` is `step` with the wind of the tick. `wind` in `SpringFeel3d` says how much of it a spring feels, from 0 to 10, and starts at 0:

```rust
use linterna::prelude::*;
use linterna::skel3d::{Pose3dEval, SpringRig3d, SpringState3d, Wind3d};

/// `tick` is your game's own count of ticks.
fn blow(coat: &SpringRig3d, swing: &mut SpringState3d, root: Pose3d, pose: &mut Pose3dEval, tick: u64) {
    let east = Vec3Fx::new(Fx::from_int(6), Fx::ZERO, Fx::ZERO);
    let wind = Wind3d::steady(east).gusting(Fx::ratio(3, 5), tick);
    coat.step_in_wind(swing, root, pose, &wind);
}
```

The wind points where it blows in the world, and is as strong as a gravity of that size. `gusting` lets a share of it come and go, a little later on each bone than on the one before, so a gust runs down a cloak. Gusts go by the tick and the bone alone, so replays and other players see the same ones. The wind is not saved with the springs. If a game changes it, it belongs in the game's state.

## Limits and springs in the model's file

A modelling tool can write the limits and springs into the `.glb`, in the extras of the joints. `cargo xtask assets` packs them, and the game asks for them:

```rust
use linterna::assets3d::{Asset3dError, JointRules3d};
use linterna::skel3d::{JointLimits3d, Skel3dError, SkeletonData3d, SpringRig3d};

/// 60 is the game's tick rate.
fn body(rig: &SkeletonData3d, rules: &JointRules3d) -> Result<(JointLimits3d, SpringRig3d), Skel3dError> {
    Ok((JointLimits3d::from_rules(rig, rules)?, SpringRig3d::from_rules(rig, 60, rules)?))
}

/// `blob` is the packed model that the rig came from.
fn rules(blob: &[u8]) -> Result<JointRules3d, Asset3dError> {
    JointRules3d::decode(blob)
}
```

A joint in the `.glb` looks like this:

```json
{"name": "forearm_l", "extras": {"linterna": {
  "limit": {"kind": "hinge", "axis": [1, 0, 0], "min": 0, "max": 150, "straight": [0, 0, 0]},
  "spring": {"hertz": 4, "max_angle": 15, "parent_drag": 0.25}
}}}
```

A misspelt field or a number out of range stops the packing with the name of the joint. A model without any gives limits and springs that do nothing. `docs/joint-rules-format.md` in the engine's repository has every field.

Colliders and wind go the same way. A joint can have a `collider`, or a list of them, and a `spring` takes `radius`, `groups` and `wind`. Groups are numbers here, from 0 to 31:

```json
{"name": "thigh_l", "extras": {"linterna": {"collider": {"radius": 0.09, "to": [0, 0.42, 0], "groups": [0]}}}}
```

Read them with `BodyRules3d` in the place of `JointRules3d`. Give `&rules` to `SpringRig3d::from_rules` and `&rules.joints` to `JointLimits3d::from_rules`. An engine before 0.21.0 reads none of these rules.

## Coats, cloaks and skirts

Springs move each row of a coat by itself, so neighbours drift apart and an arm can pass between them. A cloth ties the rows together: the space between two of them stays closed, and colliders push the whole sheet. Use it for a coat, a cloak, a skirt or a shroud, on the same bones and the same mesh. Springs stay right for a ponytail, a tail or an antenna.

The bones hang in rows from the top down, side by side. Name them in that order:

```rust
use linterna::prelude::*;
use linterna::skel3d::{
    Bone3dId, ClothFeel3d, ClothRig3d, ClothRow3d, ClothSheet3d, Skel3dError, SkeletonData3d, SpringCollider3d,
};

/// Six rows round the hips, each of the bones `coat_0_a` and `coat_0_b` and so on. 60 is the game's tick rate.
fn coat(rig: &SkeletonData3d, legs: Vec<SpringCollider3d>) -> Result<ClothRig3d, Skel3dError> {
    let rows = (0..6u32).map(|row| {
        let bones: Vec<Bone3dId> = ["a", "b"].iter().filter_map(|k| rig.bone_id(&format!("coat_{row}_{k}"))).collect();
        // Away from the body, and where the last bone ends, both in the axes of the row's own bones.
        let (sin, cos) = Angle::from_degrees(60 * row as i32).sin_cos();
        ClothRow3d { bones, tail: Vec3Fx::new(Fx::ZERO, Fx::ratio(-27, 100), Fx::ZERO), out: Vec3Fx::new(sin, Fx::ZERO, -cos) }
    });
    let feel = ClothFeel3d { groups: 1, ..ClothFeel3d::cloak() };
    ClothRig3d::new(rig, 60, vec![ClothSheet3d { rows: rows.collect(), closed: true, feel }])?.with_colliders(rig, legs)
}
```

`closed` ties the last row to the first, as a coat or a skirt needs. The colliders are those that springs have. In each tick, step the cloth after inverse kinematics, springs and joint limits:

```rust
use linterna::prelude::*;
use linterna::skel3d::{ClothRig3d, ClothState3d, ClothWorld3d, Pose3dEval, Wind3d};

/// `state` is in your state, one for each character.
fn hang(coat: &ClothRig3d, state: &mut ClothState3d, root: Pose3d, pose: &mut Pose3dEval, wind: Wind3d) {
    coat.step(state, root, pose, ClothWorld3d { wind, ..ClothWorld3d::default() });
}
```

`ClothWorld3d` also takes colliders in the world, such as a sword, each with a `key` that stays the same from tick to tick. Save `ClothState3d` with your state and hash it with `state.hash_into(h)`. After a teleport call `state.teleport(root)`, and for a character that appears `state.reset()`.

| Setting | What it does |
| --- | --- |
| `radius` | how thick the cloth is to colliders |
| `back` | how far it gets behind the animation, against `out`: at the top, and how much more for each point further down |
| `hertz` | how strongly it goes back to the animation, at the top and at the hem |
| `damping`, `gravity`, `drag`, `wind` | as for springs, except that `damping` is how much speed it loses in a second |
| `bend` | how far a joint bends beyond its angle at rest |
| `swing` | how far a bone swings from where the animation has it. It keeps a coat from turning inside out. |
| `fold`, `give`, `shear` | how close and how far apart two rows get, and how long a diagonal between them gets, times their length at rest |

- **`radius` and `back` go with the size of the character.** `ClothFeel3d::cloak()` has those for about 1.8 units. Halve them for a character of half that size. The other settings stay.
- **Keep the top of each row out of the colliders,** by their radius and the cloth's together. Else the coat can turn inside out. `coat.pins_in_colliders(rig)` lists the rows that are not.
- **A wider `back`,** such as 0.2 and 0.1, suits a shroud whose arms press it inward. A coat over legs wants the small one.
- **Loose strips** are sheets of one row each, with `ClothFeel3d::strip()`. One can hang on a bone of another cloth, as a ribbon on a hem.
- **A bone is in a cloth or has a spring,** not both. `refuse_springs` finds a bone that has.
- **Cloth does not touch cloth,** and it does not push back on what it touches. Something very fast can still pass through it.

A coat of 16 rows of 4 bones costs about 65 microseconds a tick on a recent Mac. A shroud of 269 bones costs about 250.

### Cloth in the model's file

A modelling tool can write the cloth into the `.glb`, and then the game names no bones:

```rust
use linterna::assets3d::{Asset3dError, BodyRules3d, ClothRules3d};
use linterna::skel3d::{ClothRig3d, Skel3dError, SkeletonData3d};

/// `blob` is the packed model that the rig came from.
fn rules(blob: &[u8]) -> Result<(ClothRules3d, BodyRules3d), Asset3dError> {
    Ok((ClothRules3d::decode(blob)?, BodyRules3d::decode(blob)?))
}

/// 60 is the game's tick rate. The colliders come from `body`.
fn worn(rig: &SkeletonData3d, cloth: &ClothRules3d, body: &BodyRules3d) -> Result<ClothRig3d, Skel3dError> {
    ClothRig3d::from_rules(rig, 60, cloth, body)
}
```

Every joint of a row names its sheet and the number of its row. The first joint of a row has `out`, and the first of row 0 the settings of the sheet, of which `radius` and `back` must be there:

```json
{"name": "coat_0_a", "extras": {"linterna": {"cloth": {
  "sheet": "coat", "row": 0, "out": [0, 0, -1],
  "settings": {"closed": true, "radius": 0.02, "back": [0.04, 0.05], "groups": [1]}
}}}}
```

A mistake stops the packing with the name of the joint, and a row that starts inside a collider is a warning. A model without cloth gives a rig that does nothing. An `xtask` from before cloth drops it without a word, so a game that needs it checks that `ClothRules3d::is_empty` is false. `docs/cloth-format.md` in the engine's repository has every field and two whole examples.

## Skin, wax and leaves

Light goes into skin and comes out again a little further on. Without that, ears in front of the sun are black and a face looks like painted stone. A material in a `.glb` that has two standard extensions, both of them, lets light in, and there is nothing to call:

```json
"extensions": {
  "KHR_materials_diffuse_transmission": {
    "diffuseTransmissionFactor": 0.5,
    "diffuseTransmissionColorFactor": [1.0, 0.35, 0.25]
  },
  "KHR_materials_volume": {
    "thicknessFactor": 0.01,
    "attenuationDistance": 0.00367,
    "attenuationColor": [0.368, 0.069, 0.0045]
  }
}
```

These are good numbers for a person in a model whose unit is a metre: red light goes 3.7 mm deep, green 1.4 and blue 0.7. `attenuationColor` is the share of each colour that is left at `attenuationDistance`. For a model at another scale change only `attenuationDistance`, which is in units of the world. `diffuseTransmissionFactor` and its colour set how strongly thin parts glow when the light is behind them. `thicknessFactor` only has to be above 0.

The edge of light gets soft and warm, folds turn red in place of black, and thin parts let light through. It works with the sun and with point and spot lights. To shine through, a light needs shadows, since the shadow map tells how thick a part is: `shadows: true`, and [`set_lamp_shadows`](lighting.md#shadows-from-lamps) for lamps.

- **Close the mesh.** Light shines in through holes, so the open neck of a head without a body glows.
- **The sun in a wide scene.** Its one shadow map covers everything, and when its texels are more than a few times as large as light goes deep, light no longer shines through. Lamps have maps of their own and do better.
- At `Detail::Medium` and `Low` and with `Quality::Reduced`, only the soft edge and the softer bumps are left.
- The textures of the two extensions are not read. See-through parts and parts drawn with a `material_override` look as without them.

With the head of a person as high as a picture of 1920 by 1080, and covering about a fifth of it, an Apple M4 Pro took 0.3 to 0.6 ms more for a frame at `Full` and `High`, and about 0.1 ms more at the lower levels. No phone and no browser has been tried. `cargo run --release -p render --features d3 --example skin_light -- MODEL.glb` measures your own model, and with a path for a PNG behind it draws it with and without.

## Eyes that shine

An eye looks alive when something shines in it. Give its material a `roughnessFactor` of 0.12 to 0.2 and no metal. Below that the highlight of a light is smaller than a pixel, and far above it is a grey smear. Then put a small point light without shadows near the camera, since the brow keeps the sun out. A sky with a bright `zenith` adds a soft gradient. Eyes need no light in their material.

## No models at all

A game can make its art from [shapes](drawing.md#shapes), terrain, light and fog alone, with no asset step. Animate the parts of a figure by working out each part's `Pose3d` from the tick. That is a good way to start, and often enough to finish.
