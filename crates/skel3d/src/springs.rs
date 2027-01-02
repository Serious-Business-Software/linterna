//! Bones that follow the animation late and swing past it (joint limits and springs contract, JSP-8 to JSP-18, JSP-40 to JSP-44).

use crate::anim::Pose3dEval;
use crate::collide::{self, Room, Solid, SpringCollider3d, Stick, WorldCollider3d};
use crate::data::{Bone3dId, Skel3dError, SkeletonData3d, affine3_serde};
use crate::limits::{JointLimits3d, angle_serde, check_bones, twist};
use crate::q30::{self, Dir};
use crate::wind::Wind3d;
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3, isqrt_u128};
use game::StateHasher;
use game::d3::Pose3d;
use serde::{Deserialize, Serialize};

/// How one bone swings. Values outside the ranges given here are brought into them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpringBone3d {
    pub bone: Bone3dId,
    /// Where the bone ends, in its own space. `ZERO` is the first child's place at rest, or for a bone without children as
    /// far again as it is from its parent.
    #[serde(with = "game::serde_vec3")]
    pub tail: Vec3Fx,
    /// How stiff it is: how often it swings in a second, 0.1 to 20, and at most a quarter of the tick rate.
    #[serde(with = "game::serde_fx")]
    pub hertz: Fx,
    /// How soon it comes to rest, 0.05 to 4, for a bone that hangs too. It does not swing past from 1 on.
    #[serde(with = "game::serde_fx")]
    pub damping: Fx,
    /// Pulls the end down in the world, in units per second squared, up to 200 and to one length of the bone in a tick.
    #[serde(with = "game::serde_fx")]
    pub gravity: Fx,
    /// How far from the animated direction it may get, up to half a turn.
    #[serde(with = "angle_serde")]
    pub max_angle: Angle,
    /// How much of the movement and turning of the character as a whole, `root`, it feels, 0 to 1.
    #[serde(with = "game::serde_fx")]
    pub drag: Fx,
    /// How much of the movement and turning of the bones above it, within the character, it feels, 0 to 1. At 1 a finger
    /// trails the whole arm. At 0 it only comes late in its own turning, and otherwise goes along with the hand.
    #[serde(with = "game::serde_fx", default = "all")]
    pub parent_drag: Fx,
    /// How far its turn about its own length may get from the animated one, up to half a turn. At 0 the two are the same.
    #[serde(with = "angle_serde", default)]
    pub max_twist: Angle,
}

fn all() -> Fx {
    Fx::ONE
}

impl SpringBone3d {
    /// 3 swings a second with damping of a half, no gravity, up to 60 degrees, a quarter of the character's movement and all
    /// of that of the bones above. It turns about itself as the animation does.
    pub fn new(bone: Bone3dId) -> Self {
        Self {
            bone,
            tail: Vec3Fx::ZERO,
            hertz: Fx::from_int(3),
            damping: Fx::ratio(1, 2),
            gravity: Fx::ZERO,
            max_angle: Angle::from_degrees(60),
            drag: Fx::ratio(1, 4),
            parent_drag: Fx::ONE,
            max_twist: Angle::ZERO,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Spring {
    pub(crate) bone: Bone3dId,
    /// Whether the spring after this one hangs on it.
    feeds: bool,
    /// Which way the bone runs, and how long it is in the skeleton's space, at least one unit of an `Fx`.
    out: Dir,
    length: i32,
    /// One tick of the way from the goal and of the speed, by rows, with 28 digits.
    tick: [i32; 4],
    /// How far gravity moves the goal, in lengths of the bone, with 30 digits.
    sag: i64,
    #[serde(with = "angle_serde")]
    max_angle: Angle,
    #[serde(with = "game::serde_fx")]
    drag: Fx,
    #[serde(with = "game::serde_fx", default = "all")]
    parent_drag: Fx,
    #[serde(with = "angle_serde", default)]
    max_twist: Angle,
    /// How thick the bone is, in the skeleton's space.
    #[serde(with = "game::serde_fx", default)]
    pub(crate) radius: Fx,
    #[serde(default)]
    pub(crate) groups: u32,
    /// Where the colliders that push it start and end in the list of the rig.
    #[serde(default)]
    pub(crate) touches: [u32; 2],
    /// How far a wind of 1 would move the goal of a spring that feels all of it, in lengths of the bone, with 30 digits.
    #[serde(default)]
    lean: i64,
    /// How much of it this one feels.
    #[serde(with = "game::serde_fx", default)]
    pub(crate) wind: Fx,
    /// Whether `max_angle` and the limit of its joint give way to colliders.
    #[serde(default)]
    pub(crate) soft: bool,
}

/// The springs of one skeleton, worked out for one tick rate. Keep it beside the [`SkeletonData3d`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpringRig3d {
    /// Every spring after those above it, and right after its parent where it can be.
    pub(crate) springs: Vec<Spring>,
    /// Takes a direction of the character's space to the skeleton's, whose root may be turned and scaled.
    #[serde(with = "affine3_serde")]
    pub(crate) into_rig: Affine3,
    #[serde(with = "game::serde_quat")]
    root_rot: QuatFx,
    /// Where the character's origin is, seen from the skeleton's.
    #[serde(with = "game::serde_vec3")]
    pub(crate) lift: Vec3Fx,
    /// In the order of their bones, with their radius in the skeleton's space.
    #[serde(default)]
    pub(crate) colliders: Vec<SpringCollider3d>,
    /// The numbers of the colliders that push each spring, one spring after the other.
    #[serde(default)]
    pub(crate) touches: Vec<u32>,
    /// What the springs were worked out for. Only wind needs it.
    #[serde(default)]
    tick_rate: u32,
}

/// 2 pi with 44 digits.
const FULL_TURN: i128 = 110_534_964_875_444;
const ONE_60: i128 = 1 << 60;

/// What a tick does to the way from the goal and the speed, in lengths and ticks. It is 256 small steps of
/// `v += -a * e - b * v; e += v`. `square` is that of the angle which the spring goes through in a tick, and `fall` the way
/// of a first tick of falling, both with 60 digits. A bone that hangs swings as `fall` says, so that counts for damping.
fn one_tick(square: i128, fall: i128, damping: Fx) -> [i32; 4] {
    let angle = i128::from(isqrt_u128(((square + fall.abs()) << 28) as u128));
    let keep = ONE_60 - ((2 * angle * i128::from(damping.0)) >> 8);
    let mut m = [ONE_60 - (square >> 16), keep >> 8, -(square >> 8), keep];
    for _ in 0..8 {
        let [a, b, c, d] = m;
        m = [a * a + b * c, a * b + b * d, c * a + d * c, c * b + d * d].map(|v| v >> 60);
    }
    m.map(|v| ((v + (1 << 31)) >> 32) as i32)
}

impl SpringRig3d {
    /// `tick_rate` is that of the game, up to 1000.
    pub fn new(
        rig: &SkeletonData3d,
        tick_rate: u32,
        springs: impl IntoIterator<Item = SpringBone3d>,
    ) -> Result<Self, Skel3dError> {
        let mut given: Vec<SpringBone3d> = springs.into_iter().collect();
        given.sort_by_key(|s| s.bone);
        check_bones(rig, given.iter().map(|s| s.bone))?;
        let rate = tick_rate.clamp(1, 1000) as i32;
        let rest = rig.setup_pose_eval();
        let made = |s: &SpringBone3d| {
            let tail = match s.tail {
                Vec3Fx::ZERO => bone_end(rig, s.bone),
                given => given,
            };
            let length = rest.world_affine(s.bone).apply_vector(tail).length();
            let Some(out) = q30::of(tail).filter(|_| length > Fx::ZERO) else {
                let problem = "has no length, so it needs a `tail`";
                return Err(Skel3dError::BadJoint {
                    bone: s.bone,
                    problem,
                });
            };
            let fastest = Fx::ratio(rate, 4).min(Fx::from_int(20));
            let hertz = s.hertz.clamp(Fx::ratio(1, 10), fastest);
            let damping = s.damping.clamp(Fx::ratio(1, 20), Fx::from_int(4));
            let angle = (i128::from(hertz.0) * FULL_TURN / i128::from(rate)) >> 16;
            let square = (angle * angle) >> 28;
            let most = Fx::from_int(200);
            let gravity = i128::from(s.gravity.clamp(-most, most).0);
            let fall = (gravity << 60) / (i128::from(length.0) * i128::from(rate * rate));
            let fall = fall.clamp(-ONE_60, ONE_60);
            let sag = (fall << 30) / square;
            let one = (ONE_60 << 16) / (i128::from(length.0) * i128::from(rate * rate));
            let lean = (one << 30) / square;
            Ok(Spring {
                bone: s.bone,
                feeds: false,
                out,
                length: length.0,
                tick: one_tick(square, fall, damping),
                sag: sag.clamp(-MOST_LENGTHS, MOST_LENGTHS) as i64,
                max_angle: s.max_angle.min(Angle::HALF_TURN),
                drag: s.drag.clamp(Fx::ZERO, Fx::ONE),
                parent_drag: s.parent_drag.clamp(Fx::ZERO, Fx::ONE),
                max_twist: s.max_twist.min(Angle::HALF_TURN),
                radius: Fx::ZERO,
                groups: 0,
                touches: [0; 2],
                lean: lean as i64,
                wind: Fx::ZERO,
                soft: false,
            })
        };
        let made: Vec<Spring> = given.iter().map(made).collect::<Result<_, _>>()?;
        let root = rig.root_transform();
        let into_rig = root.inverse().unwrap_or(Affine3::IDENTITY);
        Ok(Self {
            springs: in_rows(rig, made),
            into_rig,
            root_rot: QuatFx::look_rotation(root.cols[2].neg(), root.cols[1]),
            lift: into_rig.apply_vector(root.translation),
            colliders: Vec::new(),
            touches: Vec::new(),
            tick_rate: rate as u32,
        })
    }

    /// What only depends on the skeleton is left to the hash of that.
    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(self.springs.len() as u32);
        for s in &self.springs {
            h.write_u32(u32::from(s.bone.0));
            s.out.into_iter().for_each(|c| h.write_i32(c));
            h.write_i32(s.length);
            s.tick.into_iter().for_each(|c| h.write_i32(c));
            h.write_u32((s.sag >> 32) as u32);
            h.write_u32(s.sag as u32);
            h.write_u32(s.max_angle.0);
            h.write_fx(s.drag);
            if s.parent_drag != Fx::ONE {
                h.write_fx(s.parent_drag);
            }
            if s.max_twist != Angle::ZERO {
                // No share looks like this.
                h.write_u32(u32::MAX);
                h.write_u32(s.max_twist.0);
            }
            if s.radius != Fx::ZERO || s.groups != 0 {
                h.write_u32(u32::MAX - 1);
                h.write_fx(s.radius);
                h.write_u32(s.groups);
            }
            if s.wind != Fx::ZERO {
                h.write_u32(u32::MAX - 3);
                h.write_fx(s.wind);
                h.write_u32(self.tick_rate);
            }
            if s.soft {
                h.write_u32(u32::MAX - 4);
            }
        }
        Self::hash_colliders(&self.colliders, h);
    }
}

/// The furthest that gravity moves a goal: 64 lengths, which is straight down but for a degree.
const MOST_LENGTHS: i128 = 64 << 30;

/// Where a bone ends as far as the skeleton shows, in the bone's own space.
pub(crate) fn bone_end(rig: &SkeletonData3d, bone: Bone3dId) -> Vec3Fx {
    let mut children = rig.bones().iter().filter(|b| b.parent == Some(bone));
    let own = &rig.bones()[usize::from(bone.0)];
    if let Some(child) = children.next() {
        child.rest_pos
    } else {
        own.rest_rot.conjugate().rotate(own.rest_pos)
    }
}

/// Puts each row of springs together, from the top down. `springs` is in the order of the bones, parents first.
fn in_rows(rig: &SkeletonData3d, springs: Vec<Spring>) -> Vec<Spring> {
    let parent = |s: &Spring| rig.bones()[usize::from(s.bone.0)].parent;
    let find = |bone: Bone3dId| springs.binary_search_by_key(&bone, |s| s.bone).ok();
    let mut below = vec![Vec::new(); springs.len()];
    let mut next = Vec::new();
    for (i, s) in springs.iter().enumerate().rev() {
        match parent(s).and_then(find) {
            Some(over) => below[over].push(i),
            None => next.push(i),
        }
    }
    let mut rows: Vec<Spring> = Vec::with_capacity(springs.len());
    while let Some(i) = next.pop() {
        next.append(&mut below[i]);
        if let Some(last) = rows.last_mut() {
            last.feeds = parent(&springs[i]) == Some(last.bone);
        }
        rows.push(springs[i]);
    }
    rows
}

/// What one spring keeps from tick to tick, in the skeleton's space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Point {
    /// From the start of the bone to its end, and the end's speed in lengths a tick, with 30 digits.
    dir: Dir,
    speed: [i32; 3],
    #[serde(with = "game::serde_vec3")]
    start: Vec3Fx,
}

/// How a spring turns about its own length.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Roll {
    /// The animated rotation of the bone at the last step, in the skeleton's space.
    was: [i32; 4],
    /// How far the bone is turned from the animated way, and how fast it turns in a tick, both as an [`Angle`] is.
    off: i32,
    speed: i32,
}

/// How the springs of one character swing now. It belongs in the game's state, one for each character.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpringState3d {
    started: bool,
    #[serde(with = "game::serde_pos3")]
    root_pos: WorldPos3,
    #[serde(with = "game::serde_quat")]
    root_rot: QuatFx,
    points: Vec<Point>,
    /// How the bone above each spring was turned, in the skeleton's space. Empty if every spring feels all of that.
    #[serde(default)]
    above: Vec<[i32; 4]>,
    /// One for each spring, or none if no spring may twist.
    #[serde(default)]
    rolls: Vec<Roll>,
    #[serde(skip)]
    room: Room<Vec<Solid>>,
}

impl SpringState3d {
    pub fn new() -> Self {
        Self::default()
    }

    /// Lets every spring start again at rest in the next step, for a character that appears or changes completely.
    pub fn reset(&mut self) {
        self.started = false;
    }

    /// Tells that the character was put at `root` without moving there, so that nothing trails. The swing goes on.
    pub fn teleport(&mut self, root: Pose3d) {
        (self.root_pos, self.root_rot) = (root.pos, root.rot);
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(u32::from(self.started));
        for i in 0..3 {
            h.write_i32(self.root_pos.chunk[i]);
            h.write_fx(self.root_pos.local[i]);
        }
        for c in self.root_rot.components_q30() {
            h.write_i32(c);
        }
        h.write_u32(self.points.len() as u32);
        for p in &self.points {
            for c in p.dir.into_iter().chain(p.speed) {
                h.write_i32(c);
            }
            for c in [p.start.x, p.start.y, p.start.z] {
                h.write_fx(c);
            }
        }
        self.above.iter().flatten().for_each(|&c| h.write_i32(c));
        for r in &self.rolls {
            let rest = [r.off, r.speed];
            r.was.into_iter().chain(rest).for_each(|c| h.write_i32(c));
        }
    }
}

/// What a step of the springs takes in besides the pose, for [`SpringRig3d::step_in`]. The default has none of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct SpringWorld3d<'a> {
    pub wind: Wind3d,
    /// Holds the pose to these limits at the end of the step, as [`JointLimits3d::clamp`] does. Those of springs with
    /// [`SpringRig3d::with_soft_limits`] give way to colliders.
    pub limits: Option<(&'a SkeletonData3d, &'a JointLimits3d)>,
    /// What pushes the springs in this tick besides the colliders on the character's own bones.
    pub colliders: &'a [WorldCollider3d],
}

/// How the character moved since the last step, as a spring with this `drag` feels it.
struct Moved {
    drag: Fx,
    turn: Option<QuatFx>,
    shift: Vec3Fx,
}

/// What is around the character in this tick, in the skeleton's space.
struct Around<'a> {
    down: Vec3Fx,
    /// The wind, turned as `down` is, and as it was given.
    wind: Vec3Fx,
    gusts: &'a Wind3d,
    tick_rate: u32,
    solids: &'a [Solid],
    /// Those of the world.
    others: &'a [Solid],
    touches: &'a [u32],
}

/// A bone's place, for the springs that hang on it.
type Place = (Affine3, QuatFx);

/// The places of the spring before this one and of the last bone that was looked up.
#[derive(Default)]
struct Places([Option<(Bone3dId, Place)>; 2]);

impl Places {
    fn above(&mut self, pose: &Pose3dEval, bone: usize) -> Place {
        match pose.parents.get(bone).copied().flatten() {
            None => (Affine3::IDENTITY, QuatFx::IDENTITY),
            Some(p) => match self.0.into_iter().flatten().find(|b| b.0 == p) {
                Some((_, place)) => place,
                None => self.0[1].insert((p, pose.world_trs(p))).1,
            },
        }
    }

    /// Keeps the place of a bone that hangs on `above`.
    fn keep(&mut self, pose: &Pose3dEval, bone: Bone3dId, above: Place) {
        let own = pose.local[usize::from(bone.0)];
        let place = above.0.then(Affine3::from_trs(own.pos, own.rot, own.scale));
        self.0[0] = Some((bone, (place, above.1.mul(own.rot))));
    }
}

/// So near to rest, and so slow, a spring is at rest: 0.007 degrees, and a tenth of that in 240 ticks.
const NEAR: i64 = 1 << 17;
const SLOW: i64 = 1 << 13;
/// The same for a turn about the bone's length, as an [`Angle`], and what rounding may make of a tick without a turn.
const NEAR_ROLL: i64 = 1 << 16;
const SLOW_ROLL: i64 = 1 << 12;
const NO_ROLL: i64 = 1 << 14;
/// A bone that lies on a collider and whose end moves less than this in a tick, half a millionth of its length, lies still.
const STILL: i64 = 1 << 9;
/// How often a bone is brought out of its colliders and back within its bound, one after the other, until it is both.
const ROUNDS: usize = 4;
/// What a round leaves is rounding, or another collider that is nearly as near: this part of the reach.
const ROUGH: i64 = 1 << 12;
/// How often the way from a soft limit to where a bone is free is halved.
const HALVINGS: usize = 16;

fn add(a: [i64; 3], b: [i64; 3], times: i64) -> [i64; 3] {
    std::array::from_fn(|i| a[i] + b[i] * times)
}

/// How far `v` goes along `dir`, and the rest of it.
fn split(v: [i64; 3], dir: Dir) -> (i64, [i64; 3]) {
    let sum: i128 = (0..3).map(|i| i128::from(v[i]) * i128::from(dir[i])).sum();
    let along = (sum >> 30) as i64;
    let part = dir.map(|d| ((i128::from(d) * i128::from(along)) >> 30) as i64);
    (along, add(v, part, -1))
}

/// `v`, of up to 2 with 30 digits, turned. Halved on the way to stay in the range of an `Fx`.
fn spin(turn: QuatFx, v: [i64; 3]) -> [i64; 3] {
    let v = turn.rotate(q30::as_vec(v.map(|c| (c >> 1) as i32)));
    [v.x, v.y, v.z].map(|c| i64::from(c.0) << 1)
}

/// A rotation from a state. A save may hold anything.
fn loaded([x, y, z, w]: [i32; 4]) -> QuatFx {
    QuatFx::from_q30_normalized(x, y, z, w)
}

impl Point {
    /// The point taken along with the bone above, by `turn` and by what is not `felt` of the way of its start to `start`.
    fn carried(&self, turn: QuatFx, start: Vec3Fx, felt: Fx) -> Self {
        let spun = |v: [i32; 3]| {
            let most = i64::from(i32::MAX);
            spin(turn, v.map(i64::from)).map(|c| c.clamp(-most, most) as i32)
        };
        Self {
            dir: spun(self.dir),
            speed: spun(self.speed),
            start: start.add_sat(self.start.sub_sat(start).scale_sat(felt)),
        }
    }
}

impl SpringRig3d {
    /// Lets the springs follow `pose`, which has this tick's clips and inverse kinematics, and turns its bones to where
    /// they swing. `root` is where the character is drawn. Call it once a tick, before [`JointLimits3d::clamp`].
    ///
    /// [`JointLimits3d::clamp`]: crate::JointLimits3d::clamp
    pub fn step(&self, state: &mut SpringState3d, root: Pose3d, pose: &mut Pose3dEval) {
        self.step_in_wind(state, root, pose, &Wind3d::default());
    }

    /// As [`Self::step`], in this tick's wind.
    pub fn step_in_wind(
        &self,
        state: &mut SpringState3d,
        root: Pose3d,
        pose: &mut Pose3dEval,
        wind: &Wind3d,
    ) {
        let world = SpringWorld3d {
            wind: *wind,
            ..SpringWorld3d::default()
        };
        self.step_in(state, root, pose, &world);
    }

    /// As [`Self::step`], with all that is around the character in this tick. With `limits` it takes the place of
    /// [`JointLimits3d::clamp`] too.
    pub fn step_in(
        &self,
        state: &mut SpringState3d,
        root: Pose3d,
        pose: &mut Pose3dEval,
        world: &SpringWorld3d<'_>,
    ) {
        let wind = &world.wind;
        let count = self.springs.len();
        let shares = self.springs.iter().any(|s| s.parent_drag != Fx::ONE);
        let turns = if shares { count } else { 0 };
        let twists = self.springs.iter().any(|s| s.max_twist != Angle::ZERO);
        let rolls = if twists { count } else { 0 };
        let fresh = !state.started
            || state.points.len() != count
            || state.above.len() != turns
            || state.rolls.len() != rolls;
        if fresh {
            state.points.clear();
            state.points.resize(count, Point::default());
            state.above.clear();
            state.above.resize(turns, [0; 4]);
            state.rolls.clear();
            state.rolls.resize(rolls, Roll::default());
            state.started = true;
            state.teleport(root);
        }
        let upright = root.rot.conjugate();
        let into_rig = |v: Vec3Fx| self.into_rig.apply_vector(upright.rotate(v));
        let own = self.place(pose, root, world.colliders, &mut state.room.0);
        let (solids, others) = state.room.0.split_at(own);
        let around = Around {
            down: into_rig(Vec3Fx::Y.neg()),
            wind: into_rig(wind.push),
            gusts: wind,
            tick_rate: self.tick_rate,
            solids,
            others,
            touches: &self.touches,
        };
        let shift = into_rig(state.root_pos.delta_to(root.pos));
        let turn = (state.root_rot != root.rot).then(|| {
            let turn = upright.mul(state.root_rot);
            self.root_rot.conjugate().mul(turn).mul(self.root_rot)
        });
        (state.root_pos, state.root_rot) = (root.pos, root.rot);
        let felt = |drag: Fx| Moved {
            drag,
            turn: turn.map(|t| QuatFx::IDENTITY.slerp(t, drag)),
            shift: shift.scale_sat(drag),
        };
        let mut moved = felt(Fx::ONE);
        let mut places = Places::default();
        let mut turns = state.above.iter_mut();
        let mut rolls = state.rolls.iter_mut();
        for (s, point) in self.springs.iter().zip(&mut state.points) {
            let (turned, roll) = (turns.next(), rolls.next());
            let i = usize::from(s.bone.0);
            let Some(&own) = pose.local.get(i) else {
                continue;
            };
            let place = places.above(pose, i);
            if moved.drag != s.drag {
                moved = felt(s.drag);
            }
            let aimed = place.1.mul(own.rot);
            let start = place.0.apply(own.pos).add_sat(self.lift);
            let aim = q30::rotate(aimed, s.out);
            let mut taken = QuatFx::IDENTITY;
            if let Some(was) = turned {
                let was = loaded(std::mem::replace(was, place.1.components_q30()));
                if !fresh && s.parent_drag != Fx::ONE {
                    let turn = place.1.mul(was.conjugate());
                    taken = QuatFx::IDENTITY.slerp(turn, Fx::ONE - s.parent_drag);
                    *point = point.carried(taken, start, s.parent_drag);
                }
            }
            *point = s.swing(point, &moved, aim, start, &around, fresh);
            let mut off = 0;
            if let Some(roll) = roll.filter(|_| s.max_twist != Angle::ZERO) {
                let was = taken.mul(loaded(roll.was));
                let was = moved.turn.map_or(was, |turn| turn.mul(was));
                *roll = s.roll(roll, was, aimed, fresh);
                off = i64::from(roll.off);
            }
            if off != 0 || (0..3).any(|k| point.dir[k] != aim[k]) {
                let mut turned = q30::turn_between(aim, point.dir).mul(aimed);
                if off != 0 {
                    turned = turned.mul(q30::about(s.out, off));
                }
                pose.local[i].rot = place.1.conjugate().mul(turned);
            }
            if s.feeds {
                places.keep(pose, s.bone, place);
            }
        }
        if let Some((rig, limits)) = world.limits {
            limits.clamp(rig, pose);
            self.give_way(&state.points, &around, pose);
        }
    }

    /// Brings the bones with soft limits, which `pose` is within, out of the colliders again.
    fn give_way(&self, points: &[Point], around: &Around<'_>, pose: &mut Pose3dEval) {
        let mut places = Places::default();
        for (s, point) in self.springs.iter().zip(points) {
            let i = usize::from(s.bone.0);
            let Some(&own) = pose.local.get(i).filter(|_| s.soft) else {
                continue;
            };
            let place = places.above(pose, i);
            let held = place.1.mul(own.rot);
            let stick = s.stick(place.0.apply(own.pos).add_sat(self.lift));
            let dir = q30::rotate(held, s.out);
            if s.is_in(around, &stick, dir) {
                // The bones above it were held too, so the place where the spring had it may be in one by now.
                let mut free = point.dir;
                s.push_out(around, &stick, &mut free, &mut [0; 3], |_, _| ());
                if let Some(way) = s.between(around, &stick, dir, free) {
                    let turned = q30::turn_between(dir, way).mul(held);
                    pose.local[i].rot = place.1.conjugate().mul(turned);
                }
            }
            if s.feeds {
                places.keep(pose, s.bone, place);
            }
        }
    }
}

impl Spring {
    fn within(&self, around: &Around<'_>, aim: Dir, dir: Dir) -> Option<Dir> {
        let cos = self.max_angle.cos();
        let least = i64::from(cos.0) << 14;
        let others = || around.others.iter().any(|o| o.groups & self.groups != 0);
        if self.touches[0] != self.touches[1] || others() {
            // An end that a collider presses on its bound must not jump to it, so here the bound has 30 digits.
            let near = q30::dot(aim, dir) < least + (1 << 15);
            let sin = self.max_angle.sin();
            let [cos, sin, _] = q30::unit([cos.0, sin.0, 0].map(i64::from)).filter(|_| near)?;
            return (q30::dot(aim, dir) < i64::from(cos)).then(|| {
                let side = q30::unit(q30::beside(dir, aim)).unwrap_or_else(|| q30::square_to(aim));
                collide::mix(aim, cos.into(), side, sin.into()).unwrap_or(aim)
            });
        }
        (q30::dot(aim, dir) < least).then(|| q30::at_angle(aim, dir, self.max_angle))
    }

    /// How far the wind moves the goal.
    fn blown(&self, around: &Around<'_>) -> [i64; 3] {
        let share = self.wind * around.gusts.share(self.bone, around.tick_rate);
        [around.wind.x, around.wind.y, around.wind.z].map(|c| {
            let push = (i128::from(c.0) * i128::from(share.0)) >> 16;
            let way = (push * i128::from(self.lean)) >> 16;
            way.clamp(-MOST_LENGTHS, MOST_LENGTHS) as i64
        })
    }

    /// Brings the end within `max_angle` and takes the speed away that points out of it.
    fn bound(&self, around: &Around<'_>, aim: Dir, dir: &mut Dir, speed: &mut [i64; 3]) {
        let Some(edge) = self.within(around, aim, *dir) else {
            return;
        };
        *dir = edge;
        let cos = i64::from(self.max_angle.cos().0);
        let outward =
            std::array::from_fn(|i| ((i64::from(edge[i]) * cos) >> 16) - i64::from(aim[i]));
        // A bound of 0 has no outward: nothing moves.
        *speed = match q30::unit(outward).map(|o| split(*speed, o)) {
            Some((along, _)) if along <= 0 => *speed,
            Some((_, inside)) => inside,
            None => [0; 3],
        };
    }

    fn stick(&self, start: Vec3Fx) -> Stick {
        Stick {
            start,
            length: i64::from(self.length.max(1)),
            radius: self.radius,
        }
    }

    /// The colliders that push it.
    fn solids<'a>(&self, around: &Around<'a>) -> impl Iterator<Item = &'a Solid> + use<'a> {
        let groups = self.groups;
        let others = around.others.iter();
        let others = others.filter(move |o| o.groups & groups != 0);
        let [from, to] = self.touches.map(|i| i as usize);
        let (solids, mine) = (around.solids, around.touches.get(from..to));
        let mine = mine.unwrap_or_default().iter();
        mine.filter_map(move |&i| solids.get(i as usize))
            .chain(others)
    }

    fn is_in(&self, around: &Around<'_>, stick: &Stick, dir: Dir) -> bool {
        self.solids(around)
            .any(|solid| solid.holds(stick, dir, ROUGH))
    }

    /// The first way out of the colliders on the turn from `held`, which is in one, to `free`. Nothing if that is in one too.
    fn between(&self, around: &Around<'_>, stick: &Stick, held: Dir, free: Dir) -> Option<Dir> {
        if self.is_in(around, stick, free) {
            return None;
        }
        let (mut inside, mut outside) = (held, free);
        for _ in 0..HALVINGS {
            let Some(middle) = collide::mix(inside, 1, outside, 1) else {
                break;
            };
            if self.is_in(around, stick, middle) {
                inside = middle;
            } else {
                outside = middle;
            }
        }
        Some(outside)
    }

    /// Brings the bone out of the colliders and takes the speed away that points into them. The bound has the last word, but
    /// for a soft one. Says whether it touches any.
    fn keep_out(
        &self,
        around: &Around<'_>,
        (aim, start): (Dir, Vec3Fx),
        dir: &mut Dir,
        speed: &mut [i64; 3],
    ) -> bool {
        let stick = self.stick(start);
        if !self.soft {
            return self.push_out(around, &stick, dir, speed, |dir, speed| {
                self.bound(around, aim, dir, speed);
            });
        }
        let touches = self.push_out(around, &stick, dir, speed, |_, _| ());
        let Some(edge) = self.within(around, aim, *dir) else {
            return touches;
        };
        if self.is_in(around, &stick, edge)
            && let Some(way) = self.between(around, &stick, edge, *dir)
        {
            *dir = way;
            return true;
        }
        self.bound(around, aim, dir, speed);
        touches
    }

    /// Brings the bone out of one collider after the other, with `then` after each round.
    fn push_out(
        &self,
        around: &Around<'_>,
        stick: &Stick,
        dir: &mut Dir,
        speed: &mut [i64; 3],
        then: impl Fn(&mut Dir, &mut [i64; 3]),
    ) -> bool {
        for round in 0..ROUNDS {
            let slack = (round > 0).then_some(ROUGH);
            let mut pushed = false;
            for solid in self.solids(around) {
                let Some((edge, out)) = solid.push(stick, *dir, slack) else {
                    continue;
                };
                (*dir, pushed) = (edge, true);
                if let Some((along, beside)) = out.map(|out| split(*speed, out))
                    && along < 0
                {
                    *speed = beside;
                }
            }
            if !pushed {
                return round > 0;
            }
            then(dir, speed);
        }
        true
    }

    /// One tick of the turn about the bone's length, which the animation took from `before` to `aimed`.
    fn roll(&self, roll: &Roll, before: QuatFx, aimed: QuatFx, fresh: bool) -> Roll {
        let was = aimed.components_q30();
        let still = Roll {
            was,
            ..Roll::default()
        };
        if fresh {
            return still;
        }
        let went = twist(before.conjugate().mul(aimed), self.out);
        let went = if went.abs() > NO_ROLL { went } else { 0 };
        let [off, speed] = [i64::from(roll.off) - went, i64::from(roll.speed)].map(i128::from);
        let row = |a: i32, b: i32| (i128::from(a) * off + i128::from(b) * speed + (1 << 27)) >> 28;
        let [a, b, c, d] = self.tick;
        // One short of half a turn, which is as far the other way.
        let most = i128::from(self.max_twist.0.min(i32::MAX as u32));
        let (all, speed) = (row(a, b), row(c, d));
        let off = all.clamp(-most, most);
        let outward = off != all && (speed > 0) == (all > 0);
        let most = i128::from(i32::MAX);
        let speed = if outward { 0 } else { speed.clamp(-most, most) };
        if off.abs() < i128::from(NEAR_ROLL) && speed.abs() < i128::from(SLOW_ROLL) {
            return still;
        }
        Roll {
            was,
            off: off as i32,
            speed: speed as i32,
        }
    }

    /// One tick of the point, whose bone starts at `start` now and is animated to point at `aim`.
    fn swing(
        &self,
        was: &Point,
        moved: &Moved,
        aim: Dir,
        start: Vec3Fx,
        around: &Around<'_>,
        fresh: bool,
    ) -> Point {
        let down = around.down;
        let sag = [down.x, down.y, down.z].map(|c| {
            let sag = (i128::from(c.0) * i128::from(self.sag)) >> 16;
            sag.clamp(-MOST_LENGTHS, MOST_LENGTHS) as i64
        });
        let calm = self.wind == Fx::ZERO || around.wind == Vec3Fx::ZERO;
        let sag = if calm {
            sag
        } else {
            add(sag, self.blown(around), 1)
        };
        let goal = add(aim.map(i64::from), sag, 1);
        let rest = if calm && self.sag == 0 {
            aim
        } else {
            let dir = q30::unit(goal).unwrap_or(aim);
            self.within(around, aim, dir).unwrap_or(dir)
        };
        if fresh {
            let mut dir = rest;
            self.keep_out(around, (aim, start), &mut dir, &mut [0; 3]);
            return Point {
                dir,
                speed: [0; 3],
                start,
            };
        }
        // A save may hold anything.
        let mut dir = was.dir.map(|c| i64::from(c).clamp(-q30::ONE, q30::ONE));
        let mut speed = was.speed.map(i64::from);
        let mut from = was.start;
        if let Some(turn) = moved.turn {
            (dir, speed, from) = (spin(turn, dir), spin(turn, speed), turn.rotate(from));
        }
        // How far the start of the bone went, in lengths.
        let went = start.sub_sat(from.sub_sat(moved.shift));
        let length = i64::from(self.length.max(1));
        let went = [went.x, went.y, went.z]
            .map(|c| ((i64::from(c.0) << 30) / length).clamp(-(16 << 30), 16 << 30));
        let before = dir;
        let off = add(add(dir, went, -1), goal, -1);
        let row = |a: i32, b: i32| -> [i64; 3] {
            std::array::from_fn(|i| {
                let sum = i128::from(a) * i128::from(off[i]) + i128::from(b) * i128::from(speed[i]);
                ((sum + (1 << 27)) >> 28) as i64
            })
        };
        let [a, b, c, d] = self.tick;
        let mut dir = q30::unit(add(goal, row(a, b), 1)).unwrap_or(aim);
        // The speed seen from the start of the bone, without what would stretch the bone or leave the bound.
        let mut speed = add(row(c, d), went, -1);
        if !self.soft {
            self.bound(around, aim, &mut dir, &mut speed);
        }
        let touching = self.keep_out(around, (aim, start), &mut dir, &mut speed);
        speed = split(speed, dir).1;
        let near = (0..3).all(|i| i64::from(dir[i]).abs_diff(i64::from(rest[i])) < NEAR as u64);
        if touching {
            let way: [i64; 3] = std::array::from_fn(|i| i64::from(dir[i]) - before[i]);
            // It sticks within a hundredth of its length of where the spring would bring it. Without this the rounding of a tick
            // could turn an end that is pressed on a collider to and fro for ever.
            let still = (((1 << 28) - i64::from(a)) * (q30::ONE / 100)) >> 28;
            if went == [0; 3] && way.iter().all(|c| c.abs() < still.max(STILL)) {
                (dir, speed) = (before.map(|c| c as i32), [0; 3]);
            }
            // It rubs, and an end that is held between two sides is not as fast as the pull on it makes it seem.
            speed = speed.map(|c| c - c / 16);
            let [fast, far] = [speed, way].map(|v| i128::from(collide::long(v)));
            if fast > far {
                speed = speed.map(|c| (i128::from(c) * far / fast) as i64);
            }
        } else if near && speed.iter().all(|c| c.abs() < SLOW) {
            (dir, speed) = (rest, [0; 3]);
        }
        let most = i64::from(i32::MAX);
        Point {
            dir,
            speed: add(speed, went, 1).map(|c| c.clamp(-most, most) as i32),
            start,
        }
    }
}
