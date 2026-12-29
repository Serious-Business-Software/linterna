# SDF shapes: ground that digs, blobs and props from formulas

**Date:** 2026-12-28

**Status:** Design only. Nothing here is built. Building starts on the owner's word.

**Scope:** a new crate `field3d`; `game`, `render_core`, `render`, `geom3d`, `physics3d`, `nav3d`; docs and one example.

An SDF (signed distance function) is a formula that says, for any point, how far the nearest surface is and on which side of it the point lies. Shapes made this way can be joined, blended and carved with a few operations, which is hard with triangles.

## 1. Decision in short

1. **The ground is data in the game state, not a list of formulas and not a texture on the graphics card.** A `Field3` is a box of small cells. Near a surface each cell corner stores a distance in one byte and a material in one byte, in chunks of 16 by 16 by 16. Formulas make it, and an edit writes its result into the few chunks it touches. The ten-thousandth hole costs what the first did.
2. **Collision, rays and the picture use the same triangles,** computed from that data in whole numbers, and navigation reads the same data. Up close, a player stands on the surface that is drawn.
3. **It is drawn as meshes** built on the processor and sent through the path that generated meshes already use, so light, shadows, fog, near light, split screen, the diagnostic passes and WebGL2 work from the first step.
4. **Blobs** (soft creatures) are a short list of shapes that the renderer turns into a mesh each frame. The simulation asks the same list questions in fixed point.
5. **Props** (a rock, an arch, a machine part) are turned into an ordinary mesh once, with sharp edges where asked for.
6. **Drawing by stepping rays through the data on the graphics card is queued, not rejected.** Section 5 measures it: on a desktop it is quick. It loses for other reasons.

## 2. Intent, goals and limits of the job

Players remember games where the ground gives way: a cave dug by hand, a wall blown open, a slime that splits in two. The engine can draw a hole a game makes with `GeneratedMesh3d` today, but the game has to write the geometry, the collision, the saves and the joints itself.

**Goals**

- A game maker digs a cave with about ten lines, with collision, saves, replays and netplay included.
- The same result, bit for bit, on every machine the engine runs on.
- A frame that does not get slower as edits pile up, and memory with a limit the game sets.
- iPhone and Android phones are first-class. Not every platform has to draw these shapes (the owner's rule), but a game can ask, and nothing crashes where they are missing.

**Not goals:** an art tool (Arcilla makes models, and the 3D architecture rejected folding its sculpting into the engine), and fluids or sand.

**Failure would be:** ground that looks solid and lets a player fall through, a cave that differs between two players, or a feature that only a desktop can run.

## 3. What PR 22 teaches

PR 22 ([Serious-Business-Software/linterna#22](https://github.com/Serious-Business-Software/linterna/pull/22), read at commit `3064b8e25`) draws SDFs with one full-screen shader, `crates/render/src/d3/sdf_march.wgsl`. Its author reports about 50 to 75 ms of graphics time a frame at 1280 by 720 on Apple Silicon, against 16.7 ms available at 60 frames a second.

**Why it is slow.** The cost is pixels times steps times shapes, and nothing cuts any of the three.

- Every pixel runs the shader, sky included. A ray that hits nothing goes 135 units or runs out of its 84 steps.
- Each step evaluates the whole scene again: a canyon and creek written into the shader with many `sin`, `cos` and `exp`, then the shapes, then every edit.
- Edits are skipped only by one sphere around all of them. Two holes at opposite ends of a level make that sphere the level, and then every step near it pays for every edit.
- A hit adds one full evaluation, 4 for the normal, 4 for contact shade and up to 26 for the soft shadow. The worst pixel does 84 + 1 + 4 + 4 + 26 = 119 evaluations, or about 110 million for a 720p frame, each over the whole list.
- The ground formula is not a true distance and is scaled by 0.72 to be safe, so rays need more steps.
- It writes its own depth with the test always passing, which turns off the early rejection of hidden pixels.

**What else is wrong with it for a general engine**

| Problem | Effect |
|---|---|
| Edits exist only in the draw list | No collision, rays, navigation, saves, hashes or netplay. The ground is a picture |
| Three storage buffers in the pixel stage | Cannot run on WebGL2 |
| Its own light, fog and sky, and it never touches the shadow map | It neither casts nor receives the engine's shadows, takes none of the 128 lights, and does not match models beside it |
| It paints the sky and overwrites depth | It must be first, and only one can exist |
| One game's canyon, creek, shrine and reptile hide in engine code, with fixed arena bounds | No other game can use it |
| Caps of 64 groups, 1,024 shapes and 256 edits cut off silently | The 257th hole does not appear, with no error |
| No normal, id or wireframe pass | Agents and tests cannot inspect it |
| No rotation for boxes, no intersection, and blends that are not true distances | Artifacts, and shapes that cannot be made |

**What to keep:** shapes in groups with materials, smooth blends as the everyday operation, and its warning that this is for ground that changes, not a replacement for models.

## 4. What a game maker writes

### 4.1 Shapes and operations

The names in this section are new, except those of the physics world, poses, materials and numbers. `Shape3` is a value: a small tree of nodes in fixed point, with builder methods. It can be saved, sent and written in JSON, so a level file or an agent can hold one.

| Group | First version |
|---|---|
| Solids | `ball`, `block` (with a corner radius), `capsule`, `cylinder`, `cone`, `torus`, `ground` (everything below a height), `hills` (seeded noise over a flat ground) |
| Join | `union`, `subtract`, `intersect`, each with an optional `blend` width |
| Place | `at`, `turned` (any rotation), `scaled` (the same on all axes) |
| Change | `grown` (rounder and larger), `shell` (hollow, with a wall thickness) |
| Material | `made_of(id)` on any node. In a blend, a point takes the material of the nearer part. `inlay(vein)` changes the material where the vein is and leaves the shape alone: deep in the ground the ground is always the nearer part, so a union would never show the ore |

**One rule for every formula: it never claims to be farther from the surface than it is.** In mathematics, its value never changes faster than the distance moved. Union, intersection, subtraction and the blend used here all keep that rule when their parts do. `hills` is divided by its steepest slope to keep it, and a cone or torus formula that breaks it by a rounding step is lowered by that step. Skipping empty chunks, and stepping rays through a blob, are only right because of this rule, so a property test holds every node to it.

**The box has an end.** The surface stops at the sides of the field's box as an open sheet, like the edge of a `HeightField`. Nothing is there beyond it, in the picture or for collision, and the last layer of cells cannot be edited, so no tunnel opens into nothing. A field of 256 samples a side has 255 cells: the last sample ends the last cell, no sample lies outside, and a square is made only where all four of its cells exist, on all six sides alike. A game puts walls, water or other ground there. A shape that lies wholly inside the box, such as a floating island, is closed on all sides.

### 4.2 A cave being dug

```rust
fn init(cfg: &Config) -> State {
    let m = Fx::from_int;
    let ground = Shape3::ground(Fx::ZERO)
        .hills(cfg.seed, m(3), m(24))
        .made_of(SOIL)
        .inlay(Shape3::ball(m(6)).at(Vec3Fx::new(m(20), m(-4), m(-8))).made_of(ORE));
    let field = Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,           // a quarter of a metre
        samples: [256, 64, 256],            // multiples of 16; just under 64 x 16 x 64 metres
        origin: WorldPos3::from_units(m(-32), m(-10), m(-32)),
        base: ground,
        edited_chunks: 1_024,               // how much of it may be dug
    })
    .expect("fits the limits");
    let mut physics = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let ground = physics.add_field(field, Fx::ratio(1, 2)).expect("this physics takes fields");
    State { physics, ground, ore: Fx::ZERO, /* ... */ }
}

// In tick, while the player holds the drill:
let hole = Shape3::capsule(state.drill_was, drill_now, Fx::ratio(4, 5));
match state.physics.edit_field(state.ground, FieldEdit3::carve(hole)) {
    Ok(done) => state.ore += done.taken(ORE),   // cubic metres taken out
    Err(FieldError3::Full) => state.message = Message::RockTooHard,
    Err(e) => state.message = Message::Bug(e),
}

// In draw_3d:
out.push(GROUND, DrawItem3d::Field {
    field: state.physics.field(state.ground).clone(),   // a few microseconds
    look: FieldLook3d::colors(&PALETTE),
    cast_shadows: true,
});
```

The formula, the edits and all questions to a field use metres from the zero point of the world, and a field must lie within 16,384 metres of it, so that every place in it is one plain vector.

`FieldEdit3` is `carve`, `fill` or `paint`, with a shape of at most 16 nodes and an optional `blend`. The shape brings the material. Filling where ground is deep already changes nothing there. A plain edit made twice changes nothing the second time. A blended one eats a little more each time, because blending is not a yes or no: a drill of 3.2 cells held still with a blend of one cell reached 3.75 after 5 ticks and 4.03 after 30 (worked out by the reviewer of this design). So the drill above does not blend, and the docs keep `blend` for single edits such as an explosion. A blend is at most one and a half cells, or it is refused: the stored distances end just below two cells, and the last half cell keeps the numbers around the surface right. The edit answers with the chunks changed, the box that changed and the volume gained and lost by material. A game counts ore, spawns rubble or refuses to dig stone from those numbers. `paint` changes materials only.

A game without physics keeps the `Field3` in its own state and calls `field.edit(..)`, `field.raycast(..)`, `field.distance(..)` and `field.material_at(..)`. With physics there is one owner, the physics world. Two copies that could drift apart are not offered.

### 4.3 A blob creature

```rust
// In draw_3d. The body follows the skeleton or the physics bodies of the creature.
let mut slime = Blob3::new(Fx::ratio(3, 5));              // how far parts melt together
for (part, body) in state.slime.parts.iter().enumerate() {
    slime.ball(state.slime.pose.pos.delta_to(body.pos), body.radius, SLIME[part % 2]);
}
out.push(id, DrawItem3d::Blob {
    pose: state.slime.pose,
    blob: slime,
    material: Material3d::pbr(Color::Green),
    cells: 32,                                        // on its longest side
    cast_shadows: true,
});

// In tick, the same list answers questions in fixed point:
if let Some(hit) = state.slime.blob().raycast(shot) { state.slime.split(hit.point); }
```

A blob holds up to 32 balls and capsules, placed relative to its `pose` before its turn (the example keeps the turn at identity). It moves smoothly between ticks, because the renderer blends the shapes of two ticks before it makes the mesh. The creature's bodies in the physics world are ordinary balls and capsules, one for each part; the melted skin between them is for looks and for rays.

### 4.4 A prop from a formula

```rust
let arch = Shape3::block(Vec3Fx::new(m(3), m(2), Fx::ratio(1, 2)), Fx::ZERO)
    .subtract(Shape3::cylinder(Fx::ratio(6, 5), m(2)).turned(quarter_x).at(Vec3Fx::new(m(0), m(-1), m(0))), Fx::ZERO);
let mesh = arch.to_mesh(CellSize3::Eighth, Edges3::Sharp)?;     // once, at load
```

`to_mesh` gives plain numbers that make a `GeneratedMesh3d` for drawing and a `TriMesh3` for collision. From then on it is an ordinary mesh with every feature of one.

## 5. How it is drawn

### 5.1 The ways to draw it

WebGL2 has no compute shaders and no storage buffers. The owner has said that a feature may leave a platform out, so a way that needs them was allowed here if it made a better product. Leaving out recent phones would need a very strong reason.

| | A. Meshes of changed chunks | B. March stored distances | C. March formulas in boxes | D. A mix |
|---|---|---|---|---|
| How | The processor makes triangles from chunks that changed | Distances in a 3D texture; the pixel shader steps through them | The shader evaluates each object's formula inside its box | A for ground, C for blobs |
| WebGL2 | Yes, as today | Possible: 3D textures exist there. No compute, so the processor fills them | Shapes in a uniform block (16 KB is promised), so roughly 200 at most | As its parts |
| Cost follows | The change | Pixels times steps, every frame, again for each shadow map | Pixels times steps times shapes | Both |
| Light, shadow, passes | Exist | New versions of the lighting, shadow, near-light, depth, normal and id shaders, with depth written by the pixel shader | The same new versions | Two sets to keep equal |
| Distance | Detail levels are needed | A coarser texture | Cheap if small | Both |
| What it loses | Edges round off by up to a cell; many triangles up close; a changed chunk must be rebuilt | Early rejection of hidden pixels; wireframe; needs an empty-space structure kept current while digging; collision still needs the processor's data | Grows with shapes, as in PR 22; every shape kind written twice, in WGSL and in Rust | Two renderers that must match in look and edge |

**Measured, because the first draft assumed marching was too slow and that turned out to be wrong for a desktop.** A throwaway WebGL2 page drew the same hilly ground, 256 by 64 by 256 cells, both ways in headless Chrome 159 on an M4 Pro (20 frames for each reading, median of 25 readings, one light, no engine shading):

| Picture | Mesh, 284,840 triangles, no detail levels | March, whole distances | March with sun shadow | March, distances kept only near the surface |
|---|---|---|---|---|
| 1280 x 720, across the ground | 0.18 ms | 0.26 ms | 0.34 ms | 0.38 ms |
| 1280 x 720, looking down | 0.16 ms | 0.19 ms | 0.28 ms | 0.40 ms |
| 2622 x 1206, across the ground | 0.21 ms | 0.79 ms | 1.06 ms | 1.14 ms |
| 2622 x 1206, looking down | 0.19 ms | 0.56 ms | 0.83 ms | 1.35 ms |

So PR 22 is slow because it evaluates formulas, not because it marches. Two things in the table matter. The mesh hardly changes with the number of pixels, while marching grows about threefold with 3.4 times the pixels. And marching stored near-surface distances, which is what a game that digs would have, costs about 5 to 7 times the mesh at a phone's resolution. No phone was measured.

**E. Meshes made by the graphics card.** A compute shader could build the triangles of changed blocks. It would save the processor 0.2 to 0.3 ms a block, but the simulation still has to compute the same triangles in fixed point for collision, the card's float results would not match them exactly, and it needs compute shaders. It saves little because building is already cheap. For the same reason, storage buffers would make marching (B) easier to write and faster in empty space, and would change none of the four reasons below.

### 5.2 Recommendation: A for everything, with blobs as small meshes rebuilt each frame

The numbers alone would not settle it on a desktop. These do:

1. **The simulation needs the triangles anyway.** Collision must come from fixed-point data on the processor. Drawing the same triangles makes the ground a player sees and the ground they stand on one thing.
2. **Everything else already draws meshes.** The sun's shadow map, 128 lights, contact shade and bounce, fog, splats, split screen, and the depth, normal, id and wireframe passes take a generated mesh today. B and C need a second version of each, kept equal for good.
3. **Phones.** Work for each pixel is what heats a phone. The mesh pays when the ground changes, not on every pixel of every frame.
4. **It is cheap, and it leaves nobody out.** WebGL2 is not why this was chosen, but it comes free. A dig 2 m wide changes 4.3 blocks of 16 cells on average, and building them takes 0.25 ms on an M4 Pro (measured, section 7).

What it loses, plainly: edges carved into the ground round off by up to one cell; a very fine field has many triangles; and a change shows a frame or a few after it happens when many blocks change at once.

### 5.3 From cells to triangles

The method is **surface nets**. Each cell whose eight corners are not all on one side gets one point, the average of the places where its edges cross the surface. Each cell edge that crosses gives a square between the four cells around it, if all four are in the field. It was chosen over marching cubes because it makes fewer slivers, needs no large table, and gives one point to a cell, which makes joints simple.

- All of it is in fixed point in `field3d`, because physics uses the same function.
- A corner exactly on the surface counts as outside. A square is always cut along the same corner order. Both rules are part of the format and pinned by tests.
- When the surface passes exactly through a sample, two cells can share a point and a triangle can have no area: 0.1 to 0.8% of them in the prototype (measured). The shared method drops them by a fixed rule, before anyone sees them, because `TriMesh3::build` refuses them and a contact with one has no true direction. A few edges (0.1 to 0.4%) belong to four triangles where two pieces of ground touch. Drawing and collision do not mind, and `NavField3d` does not use triangles.
- Normals come from how the distance changes across the cell. With one byte a distance they are off by 0.5 degrees on average and 2.6 at most on a ball 20 cells in radius, against 0.4 and 1.95 with two bytes (measured). One byte is enough and halves the memory.
- Points of different cells can fall on one place, on a side that the cells share. There the normal is measured across the side, from the samples of both cells, and the material is that of the nearest sample in the ground of all cells that touch the place. So one place has one normal and one material, whichever block it comes from. Otherwise a tunnel that passes exactly through samples shows a hard line in light and colour (SD-15).

### 5.4 Everything the picture needs

| Topic | Answer |
|---|---|
| **Joints between chunks** | One mesh is a block of 16 cells a side, the same as a chunk. It reads two layers of samples past each of its sides, one for its cells and one more for normals on the sides of cells, and each square belongs to the block that holds its cell edge. Neighbours compute the same shared points from the same numbers, so joints close exactly. Checked in the prototype: in the whole ground, before and after 600 digs, every triangle edge inside the field had its partner (measured) |
| **Which blocks to build again** | The renderer keeps the last field it drew and compares the edited chunks. A different pointer is not enough, since a rollback makes equal chunks again, so it then compares the chunks' hashes. A changed chunk also marks each neighbour that reads one of its changed samples |
| **Blocks that change together** | Changed blocks are built within a budget for each frame and swapped in all at once, so there is never a crack between old and new and no picture is half an edit. An ordinary dig fits in one frame. A large one shows a few frames late: the player already falls into a hole that still looks solid for up to about a tenth of a second. The renderer finishes the state it began before it takes the newest one, so digging without a pause cannot starve the picture |
| **First picture** | Built in full before it is shown |
| **Tests and captures** | A capture always builds everything first, so it does not depend on the machine's speed |
| **Detail levels** | Level 0 is every sample, level 1 every second, level 2 every fourth. A mesh is always 16 of its own cells a side, so a level 2 mesh covers 64. The level follows the cell's size on screen from the nearest camera, and neighbours differ by at most one. Stored distances reach only two cells, so at a coarse level the place **and the normal** come from the fine samples: walk along the coarse edge to the crossing, and take the direction from the fine cell there |
| **Joints between levels** | Each square is made once, by one block: of the finest blocks that touch its cell edge, the one with the highest block coordinates (z, then y, then x), which between equal levels is the block that holds the edge. Where the square touches a cell of a coarser neighbour, it uses that neighbour's point, as dual contouring of octrees does, and corners that fall together are dropped. The surface then closes with no gap and no overlap. A coarse cell gets a point if any of its own edges crosses, or any fine edge on a face or edge it shares with a finer block; the point is the average over all of those. Blocks that share a face, an edge or a corner are neighbours, both for the rule that levels differ by at most one and for building again when a level changes. Checked with small models: 30 random shapes on one border, and eight blocks of mixed levels around one corner, no open edge in any (measured). Skirts were in the first draft and do not work: the points lie inside the cells, so two levels leave a slot 1.5 cells wide on flat ground, which a strip hanging down does not cover |
| **Sharp edges** | Props from formulas have them (`Edges3::Sharp` moves each cell's point onto the meeting line of the true surfaces). Dug ground rounds off within a cell. Storing edges in the field is queued |
| **Textures without UVs** | First version: a colour for each material, blended across the cell, with one roughness for the field. Then ground looks (piece 6): up to four materials, each with a colour and a normal texture laid along the world's axes. Each pixel reads the two strongest axes, not three. Material weights go in the place of the UVs, so the vertex stays 32 bytes. The textures are layers of one array, which WebGL2 has |
| **Shadows** | Blocks cast into the sun's map like any mesh, with the detail level of the picture, so surfaces do not shade themselves. There is one map for the whole view: a very large field makes its texels coarser, as large terrain does today |
| **Light** | Sun, 128 lights, contact shade and bounce apply with no new code, inside caves too. A cave is dark when the sun's shadow reaches it, but the sky's ambient light still comes in, as it does in any closed room today. Contact shade softens this. The docs say to lower ambient light underground |
| **Fog** | The same code as models |
| **See-through things** | The field is solid. Water and glass inside a cave sort against its depth as they do now. A blob may be see-through; it is sorted as one thing, and its own back shows through unless the material is one-sided |
| **Splats** | They read depth, so ground hides them correctly |
| **Split screen** | One set of block meshes serves all cameras. Each camera leaves out what it does not see. The level follows the nearest camera |
| **Picking** | In the game: a ray in fixed point from physics or the field, with the material hit. For tools: `inspect_3d` answers with the field's id |
| **Depth, normal, id, wireframe** | Free. The field is one id |
| **Collider picture** | `spatial_3d` gets the triangles near the camera, up to its limit |
| **Between ticks** | The field does not move. An edit appears at once, not faded |

### 5.5 Where it works

| Platform | Ground and props | Blobs | Simulation: digging, collision, rays, saves, replays |
|---|---|---|---|
| Desktop (Mac, Windows, Linux) | Full | Full | Yes |
| iPhone | Full | Full | Yes |
| Android | Full. Slower phones use a lower detail: fewer blocks rebuilt a frame and coarser levels sooner | Full, with fewer cells at a lower detail | Yes |
| Browser with WebGPU | Full | Full | Yes |
| Browser with WebGL2 | Full in pieces 1 to 5. Ground looks (piece 6) may use one texture axis for each pixel instead of two if measuring asks for it, which is the simpler picture | Full | Yes |
| Playdate and other `Canvas` targets | Not available: they draw no 3D | Not available | Yes, with the same result. A Playdate has 16 MB of memory in all, so only a small field fits |

**A game can ask,** at two moments:

- **Before anything opens:** `linterna::shapes_3d_here()` in the runner's part of the crate, for `main` and for choosing what to offer. It knows what the build can draw: `Missing` for `Canvas` targets, `Full` for the rest.
- **On the title screen and later:** `DrawCtx::shapes_3d`, one of `Missing`, `Simpler` and `Full`, known for the real device from the first frame. A headless draw without a renderer says `Full`, since nothing is lost.

Neither is part of the state, the recording or a hash, so neither may change what `tick` does. A game that must play differently without the picture lets the player choose, and the choice is ordinary input. Putting the answer in `LaunchContext::capabilities` was considered and is queued: a new field there makes recordings unreadable to older engines, browsers report no capabilities by an earlier decision, and a joining player gets the host's answer instead of their own.

**Where they are missing,** the items are skipped, the log or the report of the picture says once that 3D is left out, and the game goes on. A test on the one-bit renderer pins this. A device cannot refuse a block for its size: one has at most 4,913 points (17 cells each way), so its buffers stay under half a megabyte, far below the smallest limit of any target. Running out of graphics memory ends the game as it does for every other item; the engine has no way yet to carry on from that.

### 5.6 Blobs

The renderer fills a small grid with plain floating point, since nothing here reaches the simulation, and skips 4 by 4 by 4 groups that no surface can reach. It then runs the same surface-nets method. A blob whose shapes did not change keeps its mesh and only moves.

Blobs in view share a budget each frame. Past it, the farthest use half the cells, then a quarter. The rule uses the draw list only, never a clock, so a capture is the same everywhere.

## 6. How the simulation uses it

### 6.1 The data

- **Distance:** one signed byte in units of 1/64 cell, so it reaches just under two cells each way. Farther is "at least that far".
- **Material:** one byte, 0 to 255. The palette belongs to the look, not the state.
- **Chunk:** 4,096 samples, 8 KB. A chunk that is all air or all one solid far from any surface is a single value with no storage.
- **Field:** the definition; the base, which the formula makes once and which never changes (one `Arc`); a sorted map of chunks that edits have touched, each behind its own `Arc`; and a running hash.

A lookup takes the edited chunk if there is one and the base otherwise. An edit copies a chunk before changing it if anything else holds it. This is what makes snapshots cheap.

**Why not keep the list of edits as the state?** It is tiny and exact, but holding a drill for an hour at 60 edits a second is 216,000 edits, so it grows without limit, every load must repeat them all, and undoing one tick means computing chunks again. The stored field is limited by the size of the world. In the prototype, 20,000 more digs in a dug area took the edited chunks from 662 to only 688 (measured).

### 6.2 The same on every machine

- `field3d` has no floating point and joins `FLOAT_FREE_CRATES` in the gate. That list only bans floats. What proves equal results is hashes written into its tests; the gate runs them on x86-64, and the lane that builds each piece runs the same tests on an Apple processor and as WebAssembly before it hands over.
- The prototype gave the hash `0e34106d` on Apple arm64, on x86-64 Linux and as WebAssembly in V8, over 600 digs, 128 block meshes, 2,000 rays and 20 blobs (measured).
- Meshing for the picture happens in the renderer and never writes to the state. What the simulation needs, it computes itself for the cells it touches.
- Formula results are pinned by hashes in tests. If a formula must ever change, it gets a new version number and the old one stays, because a save keeps only edited chunks and needs the same base.

### 6.3 Collision

One new collider, `ColliderShape3d::Field(Field3)`, follows the pattern of `HeightField3`: it makes the triangles of the cells a body touches and runs the same `convex_vs_triangle`, `ray_triangle` and `cast_convex3` as other ground. Rejected: a `TriMesh3` for each block. Queries and the search for fast bodies go over every collider, a changed collider can be replaced only by removing its body, and a `TriMesh3` builds a tree and a table of edges over all its triangles, where the field reads only the cells a body touches.

- **Several contact groups.** Today a pair of colliders has one set of contacts with one normal, the first found. The whole ground is one collider, so a crate in a tunnel's corner would lose either the floor or the wall, and a ball in a round trough would be held by one side at a time. A pair with a field may have up to three sets, one for each direction: contacts are sorted deepest first, each joins the set whose normal is within about 25 degrees or starts a new one, and each set keeps its four best. Ties break by cell order. Stored impulses go from last tick's points to the nearest new ones, in set order, and each old point is used once, or a bump that splits a set in two would push twice. A pair still gives one contact event, from its deepest set. The sets of a pair are numbered, and a world without a field has only number 0, which is not written into the hash or the save, so old worlds stay as they are.
- **Sweeps look past what a shape already touches.** `cast_convex3` answers "at once" for any overlap, and the sweep keeps the smallest answer. With one collider for the whole ground, a ball rolling on the floor would hide the wall in front of it and pass through. So a sweep against a field leaves out each triangle that the shape already touches and is not moving into, and goes on to the next hit. The list of pairs that the fast-body step skips is kept by pair and direction for fields. The sweep itself gets the skipped directions and leaves out touched triangles that face them, also when the shape still moves into them. Skipping after the sweep has answered would drop the wall with the floor. This holds for the solver's fast bodies and for `shape_cast`.
- **Being inside needs its own answer,** since triangles are thin and a shape wholly in the ground touches none. A shape's centre counts as inside by the side of the nearest triangle, where its cell has a surface, and by the stored sign elsewhere. The stored sign alone would be wrong by up to half a cell near edges, and pebbles would get a push in open air. For an inside shape, contacts add one that pushes it out, and `shape_cast` answers at once unless the motion leads out. The way out is where the distance grows, or up where the stored numbers are flat because the surface is more than two cells away.
- **Filling on top of a body** is allowed. The answer to the edit lists the bodies that the changed box overlaps, so a game can refuse or crush.
- **Sleeping bodies** wake when an edit's box, grown by a cell, touches theirs. Without this a crate would hang over a fresh hole.
- **Rays** walk cell by cell and jump over uniform chunks. In each cell with a surface they test the squares around that cell's edges, and go on until the best hit lies before the next cell. A square always lies inside the four cells that make it, so none is missed.
- **The character controller gets one new step.** Before it moves, it is pushed out of any field it overlaps, by at most half its radius a tick. Without that, five centimetres of soil filled in under a player's feet would stop them from walking and jumping, because every sweep would begin in an overlap. With it, a player rises through a shallow fill in a tick or a few, and one who is buried climbs out at a steady pace or digs. This needs a new method of the backend trait, `field_push_out(shape, pose, filter)`, which answers `None` by default. The push is swept against all other colliders and stops at them, so nobody is pushed into a wall model or a crate. A game that wants burial to hurt has the list of bodies from the edit.
- **Other physics backends.** The new methods of `Physics3dBackend` have default bodies that answer "not supported", so existing backends and test doubles still build.
- **The physics hash** covers only a collider's box today. A field collider adds the field's hash. Worlds without a field keep the hashes they have.

### 6.4 Navigation

`NavMesh3d::from_trimesh` builds a whole mesh at once, with a polygon for each small triangle, and a search over all polygons to find a start. It also shoots a ray up from every triangle. The reference scene has over 500,000 triangles, so that is wrong for ground with a change every tick.

Instead, `NavField3d` reads the field directly. It cuts the ground into columns two cells wide and finds in each the floors with enough room above, so a cave under a hill has two. Neighbouring floors connect when the step is small enough and the agent's width fits. Each block of columns is worked out when a path first needs it. It is kept with the hashes of every chunk it read, including those beside and above it that it read for the agent's width, the headroom and the links, and it is used again only while all of them match. So a result depends on the field's content alone, never on when it was computed or on who dug first, and a player who loaded a save gets the same paths. It is not saved or hashed. Paths come back as today's `NavPath3d`, so crowd steering works with them. Jump and ladder links work as they do now.

### 6.5 Saves, replays, hashes, rewind and netplay

| Need | How | Size |
|---|---|---|
| **State hash each tick** | Each edited chunk has a hash made when it is edited. The field keeps their sum, changed by the difference. A tick adds one field hash however large the world is | 16 bytes |
| **Replay** | Nothing new. Inputs make the edits again | 0 |
| **Snapshot** (rollback keeps up to 16, rewind up to 64) | Copies the map; chunks are shared | 5 microseconds for 662 chunks. New memory is 8 KB for each chunk changed between two snapshots |
| **Save** | The definition, the base's hash and the edited chunks. Each byte is predicted from its neighbours and only the errors are stored, then written as text | 1.3 to 1.5 KB a chunk before base64, 1.7 to 2 KB after |
| **Load** | Makes the base again from its formula, checks its hash, then puts the edits in | The bake, section 7 |
| **Rollback** | As any state. Edits made again give the same chunks. **It costs time:** a wrong guess runs up to 8 ticks again (16 at most), with their digs, see 7.1 | 16 ticks x 3 chunks x 8 KB is about 0.4 MB with one digger |
| **Joining late** | The part of netplay that sends a state to a late player is not built yet. By its contract it can send 72 KB a second and at most 8 MiB in one message | 700 chunks: about 1.4 MB, 20 seconds. The most a field allows, 2,048 edited chunks: about 4 MB, 60 seconds, which is where the contract turns a player away |

A save from a build whose formula differs is refused with a message that says so. It never loads with edits that do not fit.

### 6.6 Memory stays bounded

The base has at most 4,096 chunks with a surface, fixed when the field is made. `edited_chunks` in the definition limits the rest. It is part of the state, so all machines refuse the same edit on the same tick. An edit that would pass it changes nothing and returns `FieldError3::Full`.

**Snapshots are the part to watch.** Each keeps its own copy of the chunks that changed since the one before. A runner takes one every 600 ticks and keeps 64, so a player who digs new ground for ten minutes adds about 50 chunks to each, or 25 MB in all. The worst case is a game that changes all of 688 edited chunks between any two snapshots: 350 MB. So `Session` learns to weigh its snapshots. `Game::snapshot_bytes(state, previous)` says how much a state holds that the one before does not, zero by default. `Field3` and the physics world each have a helper that makes it one line, and the example and the docs use it. When the sum passes 64 MB the session drops every other snapshot, as it does today past 64, and weighs the new neighbours again. It stops after one round if that freed less than a quarter, since then the bytes are ground that is really dug and dropping more would only cost rewind its detail, and does not thin for weight again until the sum has grown by a quarter. Each round doubles the interval between snapshots, as today. Rewind then takes a little longer to reach a tick, and nothing else changes. The limit is a target, not a promise: a field at its limits can hold 16 MB of edits that all snapshots share, plus what changed between them.


## 7. Costs

**M** is measured with the prototype in this design's work, **S** is from a named source, **E** is estimated. The prototype is a single Rust file with no engine code, one thread, Rust 1.95 with optimization, on an M4 Pro, on the Intel i5-13500 build server while it was busy (load 24 to 140, so its times are high), and as WebAssembly in Node 25 (V8) on the M4 Pro. The world is 256 by 64 by 256 cells. Medians, with the 95th percentile in brackets.

| Work | M4 Pro | WebAssembly, M4 Pro | i5-13500, busy | |
|---|---|---|---|---|
| Make the world: 1,024 chunks, 512 with a surface | 69 ms | 114 ms | 135 ms | M |
| Dig, radius 1 m (4 cells), about 3 chunks | 0.20 ms (0.32) | 0.34 ms (0.51) | 0.41 ms (0.59) | M |
| Dig, radius 4 m (16 cells), about 13 chunks | 0.85 ms (1.12) | | | M |
| Copy a field with 662 edited chunks | 0.004 ms | 0.005 ms | 0.009 ms | M |
| Triangles of one block with a surface, 393 points | 0.05 ms (0.3) | | | M, while the Mac was busy |
| The same over all blocks, half of them empty | 0.029 ms (0.08) | 0.039 ms (0.10) | 0.043 ms (0.12) | M |
| Triangles of all blocks that one 2 m dig changes, 4.3 on average | 0.25 ms (0.8) | | | M, while the Mac was busy |
| Finding what changed, 660 edited chunks | 0.025 ms | | | M |
| Triangles under a 1 m body, 72 of them | 0.004 ms | 0.006 ms | 0.007 ms | M |
| One ray from above, with its triangles | 0.014 ms (0.028) | | | M |
| One ray that skims the ground for up to 50 m | 0.015 ms (0.052) | | | M. One of 4,000 took far longer from a step that overflowed in the prototype; the real one first clips the ray to the box |
| Blob distances, 12 parts, 24 cells a side | 0.23 ms | | | M |
| Blob distances, 32 parts, 48 cells a side | 0.84 ms | | | M |
| Packing and uploading a block | 0.05 to 0.1 ms | | | E, from 0.05 ms for each 1,024 points and under 1 ms to upload them (S: `docs/site/3d/generated-meshes.md`) |

**Not measured:** the time of a contact or a sweep against these triangles, and of building today's `TriMesh3` and `NavMesh3d` from them. A timing program was ready, but the build server had no free slot in two tries (5 and 25 minutes). No choice here rests on those numbers. The budget for physics does: about 72 triangles lie under a 1 m body at a quarter metre, and the solver tests each one near it. Step 4 of piece 2 starts by measuring this. If it is too slow, the cheap way out is to test balls and capsules against the nearest few triangles only, and boxes against triangles whose own box they touch, as `TriMesh3` does.

### 7.1 Budget for a frame at 60 frames a second

A frame has 16.7 ms. These are the shares this feature may take, for the reference scene: 64 by 64 metres of ground at a quarter metre, dug, with one player digging every tick and one blob. Section 8's piece 3 measures each on the real device and changes the limits if they do not hold.

| | iPhone 17 Pro | Mid-range Android | Browser on a desktop | Desktop | |
|---|---|---|---|---|---|
| Speed against M4 Pro, one thread | 1x | 3 to 4x slower | 1.5 to 1.9x slower | 1x | E, M for the browser |
| Edits in the tick | 0.3 ms | 1 ms | 0.5 ms | 0.3 ms | E |
| An ordinary dig in the picture, 4.3 blocks | 0.6 ms | 2 ms | 1 ms | 0.6 ms | E |
| The most blocks rebuilt a frame | 16 (2.2 ms) | 8 (3.9 ms) | 16 (3.7 ms) | 16 (2.2 ms) | E |
| **Online, a wrong guess:** 8 ticks again with one digger | 1.6 ms | 5.6 ms | 2.7 ms | 1.6 ms | E, from M |
| The same with four diggers, each every tick | 6.4 ms | 22 ms, too much | 11 ms | 6.4 ms | E, from M |
| One blob | 0.6 ms | 2 ms | 1 ms | 0.6 ms | E |
| Graphics card, ground with shadows | 2 ms | 4 ms | 1 ms | 1 ms | E |
| Memory: the field, reference scene to the most | 8 to 48 MB | 8 to 48 MB | 8 to 48 MB | 8 to 48 MB | M for 8 KB a chunk |
| Memory: snapshots | about 25 MB, target 64 | the same | the same | the same | E, see 6.6 |
| Memory: meshes on the graphics card | 15 to 40 MB | 10 to 20 MB | 15 to 40 MB | 15 to 40 MB | E, from 14 to 18 MB for the reference scene without levels (M: 329,000 points, 581,000 triangles) |

So a game with several diggers online on slower phones should let each dig every second or fourth tick with a longer capsule, which looks the same. The docs say so. Keeping the results of recent edits, so that a repeated tick finds them instead of computing them, would remove most of this cost and is queued.

Each block is a draw call. The 512 blocks of the reference scene, all at level 0 and in view, would take about 2.5 ms of processor time on an M4 Pro with shadows (E, from 17 to 26 ms for 4,000 small meshes, S: the same page). Levels bring a scene to an estimated 100 to 200 draws in view.

For scale, a courtyard scene takes 7.9 ms of graphics time and 2.9 ms of processor time on an iPhone 17 Pro (S: `docs/speed-test.md`), so the ground fits beside it. There is no engine measurement of any Android phone, older iPhone or phone browser, so those columns are the weakest numbers here.

### 7.2 Limits

| Limit | Value | Past it |
|---|---|---|
| Samples of a field | 512 x 256 x 512 (128 by 128 m at a quarter metre, 256 by 256 m at half a metre) | `Field3::new` returns an error |
| Chunks with a surface in the base | 4,096 (32 MB). Hilly ground needs about two for each column of 16 by 16 cells, so 2,048 for the largest field. Making that takes about 0.3 s on an M4 Pro, 0.5 s in a browser and 1 s on a slower phone (E, four times the measured world) | `Field3::new` returns an error |
| Distance from the zero point of the world | 16,384 metres | Error `TooFar` |
| Edited chunks | The game sets it, at most 2,048 (16 MB) | The edit changes nothing and returns `Full` |
| Blend of an edit | One and a half cells | Error |
| Nodes in a base formula | 1,024 | Error |
| Nodes in an edit | 16 | Error |
| Chunks one edit may touch | 64 (a radius of about 5 m at a quarter metre) | Error `TooLarge`. The game splits it |
| Edits in a tick | No limit; the cost is the game's, as with any code in `tick` | The frame slows. The docs give the table above |
| Blocks rebuilt in a frame | 16 at Full and High, 8 at Medium and Low | The old ground stays until the new is ready. With more than 64 blocks waiting (a rewind, a load) the budget is 64: one slow frame is better than half a second of wrong ground |
| Fields in one scene | 4 | The draw list refuses the fifth with a message, as it does with cameras |
| Parts in a blob | 32 | Error |
| Cells along a blob | 48 | Clamped, and documented |
| Blob cells in a frame | 262,144 at Full (eight blobs of 32), less at lower detail | The farthest use fewer cells |

Every refusal is an error the game can see or a rule in the docs. Nothing is dropped in silence.

## 8. Building it

Steps follow `docs/PROCESS.md`: a failing test first, at most 300 lines, one gate each. Step ids are `SD-n`. Nothing starts without the owner's word. Each piece ends with something the owner can see. The steps of the later pieces are listed when their turn comes.

### Piece 1: dig a hole and see it (the first, and useful alone)

| Step | What | Proof |
|---|---|---|
| SD-1 | Crate `field3d` with `Shape3::ball`, `block`, `capsule`, `ground`, built on `fixed` and `serde` alone, without `std`, with its own small serde helpers that write the same raw integers as those in `game`, which it cannot depend on, and its place in the gate's float-free list. Merged first, since the gate reads the trusted copy | Known distances; the "never farther than it is" property over random points |
| SD-2 | `union`, `subtract`, `intersect`, `blend`, `at`, `turned`, `scaled`, materials | The same property over random trees |
| SD-3 | `Field3::new`: the base, uniform chunks, limits | The field equals the formula at every sample; skipping chunks changes nothing; errors at each limit |
| SD-4 | `edit`: carve, fill, paint, copy on write, the answer | An edited field equals the combined formula near its surface; a clone is unchanged by later edits; volumes; `Full` leaves everything as it was |
| SD-5 | The running hash, with `HashState` for it in `game` (`game` depends on `field3d`, never the other way) | Equals a full recount after thousands of random edits; edits that end in uniform chunks count too |
| SD-6 | Saving: packed chunks, the base's hash | Round trip; bad and cut-off input is refused without a panic; a wrong base is refused |
| SD-7 | Surface nets for a block, with pinned hashes | Every edge used an even number of times over random fields and across every block joint, except at the box's end; no triangle without area; triangles face outward; the pinned hash also on arm64 and WebAssembly, run by the lane |
| SD-8 | `DrawItem3d::Field` in `game`, and finding the changed blocks in `field3d` | A dig marks exactly the blocks that read a changed sample; equal chunks behind new pointers mark none |
| SD-9 | Drawing in `render`: blocks at level 0, all changed ones built at once, shadows | A capture of a dug field with its shadow; only changed blocks upload |
| SD-10 | Depth, normal, id and wireframe pictures, and WebGL2 | A picture test for each |
| SD-11 | `Game::snapshot_bytes` and the weighing in `Session` | Sums after thinning equal a fresh count; a round that frees little is not repeated at the next snapshot; games without it keep today's behaviour |
| SD-12 | `DrawCtx::shapes_3d` and `shapes_3d_here`; skipped with one line where missing | The one-bit renderer skips and names it once a picture; the state hash is the same with and without drawing |
| SD-13 | Example `dig`: a hill, a tunnel dug by a script, replay and save checks | Bot run, replay verify, and pictures |
| SD-14 | A docs page with a cave example that keeps the field in the game's state, since physics comes in piece 2 (the example in 4.2 is the page after piece 7) | `cargo xtask docs check` |
| SD-15 | One normal and one material for each place, after pictures of the sample showed hard lines | A tunnel through samples: no place has two |

**What the owner sees:** a hill with a tunnel being dug through it, lit, with shadows, that saves and replays. There is no collision yet; the camera flies.

### Piece 2: stand in it

| Step | What |
|---|---|
| 1 | `geom3d` builds without `std`, so that `field3d` can use its triangle functions. Only moves code |
| 2 | Rays against the field |
| 3 | The field collider in `physics3d`: bounds, serialization, its part of the hash |
| 4 | Contacts for balls, capsules and boxes, with one set, measured first (section 7) |
| 5 | Up to three sets for a pair, stored impulses, events |
| 6 | Sweeps that look past what is touched |
| 7 | Being inside, and its contact |
| 8 | The character controller's push out, with `field_push_out` on the backend trait |
| 9 | `add_field` and `edit_field` on the world and the backend trait, with waking |
| 10 | The collider picture, the example with a character and crates, the docs |

**Proof:** a box at rest on flat field ground matches one on a flat `HeightField3`; a crate in a corner rests against floor and wall and falls asleep; a ball lies still in a round trough; a character with soil filled in under the feet still idles, walks and jumps, and one filled over never falls out of the world; worlds without a field keep their hashes; a fast ball never passes through a one-cell wall, in the air **and while rolling on the floor of the same field**; small balls above sharp ridges feel nothing; a crate falls when its ground is dug; a buried body comes out; rollback under digging gives equal hashes with two peers and lost packets. **Seen:** a character digs, walks in, and crates fall into the hole.

### Piece 3: large ground at a steady frame rate

The frame budget with the swap, levels 1 and 2 with their joints, `ViewStats3d` numbers, a scene in the phone speed test. **Proof:** every edge has its partner across levels, on random fields and all mixes of levels in two by two by two blocks; no gap pixels over a bright background from many cameras; shading of a plain slope is the same at each level; a capture is the same with any budget; no frame shows part of an edit; rebuilt blocks a frame stay in budget. **Seen:** a landscape of 128 by 128 metres with caves, and a table from the iPhone, a browser and, when one is at hand, an Android phone.

### Piece 4: blobs

`Blob3` with rays and distance in fixed point; the renderer's grid and mesh; the shared budget; an example slime that hops and splits. **Proof:** the drawn surface lies within half a cell of the fixed-point one; a still blob uploads nothing; captures repeat. **Seen:** the slime.

### Piece 5: enemies that follow you into the cave

`NavField3d` as in 6.4. **Proof:** paths over hills and into caves are walkable by the character controller; a filled tunnel closes the path and a dug one opens it; results equal those of a fresh `NavField3d` after every dig, also across a chunk's border, in any order of asking; no rebuild outside changed blocks. **Seen:** an enemy takes the tunnel that was just dug.

### Piece 6: rock, soil and grass

Texture arrays in the packer, `FieldLook3d::textured`, two-axis projection, blending of up to four materials. **Proof:** no stretching on a ball from any side; textures do not slide when the camera moves; the WebGL2 test; graphics time on the iPhone. **Seen:** the same cave with real materials.

### Piece 7: props and the rest of the shapes

`to_mesh` with sharp edges; `cylinder`, `cone`, `torus`, `hills`, `shell`, `grown`. `hills` may move up to piece 1 if the first example needs it. **Proof:** a cube's corners lie within 1/64 cell of the true ones; closed surfaces; the property of 4.1. **Seen:** an arch and a gear made of a few lines.

Pieces 4 and 7 need only piece 1. Pieces 2 to 4 can run beside each other after it.

## 9. Queued, not in the first version

| Queued | Why not first |
|---|---|
| Loose pieces that fall when cut off | Needs a search for connected parts after each edit and moving fields. Best next step after piece 5, and players will ask for it |
| Fields that move or turn (a ship that can be holed) | Collision and drawing with a pose are simple; the meeting of two fields is not |
| Sharp edges in dug ground | Needs a stored direction for each crossing: about 3 bytes more for each surface cell, and rules for how edits change them |
| Worlds without an end | The base must be made and dropped as players move, by rules that count in ticks |
| Marching on the graphics card | For soft glows, smoke and very detailed blobs on a desktop. 5.1 shows that it is worth another look, as an addition |
| Building blocks on other threads | Steadier frames on a desktop and phones. The browser has one thread without special headers |
| Keeping the results of recent edits | Makes digging online cheap on slow phones. First measure whether it is needed |
| Larger worlds in one field | The box limit keeps loading short. Several fields side by side need closed joints between them |
| Snow and mud that press down, smoothing brush | Edits of a different kind over the same data |
| See-through fields (ice, glass) | Needs sorting inside one mesh |
| Baking a formula to a packed model with detail levels | For a prop used hundreds of times. The packer already does this for `.glb` |
| Twist, bend, repeat | They break the rule in 4.1 without care |
| Smaller joining data for late players | Compress the save, or send only chunks |
| The answer to "can it be drawn" inside the recorded session | See 5.5. Needs a new version of saves and replays |
| Drawing on Playdate | It draws no 3D. The field itself builds without `std`, so a game can still use it for collision |

## 10. Risks

1. **Weak phones.** The Android and older iPhone columns are estimates. Piece 3 measures them before the limits become a promise, and the block budget, the size of the field and the detail levels are the dials.
2. **Contacts on bumpy ground.** Many small triangles are the hardest case for the present solver. Piece 2 starts with a resting-box test, and if triangle contacts jitter, balls and capsules can take one contact straight from the distance.
3. **Rounded edges** disappoint in a game about building walls. The docs must say that this is for ground, and that walls are models or props.
4. **The solver changes** (contact groups, being inside) touch code that every 3D game uses. They apply only to pairs with a field, and the unchanged hashes of worlds without one are the proof.
5. **Changed formulas.** Any change to a formula or the meshing alters old saves and replays. The pinned hashes make this a decision, not an accident.

6. **Fast and buried bodies.** Most of the hard cases of 6.3 were found by reading, not by running. Piece 2 is the riskiest piece and the one to give the most time.

## 11. Choices that are the owner's

Neither stops the build. Both have a recommendation that will be used without another word.

1. **Default cell size: a quarter of a metre.** An eighth looks finer and costs about four times the triangles and memory for the same ground. Recommended: a quarter, with an eighth for small arenas.
2. **What comes after piece 1.** Recommended: standing in it (piece 2), because ground without collision is a picture. If blobs matter more, piece 4 can go first.

## 12. How the numbers were made

Three throwaway programs, deleted after this was written: the fixed-point field described in section 6 (run natively on two processors and as WebAssembly), a float version of the blob grid, and a WebGL2 page that drew the field's mesh and marched the same ground from an R16F 3D texture. The page timed 20 frames into two targets in turn, then read one pixel back so that the work had to finish. A small Python model checked that joints between levels close. The normals were compared with the true ones of a ball.
