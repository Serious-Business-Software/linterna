---
title: "Find a way in 3D"
weight: 60
description: "Build a 3D navigation mesh from your level, find paths over several floors, add jumps and ladders as links, and steer agents and crowds along them."
engine_version: "%%ENGINE_VERSION%%"
---

The `nav3d` feature adds `linterna::nav3d`: a mesh of the places a character can stand, paths over it, and steering that follows them. It works over several floors, and like everything else it gives the same answer on every device.

## From a level to a path

```rust
use linterna::d3::SpatialWorld3d;
use linterna::nav3d::{Nav3dError, NavAgent3d, NavMesh3d, NavPath3d};
use linterna::prelude::*;

fn agent() -> NavAgent3d {
    NavAgent3d {
        radius: Fx::ratio(2, 5),
        height: Fx::ratio(9, 5),
        max_slope: Angle::from_degrees(45),
        max_step: Fx::ratio(35, 100),
    }
}

fn plan(world: &SpatialWorld3d, from: Vec3Fx, to: Vec3Fx) -> Result<NavPath3d, Nav3dError> {
    let mesh = NavMesh3d::from_spatial(world, &agent())?;
    mesh.find_path(from, to, 2048)
}

let mut world = SpatialWorld3d::new();
let corners = |x, z| Vec3Fx::new(Fx::from_int(x), Fx::ZERO, Fx::from_int(z));
world.push_nav_tri([corners(0, 0), corners(0, 10), corners(10, 10)], true);
world.push_nav_tri([corners(0, 0), corners(10, 10), corners(10, 0)], true);

let path = plan(&world, corners(1, 2), corners(9, 8)).unwrap();
assert_eq!(path.waypoints.last(), Some(&corners(9, 8)));
```

`SpatialWorld3d` is the description of the level that `Game::spatial_3d` and `Scene3d::describe_spatial` fill in. With walkable triangles in it, the mesh is made from those. With none, it is made from the flat tops of its static boxes, which is enough for a level of blocks, stairs and platforms. `NavMesh3d::from_trimesh` takes a triangle mesh instead, for slopes and terrain.

Build the mesh once, in `init` or when the level changes. The last argument of `find_path` is how many triangles it may visit: twice `mesh.polys().len()` is always enough. A mesh made from boxes stays the agent's `radius` away from walls. One made from triangles goes to their edges, so leave that room yourself. The [navmesh picture](checking.md) shows what came out.

`find_path` first moves both ends onto the mesh, and how far it looks for that depends on the size of the agent. To set those distances yourself, call `mesh.find_path_with_endpoint_extents(from, to, horizontal, vertical, max_nodes)`. `mesh.closest_poly_with_extents(point, horizontal, vertical)` does the same for one point, and answers `None` when no triangle is that near.

## Jumps, ladders and lifts

A link joins two places that a walk does not:

```rust
use linterna::nav3d::{NavMesh3d, OffMeshLink3d};
use linterna::prelude::*;

fn add_ladder(mesh: &mut NavMesh3d, foot: Vec3Fx, top: Vec3Fx) {
    mesh.add_off_mesh_link(OffMeshLink3d {
        start: foot,
        end: top,
        bidirectional: true,
        // A slow climb: paths take it only when it saves enough walking.
        cost_scale: Fx::from_int(3),
    });
}
```

A path lists the links it takes in `used_links`, so the game knows when to play the climb.

## Follow the path

```rust
use linterna::nav3d::{NavPath3d, NavSteer3d, SteeringAgent3d, avoid_neighbors_3d};
use linterna::prelude::*;

/// This tick's wanted velocity for one agent. Keep `steer` in the state, starting from
/// `NavSteer3d::new(waypoint_radius, vertical_window)`, and call `steer.reset()` for a new path.
fn velocity(steer: &mut NavSteer3d, me: &SteeringAgent3d, path: &NavPath3d, others: &[SteeringAgent3d]) -> Vec3Fx {
    if steer.is_finished(me.pos, path) {
        return Vec3Fx::ZERO;
    }
    let wanted = steer.follow(me, path);
    avoid_neighbors_3d(me, wanted, others)
}
```

`steer_crowd_3d` does the avoiding for a whole crowd in one call. Hand the velocity, times the length of a tick, to `move_character_3d` from [Physics and characters](physics.md#a-character), so agents still climb steps and stop at walls.

Plan again a few times a second, not every tick, and not all agents in the same tick. The bot in `crates/samples/src/arena_3d.rs` is a complete example, with a way out when it gets stuck.

## Repeated searches on a 2D mesh

For several point lookups or paths on the same 2D `nav::NavMesh`, keep `let mut queries = mesh.queries();` across calls to reuse the polygon index and search storage. Drop `queries` before editing the mesh.
