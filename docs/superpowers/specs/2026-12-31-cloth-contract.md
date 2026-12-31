# Cloth contract (CLO)

2026-12-31. A coat, a shroud, a skirt or a sheet of hair on a skinned character. Today such a thing is rows of spring bones (JSP), and each row swings by itself: neighbours drift apart, arms pass between them, and a fast arm goes through without a touch. Here the ends of the same bones are points of one sheet that is solved together, in fixed point, inside the tick, and the bones are turned to the points. The mesh, its weights and the renderer stay as they are. The measurements behind this choice are in `2026-12-31-cloth-study.md`.

This is a contract for work that has not been started. "The prototype" is the one of that study. Numbers marked "from the prototype" were measured there, the others are decisions.

Outside this contract: cloth against cloth or against itself, tearing, cloth that pushes back on what it touches, a mesh whose own points are solved, and the triangles of the drawn mesh (only the ways between the points are kept out of colliders). Spring bones stay, and stay the right tool for a finger, a chain, a plait or a loose strip.

## Order in a tick

1. `Skeleton3d::step`, `evaluate`, inverse kinematics.
2. `SpringRig3d::step_in` and joint limits, as in the JSP contract.
3. `ClothRig3d::step`. It reads the pose that steps 1 and 2 made, and turns only the bones of its rows.
4. `Skeleton3d::set_pose_override`.

Colliders on the character are therefore where springs and limits left them, not where the animation had them as in JSP-39. Nothing runs unless it is called.

## Types

```rust
// skel3d
struct ClothRow3d {
    bones: Vec<Bone3dId>,   // from the top down, each the child of the one before
    tail: Vec3Fx,           // where the last bone ends, in its own space
    out: Vec3Fx,            // away from the body, in the axes of the first bone at rest
}
struct ClothSheet3d {
    rows: Vec<ClothRow3d>,  // side by side, in order
    closed: bool,           // the last row is also beside the first
    feel: ClothFeel3d,
}
struct ClothFeel3d {
    hertz: [Fx; 2],     // how strongly it goes back to the animation, at the top and at the hem
    damping: Fx,        // the share of its speed that it loses in a second
    gravity: Fx,        // units per second squared
    drag: Fx,           // how much of the movement of the whole character it feels, 0 to 1
    wind: Fx,
    radius: Fx,         // how thick it is to colliders
    groups: u32,        // the groups of colliders that push it
    back: [Fx; 2],      // how far behind the animation it gets, at the top and for each point further down
    bend: Angle,        // how much more a joint bends than it does at rest
    fold: Fx, give: Fx, // neighbours stay between these two times their distance at rest
    shear: Fx,          // the most that a diagonal gets, times its length at rest
    skip: Fx,           // the least between points two rows apart, times their distance at rest
}
impl ClothFeel3d { fn cloak() -> Self; }  // the values in the table of CLO-6
struct ClothRig3d { /* settings */ }
impl ClothRig3d {
    fn new(rig: &SkeletonData3d, tick_rate: u32, steps: u32, sheets: Vec<ClothSheet3d>) -> Result<Self, Skel3dError>;
    fn with_colliders(self, rig: &SkeletonData3d, colliders: Vec<SpringCollider3d>) -> Result<Self, Skel3dError>;
    fn from_rules(rig: &SkeletonData3d, tick_rate: u32, rules: &ClothRules3d) -> Result<Self, Skel3dError>;
    fn step(&self, state: &mut ClothState3d, root: Pose3d, pose: &mut Pose3dEval, world: ClothWorld3d);
    fn hash_into(&self, h: &mut StateHasher);
}
struct ClothWorld3d<'a> { wind: Wind3d, colliders: &'a [WorldCollider3d] }   // Default has none
struct ClothState3d { /* CLO-22 */ }
impl ClothState3d { fn new() -> Self; fn reset(&mut self); fn teleport(&mut self, root: Pose3d); fn hash_into(&self, h: &mut StateHasher); }
```

`SpringCollider3d`, `WorldCollider3d` and `Wind3d` are those of the JSP contract, unchanged. A colliders list of a model serves springs and cloth alike.

## Sheets and settings

- **CLO-1.** A row's points are the start of its first bone, which is a pin, and the end of every bone. A bone ends where the next one starts, and the last at `tail`. A pin goes where the pose has it and is never moved by the solver.
- **CLO-2.** `new` refuses with `Skel3dError::BadJoint` a bone that is not there, that is in two rows or twice in one, or that is not the child of the bone before it in its row, a bone without a length, a sheet without rows, a row without bones, an `out` without a length, and more than the caps of CLO-3. A sheet of one row is allowed: a sleeve strip or a ribbon. Rows of one sheet may have different lengths. The first bones may have different parents.
- **CLO-3.** Caps for a rig: 1,024 points, 128 sheets (every loose strip is one), 16 bones in a row, 1 to 8 steps. A cloth lives within 32 units of its root on each axis; points, goals and colliders beyond that are brought to the edge of that box, so no product below overflows.
- **CLO-4.** Sheets are solved one after another, those first whose rows hang on bones of others last: a hem that hangs on a shroud follows the shroud of this tick. Two sheets that hang on each other are refused. Otherwise the order is the one given.
- **CLO-5.** All distances come from the rest pose of the skeleton. A scale of a bone at rest counts, one in a clip does not.
- **CLO-6.** `new` brings settings into their ranges, as JSP-13 does.

| Setting | Range | `cloak()` | Setting | Range | `cloak()` |
| --- | --- | --- | --- | --- | --- |
| `hertz` | 0 to 20 | 0.9, 0.4 | `back` | 0 to 32 | 0.04, 0.05 |
| `damping` | 0 to 60 | 2.5 | `bend` | 0 to 180 degrees | 25 |
| `gravity` | -200 to 200 | 5 | `fold` | 0 to 1 | 0.5 |
| `drag` | 0 to 1 | 0.8 | `give` | 1 to 4 | 1.05 |
| `wind` | 0 to 10 | 1 | `shear` | 1 to 4 | 1.1 |
| `radius` | 0 to 16 | 0.1 | `skip` | 0 to 1 | 0.6 |

The `cloak()` values are from the prototype, for a shroud of about 2.4 units. `steps` was 4, and the loose strips had 0.5 hertz. `radius` and `back` are lengths, so a model of another size needs its own.

## A tick

- **CLO-7.** The cloth is held in the space of the skeleton. A tick first takes the share `1 - drag` of the root's movement along with the points, their speeds and the last places of the colliders, and leaves `drag` of it for the cloth to feel.
- **CLO-8.** The goal of a point is where the incoming pose has it, seen from the row's parent as it is after the parent's own sheet was solved. Nothing is measured from the pose of the tick before.
- **CLO-9.** A tick is `steps` equal small steps. Each does, once and in this order: pins and colliders move a further part of their way in this tick; free points lose speed to `damping`, gain gravity and wind, move, and go toward their goal; ties; the back bound; colliders; new speeds from the way that each point went. There is no loop that ends when something is good enough.
- **CLO-10.** The pull to the goal is `s / (1 + s)` of the way with `s = (2 pi hertz / (tick_rate * steps))^2`, so no `hertz` makes it swing up. It goes from the first to the second value of `hertz` evenly down the row.
- **CLO-11.** Ties are solved in one fixed order: depth by depth, and in each depth row by row, first the bone's own length, then for each pair of neighbours the way across (`fold` to `give`), the two diagonals (at most `shear`) and the way to the row after the next (at least `skip`), then all bends. A pin does not move, two free points share the way equally. Rows of different lengths are tied as deep as the shorter one goes.
- **CLO-12.** `bend` is a least distance between two points with one between them, counted from the angle that the joint has at rest. It is a bound on the points and a joint can pass it when a collider pushes. The prototype had joints beyond 40 degrees in the arm sweep.
- **CLO-13.** A point gets at most `back` behind its goal against `out`. That is what keeps cloth out of the body without colliders there. It turns with the animated bone.
- **CLO-14.** No point goes faster than 24 units a second in the space of the skeleton.
- **CLO-15.** Wind is an input, as in JSP-44 and 45: a gust depends on `tick`, the number of the bone and the tick rate. A pin feels none.
- **CLO-16.** After a sheet is solved its bones are turned from the top down, each by the shortest turn that takes its end toward its point. Bones are only turned, so each keeps its length to the bit and what is drawn can be off the points by what the ties left (up to a tenth of a bone while a bar pushed the cloth out, from the prototype; not measured in ordinary movement). A bone gets no twist. A bone whose end is on its start keeps its rotation.

## Colliders

- **CLO-17.** The ways between points are kept out, along the rows and across them, as capsules of `radius`. The diagonals are not. A collider that shares no group with a sheet changes nothing, to the bit. Colliders on a cloth's own bones are refused.
- **CLO-18.** Colliders are swept. The state holds where each was at the end of the last tick, and in every small step it is at its part of the way. A way that was on one side of a collider and is now on the other, seen at the two points that are nearest now, goes back to the side that it came from. So a collider pushes cloth ahead of itself at any speed. (A cloth can still slip off over the end of a capsule or past its own hem, as it should.)
- **CLO-19.** If there is another number of colliders than in the tick before, none is swept in that tick. A game that adds and removes world colliders keeps a fixed list, or accepts one tick without a sweep.
- **CLO-20.** A way that starts at a pin inside a collider is kept only as far out as its pin is, less a sixteenth. Without this rule a strip that is pinned inside a sleeve is thrown from side to side for ever: the prototype did that until it had the rule.
- **CLO-21.** In a touch a point loses a sixteenth of its movement along the collider, as the collider moves, in each small step. It gets no other speed from it than the way it was pushed.

## Rest, saves and hashes

- **CLO-22.** The state is place and speed of each point (six `i32`, Q8.24 with the speed as units in a small step), two ends of each collider (six `i32`), the last `root` and whether it has started. That is 24 bytes a point and 24 a collider. All of it is saved as whole numbers and hashed with its counts. A run continued from a save has the hashes of one that went on. Ties, room for the solver and settings are not in it.
- **CLO-23.** If neither root, pins nor colliders moved, and no point would go further than 1/20,000 of a unit on any axis in the tick, all points keep their places to the bit and their speeds become 0. With a pose that does not move and no gusts a cloth gets there. A gust keeps it moving.
- **CLO-24.** A new state, and one after `reset`, starts at its goals without speed, and is then moved out of its colliders by the first tick. `teleport` takes the cloth along as it is.
- **CLO-25.** Whole numbers only, 64 bits, rounding stated in the code. No floats, no maps, no clock, no 128 bits in the solver, no threads.
- **CLO-26.** A damaged state (another number of points, any numbers) or damaged settings give a wrong pose, never a panic. A state with another number of points starts anew.
- **CLO-27.** After the first step of a state nothing allocates, as long as a tick does not bring more colliders than any before it. (The prototype does allocate.)
- **CLO-28.** `ClothRig3d` is settings: saved and hashed as in JSP-18. A game that uses no cloth has the poses, saves and hashes of before, and a model without cloth packs to the bytes of before.

## In files

The cloth is in the `.glb` as node extras, next to `limit`, `spring` and `collider`. Every joint of a row names its sheet and row. The first joint of a row can have `out`, the last a `tail`, and the first joint of row 0 the settings of the sheet:

```json
[
  {"name": "robe_00_a", "extras": {"linterna": {"cloth": {
    "sheet": "robe", "row": 0, "out": [0, 0, -1],
    "settings": {"closed": true, "hertz": [0.9, 0.4], "gravity": 5, "radius": 0.1, "groups": [1], "bend": 25}
  }}}},
  {"name": "robe_00_b", "extras": {"linterna": {"cloth": {"sheet": "robe", "row": 0, "tail": [0, -0.4, 0]}}}},
  {"name": "robe_01_a", "extras": {"linterna": {"cloth": {"sheet": "robe", "row": 1, "out": [0.2, 0, -0.98]}}}}
]
```

- **CLO-29.** Rows are numbered from 0 without a gap, in the order in which they lie side by side. The joints of a row must be one chain. Settings left out are those of `cloak()`, `groups` left out is none, `closed` left out is false. `tail` left out follows the rule of a spring's `tail`. Decimals, axes, unknown fields and mistakes are treated as in JSP-34. A joint with both `cloth` and `spring`, or `cloth` and `collider`, is an error. An older packer refuses a file with `cloth`, since it is a field that it does not know.
- **CLO-30.** Cloth goes into a chunk of its own, `CLTH`, version 1, and not into a third version of `JNTR`: a reader that knows only `JNTR` 1 and 2 refuses a third and would lose limits and springs with it, while it skips a chunk that it does not know. `sim_fingerprint` covers the chunk if there is one. It is written only for a model with cloth.

Little-endian. Lengths and shares are Q16.16, angles are parts of 2^32 of a turn, directions are in the engine's axes. The length must be exactly `16 + 72 * sheets + 32 * rows`, checked before memory is reserved.

| Offset | Type | Head | Offset | Type | A row, 32 bytes, by sheet and then in order |
| --- | --- | --- | --- | --- | --- |
| 0 | `u16` | version, 1 | 0 | `u16` | sheet |
| 2 | `u16` | steps, 1 to 8 | 2 | `u16` | first joint |
| 4 | `u32` | joints of the first skin | 4 | `u16` | last joint |
| 8 | `u32` | sheets | 6 | `u16` | 0 |
| 12 | `u32` | rows | 8 | 3 `i32` | tail |
| | | | 20 | 3 `i32` | out |

| Offset | Type | A sheet, 72 bytes |
| --- | --- | --- |
| 0 | `u32` | 1 if closed, else 0 |
| 4 | `u32` | how many rows |
| 8 | 2 `i32` | hertz |
| 16 | 5 `i32` | damping, gravity, drag, wind, radius |
| 36 | `u32` | groups |
| 40 | 2 `i32` | back |
| 48 | `u32` | bend |
| 52 | 4 `i32` | fold, give, shear, skip |
| 68 | `u32` | 0 |

The joints between the first and the last of a row are found by going up from the last. `steps` is one number for the model: `steps` in the settings, and the largest where sheets differ. Colliders stay in `JNTR`.

## What a modelling tool has to make

For Arcilla that is mostly what it makes for spring rows today: bones in rows, weights across neighbouring rows, colliders on arms and legs. New are the number of the sheet and the row, whether the ring closes, and `out`. It makes no particles, pins or constraints: they follow from the rows. Three things matter more than before. Rows of a sheet should have the same number of bones at about the same heights, since points of the same depth are tied. Rows should be straight, since `bend` counts from rest and the study's jagged rows bent up to 55 degrees at rest. Strips and sleeves that wear a limb should be sheets of one row.

## Platforms

The solver ends in a pose, so the renderer, its shaders, WebGL2 and the phones have nothing new to do. The limit of 64 bones in a mesh stays, and a large cloth is several meshes as today. The cost is processor time: 0.27 ms a tick on an M4 Pro for 356 points in the prototype. No phone was measured. For a very small handheld without fast 64-bit products a game uses fewer rows and 2 steps, or leaves the cloth to the animation by not calling `step`. That is a choice of the game's settings and not of the platform, or two players would not agree.

## Conformance tests

| Test file | Holds |
| --- | --- |
| `skel3d/tests/cloth_settings.rs` | CLO-1 to 6, 28: every refusal, caps, ranges, order of sheets, saved and hashed, the hashes of before without cloth |
| `skel3d/tests/cloth_ties.rs` | CLO-9 to 12, 14: a hanging sheet keeps its lengths, neighbours stay together under a sideways push where loose rows do not, order, no swinging up at 20 hertz |
| `skel3d/tests/cloth_on_bones.rs` | CLO-7, 8, 16: glide, stop and turn with `drag` 0 and 1, a hem on a sheet, bone lengths to the bit, a pinned hash |
| `skel3d/tests/cloth_rest.rs` | CLO-22 to 24, 26: at rest to the bit, saves in mid-swing, reset, teleport, damaged states |
| `skel3d/tests/cloth_wind_and_back.rs` | CLO-13, 15: the back bound under wind from the front, gusts by tick and bone |
| `skel3d/tests/cloth_colliders.rs` | CLO-17 to 19: a bar pushed out at 1 to 100 units a second with none of the rows left behind, between rows, groups, a world collider, a changed list |
| `skel3d/tests/cloth_collider_rest.rs` | CLO-20, 21: a strip pinned inside a capsule comes to rest, friction on a moving arm, 100 random sets at rest |
| `skel3d/tests/cloth_extremes.rs` | CLO-3, 25 to 27: 10,000 ticks of extreme settings and places without a panic in a build with overflow checks, no allocation after the first step |
| `assets3d/tests/cloth_chunk.rs` | CLO-30: the bytes above, round trip, damaged chunks, a pack without cloth unchanged |
| `assets3d/tests/cloth_extras.rs` | CLO-29: the example above, defaults, models that face each way, mistakes |
| `devtools/tests/models3d_cloth.rs` | CLO-30: rows follow their joints into a pack, fingerprints, a broken one stops the pack |
| `skel3d/tests/cloth_from_a_model.rs` | `from_rules` is the same as `new`, another skeleton |

Pinned hashes are checked in a debug and a release build.

## Steps

Each is one commit under 300 changed lines of engine source, with the test that proves it. The sizes are guesses from the prototype, whose solver and bone part are 181 and 231 long lines.

| Step | What | About | Proved by |
| --- | --- | --- | --- |
| 1 | Settings: types, refusals, ranges, order of sheets, hash | 250 | `cloth_settings` |
| 2 | The solver without bones: points, pull, damping, gravity, ties | 270 | `cloth_ties` |
| 3 | On a pose: goals, root and `drag`, turning the bones | 280 | `cloth_on_bones` |
| 4 | Rest, saves, reset, teleport, damaged states | 150 | `cloth_rest` |
| 5 | Wind and the back bound | 120 | `cloth_wind_and_back` |
| 6 | Colliders, swept, with the crossing test | 290 | `cloth_colliders` |
| 7 | Pins inside colliders, friction, the reach, room kept between ticks | 180 | `cloth_collider_rest`, `cloth_extremes` |
| 8 | What it costs, measured (a bench, no source) | 0 | a table in `docs/LOG.md` |
| 9 | The chunk, written and read | 270 | `cloth_chunk` |
| 10 | The extras | 260 | `cloth_extras` |
| 11 | The packer and the fingerprint | 80 | `models3d_cloth` |
| 12 | From a file to a game | 100 | `cloth_from_a_model` |
| 13 | Docs: the format page, the page on models and animation, changelog | 0 | the docs build |

1 to 8 are one lane, one after another. 9 to 11 need only step 1 and can be a second lane beside it. 12 and 13 need both. Before step 9 the study's shroud should be run again with the engine's solver: if its pictures are not at least as good as the prototype's, the contract is wrong and is changed first.
