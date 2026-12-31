# Joint limits and spring bones contract (JSP)

2026-12-30. Two things that make a posed character look alive and that `skel3d` does not have: limits that no reach, clip or swing can break, and bones that arrive late and swing past. Both work on a `Pose3dEval`, in fixed point, inside the tick. The need comes from a character study whose arms got both in private viewer code: an elbow that folds in one plane from 0 to about 150 degrees, an upper arm that turns about 90 degrees each way and never rises above the shoulder, a wrist of about 70, and fingers, rags and chains that trail.

Outside this contract: cloth as a mesh of its own, springs that collide with each other, and wind that knows what stands in its way.

## Order in a tick

1. `Skeleton3d::step`, then `evaluate`: clips, layers, morphs.
2. Inverse kinematics. Two-bone IK with `apply_two_bone_ik_within` keeps the limits of the two bones it turns.
3. `SpringRig3d::step`, `step_in_wind` or `step_in`: springs follow the pose that steps 1 and 2 made. Its target is never the pose of the tick before, so nothing adds up.
4. `JointLimits3d::clamp`, or the limits given to `step_in`: the last word, but for soft limits that a collider pushes (JSP-52). Whatever came before, the pose that is drawn, hashed and asked for sockets is within the limits.
5. `Skeleton3d::set_pose_override`.

A game leaves out what it does not use. Nothing runs unless it is called: `Skeleton3d` and its saved form and hash do not change.

## Limits

```rust
enum JointLimit3d {
    Hinge { axis: Vec3Fx, min: Angle, max: Angle },
    SwingTwist { axis: Vec3Fx, center: Vec3Fx, swing: Angle, twist_min: Angle, twist_max: Angle },
    Oval { axis: Vec3Fx, center: Vec3Fx, side: Vec3Fx, swing: Angle, side_swing: Angle, twist_min: Angle, twist_max: Angle },
}
impl JointLimit3d {
    fn hinge(axis: Vec3Fx, min_degrees: i32, max_degrees: i32) -> Self;
    fn cone(axis: Vec3Fx, swing_degrees: i32, twist_degrees: i32) -> Self;   // center = axis, twist each way
    fn oval(axis: Vec3Fx, swing_degrees: i32, side: Vec3Fx, side_degrees: i32, twist_degrees: i32) -> Self;
    fn centered_on(self, center: Vec3Fx) -> Self;
}
struct JointLimits3d;   // for one skeleton, bones in order
impl JointLimits3d {
    fn new(rig: &SkeletonData3d, limits: impl IntoIterator<Item = (Bone3dId, JointLimit3d)>) -> Result<Self, Skel3dError>;
    fn get(&self, bone: Bone3dId) -> Option<&JointLimit3d>;
    fn clamp(&self, rig: &SkeletonData3d, pose: &mut Pose3dEval);
    fn hash_into(&self, h: &mut StateHasher);
}
impl Pose3dEval {
    fn apply_two_bone_ik_within(&mut self, rig: &SkeletonData3d, ik: &TwoBoneIk3d, limits: &JointLimits3d);
}
```

- **JSP-1.** Limits speak of the turn away from the bone's rest: `d = rest_rot⁻¹ · local_rot`, or from another rotation in the place of `rest_rot` (JSP-21). Directions are in the bone's own axes in that pose. A bone that is not listed is free. Position and scale are never touched.
- **JSP-2.** `min`, `max` and the twists are signed, from -180 to 180 degrees: an `Angle` past half a turn is negative, and exactly half a turn is -180 as a lower bound and 180 as an upper one. `swing` is 0 to 180 degrees, and half a turn or more leaves the swing free.
- **JSP-3.** A hinge keeps the part of `d` that turns about `axis`, brought to the nearer end when it is outside, going round the shorter way, and drops the rest.
- **JSP-4.** A cone splits `d` into a twist about `axis` and then the shortest swing that takes `axis` to where it points. The direction stays within `swing` of `center`, on the side it was on. The twist stays between its bounds. `center` need not be `axis`: a cone of 90 degrees about "down" is an arm that never rises above the shoulder, however the arm was modelled.
- **JSP-5.** A bone that is within its limits, to a fiftieth of a degree, keeps its rotation bit for bit, so clamping twice is clamping once. After a clamp no bone is outside by more than that. A measured angle that rounding puts just below 0 or just past half a turn counts as 0 or as half a turn, never as the way round from the other side.
- **JSP-6.** `new` refuses a bone that the skeleton does not have or that is listed twice, a direction of length 0, and a `min` above its `max`, with `Skel3dError::BadJoint`, which names the bone. `clamp` accepts any pose, one with fewer bones included, and never panics.
- **JSP-7.** Two-bone IK within limits. With no limit on either bone it is `apply_two_bone_ik`, bit for bit. Otherwise:
  - A lower bone with a hinge folds about that hinge until the end is as far from the upper bone as the target is, or as near to that as the range allows. The upper bone then points the end at the target and turns so that the joint in the middle is on the side of the pole.
  - The upper bone is clamped. If that moved it, the lower bone is turned once more to bring the end as near the target as it can within its own limit. The two do not go on answering each other: that gets nearer still, but makes the arm jump between ticks when the target hardly moves.
  - `weight` blends from the pose before to this one, and both bones are clamped again.
  - A target in reach and within the limits, for the given pole, is reached as closely as without limits. The pole decides the roll; IK does not look for another roll that would suit the limits of the upper bone better.

### Counted from a straight joint

Added after the first model used limits. Its arms rest with the elbow bent by 113 and 103 degrees, so "0 to 150" had to be written as -113 to 37 and -103 to 47.

```rust
impl JointLimits3d {
    fn counted_from(self, bone: Bone3dId, rotation: QuatFx) -> Result<Self, Skel3dError>;
    fn straight_along(self, rig: &SkeletonData3d, bone: Bone3dId, way: Vec3Fx) -> Result<Self, Skel3dError>;
}
```

- **JSP-21.** `counted_from` puts `rotation`, a rotation in the parent as `rest_rot` is, in the place of the rest in JSP-1 for one bone, also for two-bone IK (JSP-7). The range is then as wide as it would be from rest, even where the same range counted from rest would go past half a turn. The rest pose may be outside the limit. `clamp` then moves it.
- **JSP-22.** `straight_along` works that rotation out: the rest, turned until the bone points along `way`, a direction in the parent's axes. `ZERO` means from the parent's start to the bone's. With a hinge the turn is about the hinge, up to where the end of the bone (as in JSP-13) is nearest to `way`. With a cone it is the shortest turn that takes the cone's `axis` there.
- **JSP-23.** Both refuse a bone without a limit, and `straight_along` a bone or a `way` that lies within a degree of the hinge, with `Skel3dError::BadJoint`. The rotations are saved, and hashed only where there are any, so limits without them have the hashes that they had.

### A cone with two widths

A wrist leans 66 degrees up and down but 30 to the sides. A round cone has to allow the larger of the two every way.

- **JSP-24.** An `Oval` is a cone (JSP-4) that reaches `side_swing` toward `side` and away from it, and `swing` square to that. Only the part of `side` that is square to `center` counts. Directions are taken as points of a flat map round `center`, each as far from it as the angle between them, and the edge is the ellipse with these two half widths on that map. Half a turn or more both ways leaves the swing free.
- **JSP-25.** A direction outside goes to the nearest point of the ellipse on that map, not back toward the middle: in a narrow oval that would take the lean along the wide way with it. The point is found by halving an interval, 45 times at most, in whole numbers of 64 bits. JSP-5 holds for ovals too.
- **JSP-26.** `new` refuses a `side` within a degree of `center`, or opposite to it.

## Springs

```rust
struct SpringBone3d {
    bone: Bone3dId,
    tail: Vec3Fx,       // the end of the bone in its own space; ZERO asks the skeleton
    hertz: Fx,          // stiffness: how often it swings in a second; 0.1 to 20, and at most a quarter of the tick rate
    damping: Fx,        // 1 stops without swinging past; 0.05 to 4
    gravity: Fx,        // units per second squared, down in the world; 0 is none, -200 to 200, at most a length in a tick
    max_angle: Angle,   // from the animated direction; at most half a turn
    drag: Fx,           // how much of the character's own movement it feels; 0 to 1
    parent_drag: Fx,    // how much of the movement of the bones above it, within the character; 0 to 1, 1 if not given
    max_twist: Angle,   // how far its turn about its own length may get from the animated one; 0 if not given, at most half a turn
}
struct SpringRig3d;     // settings of one skeleton, worked out for a tick rate; no state
impl SpringRig3d {
    fn new(rig: &SkeletonData3d, tick_rate: u32, springs: impl IntoIterator<Item = SpringBone3d>) -> Result<Self, Skel3dError>;
    fn step(&self, state: &mut SpringState3d, root: Pose3d, pose: &mut Pose3dEval);
    fn hash_into(&self, h: &mut StateHasher);
}
struct SpringState3d;   // in the game's state: Clone, PartialEq, Serialize, Deserialize, Default
impl SpringState3d {
    fn new() -> Self;
    fn reset(&mut self);
    fn teleport(&mut self, root: Pose3d);
    fn hash_into(&self, h: &mut StateHasher);
}
```

- **JSP-8.** A spring bone is a point on a stick. The stick starts where the bone does and keeps its length. The point is pulled to where the animation has the end of the bone, slowed in proportion to its own speed, and drawn down by gravity. It lives in the space of the character, not of its parent bone, so everything above it moves it: a wrist that stops lets the fingers swing on. The bone is then turned by the shortest way from the animated direction to the point, so its twist is the animation's, unless it has a `max_twist` (JSP-29).
- **JSP-9.** Springs are stepped parents first, and each sees the result of those above it. The order in which they are given does not matter.
- **JSP-10.** `root` is the place of the character this tick, as for `draw`. `drag` is the share of its movement and turning since the last step that the point feels: 1 trails like cloth in still air, 0 knows only the animation. Gravity is down in the world, whatever way the character is turned.
- **JSP-11.** Integration. In lengths of the bone and ticks, `e` is the way from the goal (animated direction plus the sag of gravity, `gravity / ω²`) to the point and `v` its speed. One tick is 256 steps of the semi-implicit rule `v += -ω²h²e - 2ζωₐh·v; e += v`. `ωₐ` is the square root of `ω² + gravity / length`, how fast the bone swings with gravity in it, so that a damping of 1 stops a loose chain as well as a stiff finger. That rule is linear, so `new` folds the 256 into one 2 by 2 matrix by squaring it eight times in 128-bit integers, and a tick costs one product. With the bounds above every step is far inside the rule's stable range, so the matrix shrinks what it is given. A tick follows the goal as it is at the tick's end, so a spring behind a steady movement is half a tick nearer than the formula for a flowing one says.
- **JSP-12.** After the product the point is put back on the stick's length, brought within `max_angle`, and loses the speed that points along the stick, or outward at that bound. Speed is held to 2 lengths a tick in each axis. So the state is bounded for every input, and a spring at rest leaves the pose alone bit for bit.
- **JSP-13.** Values outside the ranges are brought into them. `new` refuses a bone that is not there or is listed twice and a bone with no length, with `Skel3dError::BadJoint`. `tail: ZERO` means the first child's place at rest, or for a bone at the end, as far again as it is from its parent.
- **JSP-14.** A new state, and one after `reset`, starts at rest: at the animated direction with the sag of gravity already in it and no speed, whatever pose comes next. So a character does not swing when it appears. `teleport` takes the new place of the character without its movement and keeps the swing. A changed clip needs neither: the point goes on from where it is.
- **JSP-15.** A state made for another number of springs starts again as after `reset`.
- **JSP-27.** `parent_drag` is the share of the movement and turning of the bones above, since the last step and in the character's space, that the point feels. What it does not feel, the point is taken along with before JSP-11: its direction and speed are turned by that part of the parent bone's turn, and the place of its start goes that part of the way. `drag` still says what it feels of `root`. At 1 nothing is taken along, which is the rule from before there was a choice, to the bit. At 0 a spring only comes late in its own bone's turning, and a bone that its clip holds still in its parent keeps its bits. The bones above are as their own springs left them, so fingers with 0 on a loose hand go with it in one piece. A steady movement leaves a spring behind in proportion to the share. The outward pull of a turning arm grows with the square of the speed, so what a share does to a fast swing is less even.
- **JSP-28.** If any spring of a rig has a share below 1, the state also has the rotation of the bone above each spring at the last step, in Q30, saved and hashed after the points. If none has, that list is empty and adds nothing to the hash. A state without the list that its rig needs starts again, as in JSP-15. In the hash of a rig a share is written only if it is below 1.
- **JSP-29.** With a `max_twist` above 0 the turn about the bone's length is a spring too. What the animation turned the bone about its length since the last step (the twist part of swing and twist, seen from the last rotation after the shares of JSP-10 and JSP-27 are taken along) is what it comes late by. The same matrix as in JSP-11, without gravity's sag, moves the angle and its speed, the angle is held to `max_twist`, and speed outward is lost there. A turn below 0.0014 degrees in a tick is rounding and counts as none. At rest the bone has the animation's bits. The turn is put on after the swing, and springs below see it.
- **JSP-30.** If any spring of a rig may twist, the state also has six numbers of 32 bits for each: the animated rotation in the skeleton's space, the angle and its speed, saved and hashed last. Otherwise that list is empty and adds nothing. A state without the list that its rig needs starts again. In the hash of a rig `max_twist` is written only if it is above 0, behind a word that no share has.

### Colliders

Added after a study hung a shroud on 268 springs. It read as cloth, but went through the body and the arms.

```rust
struct SpringCollider3d {
    bone: Bone3dId,
    from: Vec3Fx, to: Vec3Fx,   // the ends of a capsule in the bone's own space; the same for a sphere
    radius: Fx,                 // above 0, in the bone's own space
    groups: u32,                // a bit for each group it is in
}
impl SpringCollider3d {
    fn sphere(bone: Bone3dId, at: Vec3Fx, radius: Fx) -> Self;                   // group 0, which is bit 0
    fn capsule(bone: Bone3dId, from: Vec3Fx, to: Vec3Fx, radius: Fx) -> Self;
    fn in_groups(self, groups: u32) -> Self;
}
struct SpringFeel3d {
    bone: Bone3dId,
    radius: Fx,    // how thick the bone is, all along; 0 or more, 0 if not given
    groups: u32,   // the colliders that push it; none if not given
    wind: Fx,      // how much of the wind it feels; 0 to 10, 0 if not given
}
impl SpringFeel3d { fn new(bone: Bone3dId) -> Self; }
impl SpringRig3d {
    fn with_colliders(self, rig: &SkeletonData3d, colliders: impl IntoIterator<Item = SpringCollider3d>) -> Result<Self, Skel3dError>;
    fn feeling(self, rig: &SkeletonData3d, feels: impl IntoIterator<Item = SpringFeel3d>) -> Result<Self, Skel3dError>;
}
```

- **JSP-37.** A spring that shares a group with a collider is pushed by it. A collider on the spring's own bone or below it never pushes that spring. A collider that no spring shares a group with changes nothing, to the bit. The two calls can come in either order. A second `with_colliders` puts its list in the place of the first, and a second `feeling` changes only the springs that it names.
- **JSP-38.** `with_colliders` refuses a bone that is not there and a radius of 0 or less. `feeling` refuses a bone that is not there, is listed twice or has no spring, and a radius below 0. Both with `Skel3dError::BadJoint`. A radius is scaled as its bone is at rest, by the largest of the three scales. Scales in a clip move the ends of a capsule but not its radius.
- **JSP-39.** Colliders are where the pose that comes into the step has them: after clips and inverse kinematics, before any spring. So one on a bone that a spring turns stays where the animation has that bone.
- **JSP-40.** The end of a spring bone is kept out, and the stick to it as JSP-51 says. After JSP-11 and the bound of JSP-12 the end goes to the surface by the shortest turn of the stick, and loses the speed that points in. It gets no speed from the collider, loses a sixteenth of its own in every tick in which it touches, and keeps no more of it than it moved in that tick. From the side of a capsule it goes the way that is nearly the shortest, and stays on the side that it is on. An end between several goes from one to the next in the order of their bones, then back within `max_angle`, up to four rounds. `max_angle` has the last word, and after it the joint limits (step 4 of a tick), so an end can be left inside where those ask for it. If no turn of the stick gets the end out of a sphere, it points straight away from the middle. Beside a capsule it leans along it as far as it takes.
- **JSP-41.** An end that touches a collider lies still if its bone starts where it did and the tick would turn it by less than a hundredth of the share of the way to its goal that the spring covers in a tick (and at the least by 2^-21 of its length): direction and pose keep their bits and the speed is 0. It does not matter whether it touches with its end or its side. So it sticks up to about a hundredth of its length away from where a perfect surface would let it slide. Otherwise the rounding of a press between two colliders would never end. Limits do not come into it, because a spring never sees what the clamp made of it (JSP-9 and step 4). This is tested and not proven: where several colliders overlap and ask for opposite things, an end can keep going between them. In a trial with 20,000 rows of four bones among one to four colliders placed at random, 2 did.
- **JSP-42.** A new state, and one after `reset`, starts outside of its colliders and without speed.
- **JSP-43.** There is no sweep. A collider whose way in a tick, seen from the end, is shorter than its radius and that of the end together always pushes ahead of itself. A faster one may push the end out behind it, and from twice that on it may go through without a touch. At 60 ticks a second and a radius of 0.1 those are 6 and 12 units a second.

### Whole bones, soft limits and colliders in the world

Added after the shroud met two moving arms. The ends of its bones stayed out of them and the cloth between did not, narrow cones held it in them, and the arms had to be put into the cloth's skeleton to push it at all.

```rust
struct WorldCollider3d {
    from: WorldPos3, to: WorldPos3,   // the ends of a capsule in the world; the same for a sphere
    radius: Fx,                       // in the world; one of 0 or less pushes nothing
    groups: u32,
}
struct SpringWorld3d<'a> {            // Default has none of it
    wind: Wind3d,
    limits: Option<(&'a SkeletonData3d, &'a JointLimits3d)>,
    colliders: &'a [WorldCollider3d],
}
impl SpringRig3d {
    fn with_soft_limits(self, bones: impl IntoIterator<Item = Bone3dId>) -> Result<Self, Skel3dError>;
    fn step_in(&self, state: &mut SpringState3d, root: Pose3d, pose: &mut Pose3dEval, world: &SpringWorld3d<'_>);
    fn colliders_in_world(&self, rig: &SkeletonData3d, root: Pose3d, pose: &Pose3dEval) -> impl Iterator<Item = WorldCollider3d>;
}
```

- **JSP-51.** A spring bone is as thick all along as its end, and all of it is kept out. If it is in a collider and long enough to touch it with its side, it turns about its start until it does: beside a capsule by the shortest way to one of the two planes through its start that touch the capsule, the one on its side, and at a ball or the end of a capsule to the cone that touches that. If it is too short for that, its end goes to the surface (JSP-40). A bone that starts in a collider goes no deeper than its start, and its end still goes out. So a bone whose start is on the surface, as those in a row are, may point along the surface or away from it. JSP-41 and 42 hold as they are.
- **JSP-52.** `max_angle` and joint limits have the last word, and a bone can be in a collider because of them. No rule that keeps the limit can do better on the way between the edge and the place where the bone is free: all of that way is outside of the limit. So a spring can be given soft limits. If its edge is not in a collider, nothing changes, to the bit. If it is, the bone goes from the edge back toward where it would be without the limit, by as little as gets it out, found by halving the way 16 times. If it is in a collider there too, the limit holds. `with_soft_limits` refuses a bone without a spring with `Skel3dError::BadJoint`. It is not in a model's file.
- **JSP-53.** `step_in` with `limits` is a step and then `clamp`, bit for bit, and after that soft bones give way, parents first, each seen from where the clamp left the bones above it. A `clamp` that a game calls by itself knows no colliders and holds soft limits too. As in JSP-9 the state does not know what the clamp did.
- **JSP-54.** `colliders` of a step push the springs that share a group with them, after the colliders of the rig and in the order given. They have no part in the state, so a replay has to give the same ones. Nothing keeps a limit on how many there are. The state's room holds them, so JSP-19 holds as long as a tick does not bring more than any before it. Colliders that no spring shares a group with change nothing, to the bit.
- **JSP-55.** `colliders_in_world` gives the colliders of a rig where `pose` has them, with their radius in the world, for a character that is drawn at its own size. With a pose from after springs and limits they are where the bones are seen, unlike those of JSP-39.

### Wind

```rust
struct Wind3d {
    push: Vec3Fx,   // where it blows in the world and how hard, in units per second squared, as gravity is
    gust: Fx,       // how much of it comes and goes; 0 to 1
    tick: u64,      // the game's tick, which the gusts go by
}
impl Wind3d {
    fn steady(push: Vec3Fx) -> Self;
    fn gusting(self, gust: Fx, tick: u64) -> Self;
}
impl SpringRig3d {
    fn step_in_wind(&self, state: &mut SpringState3d, root: Pose3d, pose: &mut Pose3dEval, wind: &Wind3d);
}
```

- **JSP-44.** Wind is an input of a step and not a part of the state. `step` is `step_in_wind` with no wind. A spring with a `wind` of 1 feels `push` as it would feel a gravity of that strength in that direction: it moves the goal of JSP-11 by `push / ω²`, up to 64 lengths. A spring with a `wind` of 0 has the bits that it has in still air. Damping does not count wind (as it counts gravity in `ωₐ`), so a spring in a storm swings a little longer.
- **JSP-45.** With a `gust` a spring feels between `1 - gust` and all of `push`. The share is made of two sines, one of 0.4 and one of 1.1 swings a second. Each bone is a little later than the one before it in the skeleton, so a gust runs down a row of bones. It depends on `tick`, the number of the bone and the tick rate, and on nothing else.
- **JSP-46.** `feeling` brings `wind` into its range, as JSP-13 does for the settings of a spring.

## Determinism, saves and hashes

- **JSP-16.** Integers only: `Fx`, `Angle`, `QuatFx`, Q30 directions, products in 64 or 128 bits, rounding stated in the code. No floats, no maps, no clock.
- **JSP-17.** A spring's state is nine numbers of 32 bits: direction and speed (Q30, three each), the place of its start (Q16, three). For the whole rig there is also the last `root`. All of it is saved as whole numbers and hashed, with the count and whether it has started. A run continued from a save has the same hashes as one that went on.
- **JSP-18.** `JointLimits3d` and `SpringRig3d` are settings. They can be saved, and hash their settings, so a game may keep them in its state, as some do with `SkeletonData3d`. A damaged save may give a wrong pose, never a panic.
- **JSP-19.** After the first step of a state, nothing in `clamp`, `apply_two_bone_ik_within` and `SpringRig3d::step` allocates. (`Skeleton3d::evaluate` makes its pose anew each time, as before.)
- **JSP-20.** A game that uses none of this has the same poses, saves and hashes as in 0.20.0.
- **JSP-47.** Colliders add nothing to the state. The settings of a rig have them, saved and hashed. In that hash a spring's radius and groups, its `wind` and the colliders are written only where they are not 0 or none, and whether its limits are soft, behind words that no other setting has, so a rig without them has the hash that it had. A rig that was saved before there were colliders loads without any. A step reuses the room for its colliders, so JSP-19 holds, and that room is not saved, hashed or compared.

## In files

A model carries its limits and springs from the modelling tool to the game: glTF node extras, a chunk of the `.l3d`, and two constructors. The fields, their ranges and the bytes are in `docs/joint-rules-format.md`, which is part of this contract.

```rust
// assets3d
struct JointRules3d { joints: u32, limits: Vec<LimitRule3d>, springs: Vec<SpringRule3d> }
impl JointRules3d {
    fn from_glb(bytes: &[u8]) -> Result<Self, Asset3dError>;   // the extras of a .glb
    fn decode(l3d: &[u8]) -> Result<Self, Asset3dError>;       // the chunk of a .l3d
    fn is_empty(&self) -> bool;
}
// skel3d
impl JointLimits3d { fn from_rules(rig: &SkeletonData3d, rules: &JointRules3d) -> Result<Self, Skel3dError>; }
impl SpringRig3d { fn from_rules<'a>(rig: &SkeletonData3d, tick_rate: u32, rules: impl Into<RulesView3d<'a>>) -> Result<Self, Skel3dError>; }
```

`JointRules3d` has public fields and no room for more, so the colliders and what springs feel are in a type around it:

```rust
// assets3d
struct BodyRules3d { joints: JointRules3d, colliders: Vec<ColliderRule3d>, feels: Vec<FeelRule3d> }
impl BodyRules3d {
    fn from_glb(bytes: &[u8]) -> Result<Self, Asset3dError>;
    fn decode(l3d: &[u8]) -> Result<Self, Asset3dError>;
    fn is_empty(&self) -> bool;
}
struct RulesView3d<'a>;   // From<&'a JointRules3d> and From<&'a BodyRules3d>
```

- **JSP-31.** The rules are a chunk of their own with their own version, and not fields of `SIM0`, whose readers refuse bytes that they do not know. Readers from before skip a chunk that they do not know, so old games load new files, and new games load old files, both kinds of `.l3d`, with no rules.
- **JSP-32.** A model without rules is packed to the bytes of before, with the fingerprints of before. With rules, `sim_fingerprint` covers them.
- **JSP-33.** `decode` checks the length that the counts ask for before it reserves memory, and then every number. Any fault is `Asset3dError::InvalidL3d`. It never panics.
- **JSP-34.** `from_glb` reads decimals exactly, turns directions and rotations as the import turns the skeleton, and refuses what the format page refuses with an error that names the node. Extras are not looked at by the other import functions, so a file with broken rules can still be read as a model. Packing it is an error.
- **JSP-35.** The packer orders joints parents first, and the rules follow their joints.
- **JSP-36.** `from_rules` gives what a game would get by calling the constructors of this contract with the same numbers. A skeleton with another number of joints than the rules were made for is refused with `Skel3dError::RulesOfAnother`.

- **JSP-48.** The chunk has a second version, which is written only for a model with colliders or with springs that feel something. All others are packed to the bytes of before. `decode` reads both versions. An engine from before refuses a chunk of the second version with an error (`joint rule version`) and reads the rest of the file as it did.
- **JSP-49.** `JointRules3d::from_glb` and `decode` read and check everything and leave out what they have no room for. A spring rig made from a `JointRules3d` has no colliders. One made from a `BodyRules3d` has what `with_colliders` and `feeling` would give.
- **JSP-50.** The extras `collider` of a node were a word before, for the shape of a mesh that physics uses, and still are. An object, or a list of them, is for springs. An engine from before cannot read a `.glb` that has one.

## Conformance tests

| Test file | Holds |
| --- | --- |
| `skel3d/tests/joint_limits.rs` | JSP-1 to 3, 5, 6, 18, 20: a clip that breaks the limit, nearest ends, bit-for-bit inside, refusals, the hash of 0.20.0 |
| `skel3d/tests/joint_cones.rs` | JSP-4: the same for a shoulder and a wrist |
| `skel3d/tests/limits_leave_alone.rs` | JSP-5: 9,260 axes with many ranges, bones at rest, anywhere within and at half a turn keep their bits |
| `skel3d/tests/limits_from_straight.rs` | JSP-21 to 23: a bent elbow with 0 to 150, a shoulder from a hanging arm, IK, refusals, the hash of before |
| `skel3d/tests/joint_ovals.rs` | JSP-24 to 26: the nearest place on the edge against a search of all of it, narrow, round and free ovals, refusals |
| `skel3d/tests/ik_within_limits.rs` | JSP-7: targets all round an arm, in and out of reach, with weights; the same as before without limits |
| `skel3d/tests/spring_settings.rs` | JSP-13, 18: ranges, the end of a bone, refusals, any order, saved and hashed |
| `skel3d/tests/spring_bones.rs` | JSP-8 to 12, 14: settles, lags and swings past within bounds, order, gravity, drag, reset, teleport |
| `skel3d/tests/springs_on_an_arm.rs` | JSP-27, 28: shares of a strike and of steady movements, a finger's own curl, a loose hand, saves and hashes with and without |
| `skel3d/tests/spring_twist.rs` | JSP-29, 30: late, past and at rest, the bound, shares, no roll from a swing, saves, hashes, damaged states |
| `skel3d/tests/spring_bones_hold.rs` | JSP-11, 12, 15 to 18: extreme settings for 10,000 ticks, twice the same, the same across a save in mid-swing |
| `assets3d/tests/joint_rules_written.rs` | JSP-31, 33: the bytes of the format page, what is not written |
| `assets3d/tests/joint_rules_chunk.rs` | JSP-31 to 33: round trip, packs without the chunk of both kinds, the rest of a pack unchanged, damaged chunks |
| `assets3d/tests/joint_rules_extras.rs` | JSP-34: the example of the format page, defaults, models that face each way, broken extras |
| `devtools/tests/models3d_joint_rules.rs` | JSP-32, 35: rules follow their joints into a pack, fingerprints, a broken rule stops the pack |
| `skel3d/tests/rules_from_a_model.rs` | JSP-36: the same as the constructors, no rules, another skeleton, a bent elbow from a `.glb` |
| `skel3d/tests/spring_collider_settings.rs` | JSP-37, 38, 47: both calls in either order, refusals, radii under scaled bones, saves and hashes with and without |
| `skel3d/tests/spring_colliders.rs` | JSP-37 to 43, 47: out of a ball and a leg from the first tick, an arm that swings through, at rest to the bit, the bound, groups, how fast is too fast, saves, reset and teleport |
| `skel3d/tests/spring_collider_rest.rs` | JSP-40, 41: across a leg without flipping, at rest among 60 random sets of balls and capsules, a pinned hash |
| `skel3d/tests/spring_whole_bones.rs` | JSP-41, 51: a thin pole across a long bone, all parts of a row beside 150 random colliders, at rest to the bit, a pinned hash |
| `skel3d/tests/spring_soft_limits.rs` | JSP-52, 53: hard and soft cones and bounds against a pole, the same without a touch, at rest, saved and hashed |
| `skel3d/tests/spring_world_colliders.rs` | JSP-54, 55: as good as on a bone, under a turned and scaled root, another character's arm, groups, extreme numbers |
| `skel3d/tests/spring_wind.rs` | JSP-44 to 47: no wind to the bit, as good as gravity, gusts by tick and bone, a cloth pressed on a leg, ranges, saves, damaged settings, a pinned hash |
| `assets3d/tests/body_rules_chunk.rs` | JSP-48, 49: the bytes of the format page, the first version for all others, damaged chunks, what is not written |
| `assets3d/tests/body_rules_extras.rs` | JSP-50: the example of the format page, defaults, models that face each way, words and objects, mistakes |
| `devtools/tests/models3d_body_rules.rs` | JSP-48, 50: colliders follow their joints into a pack, fingerprints, a broken one stops the pack |
| `skel3d/tests/body_rules_from_a_model.rs` | JSP-49: the same as the calls, another skeleton |

## Steps

1. This contract. 2. Hinges and the clamp. 3. Cones. 4. IK within limits. 5. The matrix of a spring and its settings. 6. The spring step. 7. What they cost, measured. 8. Docs and changelog.

After the first model used them: 9. A cone holds a bone at rest. 10. A range from a straight joint. 11. Cones with two widths. 12. Shares of the bones above. 13. Twist. 14. The contract for files. 15 to 17. The chunk and the extras. 18. The packer. 19. From a file to a game. 20. Docs.

When a shroud went through its wearer: 21. The contract for colliders and wind. 22. Colliders as settings. 23. The step keeps ends out. 24. Ends stay on their side and come to rest. 25. Wind. 26 and 27. The chunk and the extras. 28. The packer. 29. From a file to a game. 30. What colliders cost, measured. 31. Docs.

When arms swept through that shroud: 40. Whole bones. 41. Soft limits. 42. Colliders in the world. 43. What they cost, measured. 44. Docs.
