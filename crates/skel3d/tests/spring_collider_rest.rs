//! A row of bones that something presses on its colliders comes to rest there and then keeps every bit, whatever side it came
//! from and however the colliders lie.

use fixed::{Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, Pose3dEval, SkeletonData3d, SpringBone3d, SpringCollider3d, SpringFeel3d,
    SpringRig3d, SpringState3d,
};

const ROOT: Bone3dId = Bone3dId(0);
const LINKS: u16 = 4;

fn vec(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 100), Fx::ratio(y, 100), Fx::ratio(z, 100))
}

/// Bones that hang in a row from bone 0, the first at `top` and each `long` hundredths long.
fn row(top: Vec3Fx, long: i32) -> SkeletonData3d {
    let bone = |i: u16| BoneData3d {
        name: format!("b{i}"),
        parent: i.checked_sub(1).map(Bone3dId),
        rest_pos: match i {
            0 => Vec3Fx::ZERO,
            1 => top,
            _ => vec(0, -long, 0),
        },
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new((0..=LINKS).map(bone).collect()).unwrap()
}

fn springs(rig: &SkeletonData3d, spring: SpringBone3d, set: &[SpringCollider3d]) -> SpringRig3d {
    let links = || (1..=LINKS).map(Bone3dId);
    let springs = SpringRig3d::new(rig, 60, links().map(|bone| SpringBone3d { bone, ..spring }));
    let springs = springs.unwrap().with_colliders(rig, set.iter().copied());
    let feels = links().map(|b| SpringFeel3d {
        groups: 1,
        radius: Fx::ratio(2, 100),
        ..SpringFeel3d::new(b)
    });
    springs.unwrap().feeling(rig, feels).unwrap()
}

/// The tick from which the pose and the state keep every bit, for at least 100 ticks.
fn rests(rig: &SkeletonData3d, springs: &SpringRig3d, root: impl Fn(i32) -> Pose3d) -> i32 {
    let mut state = SpringState3d::new();
    let mut last: Option<(Pose3dEval, SpringState3d)> = None;
    let mut since = 0;
    for tick in 0..4_000 {
        let mut pose = rig.setup_pose_eval();
        springs.step(&mut state, root(tick), &mut pose);
        let now = Some((pose, state.clone()));
        if now != last {
            since = tick;
        }
        if tick >= since + 100 {
            return since;
        }
        last = now;
    }
    panic!("it still moves after 4,000 ticks");
}

#[test]
fn a_row_that_lies_across_a_leg_does_not_flip_from_side_to_side() {
    // The character lies on its side, so gravity presses the row on the leg. The first link is longer than the way to the far
    // side of the leg, so the end of it can lie on either side.
    for (x, thick) in [(30, 20), (30, 10), (40, 20), (20, 15), (-30, 20)] {
        let rig = row(vec(0, -50, 0), 50);
        let leg =
            SpringCollider3d::capsule(ROOT, vec(x, 0, 0), vec(x, -300, 0), Fx::ratio(thick, 100));
        let spring = SpringBone3d {
            hertz: Fx::ONE,
            gravity: Fx::from_int(20),
            max_angle: Angle::from_degrees(170),
            drag: Fx::ONE,
            ..SpringBone3d::new(ROOT)
        };
        let made = springs(&rig, spring, &[leg]);
        let pos = WorldPos3::ORIGIN;
        let side = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(-90));
        let lying = Pose3d { pos, rot: side };
        // At once, and after it has hung beside the leg.
        rests(&rig, &made, |_| lying);
        let falls = |tick: i32| {
            let rot = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(-tick.min(90)));
            Pose3d { pos, rot }
        };
        rests(&rig, &made, falls);
    }
}

struct Dice(u64);

impl Dice {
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
}

#[test]
fn a_row_among_balls_and_capsules_of_all_sorts_comes_to_rest() {
    for seed in 1..=60u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let rig = row(Vec3Fx::Y, 25);
        let many = dice.roll(1, 4);
        let set: Vec<SpringCollider3d> = (0..many)
            .map(|_| {
                let from = dice.vec(40).add(vec(0, 50, 0));
                let ball = dice.roll(0, 2) == 0;
                let to = if ball { from } else { from.add(dice.vec(60)) };
                SpringCollider3d::capsule(ROOT, from, to, Fx::ratio(dice.roll(3, 30), 100))
            })
            .collect();
        let spring = SpringBone3d {
            hertz: Fx::ratio(dice.roll(5, 60), 10),
            damping: Fx::ratio(dice.roll(1, 10), 10),
            gravity: Fx::from_int(dice.roll(0, 12)),
            max_angle: Angle::from_degrees(dice.roll(10, 170)),
            drag: Fx::ONE,
            parent_drag: Fx::ratio(dice.roll(0, 4), 4),
            ..SpringBone3d::new(ROOT)
        };
        let made = springs(&rig, spring, &set);
        let axis = dice.vec(100).normalize_or_zero();
        let tilt = dice.roll(0, 180);
        let since = rests(&rig, &made, |tick| Pose3d {
            pos: WorldPos3::ORIGIN.offset(vec(tick.min(30) * 3, 0, 0)),
            rot: QuatFx::from_axis_angle(axis, Angle::from_degrees(tilt)),
        });
        assert!(since < 1_500, "{seed}: {since}");
    }
}

#[test]
fn a_run_among_colliders_is_the_same_on_every_machine() {
    let rig = row(Vec3Fx::Y, 25);
    let leg = SpringCollider3d::capsule(ROOT, vec(5, 80, 0), vec(15, -20, 0), Fx::ratio(12, 100));
    let ball = SpringCollider3d::sphere(ROOT, vec(-9, 40, 4), Fx::ratio(15, 100));
    let spring = SpringBone3d {
        gravity: Fx::from_int(9),
        max_angle: Angle::from_degrees(40),
        drag: Fx::ONE,
        ..SpringBone3d::new(ROOT)
    };
    let made = springs(&rig, spring, &[leg, ball]);
    let mut state = SpringState3d::new();
    for tick in 0..200 {
        let root = Pose3d {
            pos: WorldPos3::ORIGIN.offset(vec(tick * 3, 0, 0)),
            rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(tick * 2)),
        };
        made.step(&mut state, root, &mut rig.setup_pose_eval());
    }
    let mut h = StateHasher::new();
    state.hash_into(&mut h);
    assert_eq!(
        h.finish(),
        StateHash {
            a: 3796513047,
            b: 1038149721
        }
    );
}
