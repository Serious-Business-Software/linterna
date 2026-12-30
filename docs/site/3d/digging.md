---
title: "Ground that players dig"
weight: 29
description: "Ground made of shapes that a game can dig, fill and paint while it runs: a cave in one file, what digging gives back, how to show a dig before it is made, characters and crates that stand in it, colours, saves and replays, what it costs, and its limits."
engine_version: "%%ENGINE_VERSION%%"
---

A `Field3` is ground that can be dug anywhere, with caves, overhangs and floating rock. It starts as a formula, such as a hill, and every dig changes it. It belongs in your state: it hashes, saves, replays and rewinds with everything else, and comes out the same on every device.

Use a [`HeightField`](drawing.md#terrain) for ground that only has a height at each place, and a [mesh of your own](generated-meshes.md) for a shape that is not solid ground.

To let characters and crates stand on it, [give it to the physics world](#stand-in-it). Without physics, ask the field itself how far the ground is, as the first example does.

## A cave

```rust
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

const SOIL: u8 = 0;
const ORE: u8 = 1;
const GROUND: u32 = 1;

#[derive(Clone, Serialize, Deserialize)]
struct State {
    ground: Field3,
    #[serde(with = "linterna::game::serde_vec3")]
    drill: Vec3Fx,
    /// Cubic metres of ore.
    #[serde(with = "linterna::game::serde_fx")]
    ore: Fx,
    too_hard: bool,
}

struct Cave;

impl Game for Cave {
    type Config = ();
    type State = State;
    const NAME: &'static str = "cave";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _seed: u32) -> Result<State, ConfigError> {
        let m = Fx::from_int;
        let hill = Shape3::ball(m(14)).at(Vec3Fx::new(m(0), m(-6), m(0)));
        let vein = Shape3::ball(m(3)).at(Vec3Fx::new(m(1), m(2), m(0)));
        let ground = Field3::new(FieldDef3 {
            cell: CellSize3::Quarter,       // a quarter of a metre
            samples: [192, 96, 192],        // 48 by 24 by 48 metres
            origin: WorldPos3::from_units(m(-24), m(-12), m(-24)),
            base: Shape3::ground(Fx::ZERO).union(hill, m(6)).made_of(SOIL).inlay(vein.made_of(ORE)),
            edited_chunks: 512,             // how much of it may be dug
        })
        .expect("within the limits");
        let drill = Vec3Fx::new(m(0), m(2), m(18));
        Ok(State { ground, drill, ore: Fx::ZERO, too_hard: false })
    }

    fn tick(state: &mut State, inputs: &Inputs, _ctx: &mut TickCtx) {
        let was = state.drill;
        let [right, up] = inputs.players[0].axis.map(|a| Fx::ratio(a.into(), 12));
        let next = was.add_sat(Vec3Fx::new(right, Fx::ZERO, up.neg()));
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            let hole = Shape3::capsule(was, next, Fx::ONE);
            match state.ground.edit(&FieldEdit3::carve(hole)) {
                Ok(done) => state.ore += done.taken(ORE),
                Err(FieldError3::Full) => state.too_hard = true,
                Err(e) => panic!("a drill of one metre is always allowed: {e}"),
            }
        }
        // Without physics: go only where there is room.
        if state.ground.distance(next) >= Fx::ratio(2, 5) {
            state.drill = next;
        }
    }

    fn hash(state: &State, h: &mut StateHasher) {
        h.write(&state.ground); // the same short time, however large it is
        for v in [state.drill.x, state.drill.y, state.drill.z, state.ore] {
            h.write_fx(v);
        }
        h.write_u32(u32::from(state.too_hard));
    }

    fn snapshot_bytes(state: &State, previous: &State) -> u64 {
        state.ground.bytes_beside(&previous.ground)
    }

    fn draw_3d(state: &State, out: &mut DrawList3d) {
        out.push(GROUND, DrawItem3d::Field {
            field: state.ground.clone(),    // shares the ground, a few microseconds
            look: FieldLook3d::colors(&[Color::Green, Color::Yellow]),
            cast_shadows: true,
        });
        // The camera, the sun and the drill are as in any 3D game.
    }
}
```

`crates/samples/src/dig.rs` in the engine checkout is a complete game made this way, with a camera, a headlamp and progress saves. Launch it through the CLI and use F5 to save and F8 to load:

```sh
cargo run -p app --bin linterna -- play dig
```

## Shapes

A `Shape3` is a small value made of solids. Positions are metres from the zero point of the world, not from the corner of the field.

| To | Write |
|---|---|
| Make a solid | `ball(radius)`, `block(half, round)`, `capsule(a, b, radius)`, `cylinder(radius, half)` upright around its middle, `cone(radius, height)` that stands on its base, `torus(ring, tube)` lying flat |
| Make a land | `ground(height)`, or `hills(seed, high, wide)` for smooth hills up to `high`, about `wide` from one to the next. Neither has an end |
| Join two | `a.union(b, blend)`, `a.subtract(b, blend)`, `a.intersect(b, blend)`. A `blend` above zero melts them together over about that distance |
| Move one | `at(by)`, `turned(rotation)`, `scaled(by)` |
| Change one | `grown(by)` makes it larger all around and rounds its corners. `shell(wall)` leaves a wall of it and keeps its outer size, for a pipe or a room |
| Say what it is made of | `made_of(number)`, and `inlay(vein)` for ore inside the ground. A `union` would not show it, since deep in the ground the ground is nearer |

A shape can also become [a mesh of its own](generated-meshes.md#a-mesh-from-shapes), with sharp edges, for an arch, a gear or any other thing that is not dug.

## Dig, fill and paint

`FieldEdit3::carve(shape)` takes the shape out, `fill(shape)` puts it there, made of what the shape is made of, and `paint(shape)` only changes what the ground is made of. `field.edit(&edit)` answers with an `Edited3`: `taken(material)` and `added(material)` in cubic metres, the `bounds` of the change, and the number of `chunks` it changed. An edit that is refused changes nothing.

- **Dig with a capsule** from where the drill was to where it is, so that a fast drill leaves no gaps.
- **Keep `blended` for single edits**, such as an explosion. A blend eats a little more each time, so a drill that works every tick would grow its hole while it stands still. It is at most one and a half cells.
- **`Full` is a rule of your game.** When as many chunks have changed as `edited_chunks` allows, an edit that needs more is refused. Tell the player, for example that the rock is too hard.
- **Filling where the ground is deep changes nothing there**, not even the material.

Ask the ground with `distance(place)`, negative inside it, and `material_at(place)`, `None` in the air. Both are quick. A distance goes no further than two cells: more than that is only "far".

## Show a dig before it is made

`field.preview(&edit)` takes the edit that `edit` takes, and gives the outside of what it would change: the ground that would go, that would come, or that would be painted. Draw it over the ground in `draw_3d`:

```rust
use linterna::prelude::*;

fn show_drill(ground: &Field3, drill: &FieldEdit3, out: &mut DrawList3d) {
    let Ok(preview) = ground.preview(drill) else { return };
    // A clone is cheap, and tells whether the ground would refuse.
    let color = match ground.clone().edit(drill) {
        Ok(_) => Rgba::new(255, 214, 120, 90),
        Err(_) => Rgba::new(255, 50, 30, 110),
    };
    out.push_field_preview(preview, Color::Rgba(color));
}
```

The alpha of the colour says how strong it is. The walls of the hole show through the ground at half of that, and through anything else in front of them. It has no light, shadow or fog. The field stays as it is, and so does its hash: a preview is for the picture, so do not keep it in the state.

- **An empty preview** means that nothing would change.
- **While a drill works** there are only slivers left to take, and they flicker. The `dig` sample shows a preview from one cubic metre on, by `taken` of the edited clone.
- **A list has room** for 131,072 triangles of previews. One that would be too many is left out.

A preview of a drill 2.5 metres wide in cells of a quarter metre takes about 0.6 ms on a busy M4 Pro, and the clone and its edit 0.4 ms more.

## Stand in it

With the `physics3d` feature, the [physics world](physics.md) can own the ground. Balls, boxes, capsules, hulls and characters then rest on it, fall when it is dug away, and are stopped by its walls and ceilings.

```rust
use linterna::geom3d::Convex3;
use linterna::physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
};
use linterna::prelude::*;

let m = Fx::from_int;
let ground = Field3::new(FieldDef3 {
    cell: CellSize3::Quarter,
    samples: [64, 32, 64],
    origin: WorldPos3::from_units(m(-8), m(-6), m(-8)),
    base: Shape3::ground(Fx::ZERO),
    edited_chunks: 32,
})
.expect("within the limits");

let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
let friction = Fx::ratio(3, 5);
let soil = world.add_field(ground, friction).expect("close to the zero point of the world");

let crate_id = world.add_body(Body3dDef {
    kind: BodyKind3d::Dynamic { mass: m(20), ccd: false, can_sleep: true },
    pose: Pose3 {
        position: WorldPos3::from_units(m(0), Fx::ratio(1, 2), m(0)),
        rotation: QuatFx::IDENTITY,
    },
    velocity: Velocity3::default(),
});
world.add_collider(Collider3dDef {
    body: crate_id,
    local_pos: Vec3Fx::ZERO,
    local_rot: QuatFx::IDENTITY,
    shape: ColliderShape3d::Convex(Convex3::Box3 { half_extents: Vec3Fx::splat(Fx::ratio(1, 2)) }),
    filter: CollisionFilter::ALL,
    friction,
    restitution: Fx::ZERO,
    is_sensor: false,
});

// Dig under the crate. It wakes and falls in.
let hole = FieldEdit3::carve(Shape3::ball(m(2)));
let done = world.edit_field(soil, &hole).expect("room for the hole");
assert_eq!(done.bodies, [crate_id]);
for _ in 0..180 {
    world.step();
}
let rest = world.body_state(crate_id).expect("the crate is still there").pose.position;
assert!(WorldPos3::ORIGIN.delta_to(rest).y < Fx::ZERO);
```

- **Keep the ground only in the physics world**, and dig with `world.edit_field(soil, &edit)`. It answers with the `Edited3` as `ground`, and with the `bodies` whose box touches what changed, and those that slept in the ground near it. Read the ground with `world.field(soil)`, for example to draw it.
- **Hash the world** with `world.hash_into(h)`, which has the ground in it. In `snapshot_bytes` return `state.world.bytes_beside(&previous.world)`.
- **Characters need nothing more.** `move_character_3d` walks on this ground, in tunnels and through holes.
- **What is filled in comes out.** A body in new soil is pushed out by the shortest way at no more than about 1.5 metres a second, and rather up than down. A character rises by up to half its radius a tick. Neither is pushed through a wall of another kind. If being buried should hurt, use `bodies`.
- **Let a fill overlap the ground by a cell or two.** Soil that only touches the ground can leave a crack between the two, too thin to see, and what is buried may be pushed into it.
- **Set `ccd: true` for small fast things**, as anywhere else. A ball at any speed is then stopped even by a wall one cell thick.
- **A bouncing or rolling body feels the triangles**, so a ball on a slope of quarter metre cells does not roll as evenly as on a `HeightField3`.

`crates/samples/src/burrow.rs` in the engine checkout is a complete game made this way: one or two people dig into a hill and walk in it, and the crates on top fall through.

```sh
cargo run -p samples --features d3 --bin burrow
```

## Draw it

`FieldLook3d::colors` gives each material a colour by its number, and `roughness` is one number for the whole field. Light, shadows and fog fall on it as on a model.

- **Give the ground the same draw id every tick.** The renderer finds what was dug by comparing with what it drew last under that id, and makes only those pieces again. With a new id it makes all of them.
- **Turn the light of the sky down for caves.** `ambient_intensity` reaches everywhere, also deep in a tunnel, so a cave with much of it looks flat. The sun does stop at the ground. Carry a point light.
- **The field ends at its box** as an open sheet. Put walls, water or other ground there. The last cells cannot be dug.
- **Digging shows at once.** The shape is not smoothed between ticks.

## Where it can be seen

Digging, saves and replays work on every platform. The picture needs the `d3` feature and a target that draws 3D. `ctx.shapes_3d` in [`draw_with`](drawing.md) says what this device shows: `Full`, `Simpler` or `Missing`. `linterna::shapes_3d_here()` says it before a window opens, for example to leave a mode out of the menu. Where it is missing, the ground is left out and one line says so. Use the answer only for drawing and menus: a tick that depends on it plays differently on another device.

## What it costs

| | |
|---|---|
| Room in the state | About 8 KB for each chunk of 16 by 16 by 16 cells with a surface in it, and as much for each one that was dug. A clone shares them |
| A save | The formula and what was dug, packed. The untouched ground takes no room |
| Going back in time | A session keeps up to 64 automatic snapshots. Write `snapshot_bytes` as in the example, and it keeps fewer when the ground makes them heavy |

Measured in the dig sample on an M4 Pro that was busy with other work, with 64 by 24 by 64 metres of ground at a quarter metre and a drill 2.5 metres wide that reaches 4 metres ahead, working every tick. The numbers are medians:

| | |
|---|---|
| Make the ground | about 80 ms, once |
| A tick with a dig, all of it | 0.3 ms |
| Make the triangles of the 5 or 6 blocks that it changed | 0.2 ms |

On the same machine under more load, both took about twice as long. A smaller drill is quicker. No phone has been measured yet. When several players dig at once, let each dig every second or fourth tick with a longer capsule. It looks the same.

In a physics world, on the same busy machine, for ground at a quarter metre:

| | |
|---|---|
| A character that walks | about 0.08 ms a tick |
| An awake ball or box of 1 metre | about 0.02 ms a step for its contacts |
| An awake capsule of 1.8 metres, or a box of 2 metres | about 0.05 ms a step for its contacts |
| A body buried under 3.5 metres of soil | about 0.5 ms a step, until it is higher up |
| A sensor 14 metres wide | 0.15 ms a step if it touches the ground, 0.5 ms if it looks through air alone |
| A ray over 20 metres | under 0.01 ms |

A body that sleeps costs nothing, so let crates sleep. The time grows with the number of triangles that a body can touch: twice as wide is about three times as much.

## Limits

- At most 512 by 256 by 512 samples, each a multiple of 16. The cells are 1/8, 1/4, 1/2 or 1 metre.
- At most 2,048 chunks can be dug, and 4,096 can have a surface before anyone digs. `Field3::new` refuses more, and says which.
- The whole field lies within 16,384 metres of the zero point of the world.
- An edit has at most 16 solids and joins, and the formula of the ground 1,024.
- A detail smaller than about two cells is lost. Edges and corners of the ground come out slightly round.
- It has one colour for each material, and no textures.
- There is no path finding and no simpler version for the distance yet.
- In a physics world the ground does not move or turn, is no sensor, and has its body for itself. The physics world begins within 16,384 metres of the zero point of the world.
- A `.scene3d.json` level has no node for it. Push it in `draw_3d`.
