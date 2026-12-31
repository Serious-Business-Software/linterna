//! Colliders keep all of a spring bone out, not only its end, and a bone that lies on one with its side lies still.

use fixed::{Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, Pose3dEval, SkeletonData3d, SpringBone3d,
    SpringCollider3d, SpringFeel3d, SpringRig3d, SpringState3d,
};

const ROOT: Bone3dId = Bone3dId(0);
const ARM: Bone3dId = Bone3dId(1);
const FIRST: u16 = 2;
/// How thick the bones are.
const THICK: Fx = Fx(655);
/// What rounding and four rounds may leave of the way out.
const SLACK: Fx = Fx(40);

fn vec(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 100), Fx::ratio(y, 100), Fx::ratio(z, 100))
}

/// A body with an arm, and `links` bones, each `long` hundredths, that hang in a row from (0, 1, 0).
fn rig(links: u16, long: i32) -> SkeletonData3d {
    let bone = |i: u16| BoneData3d {
        name: format!("b{i}"),
        parent: match i {
            0 => None,
            1 | FIRST => Some(ROOT),
            _ => Some(Bone3dId(i - 1)),
        },
        rest_pos: match i {
            0 | 1 => Vec3Fx::ZERO,
            FIRST => vec(0, 100, 0),
            _ => vec(0, -long, 0),
        },
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new((0..FIRST + links).map(bone).collect()).unwrap()
}

fn links(rig: &SkeletonData3d) -> impl Iterator<Item = Bone3dId> + use<> {
    (FIRST..rig.bones().len() as u16).map(Bone3dId)
}

fn springs(
    rig: &SkeletonData3d,
    long: i32,
    spring: SpringBone3d,
    set: &[SpringCollider3d],
) -> SpringRig3d {
    let made = links(rig).map(|bone| SpringBone3d {
        bone,
        tail: vec(0, -long, 0),
        ..spring
    });
    let feels = links(rig).map(|b| SpringFeel3d {
        groups: 1,
        radius: THICK,
        ..SpringFeel3d::new(b)
    });
    let springs = SpringRig3d::new(rig, 60, made).unwrap();
    let springs = springs.with_colliders(rig, set.iter().copied()).unwrap();
    springs.feeling(rig, feels).unwrap()
}

fn loose() -> SpringBone3d {
    SpringBone3d {
        hertz: Fx::ONE,
        damping: Fx::ratio(3, 10),
        gravity: Fx::from_int(5),
        max_angle: Angle::HALF_TURN,
        drag: Fx::ONE,
        ..SpringBone3d::new(ROOT)
    }
}

fn at(pos: Vec3Fx, degrees: i32) -> Pose3d {
    Pose3d {
        pos: WorldPos3::ORIGIN.offset(pos),
        rot: QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(degrees)),
    }
}

fn place(rig: &SkeletonData3d, pose: &Pose3dEval, bone: Bone3dId) -> Affine3 {
    let own = pose.local[usize::from(bone.0)];
    let own = Affine3::from_trs(own.pos, own.rot, own.scale);
    let over = rig.bones()[usize::from(bone.0)].parent;
    over.map_or(own, |p| place(rig, pose, p).then(own))
}

/// How far `p` is from the middle of `c`.
fn distance(rig: &SkeletonData3d, pose: &Pose3dEval, p: Vec3Fx, c: &SpringCollider3d) -> Fx {
    let on = place(rig, pose, c.bone);
    let (from, to) = (on.apply(c.from), on.apply(c.to));
    let way = to.sub(from);
    let long = way.dot_wide(way);
    let along = p.sub(from).dot_wide(way).clamp(0, long);
    let share = (along << 16).checked_div(long).unwrap_or(0);
    p.sub(from.add(way.scale(Fx(share as i32)))).length()
}

/// How far the bone is from the middle of `c` where it starts, and where it is nearest to it.
fn nearest(
    rig: &SkeletonData3d,
    pose: &Pose3dEval,
    bone: Bone3dId,
    c: &SpringCollider3d,
    long: i32,
) -> [Fx; 2] {
    let on = place(rig, pose, bone);
    let part = |i: i32| {
        distance(
            rig,
            pose,
            on.apply(vec(0, -long, 0).scale(Fx::ratio(i, 64))),
            c,
        )
    };
    [part(0), (0..=64).map(part).min().unwrap()]
}

#[test]
fn a_thin_pole_does_not_cut_through_a_long_bone() {
    // It comes from the side at half the height of the bone, where the end is out of its way all the time.
    let rig = rig(1, 100);
    let pole = SpringCollider3d::capsule(ARM, vec(0, 0, -80), vec(0, 0, 80), Fx::ratio(3, 100));
    let springs = springs(&rig, 100, loose(), &[pole]);
    let mut state = SpringState3d::new();
    for tick in 0..60 {
        let mut pose = rig.setup_pose_eval();
        pose.local[1].pos = vec(tick - 30, 50, 0);
        springs.step(&mut state, at(Vec3Fx::ZERO, 0), &mut pose);
        let [_, near] = nearest(&rig, &pose, Bone3dId(FIRST), &pole, 100);
        assert!(near >= pole.radius + THICK - SLACK, "{tick}: {near:?}");
        // Pushed ahead of it, not let through.
        let end = place(&rig, &pose, Bone3dId(FIRST)).apply(vec(0, -100, 0));
        assert!(tick < 40 || end.x > pose.local[1].pos.x, "{tick}: {end:?}");
    }
}

struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    fn roll(&mut self, low: i32, high: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + ((self.0 >> 20) % (high - low + 1) as u64) as i32
    }

    fn vec(&mut self, most: i32) -> Vec3Fx {
        let [x, y, z] = [0; 3].map(|_| self.roll(-most, most));
        vec(x, y, z)
    }

    /// A ball or a capsule somewhere about the middle of the row.
    fn collider(&mut self) -> SpringCollider3d {
        let from = self.vec(40).add(vec(0, 40, 0));
        let ball = self.roll(0, 3) == 0;
        let to = if ball { from } else { from.add(self.vec(70)) };
        SpringCollider3d::capsule(ROOT, from, to, Fx::ratio(self.roll(2, 25), 100))
    }
}

#[test]
fn no_part_of_a_bone_is_in_a_collider_or_deeper_than_its_start() {
    let rig = rig(3, 45);
    let mut touched = 0;
    for seed in 1..=150 {
        let mut dice = Dice::new(seed);
        let collider = dice.collider();
        let springs = springs(&rig, 45, loose(), &[collider]);
        let mut state = SpringState3d::new();
        let (way, tilt) = (dice.vec(3), dice.roll(-2, 2));
        for tick in 0..120 {
            let mut pose = rig.setup_pose_eval();
            let gone = way.scale(Fx::from_int(tick.min(50)));
            springs.step(&mut state, at(gone, tick.min(60) * tilt), &mut pose);
            for bone in links(&rig) {
                let [start, near] = nearest(&rig, &pose, bone, &collider, 45);
                let least = start.min(collider.radius + THICK);
                assert!(
                    near >= least - SLACK,
                    "{seed}, {tick}: {bone:?} {near:?} of {least:?} in {collider:?}"
                );
                touched += u32::from(near < collider.radius + THICK + SLACK);
            }
        }
    }
    assert!(touched > 2_000, "{touched}");
}

/// The tick from which the pose and the state keep every bit, for at least 200 ticks.
fn rests(rig: &SkeletonData3d, springs: &SpringRig3d, limits: &JointLimits3d, tilt: i32) -> i32 {
    let mut state = SpringState3d::new();
    let mut last = None;
    let mut since = 0;
    for tick in 0..3_000 {
        let mut pose = rig.setup_pose_eval();
        springs.step(&mut state, at(vec(tick.min(30) * 2, 0, 0), tilt), &mut pose);
        limits.clamp(rig, &mut pose);
        let now = Some((pose, state.clone()));
        if now != last {
            since = tick;
        }
        if tick >= since + 200 {
            return since;
        }
        last = now;
    }
    panic!("it still moves after 3,000 ticks");
}

#[test]
fn a_bone_that_lies_on_a_collider_with_its_side_does_not_move_a_bit() {
    let rig = rig(3, 45);
    let none = JointLimits3d::default();
    let cone = JointLimit3d::cone(Vec3Fx::Y.neg(), 12, 5);
    let tight = JointLimits3d::new(&rig, links(&rig).map(|b| (b, cone))).unwrap();
    for seed in 1..=60 {
        let mut dice = Dice::new(seed);
        let set: Vec<_> = (0..dice.roll(1, 3)).map(|_| dice.collider()).collect();
        let spring = SpringBone3d {
            gravity: Fx::from_int(dice.roll(0, 12)),
            max_angle: Angle::from_degrees(dice.roll(10, 170)),
            ..loose()
        };
        let springs = springs(&rig, 45, spring, &set);
        let tilt = dice.roll(-120, 120);
        for limits in [&none, &tight] {
            let since = rests(&rig, &springs, limits, tilt);
            assert!(since < 1_500, "{seed}: {since}");
        }
    }
}

#[test]
fn a_run_with_long_bones_is_the_same_on_every_machine() {
    let rig = rig(3, 45);
    let pole = SpringCollider3d::capsule(ROOT, vec(12, 30, -60), vec(9, 45, 60), THICK);
    let ball = SpringCollider3d::sphere(ROOT, vec(-9, 60, 4), Fx::ratio(8, 100));
    let run = || {
        let springs = springs(&rig, 45, loose(), &[pole, ball]);
        let mut state = SpringState3d::new();
        for tick in 0..200 {
            let root = at(vec(tick.min(90) * 3, 0, tick % 7), tick / 2);
            springs.step(&mut state, root, &mut rig.setup_pose_eval());
        }
        let mut h = StateHasher::new();
        state.hash_into(&mut h);
        h.finish()
    };
    let first = run();
    assert_eq!(run(), first);
    assert_eq!(
        first,
        StateHash {
            a: 4247129979,
            b: 697954380
        }
    );
}
