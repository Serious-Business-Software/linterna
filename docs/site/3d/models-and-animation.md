---
title: "Models and animation"
weight: 30
description: "Bring in .glb models with cargo xtask assets, draw them, play and blend skeletal clips, use inverse kinematics, joint limits, spring bones, morphs, equipment and sockets."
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

A packed model is much smaller than its `.glb`: textures and triangles are compressed. Models packed for a phone or a computer carry the smaller sizes of their textures with them. Models packed for the browser do not, to keep the download small, and the engine makes those sizes when it loads the model. A part of 500 triangles or more also gets simpler versions, with half and a quarter of the triangles, that are drawn when it is small on the screen. From 4,000 triangles there is one with an eighth, and from 8,000 one with a sixteenth. A part of 20,000 or more that does not move with bones or morphs is cut into [clusters](drawing.md#large-models) instead, so that its near side has all its detail and its far side less. Two settings change that, beside `path`:

- `"lods": false` keeps only the full version, and `"lods": [1.0, 0.4]` chooses the shares of triangles yourself. Either one also turns clusters off for that model.
- `"stream": true` loads large still parts piece by piece as the cameras come near. See [Stream a huge model](drawing.md#stream-a-huge-model).
- `"max_texture_size": 1024` shrinks larger textures.

Neither changes the rig, the clips or the colliders, so a replay plays the same. Files packed by an engine before %%ENGINE_VERSION%% still load: run the step again to make them smaller.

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
| `hertz` | how stiff it is: how often it swings in a second. 1 to 2 for long hair, 4 and more for something firm |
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

Read them with `BodyRules3d` in the place of `JointRules3d`. Give `&rules` to `SpringRig3d::from_rules` and `&rules.joints` to `JointLimits3d::from_rules`. A game built with an engine from before cannot read the rules of a model that has colliders or wind.

## No models at all

A game can make its art from [shapes](drawing.md#shapes), terrain, light and fog alone, with no asset step. Animate the parts of a figure by working out each part's `Pose3d` from the tick. That is a good way to start, and often enough to finish.
