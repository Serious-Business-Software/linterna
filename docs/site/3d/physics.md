---
title: "Physics and characters"
weight: 40
description: "Deterministic 3D rigid bodies in your game state: bodies, colliders, joints, sensors, ray and shape casts, and a character controller for slopes, steps and moving platforms."
engine_version: "%%ENGINE_VERSION%%"
---

The `physics3d` feature adds `linterna::physics3d`, a rigid body world in fixed point, and `linterna::geom3d`, the shapes it uses. The same steps give the same result on every device, so physics can sit in your state, be hashed, rewound and replayed. Import the trait `Physics3dBackend`: the world's methods are on it.

## A world with a floor and a crate

```rust
use linterna::geom3d::Convex3;
use linterna::physics3d::{
    Body3dDef, Body3dId, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter,
    FixedPhysics3d, Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
};
use linterna::prelude::*;

fn add_box(world: &mut FixedPhysics3d, kind: BodyKind3d, at: WorldPos3, half: Vec3Fx) -> Body3dId {
    let body = world.add_body(Body3dDef {
        kind,
        pose: Pose3 { position: at, rotation: QuatFx::IDENTITY },
        velocity: Velocity3::default(),
    });
    world.add_collider(Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 { half_extents: half }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(1, 2),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    body
}

let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
let ground = WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO);
add_box(&mut world, BodyKind3d::Static, ground, Vec3Fx::new(Fx::from_int(10), Fx::ratio(1, 2), Fx::from_int(10)));

let falling = BodyKind3d::Dynamic { mass: Fx::from_int(2), ccd: false, can_sleep: true };
let start = WorldPos3::from_units(Fx::ZERO, Fx::from_int(3), Fx::ZERO);
let crate_id = add_box(&mut world, falling, start, Vec3Fx::splat(Fx::ratio(1, 2)));

for _ in 0..180 {
    world.step();
}
let rest = world.body_state(crate_id).expect("the crate is still there");
let height = WorldPos3::ORIGIN.delta_to(rest.pose.position).y;
assert!((height - Fx::ratio(1, 2)).abs() < Fx::ratio(1, 20));
```

Keep the `FixedPhysics3d` in your state and call `world.step()` once per `tick`. The number in `standard` is the tick rate and must match the game's. Hash it with `world.hash_into(h)`.

To draw a body, use its state's position and rotation as the item's `Pose3d`. A box collider has half sizes, while a drawn box is one unit across: the draw `scale` is twice `half_extents`.

## Bodies, shapes and joints

| Body | Use |
|---|---|
| `Static` | Never moves: ground and walls |
| `Kinematic` | You move it with `set_kinematic_target`, and it pushes others: doors, lifts |
| `Dynamic { mass, ccd, can_sleep }` | Falls and bounces. `ccd: true` keeps a small fast thing from passing through a wall |

Shapes are `Convex3::Sphere { radius }`, `Box3 { half_extents }`, `CapsuleY { half_height, radius }` and `Hull { points }`, and for static ground a triangle mesh, a height field, or [ground that players dig](digging.md#stand-in-it). Joints are made with `add_joint`: `Ball`, `Hinge` and `Slider` with optional limits, and `Fixed`.

`step()` returns what happened: `Contact` with its impulse, for sounds and damage, and `SensorEntered` and `SensorExited` for a collider with `is_sensor: true`, for pickups and doorways. `CollisionFilter { layers, mask }` decides which colliders meet.

To match a drawn `HeightField`, build the collider with `linterna::geom3d::HeightField3::new_positive_z`. Give it the draw item's column count, row count and cell size, along with exactly `cols * rows` heights in row order. Place the unrotated collider at the drawn origin. Both surfaces use the same diagonal in each cell, including when the four heights are uneven.

The original `HeightField3::new` constructor still places rows toward negative Z for existing colliders.

## Ask the world

```rust
use linterna::physics3d::{CollisionFilter, FixedPhysics3d, Physics3dBackend};
use linterna::prelude::*;

/// How far the ground is below `from`, up to 5 units.
fn ground_below(world: &FixedPhysics3d, from: WorldPos3) -> Option<Fx> {
    let hit = world.raycast(from, Vec3Fx::Y.neg(), Fx::from_int(5), CollisionFilter::ALL)?;
    Some(hit.distance)
}
```

The hit also has the `body`, the `collider`, the `point` and the `normal`. `shape_cast` sweeps a whole shape, for a thick bullet or a camera that must not go through a wall.

## A character

A player is usually not a rigid body. `move_character_3d` slides a capsule through the world: it climbs steps, stops at steep slopes, stays on the ground going downhill and rides moving platforms.

```rust
use linterna::physics3d::{
    Character3dConfig, Character3dState, CollisionFilter, FixedPhysics3d, move_character_3d,
};
use linterna::prelude::*;

fn body() -> Character3dConfig {
    Character3dConfig {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(2, 5),
        max_slope: Angle::from_degrees(45),
        max_step_height: Fx::ratio(35, 100),
        snap_down: Fx::ratio(2, 5),
        skin_width: Fx::ratio(1, 50),
    }
}

/// `walk` is this tick's step in x and z, and `fall` the up and down speed per tick, kept in the state.
fn walk(world: &FixedPhysics3d, me: &mut Character3dState, walk: Vec3Fx, fall: &mut Fx, jump: bool) {
    if me.grounded {
        *fall = if jump { Fx::ratio(1, 8) } else { Fx::ZERO };
    } else {
        *fall = *fall - Fx::ratio(1, 200);
    }
    let step = Vec3Fx::new(walk.x, *fall, walk.z);
    move_character_3d(world, &body(), me, step, CollisionFilter::ALL);
}
```

After the call, `me` says where it is (`position`, the middle of the capsule), and whether it is `grounded`, `hit_wall` or `hit_ceiling`. The capsule is `2 * (half_height + radius)` tall. A character that is covered with new soil is lifted out of it.

## Ragdolls

`linterna::physics3d::ragdoll` turns a 3D animated character into linked rigid bodies and reads their pose back into `Skeleton3d`. A `RagdollDef` is plain serializable data listing which bones get a body, with each body's shape (`RagdollShape`), mass, local offset and rotation, and joint (`RagdollJoint`). Call `propose_ragdoll(&rig)` (or `propose_ragdoll_with(&rig, Some(&limits))` when you already have `JointLimits3d`) to build a valid default definition from any skeleton's rest geometry.

Because `JointKind3d::Ball` currently has no swing limits in the solver, `propose_ragdoll` uses limited hinges (`RagdollJoint::Hinge`) for limbs meanwhile. Use ordinary floor sizes (for example a 12 by 12 metre box) rather than very large floors.

```rust
use linterna::physics3d::ragdoll::{
    RagdollDef, RagdollState, propose_ragdoll, subtree_bones,
};
use linterna::physics3d::{FixedPhysics3d, Physics3dBackend};
use linterna::prelude::*;
use linterna::skel3d::{Pose3dEval, Skeleton3d, SkeletonData3d};

fn ragdoll_fall_and_recover(
    world: &mut FixedPhysics3d,
    rig: &SkeletonData3d,
    hero: &mut Skeleton3d,
    prev_root: Pose3d,
    prev_pose: &Pose3dEval,
    curr_root: Pose3d,
    curr_pose: &Pose3dEval,
) {
    let def: RagdollDef = propose_ragdoll(rig).expect("valid ragdoll definition");
    let mut ragdoll = RagdollState::start(
        world, rig, &def, prev_root, prev_pose, curr_root, curr_pose,
    )
    .expect("spawn ragdoll bodies");

    for _ in 0..60 {
        world.step();
    }
    // Bones without a body keep their local pose from `curr_pose` and ride on their parent.
    let fallen = ragdoll.read_pose(world, rig, &def, curr_root, curr_pose);
    ragdoll.begin_blend_from_snapshot(world, fallen, 20);
    while ragdoll.is_blending() {
        ragdoll.step_blend(world);
        let blended = ragdoll.evaluate_pose(world, rig, &def, curr_root, curr_pose);
        hero.set_pose_override(Some(blended));
    }

    // For a partial ragdoll on one limb, drive only that subtree dynamically and sync anchors each tick.
    if let Some(arm_root) = rig.bone_id("arm_r") {
        let arm_bones = subtree_bones(rig, arm_root);
        if let Ok(mut partial) = RagdollState::start_partial(
            world, rig, &def, &arm_bones, prev_root, prev_pose, curr_root, curr_pose,
        ) {
            partial.sync_kinematic(world, rig, &def, prev_root, prev_pose, curr_root, curr_pose);
            world.step();
            let pose = partial.evaluate_pose(world, rig, &def, curr_root, curr_pose);
            hero.set_pose_override(Some(pose));
            partial.remove(world);
        }
    }
}
```

Keep `RagdollState` in your game state and hash it with `ragdoll.hash_into(h)`. `RagdollState::start` derives each body's linear and angular velocity from the previous and current tick poses, `read_pose` converts dynamic body poses back into local bone transforms while preserving unbodied bones, `begin_blend_from_snapshot` or `begin_blend_back` blends smoothly back to animation, and `start_partial` plus `sync_kinematic` lets a subset of bones simulate while the rest of the character keeps animating.

## Show it to agents

`world.describe_spatial(out)` in your `Game::spatial_3d` lists the colliders, so the [collider picture and the floating and overlap checks](checking.md) see what the physics sees.
