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

## Drive a car

Give the road layer bit 1 and let its mask accept cars. `Vehicle3d::add_chassis` makes a dynamic box on layer bit 2 with continuous collision detection. Start its centre about 0.7 metres above level ground, with local Y up and forward along negative Z. If you supply your own body, set `road.mask` to see only road layers. A ray that hits the car first cannot see through it.

```rust
use linterna::physics3d::{
    Body3dId, Driver3d, FixedPhysics3d, Physics3dBackend, Pose3, Vehicle3d, Vehicle3dState,
};
use linterna::prelude::*;

fn spawn(world: &mut FixedPhysics3d) -> Body3dId {
    Vehicle3d::add_chassis(world, Pose3 {
        position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(7, 10), Fx::ZERO),
        rotation: QuatFx::IDENTITY,
    }).unwrap()
}

fn tick_car(world: &mut FixedPhysics3d, id: Body3dId, state: &mut Vehicle3dState) -> [Pose3; 4] {
    let car = Vehicle3d::default();
    let input = Driver3d {
        throttle: Fx::ONE,
        steer: Fx::ratio(1, 4),
        ..Driver3d::default()
    };
    car.drive(world, id, state, input).unwrap();
    world.step();
    car.wheel_poses(world, id, state, input.steer).unwrap()
}
```

Start each car with `Vehicle3dState::default()`. Call `drive` for every car before the single world step. It already includes suspension. Draw the chassis from its body pose and the wheels from the returned world poses in left front, right front, left rear, right rear order. Model the axle along X. Save the world, body ID and wheel state together. Call `hash_into` on both the world and wheel state, hash the ID and keep the tuning and per-tick inputs identical on replay.

When drawing the same instant sampled by `drive`, pass the chassis pose before integration and its four contacts to `car.poses_from_contacts(pose, &contacts, state, input.steer)`. This saves four rays. After the world moves, use `wheel_poses` to sample the new surface.

Throttle and steering range from -1 to 1. Negative throttle reverses and positive steering turns right. The service brake ranges from 0 to 1 and overrides throttle. The handbrake locks the rear wheels and reduces sideways control. Each tyre shares its available grip between acceleration, braking and cornering. Lower `grip` for a slippery road. The contacts returned by `drive` report the ground body, normal, wheel extension and load before integration.

On a slope the tyres also counter the part of the next gravity step that pulls the car along the road. A straight car with equal axle loads can park facing uphill or downhill on the handbrake while the tangent of the slope is below half the grip coefficient. With the default grip of 1.1 it holds at 28 degrees and slides at 29. The service brake uses all four wheels. On level ground the world's own damping slows a coasting car even with no tyre braking. At 60 ticks per second it multiplies velocity by 255/256 each tick, so 20 m/s drops to about 14 m/s in a second and a half.

Each mount casts down by `travel + radius`. Increasing `spring` reduces sag, and increasing `damping` slows bouncing. The defaults target 60 ticks per second and stationary roads. The controller uses a scalar inertia and applies impulses to the chassis alone. A thin obstacle between rays can miss the wheels. The box handles body impacts. For stability the controller caps speed at 90 m/s, speed into the road at 16 m/s or less depending on travel and tick rate (downward speed in flight), and rotation at 8 radians per second.

From the repository root, run `cargo run -p physics3d --example vehicle > vehicle.svg` for side views on a flat box, a tilted box and a height field. Compare the tick labels and wheel angles with the captures in `crates/physics3d/vehicle.svg`.

To measure fleet costs on the tiled course, run `cargo run --release -p physics3d --example vehicle_cost -- fleets`. The pairs column times the broad phase alone. The step column includes collision detection, and the full tick includes driving, stepping the world and sampling fresh wheel poses. The last timing column divides the full tick by the number of cars.

## Show it to agents

`world.describe_spatial(out)` in your `Game::spatial_3d` lists the colliders, so the [collider picture and the floating and overlap checks](checking.md) see what the physics sees.
