# Cloth contract (CLO)

2026-12-31. A coat, a shroud, a skirt or a sheet of hair on a skinned character. Today such a thing is rows of spring bones (JSP), and each row swings by itself: neighbours drift apart, arms pass between them, and a fast arm goes through without a touch. Here the ends of the same bones are points of one sheet that is solved together, in fixed point, inside the tick, and the bones are turned to the points. The mesh, its weights and the renderer stay as they are. The measurements behind this choice are in `2026-12-31-cloth-study.md`.

Steps 1 to 8 are implemented on `feat/cloth-solver` and steps 9a to 9c on `feat/cloth-swing`, and steps 10 to 15 on `feat/cloth-files`. The last four sections say what changed after a first review, after the implementation of steps 1 to 8, after step 9 and after steps 10 to 15. The report of step 9 is `2026-12-31-cloth-step9.md`. "The prototype" is the one of that study. Numbers marked "from the prototype" were measured there, the others are decisions.

Outside this contract: cloth against cloth or against itself, tearing, cloth that pushes back on what it touches, a mesh whose own points are solved, and the triangles of the drawn mesh (only the ways between the points are kept out of colliders). Spring bones stay, and stay the right tool for a finger, a chain, a plait or a loose strip.

## Order in a tick

1. `Skeleton3d::step`, `evaluate`, inverse kinematics.
2. `SpringRig3d::step_in` and joint limits, as in the JSP contract.
3. `ClothRig3d::step`. It reads the pose that steps 1 and 2 made, and turns only the bones of its rows.
4. `Skeleton3d::set_pose_override`.

Colliders on the character are therefore where springs and limits left them, not where the animation had them as in JSP-39. Nothing runs unless it is called.

A spring on a bone below a cloth bone, a tassel on a hem, is stepped before the cloth. It is carried by the cloth, but it never feels the cloth move, so it does not lag behind it. JSP-9 promises that only among springs. A strip or tassel that should feel the cloth is a sheet of one row that hangs on it (CLO-4). A bone that is in a cloth and also has a spring is turned by both, and the cloth has the last word: `refuse_springs` finds that mistake for rigs made in code, and CLO-29 for files.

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
    damping: Fx,        // how fast it loses speed, per second: a rate and not a share
    gravity: Fx,        // units per second squared
    drag: Fx,           // how much of the movement of the whole character it feels, 0 to 1
    wind: Fx,
    radius: Fx,         // how thick it is to colliders
    groups: u32,        // the groups of colliders that push it
    back: [Fx; 2],      // how far behind the animation it gets, at the top and for each point further down
    bend: Angle,        // how much more a joint bends than it does at rest
    swing: Angle,       // how far each bone swings from where the animation has it, half a turn for no bound
    fold: Fx, give: Fx, // neighbours stay between these two times their distance at rest
    shear: Fx,          // the most that a diagonal gets, times its length at rest
}
impl ClothFeel3d { fn cloak() -> Self; fn strip() -> Self; }  // the values of CLO-6
struct ClothRig3d { /* settings */ }
impl ClothRig3d {
    fn new(rig: &SkeletonData3d, tick_rate: u32, sheets: Vec<ClothSheet3d>) -> Result<Self, Skel3dError>;
    fn with_colliders(self, rig: &SkeletonData3d, colliders: Vec<SpringCollider3d>) -> Result<Self, Skel3dError>;
    fn from_rules(rig: &SkeletonData3d, tick_rate: u32, cloth: &ClothRules3d, body: &BodyRules3d) -> Result<Self, Skel3dError>;
    fn pins_in_colliders(&self, rig: &SkeletonData3d) -> Vec<(Bone3dId, Bone3dId)>;   // CLO-36
    fn refuse_springs(&self, springs: &SpringRig3d) -> Result<(), Skel3dError>;   // a bone that is in both
    fn step(&self, state: &mut ClothState3d, root: Pose3d, pose: &mut Pose3dEval, world: ClothWorld3d);
    fn hash_into(&self, h: &mut StateHasher);
}
struct ClothWorld3d<'a> { wind: Wind3d, colliders: &'a [ClothCollider3d] }   // Default has none
struct ClothCollider3d { key: u64, shape: WorldCollider3d }                    // the key says which one it is from tick to tick
struct ClothState3d { /* CLO-22 */ }
impl ClothState3d { fn new() -> Self; fn reset(&mut self); fn teleport(&mut self, root: Pose3d); fn hash_into(&self, h: &mut StateHasher); }
```

`SpringCollider3d`, `WorldCollider3d` and `Wind3d` are those of the JSP contract, unchanged. A colliders list of a model serves springs and cloth alike.

## Sheets and settings

- **CLO-1.** A row's points are the start of its first bone, which is a pin, and the end of every bone. A bone ends where the next one starts, and the last at `tail`. A pin goes where the pose has it and is never moved by the solver.
- **CLO-2.** `new` refuses with `Skel3dError::BadJoint` a bone that is not there, that is in two rows or twice in one, or that is not the child of the bone before it in its row, a bone without a length, a sheet without rows, a closed sheet with fewer than three rows, a row without bones, an `out` without a length, a row that hangs on a bone of its own sheet, and more than the caps of CLO-3. A sheet of one row is allowed: a sleeve strip or a ribbon. Rows of one sheet may have different lengths. The first bones may have different parents.
- **CLO-3.** Caps for a rig: 1,024 points, 128 sheets (every loose strip is one), 16 bones in a row. `tick_rate` is brought to 1 to 1,000, as for springs. In the space of the skeleton a point is never more than 32 units from the root on an axis, a sheet is at most 4 units thick, and a collider's radius counts as at most 16. Every new place of a point is brought into that box at once, axis by axis, after each stage of CLO-9, and what gravity and wind add in a small step is at most 32 units on an axis. Colliders are treated by CLO-31, not axis by axis. So two places that are subtracted are at most 92 units apart on an axis (32 for the point, 60 for the collider), and the sum of three squares is `3 * (92 * 2^24)^2`, about 2^62.6, which fits in 63 bits. `reach` is at most 20 units and `4 * reach * reach` about 2^58.6.
- **CLO-4.** Sheets are solved one after another. A sheet whose rows hang on bones of another comes after it: a hem that hangs on a shroud follows the shroud of this tick. "Hangs on" means that a bone of the other sheet is anywhere above the row's first bone. Sheets that hang on each other, directly or by way of others, are refused, and so is a row that hangs on its own sheet (CLO-2), since its goal would need its own result. Otherwise the order is the one given.
- **CLO-5.** All distances come from the rest pose of the skeleton. A scale of a bone at rest counts, one in a clip does not.
- **CLO-6.** `new` brings settings into their ranges, as JSP-13 does.

| Setting | Range | `cloak()` | Setting | Range | `cloak()` |
| --- | --- | --- | --- | --- | --- |
| `hertz` | 0 to 20 | 0.9, 0.4 | `back` | 0 to 32 | 0.04, 0.05 |
| `damping` | 0 to 60 a second | 2.5 | `bend` | 0 to 180 degrees | 25 |
| `gravity` | -200 to 200 | 9.8 | `swing` | 0 to 180 degrees | 90 |
| `drag` | 0 to 1 | 0.8 | `fold` | 0 to 1 | 0.5 |
| `wind` | 0 to 10 | 1 | `give` | 1 to 4 | 1.05 |
| `radius` | 0 to 4 | 0.02 | `shear` | 1 to 4 | 1.1 |

`cloak()` is for a coat or a cloak on a character of about 1.8 units. `strip()` is for a loose strip, a sheet of one row: `hertz` 2 and 2, `drag` 0.4, `gravity` 10, and everything else as `cloak()`. With the values of a cloak, strips stood out sideways in the study.

- **CLO-35.** `radius` and `back` are lengths and scale with the character. A coat with the values above that was made at half the size, or at four times, only behaved the same with both of them scaled too. So a preset is right for one size, and code for another size sets the two itself. `gravity` and wind are scaled only if the movement should look the same: a giant that should look heavy keeps them. The other settings need no scaling. A file has no defaults for the two (CLO-29).

  `back` also depends on what presses on the cloth. Where the body has no colliders, `back` alone keeps the cloth out of it, and it has to be small. Where limbs press the cloth inward, a small `back` pushes it out again and the cloth folds between the two into a hard panel. A shroud that floats round the arms hung flat with 0.2 and 0.1. A coat over legs wants the narrow 0.04 and 0.05: with the wide one it turns inside out more easily, and the bound of CLO-34 does not always bring it back.

  There is no kind of sheet for sleeves. The rows of a sleeve hang well as sheets of one row, and tied into a sheet they were worse.

## A tick

- **CLO-7.** The cloth is held in the space of the skeleton. A tick first takes the share `1 - drag` of the root's movement along with the points, their speeds and the last places of the colliders, and leaves `drag` of it for the cloth to feel.
- **CLO-8.** The goal of a point is where the incoming pose has it, seen from the row's parent as it is after the parent's own sheet was solved. Nothing is measured from the pose of the tick before.
- **CLO-9.** A tick is 4 equal small steps, for every rig. Each does the stages of the listing below once and in that order. There is no loop that ends when something is good enough.
- **CLO-10.** The pull to the goal is `s / (1 + s)` of the way with `s = (2 pi hertz / (tick_rate * 4))^2`, so no `hertz` makes it swing up. It goes from the first to the second value of `hertz` evenly down the row. Speed is kept by the factor `max(0, 1 - damping / (tick_rate * 4))`. Both factors are worked out in `new`, where 128 bits are allowed: at 20 hertz and fewer than about 11 ticks a second `s` does not fit into 63 bits on the way.
- **CLO-11.** Ties, ways and contacts are taken in the order of this listing. Rows are in the order given. In a closed sheet the last row is also beside the first, and that pair comes last. `P(r, k)` is point `k` of row `r`, and `P(r, 0)` is its pin. A pin does not move, two free points share the way equally. Rows of different lengths are tied as deep as the shorter one goes.

  ```text
  for each sheet, in the order of CLO-4:
    goals and pins from the pose, as it is after the sheets before (CLO-8)
    pairs = [(way, collider) whose boxes meet], ways outer, colliders inner           (CLO-32)
    4 times:
      1. for each point: a pin goes to its part of the way in this tick,
         a free one: speed *= keep; speed += gravity + wind; place += speed; place += (goal - place) * pull
      2. for k in 0 .. deepest row:
           for each row r with a bone k:             length  P(r,k)   P(r,k+1)    exactly as at rest
           for each two neighbours r, q, both with k:  across  P(r,k+1) P(q,k+1)    fold to give
                                                     diagonal P(r,k)   P(q,k+1)    at most shear
                                                     diagonal P(q,k)   P(r,k+1)    at most shear
         for k in 1 .. deepest row:
           for each row r with a bone k:             bend    P(r,k-1) P(r,k+1)    at least (CLO-12)
      3. for each point, row by row from the top down: the swing bound (CLO-34)
         then for each point: the back bound (CLO-13)
      4. for each pair, in the order of the list: contact (CLO-18)
      5. for each point: speed = place - place before 1, at most 24 units a second (CLO-14), a pin too
    at rest or not (CLO-23), then the bones (CLO-16)
  ```

  The ways of a sheet are its `length` and `across` ties, in the order in which stage 2 has them. Colliders are first those of the rig in the order given to `with_colliders`, then those of the world in rising order of their keys. Two points of a tie that are in the same place, and that have to be apart, go apart along the X axis of the skeleton, the first toward minus and the second toward plus.
- **CLO-12.** `bend` is a least distance between two points with one between them, counted from the angle that the joint has at rest. It is a bound on the points and a joint can pass it when a collider pushes. The prototype had joints beyond 40 degrees in the arm sweep.
- **CLO-13.** A point gets at most `back` behind its goal against `out`. That is what keeps cloth out of the body without colliders there. `out` is given once for a row, in the axes of its first bone at rest. `new` turns it into the axes of every bone of the row by their rotations at rest. For the point at the end of bone `k` it is then turned by bone `k` as its goal has it (CLO-8), so it follows the animated bone and not the solved one. The bound is the first value of `back` plus `k + 1` times the second.
- **CLO-34.** The swing bound is for each bone and not for a row as a whole. `d` is the way from point `k` to point `k + 1` of a row as the solver has them, and `g` the way between their goals (CLO-8), which stays the same for the whole tick. If the angle between `d` and `g` is over `swing`, point `k + 1` goes a quarter of the way to the place that has the same distance from point `k`, lies at exactly `swing` from `g`, and is nearest: in the plane of `d` and `g`, on the side of `d`. Point `k` does not move for it. Rows are taken from the top down, so a bone is measured from where its start has just been put.

  - If `d` points straight against `g`, so that its part square to `g` is under a 64th of its length, the side is that of `out` (CLO-13), and if `out` runs along `g`, some fixed direction square to `g`. A bone whose goals are in one place has no bound in that tick.
  - A `swing` of 180 degrees is no bound and costs nothing. The setting is in the hash and in saves of the rig. The state gets nothing new.
  - It comes after the ties and before `back` and the colliders. So `back` holds as before, and a bone that `back` moved can be a little over the bound. A collider has the last word: while a leg holds the cloth up, the bones stay as far up as the leg has them. The ties see the moved points in the next small step.
  - It is a quarter and not all of the way because of the colliders. All of the way pulls the cloth so deep into a raised leg in one small step that the contact loses it. After a tick without a collider about a third of what was too far is left.

  What it is for: a closed ring can lie still with its hem down or with its hem up, and no other rule prefers the first. With no bone more than 90 degrees from the animation there is no second way.

  What it holds, measured with the coat of step 9 (16 rows of 4 bones, `cloak()`): no row is above the waist after the run, and none 350 ticks after a leg was kicked up by 60 to 169 degrees, about every 3 degrees and at two speeds, 76 kicks in all. Without the bound 32 of the 76 left rows up. It does not keep every leg covered. Beyond 90 degrees a kick can go through the cloth, and in 27 of the 76 a point of the coat was in a leg at the end, against 9 without the bound, where the coat was often over the chest instead. At 90 and 120 degrees none was; at 150 degrees one was. **With a wide `back` of 0.2 and 0.1 the bound is not enough**: of the kicks of 60 to 90 degrees 2 of 22 left rows up, and of those of 91 to 120 degrees 10 of 20. With `cloak()`, bounds of 60, 75, 100, 110 and 120 degrees left no rows up either, in 23 kicks each, and 135 did in 5 of them.

  Tried and left out: the angle of a point as seen from its pin, which left rows up more often; all or half of the way, the same; always coming back on the side of `out`, which saved the wide `back` too, but would throw a strip that the wind holds sideways at the bound outward again and again.
- **CLO-14.** No point goes faster than 24 units a second in the space of the skeleton. A pin has a speed by the same stage 5, though it goes where the pose has it at any speed. It is saved and hashed, and used only for the boxes of CLO-32.
- **CLO-15.** Wind is an input, as in JSP-44 and 45: a gust depends on `tick`, the number of the bone and the tick rate. A pin feels none.
- **CLO-16.** After a sheet is solved its bones are turned from the top down, each by the shortest turn that takes its end toward its point. Bones are only turned, so each keeps its length to the bit and what is drawn can be off the points by what the ties left (up to a tenth of a bone while a bar pushed the cloth out, from the prototype; not measured in ordinary movement). A bone gets no twist. A bone whose end is on its start keeps its rotation.

## Colliders

- **CLO-17.** The ways between points are kept out, along the rows and across them, as capsules of `radius`. The diagonals are not. For each sheet a collider that shares no group with it is taken out before anything else, and one that no sheet shares a group with never gets into the state: neither changes a bit of the sheet, its rest, the state or the hash. `with_colliders` refuses a collider on a bone of a row or below one, since it would be where the animation has that bone. It does so whatever groups that collider has.
- **CLO-18.** In a small step a collider is at its part of the way from its last place to its place now. `reach` is the radius of the collider and that of the sheet together. For a pair, the two points that are nearest to each other at the end of the small step are found, one on the way and one on the middle line of the collider. `g` is the step from the second to the first. `f` is the same step for the same two points (the same shares of both lengths) a small step before, with the way and the collider where they were then.

  1. If |g| is 2 * reach or more, nothing happens. This is the limit of the test: what has got further past than that in one small step is lost.
  2. It has crossed if g and f point to opposite sides, g . f < 0.
  3. If it has not crossed and |g| is reach or more, nothing happens.
  4. If it has crossed, the way moves by reach + |g| against g, else by reach - |g| along g.

  If `|g|` is under 2^-20 of a unit the way goes by `reach` along a direction found so: use the part of `f` that is square to the way and to the collider's middle line; if that has no length, `out` of the second point, then X. A part under 2^-20 of a unit has no length here, since it can be what was rounded off. If the way and the middle line are side by side (the sine of the angle between them is under 2^-15 on every axis), or the collider is a sphere, the part is only square to the way. The move is shared between the ends `a` and `b` of a way that is touched at the share `t` of its length: they move by `w / max(1/4, wa^2 + wb^2)` of it with `wa = 1 - t` and `wb = t`, and 0 for a pin.

  What this holds, measured with the prototype at 60 ticks a second (table in the study): a bar with a `reach` of 0.175, pushed 1 unit out through the front at full speed, went through none of the rows of the closed ring at 6, 24 and 36 units a second, which is up to 0.15 units a small step. It went through 11 and 9 of 28 rows at 60 and 100. **Loose strips are worse: from 24 on some of those that the bar meets are lost.** The margin is thin: with the parts that are now left out, a ring of twice the rows lost 2 of 56 at 24, and none without them. Pushed 3 units out, more than the cloth can follow, it went through rows at every speed. More small steps did not mend it. So the promise is a closed or wide sheet, 36 units a second at 60 ticks, and a push that the cloth has the length to follow. Nothing is promised beyond that, and other tick rates were not measured. A cloth can always slip off past its hem or over the end of a capsule, as it should.
- **CLO-19.** The rig's own colliders are always swept, whatever happens to those of the world. A world collider is swept from the place that the state has for its `key`. A key that was not there in the tick before is not swept in its first tick, and a key that is gone is forgotten. For rest (CLO-23) a key that is new counts as one that did not move. The order of the list does not matter. If a key is given twice, the first of the two in the list is swept and the other is left out of the tick. A key is the game's: an entity's number will do. A collider that moved more than 8 units on an axis in one tick, at either end and after CLO-7, is not swept in it.
- **CLO-20.** A way with a pin that is inside a collider is kept only fifteen sixteenths as far out as its pin is, in place of `reach`. Without this rule a strip that is pinned inside a sleeve is thrown from side to side for ever: the prototype did that until it had the rule. What it holds: a strip on any one capsule comes to rest; a sheet that is squeezed, or whose pins are held, may tremble (rates under CLO-23).
- **CLO-21.** A contact moves places, and stage 5 makes the speed from the way that a point went. A collider gives no other speed, and there is no friction (see "Not in the first version").
- **CLO-36.** A pin that is, at rest, inside a collider widened by the sheet's `radius` is allowed and a mistake as a rule: the coats that failed worst in step 9 had all pins in the thighs. `pins_in_colliders` lists such pins, each as the first bone of its row and the bone of the collider, by sheets, rows and colliders in the order of the rig. It only looks at the rig's own colliders that share a group with the sheet. A pin that only touches is not inside. The packer calls the same rule and warns, with the names of both nodes. It does not refuse, since a strip that starts inside a sleeve is meant to (CLO-20).
- **CLO-31.** A collider reaches far, but only the part of it near the cloth is used. The middle line, as it is now and as it was, is cut to the part that lies in a box of 32 units and `reach` round the root: along the line, by the same two shares of its length for both places, the smallest stretch that holds what is inside at either time. It is never bent by moving its ends axis by axis. If no part of it is inside at either time the collider is left out of the tick, though its place is kept for the next. Together with the 8 units of CLO-19 no used end is further than 60 units away on an axis. `with_colliders` refuses a collider of the rig with a radius of 0 or less, as springs do. One of the world pushes nothing, but its place is kept.
- **CLO-32.** Pairs are found once in a tick: the box round a way and where its speed would take it in the tick, widened by the sheet's `radius` and 1/16 of a unit, against the box round the collider's two places, widened by its radius. (In the prototype testing every pair gave the same number of lost rows up to 36 units a second.)

## Rest, saves and hashes

- **CLO-22.** The state is, for each point, its place and speed (six `i32`, Q8.24, the speed as units in a small step); for each collider of the rig its two ends (six `i32`, Q16.16, in the space of the skeleton, as they are before CLO-31); for each world collider that shares a group with a sheet its key (`u64`) and the same six, in rising order of the keys; the last `root`; and whether it has started. That is 24 bytes a point, 24 a collider of the rig and 32 a world collider. All of it is saved as whole numbers and hashed with its counts. A run continued from a save has the hashes of one that went on. Ties, room for the solver and settings are not in it.
- **CLO-23.** Rest is decided for each sheet. If the root and the sheet's pins did not move, no collider that is in one of its pairs moved, and no point would go further in the tick than `(60 / tick_rate)^2 / 20,000` of a unit on any axis, all its points keep their places to the bit and their speeds become 0. (839 of 2^-24 at 60 ticks a second, 210 at 120, never under 1.) The square makes it the same acceleration at every tick rate. A free point that is pulled at 0.4 hertz can then stop up to 0.046 units from where it would end, at any rate: about a fiftieth of the study's shroud. A bound five times finer did not come to rest in 3,000 ticks in the prototype. With a pose that does not move and no gusts a cloth gets there. A gust keeps it moving. Among colliders that is only so for a strip: a strip on any one capsule comes to rest; a sheet that is squeezed, or whose pins are held, may tremble. Measured with random capsules and 3,000 ticks for each set: a strip of four bones on one capsule came to rest in 1,000 of 1,000 sets, and a sheet of three rows of three bones did not in 9 of 1,000 sets with one capsule and in 39 of 1,000 with three. The test asks for rest in all of 100 sets of the strip, and lets at most 8 of 100 sets of the sheet with three capsules go on.
- **CLO-24.** A new state, and one after `reset`, starts at its goals without speed, and its first tick sweeps no collider: it is moved out of where they are now. `teleport` takes the new root without its movement, keeps places and speeds as the cloth has them, keeps the last places of the rig's own colliders, which are seen from the character and stay true, and forgets those of the world, so none of the world is swept in the next tick. Without that a post that the character left 20 units behind would be drawn through the cloth.
- **CLO-25.** Whole numbers only, 64 bits in a tick and up to 128 in `new`, rounding stated in the code. The 64 bits are for the code of the cloth itself: the rotations and transforms of `fixed` that it calls use 128 bits inside. No floats, no maps, no clock, no threads.
- **CLO-26.** A damaged state (another number of points or colliders, any numbers) or damaged settings give a wrong pose, never a panic. A state with another number of points or of the rig's colliders starts anew. Before they are used, loaded places are brought into the box of CLO-3 and loaded speeds under the bound of CLO-14, loaded keys that are not in rising order are forgotten, and loaded settings go through the ranges of CLO-6.
- **CLO-27.** After the first step of a state nothing allocates, as long as a tick does not bring more colliders than any before it. (The prototype does allocate.)
- **CLO-28.** `ClothRig3d` is settings: saved and hashed as in JSP-18. A game that uses no cloth has the poses, saves and hashes of before, and a model without cloth packs to the bytes of before.

## In files

The cloth is in the `.glb` as node extras, next to `limit`, `spring` and `collider`. Every joint of a row names its sheet and row. The first joint of a row has its `out`, the last can have a `tail`, and the first joint of row 0 has the settings of the sheet. This is a part of a file, with two of the ring's rows:

```json
[
  {"name": "robe_00_a", "extras": {"linterna": {"cloth": {
    "sheet": "robe", "row": 0, "out": [0, 0, -1],
    "settings": {"closed": true, "radius": 0.02, "back": [0.04, 0.05], "groups": [1], "bend": 25, "swing": 90}
  }}}},
  {"name": "robe_00_b", "extras": {"linterna": {"cloth": {"sheet": "robe", "row": 0, "tail": [0, -0.4, 0]}}}},
  {"name": "robe_01_a", "extras": {"linterna": {"cloth": {"sheet": "robe", "row": 1, "out": [0.2, 0, -0.98]}}}}
]
```

- **CLO-29.** Rows are numbered from 0 without a gap, in the order in which they lie side by side. The joints of a row must be one chain. `out` is required on the first joint of every row, must have a length, and is an error on any other joint. `settings` is required on the first joint of row 0 and an error on any other, and in it `radius` and `back` are required: they are lengths of this model, and no default is right for all sizes (CLO-35). The other settings left out are those of `cloak()`, so `swing` left out is 90 degrees, and 180 turns the bound off. A strip says its `hertz`, `drag` and `gravity` itself, since no field names a preset. `groups` left out is none, `closed` left out is false. `tail` stands on the last joint of a row and on no other. Left out or zero it follows the rule of a spring's `tail`. Decimals, axes, unknown fields inside `cloth` and mistakes are treated as in JSP-34. What `new` refuses (CLO-2 to 4, with the caps) is refused when the model is packed, with an error that names the node. A pin inside a collider is a warning (CLO-36). A joint with both `cloth` and `spring`, or `cloth` and `collider`, is an error. `cloth` with `limit` is allowed, and so is a word as the `collider`, which is for physics. A bone of a row without a length, and a collider on a joint that the cloth moves, stop the pack too, since no game could make a rig of such a model.

  **An older packer drops cloth without a word.** `GlbLinternaExtras` does not refuse unknown fields, so a packer from before this contract reads the file, makes a pack without `CLTH` and says nothing. The character then moves by its animation alone. The format page has to say so, and a game that needs its cloth checks that `ClothRules3d::decode(blob)?` is not empty.
- **CLO-30.** Cloth goes into a chunk of its own, `CLTH`, version 1, and not into a third version of `JNTR`: a reader that knows only `JNTR` 1 and 2 refuses a third and would lose limits and springs with it, while it skips a chunk that it does not know. Sheets are numbered in the order of the bytes of their names in UTF-8, whatever order the nodes have, and rows by sheet and then by their number, so one model gives one pack and one fingerprint. The names are not in the chunk. `sim_fingerprint` covers the chunk if there is one. It is written only for a model with cloth, and a chunk without sheets is refused. A `tail` that is missing or zero is stored as 0, and `from_rules` works it out from the skeleton. The chunk does not say how many joints a row has, so its reader and writer check for at most 512 rows, which is the most that 1,024 points allow. The exact cap of 1,024 points is checked when the model is packed and again when the rig is built.
- **CLO-33.** `from_rules` takes the colliders of the model from its `BodyRules3d`, where they stay, and gives what `new` and `with_colliders` would. Rules that were made for another number of joints are refused with `Skel3dError::RulesOfAnother`. The bytes of `JNTR` and the signatures that read and write it do not change: cloth is written by functions of its own, `encode_l3d2_with_cloth` and `cook_model_with_cloth`, and those from before call them without any.

Little-endian. Lengths and shares are Q16.16, angles are parts of 2^32 of a turn, directions are in the engine's axes. The length must be exactly `16 + 68 * sheets + 32 * rows`, checked before memory is reserved.

| Offset | Type | Head | Offset | Type | A row, 32 bytes, by sheet and then in order |
| --- | --- | --- | --- | --- | --- |
| 0 | `u16` | version, 1 | 0 | `u16` | sheet |
| 2 | `u16` | 0 | 2 | `u16` | first joint |
| 4 | `u32` | joints of the first skin | 4 | `u16` | last joint |
| 8 | `u32` | sheets | 6 | `u16` | 0 |
| 12 | `u32` | rows | 8 | 3 `i32` | tail, 0 if the skeleton says it |
| | | | 20 | 3 `i32` | out |

| Offset | Type | A sheet, 68 bytes |
| --- | --- | --- |
| 0 | `u32` | 1 if closed, else 0 |
| 4 | `u32` | how many rows |
| 8 | 2 `i32` | hertz |
| 16 | 5 `i32` | damping, gravity, drag, wind, radius |
| 36 | `u32` | groups |
| 40 | 2 `i32` | back |
| 48 | 2 `u32` | bend, swing |
| 56 | 3 `i32` | fold, give, shear |

A sheet of 64 bytes was full, so `swing` made it 68. It is a full angle next to `bend`, and not two bytes squeezed into the space left in a row, because it is a setting of the sheet. No file was ever written with the shorter record, so this is version 1. The joints between the first and the last of a row are found by going up from the last. Colliders stay in `JNTR`.

## What a modelling tool has to make

For Arcilla that is mostly what it makes for spring rows today: bones in rows, weights across neighbouring rows, colliders on arms and legs. New are the number of the sheet and the row, whether the ring closes, and `out` for each row. It makes no particles, pins or constraints: they follow from the rows. Three things matter more than before. Rows of a sheet should have the same number of bones at about the same heights, since points of the same depth are tied. Rows should be straight, since `bend` counts from rest and the study's jagged rows bent up to 55 degrees at rest. Strips and sleeves that wear a limb should be sheets of one row.

## Platforms

The solver ends in a pose, so the renderer, its shaders, WebGL2 and the phones have nothing new to do. The limit of 64 bones in a mesh stays, and a large cloth is several meshes as today. The cost is processor time: 0.27 ms a tick on an M4 Pro for 356 points in the prototype. The engine takes 0.25 ms in the glide and in the sweep, measured next to 0.27 and 0.28 for the prototype on a busy machine. No phone was measured. For a very small handheld without fast 64-bit products a game uses fewer rows, or leaves the cloth to the animation by not calling `step`. That is a choice of the game's settings and not of the platform, or two players would not agree.

## Not in the first version

The prototype had `skip`, friction and rows with their own `hertz`. Each was left out in a run of its own, and all three together in another. None of them earned its place in this scene. The study has the numbers.

- **Ties between every second row** (`skip`). Kinks, points in the arms and lost rows stayed the same within the noise of the scene.
- **Friction.** Without it 237 in place of 230 points were in the arms in the sweep, and 267 in place of 271 in the glide.
- **Another number of small steps**, for a rig or a sheet. 8 cost a quarter more and changed little, and neither 8 nor 16 kept a faster bar out.
- **A little more or less `hertz` in each row.** The prototype had 0.9 to 1.1 times, so that the cloth would not swing as one bell. With the rows tied together the pictures and the numbers are the same without it.
- **Turning a bone about its length** to lie as its neighbours do. It stretched the mesh more.

A later version can add any of them. In a file each needs a second version of `CLTH`.

## Conformance tests

A test file is written against the step that it belongs to. On the commit before that step it does not compile, or an assertion fails within its first 3,000 ticks. No test waits for something to happen without a bound. New files in `devtools/tests` have to be listed in `tests/suite/main.rs`, or they never run.

| Test file | Holds |
| --- | --- |
| `skel3d/tests/cloth_settings.rs` | CLO-1 to 6, 28: every refusal (closed with two rows, a row on its own sheet, sheets in a circle), caps, ranges, order of sheets, `refuse_springs`, saved and hashed, the hashes of before without cloth |
| `skel3d/tests/cloth_ties.rs` | CLO-9 to 12, 14: a hanging sheet keeps its lengths, neighbours stay together under a sideways push where loose rows do not, the order of the listing, two points in one place, no swinging up at 20 hertz and no turned speed at `damping` 60, at 1, 30, 60 and 1,000 ticks a second |
| `skel3d/tests/cloth_on_bones.rs` | CLO-7, 8, 16: glide, stop and turn with `drag` 0 and 1, a hem on a sheet, a spring below a cloth bone is carried, bone lengths to the bit |
| `skel3d/tests/cloth_rest.rs` | CLO-22 to 24, 26: at rest to the bit, the same resting place at 60 and 120 ticks a second within 0.05 units, one sheet at rest beside one that swings, saves in mid-swing, reset, teleport, damaged states |
| `skel3d/tests/cloth_wind_and_back.rs` | CLO-13, 15: the back bound under wind from the front on a row whose bones are turned at rest, gusts by tick and bone |
| `skel3d/tests/cloth_contacts.rs` | CLO-17, 18, 31, 32: out of a ball and a capsule that stand still, between rows, a way across the middle line, a capsule 200 units long, a far sphere that would touch if it were moved to the edge, a collider of another group changes no bit of cloth, state or hash |
| `skel3d/tests/cloth_sweep.rs` | CLO-18, 19, 24: a bar 1 unit out through a closed ring at 6, 24 and 36 units a second, each way checked for a real crossing in every small step; one sword gone and another there in the same tick; the list in another order; an arm swept while a shot appears; teleport 20 units from a post; reset beside a moved collider |
| `skel3d/tests/cloth_pinned_inside.rs` | CLO-20, 23: a strip pinned inside a capsule comes to rest, a strip on each of 100 random capsules too, and a sheet among 92 or more of 100 random sets of three |
| `skel3d/tests/cloth_in_plane.rs` | CLO-18: a cloth that falls or is slid along itself gets off a bar that lies exactly in its plane |
| `skel3d/tests/cloth_swing.rs` | CLO-34: each bone held at the bound and not the row, 180 degrees is no bound, straight against the pose it comes back on the side of `out`, `back` holds beside it, a collider has the last word, range, hash and save |
| `skel3d/tests/cloth_coat.rs` | CLO-34: the coat of step 9 over legs that walk, run and kick by 90 and 120 degrees ends with no row above the waist |
| `skel3d/tests/cloth_presets.rs` | CLO-6: the values of `strip()`, and what its strips do that those of a cloak do not |
| `skel3d/tests/cloth_pins.rs` | CLO-36: inside, touching and outside, groups, thickness, scales at rest, order |
| `skel3d/tests/cloth_extremes.rs` | CLO-3, 25 to 27: extreme settings, places, radii and loaded states without a panic in a build with overflow checks, no allocation after the first step, a pinned hash |
| `assets3d/tests/cloth_chunk.rs` | CLO-30: the bytes above, round trip, damaged chunks, ranges and caps, a pack without cloth unchanged |
| `assets3d/tests/cloth_extras.rs` | CLO-29: one row: the fields, defaults, `radius`, `back` or `settings` missing, `out` missing or on the wrong joint, models that face each way, unknown fields |
| `assets3d/tests/cloth_sheets.rs` | CLO-29, 30: rows in any order of nodes, gaps, broken chains, order by name, circles, both `cloth` and `spring` |
| `devtools/tests/models3d_cloth.rs` | CLO-29, 30, 36: a warning for a pin inside a collider and none beside it, rows follow their joints into a pack, the same pack for shuffled names, fingerprints, a cloth over the caps stops the pack |
| `skel3d/tests/cloth_from_a_model.rs` | CLO-33: the same as `new` and `with_colliders`, a collider from the file pushes the cloth, another skeleton, the ranges in `assets3d` are those of `new` |

Pinned hashes are checked in a debug and a release build. The first is pinned in step 8, when the state has its last form.

## Steps

Each is one commit under 300 changed lines of engine source, with the test that proves it. Each needs only steps above it, except that 13 needs 14, which is therefore done first. The sizes are guesses from the prototype, whose solver and bone part were 181 and 231 long lines. A step that grows past 300 is split, not squeezed.

| Step | What | About | Proved by |
| --- | --- | --- | --- |
| 1 | Settings: types, refusals, ranges, order of sheets, `refuse_springs`, hash | 270 | `cloth_settings` |
| 2 | The solver without bones: points, pull, damping, gravity, ties | 240 | `cloth_ties` |
| 3 | On a pose: goals, root and `drag`, turning the bones, `ClothState3d` | 280 | `cloth_on_bones` |
| 4 | Rest, saves, reset, teleport, damaged states, all without colliders | 170 | `cloth_rest` |
| 5 | Wind and the back bound | 120 | `cloth_wind_and_back` |
| 6 | Contact with colliders where they are now: groups, own and world, cutting, pairs, push | 270 | `cloth_contacts` |
| 7 | The sweep: last places, keys, the crossing test, what reset, teleport and rest do with them | 220 | `cloth_sweep` |
| 8 | Pins inside colliders, saturation, room kept between ticks | 150 | `cloth_pinned_inside`, `cloth_extremes` |
| 9 | **The gate for the format**, no engine source: the study's shroud again with the engine's solver, a coat over walking legs, the time on a desktop and on a phone | 0 | pictures and a table in `docs/LOG.md` |
| 9a | The swing bound as a setting, 90 degrees in `cloak()` | 100 | `cloth_swing`, `cloth_coat` |
| 9b | `cloak()` with a `radius` of 0.02 and a `gravity` of 9.8, and `strip()` | 20 | `cloth_presets`, `cloth_settings` |
| 9c | Pins inside colliders are listed | 40 | `cloth_pins` |
| 10 | The chunk: types of its own in `assets3d`, their ranges and caps, written and read | 270 | `cloth_chunk` |
| 11 | The extras of a joint: fields, settings with `radius` and `back` required, axes, in a file of their own | 210 | `cloth_extras` |
| 12 | Joints to rows and sheets: chains, numbers, names, circles | 190 | `cloth_sheets` |
| 13 | The packer, its warning about pins inside colliders, and the fingerprint | 130 | `models3d_cloth` |
| 14 | From a file to a game, with colliders | 130 | `cloth_from_a_model` |
| 15 | Docs: the format page with what an older packer does, the page on models and animation, changelog | 0 | the docs build |

It is one lane in this order, with 14 before 13: the packer finds pins inside colliders by building the rig, and that takes `from_rules`. The file part waited for step 9 because the format holds the settings and their defaults, and those were not settled before. The report of that step asked for 9a to 9c, and with them the format is settled but for the time on a phone, which is still open. If the shroud's pictures are then not at least as good as the prototype's, or the legs or the phone show that a setting is missing, this contract is changed first. `assets3d` cannot use `skel3d` (it is the other way round), so step 10 has its own types and checks of ranges, and the test of step 14 holds the two together. The time on a phone needs somebody with the phone in hand.

## Changes after review 1

The review is `contract-review-1.md` in the folder of the study. All of its findings were accepted. For 5, 6 and 7 its numbers were worked out again and are right. Items 1 and 16 were measured.

| Finding | What was done |
| --- | --- |
| 1. The fast bar was not measured as said | Right. Run again at full speed: the ring holds to 36 units a second and not at 60 or 100, loose strips fail from 24. CLO-18 has the exact test, its limit of twice the reach, and only that claim. The study is corrected. |
| 2. Teleport and reset sweep old places | CLO-24: reset sweeps none, teleport none of the world. CLO-19 adds a bound of 8 units a tick. |
| 3. Which collider is which | CLO-19: keys for the world's, saved and hashed. The rig's own are always swept. |
| 4. "Changes nothing" was not true | CLO-17: taken out before state, pairs and rest. CLO-23: rest for each sheet, only by colliders in its pairs. |
| 5. Products overflow, capsules bend | `4 * reach^2` passes 63 bits at 90.5 units: confirmed. Caps on radii in CLO-3, cutting in CLO-31, loaded states in CLO-26. The largest sum is now about 2^62.6. |
| 6. Ranges of the time step | -1 at 30 ticks, 1 step and `damping` 60: confirmed. At 20 hertz the square is about 2^64.1 there: confirmed, and with 4 steps it happens under about 11 ticks. The rate has a range, the factor is never under 0, `new` may use 128 bits, `damping` is a rate (CLO-3, 10, 25). |
| 7. The bound for rest | 0.046, 0.18 and 0.73 units at 60, 120 and 240 ticks: confirmed. Scaled as proposed (CLO-23), which leaves 0.046 at every rate. |
| 8. Older packers | Right, `schema.rs` lets unknown fields pass. CLO-29 says that cloth is dropped without a word. |
| 9. `from_rules` without colliders | It takes `&BodyRules3d` too (CLO-33), with a test that a collider from a file pushes. |
| 10. Order of sheets, `out` | By the bytes of the names (CLO-30). `out` is required (CLO-29). |
| 11. Order of ties and contacts | The listing in CLO-11. |
| 12. Two-row rings, points in one place | Refused (CLO-2). Fixed directions in CLO-11 and 18. |
| 13. A row on its own sheet | Refused (CLO-2, 4). |
| 14. Springs below a cloth | Said under the order of a tick. `refuse_springs` takes both rigs. |
| 15. One `out` for a row | CLO-13 says how each point gets its own. In the prototype all bones of a row had the same one, so nothing measured changes. |
| 16. Rows with their own `hertz` | Measured without: the same. Left out. |
| 17. Defaults from one shroud | Marked provisional. Legs and a phone are in step 9, before the format. |
| 18. The lanes | One lane, the file part after the gate. Contact and sweep are two steps, the extras too. `assets3d` has its own checks. |
| 19. Caps when packing | CLO-29 and step 10. |
| 20. A simpler first version | `skip`, other numbers of steps and friction are left out, each after a run without it. |

## Changes after implementation of steps 1 to 8

Two rules did not hold as written and were changed. The other rows are readings of rules that could be taken in more than one way. They are binding.

| Rule | What was found | What it says now |
| --- | --- | --- |
| CLO-18, `|g|` under 2^-20 | A bar exactly in the plane of a cloth that falls or is slid along itself has an `f` along the way. The push went that way too, and the cloth never got out. | The part of `f` that is square to the way and to the middle line, then `out`, then X. |
| CLO-20, 23 | "100 random sets of colliders at rest" is true of a strip and not of a sheet: 9 of 1,000 sheets on one capsule and 39 of 1,000 among three went on trembling. | A strip on any one capsule comes to rest; a sheet that is squeezed, or whose pins are held, may tremble. The rates and the bounds of the test are in CLO-23. |
| CLO-17 | Whether a collider that shares no group with any sheet may be on a bone of a row. | It may not: `with_colliders` looks at the bone and not at the groups. |
| CLO-31 | What a radius of 0 or less is. | An error for the rig's own, nothing that pushes for one of the world. |
| CLO-19 | Whether a new key wakes a sheet that is at rest. | It counts as not moved. The sheet goes on resting unless the push moves it over the bound of CLO-23. |
| Stage 5 of CLO-11 | Whether a pin gets a speed. The prototype gave it none. | It does (CLO-14). |
| CLO-25 | Whether the 64 bits hold for what the cloth calls. | They hold for its own code. |

The study's shroud was run again with the engine's solver on the same machine, one after the other. Kinks, gaps and stretched edges are those of the prototype within a hundredth or a degree or two. Of the 28 rows of the ring 0, 0, 0, 10 and 9 were lost at 6, 24, 36, 60 and 100 units a second (prototype 0, 0, 0, 11 and 9), of the 60 strips 0, 2, 4, 9 and 8 (0, 3, 5, 8 and 7). The median of a tick was 310 microseconds in the glide and 323 in the sweep, against 247 and 261 for the prototype. More than half of that went into turning bones and not into the solver. After places of bones were remembered for the tick, with every hash as before, it is 254 in both, against 269 and 277 for the prototype in the same runs, when the machine was busier.

## Changes after step 9

The study judged the solver good enough for the format, with a shroud and with a coat over legs, but not the settings as they were. Its numbers are in its report.

| What was found | What changed |
| --- | --- |
| The coat with `cloak()` turned inside out over the chest in a run and stayed there. | CLO-34: a bound on how far each bone swings from the animation, the setting `swing`, 90 degrees in both presets. The study tried a rougher one, of all points as seen from their pin; what each way of doing it held was measured again with a coat in the engine's tests. |
| `radius` and `back` do not hold over sizes, and the two cases want opposite ones. | CLO-35, CLO-29: both are required in a file. |
| A `radius` of 0.1 is too thick for a coat, and 5 is a light `gravity`. | CLO-6: `cloak()` has 0.02 and 9.8. |
| Strips with the values of a cloak stood out sideways. | CLO-6: `strip()`. |
| The coats that failed worst had their pins inside the thighs. | CLO-36: a function that lists such pins, and a warning when packing. |
| A panel that looked like a sleeve was made by `back` next to an arm. | CLO-35 says how to choose `back`. No sheet kind for sleeves. |
| The record of a sheet was full. | It has 68 bytes, with `swing` after `bend`. |

## Changes after steps 10 to 15

The format was built as it is written above. These points were open or not said, and are now rules.

| What was found | What changed |
| --- | --- |
| The packer's warning about pins needs a rig, and so `from_rules`. | Steps: 13 needs 14, and 14 is done first. |
| Nothing said what a `tail` in the middle of a row means. | CLO-29: it stands on the last joint of a row and on no other. |
| A rig refuses a bone without a length, but a file may leave `tail` out. | CLO-30: missing or zero is stored as 0 and worked out from the skeleton on load. |
| The chunk alone cannot count points. | CLO-30: at most 512 rows in the chunk, and exactly 1,024 points when packing and when the rig is built. |
| Some mistakes only show with the skeleton. | CLO-29: a bone without a length, or a collider on a joint that the cloth moves, stops the pack. |
| `limit` beside `cloth` was not mentioned. | CLO-29: allowed. The cloth is moved after limits and does not keep to them. |
| A chunk with no sheets could be read in two ways. | CLO-30: it is refused. A model without cloth has no chunk. |
| The signatures of `JNTR` were to stay as they are. | CLO-33: `encode_l3d2_with_cloth` and `cook_model_with_cloth` are functions of their own. |
| A default that a file writes out can differ from the preset by 1/65,536, since the file rounds to the nearest and `Fx::ratio` cuts off. | No rule changed. A setting left out is that of `cloak()` to the bit, and the format page says so. |
