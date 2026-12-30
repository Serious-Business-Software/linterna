//! Bones that follow the animation late and swing past it (joint limits and springs contract, JSP-8 to JSP-18).

use crate::data::{Bone3dId, Skel3dError, SkeletonData3d, affine3_serde};
use crate::limits::{angle_serde, check_bones};
use crate::q30::{self, Dir};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, isqrt_u128};
use game::StateHasher;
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
    /// How much of the character's own movement and turning it feels, 0 to 1.
    #[serde(with = "game::serde_fx")]
    pub drag: Fx,
}

impl SpringBone3d {
    /// 3 swings a second with damping of a half, no gravity, up to 60 degrees and a quarter of the character's movement.
    pub fn new(bone: Bone3dId) -> Self {
        Self {
            bone,
            tail: Vec3Fx::ZERO,
            hertz: Fx::from_int(3),
            damping: Fx::ratio(1, 2),
            gravity: Fx::ZERO,
            max_angle: Angle::from_degrees(60),
            drag: Fx::ratio(1, 4),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Spring {
    bone: Bone3dId,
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
}

/// The springs of one skeleton, worked out for one tick rate. Keep it beside the [`SkeletonData3d`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpringRig3d {
    /// Every spring after those above it, and right after its parent where it can be.
    springs: Vec<Spring>,
    /// Takes a direction of the character's space to the skeleton's, whose root may be turned and scaled.
    #[serde(with = "affine3_serde")]
    into_rig: Affine3,
    #[serde(with = "game::serde_quat")]
    root_rot: QuatFx,
    /// Where the character's origin is, seen from the skeleton's.
    #[serde(with = "game::serde_vec3")]
    lift: Vec3Fx,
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
            let tail = tail(rig, s);
            let length = rest.world_trs(s.bone).0.apply_vector(tail).length();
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
            Ok(Spring {
                bone: s.bone,
                feeds: false,
                out,
                length: length.0,
                tick: one_tick(square, fall, damping),
                sag: sag.clamp(-MOST_LENGTHS, MOST_LENGTHS) as i64,
                max_angle: s.max_angle.min(Angle::HALF_TURN),
                drag: s.drag.clamp(Fx::ZERO, Fx::ONE),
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
        }
    }
}

/// The furthest that gravity moves a goal: 64 lengths, which is straight down but for a degree.
const MOST_LENGTHS: i128 = 64 << 30;

fn tail(rig: &SkeletonData3d, s: &SpringBone3d) -> Vec3Fx {
    let mut children = rig.bones().iter().filter(|b| b.parent == Some(s.bone));
    let own = &rig.bones()[usize::from(s.bone.0)];
    if s.tail != Vec3Fx::ZERO {
        s.tail
    } else if let Some(child) = children.next() {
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
