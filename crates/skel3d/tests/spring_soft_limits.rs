//! Limits of a spring that give way to colliders do so by as little as it takes, and those of all others do not.

use fixed::{Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, Pose3dEval, Skel3dError, SkeletonData3d,
    SpringBone3d, SpringCollider3d, SpringFeel3d, SpringRig3d, SpringState3d, SpringWorld3d,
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

fn soft(
    rig: &SkeletonData3d,
    long: i32,
    spring: SpringBone3d,
    set: &[SpringCollider3d],
) -> SpringRig3d {
    springs(rig, long, spring, set)
        .with_soft_limits(links(rig))
        .unwrap()
}

fn cones(rig: &SkeletonData3d, degrees: i32) -> JointLimits3d {
    let cone = JointLimit3d::cone(Vec3Fx::Y.neg(), degrees, 5);
    JointLimits3d::new(rig, links(rig).map(|b| (b, cone))).unwrap()
}

/// How far the bone leans from where it hangs at rest, in its parent.
fn lean(pose: &Pose3dEval, bone: Bone3dId) -> Fx {
    let off = pose.local[usize::from(bone.0)]
        .rot
        .angle_between(QuatFx::IDENTITY);
    off.to_degrees_fx().abs()
}

fn pole() -> SpringCollider3d {
    SpringCollider3d::capsule(ARM, vec(0, 0, -80), vec(0, 0, 80), Fx::ratio(5, 100))
}

/// A pole that goes slowly through where a long bone hangs and back: how near it gets to the bone's middle and how far the bone
/// leans at each tick.
fn swept(springs: &SpringRig3d, limits: &JointLimits3d) -> Vec<(Fx, Fx)> {
    let rig = rig(1, 100);
    let mut state = SpringState3d::new();
    let world = SpringWorld3d {
        limits: Some((&rig, limits)),
        ..SpringWorld3d::default()
    };
    let step = |tick: i32| {
        let mut pose = rig.setup_pose_eval();
        pose.local[1].pos = vec(20 - (tick - 50).abs(), 50, 0);
        springs.step_in(&mut state, at(Vec3Fx::ZERO, 0), &mut pose, &world);
        let bone = Bone3dId(FIRST);
        (
            nearest(&rig, &pose, bone, &pole(), 100)[1],
            lean(&pose, bone),
        )
    };
    (0..100).map(step).collect()
}

#[test]
fn a_soft_limit_or_bound_gives_way_to_a_pole_and_a_hard_one_does_not() {
    let rig = rig(1, 100);
    let least = pole().radius + THICK - SLACK;
    let tight = SpringBone3d {
        max_angle: Angle::from_degrees(10),
        ..loose()
    };
    let free = JointLimits3d::default();
    let narrow = cones(&rig, 10);
    let edge = Fx::from_int(10) + Fx::ratio(1, 10);
    for (spring, limits) in [(loose(), &narrow), (tight, &free), (tight, &narrow)] {
        let hard = swept(&springs(&rig, 100, spring, &[pole()]), limits);
        assert!(hard.iter().all(|h| h.1 <= edge));
        assert!(hard.iter().any(|h| h.0 < pole().radius / Fx::from_int(2)));
        let soft = swept(&soft(&rig, 100, spring, &[pole()]), limits);
        assert!(soft.iter().any(|s| s.1 > Fx::from_int(20)));
        for (tick, (near, lean)) in soft.into_iter().enumerate() {
            assert!(near >= least, "{tick}: {near:?}");
            // Past the edge only where the pole asks for it, and then right on its surface.
            let on_it = near <= pole().radius + THICK + SLACK;
            assert!(lean <= edge || on_it, "{tick}: {near:?} {lean:?}");
        }
    }
}

#[test]
fn without_a_touch_soft_and_hard_are_the_same_to_the_bit() {
    let rig = rig(3, 45);
    let limits = cones(&rig, 15);
    let far = SpringCollider3d::sphere(ROOT, vec(900, 0, 0), Fx::ONE);
    let tight = SpringBone3d {
        max_angle: Angle::from_degrees(18),
        ..loose()
    };
    for set in [&[][..], &[far]] {
        let (hard, soft) = (springs(&rig, 45, tight, set), soft(&rig, 45, tight, set));
        let [mut a, mut b, mut c] = [0; 3].map(|_| SpringState3d::new());
        let world = SpringWorld3d {
            limits: Some((&rig, &limits)),
            ..SpringWorld3d::default()
        };
        for tick in 0..200 {
            let root = at(vec(tick % 50 * 4, 0, 0), tick);
            let [mut p, mut q, mut r] = [0; 3].map(|_| rig.setup_pose_eval());
            hard.step(&mut a, root, &mut p);
            limits.clamp(&rig, &mut p);
            hard.step_in(&mut b, root, &mut q, &world);
            soft.step_in(&mut c, root, &mut r, &world);
            assert_eq!((&p, &a), (&q, &b), "{tick}");
            assert_eq!((&p, &a), (&r, &c), "{tick}");
        }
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
fn a_row_with_soft_limits_comes_to_rest() {
    let rig = rig(3, 45);
    for seed in 1..=60 {
        let mut dice = Dice::new(seed);
        let set: Vec<_> = (0..dice.roll(1, 2)).map(|_| dice.collider()).collect();
        let spring = SpringBone3d {
            gravity: Fx::from_int(dice.roll(0, 12)),
            max_angle: Angle::from_degrees(dice.roll(5, 60)),
            ..loose()
        };
        let springs = soft(&rig, 45, spring, &set);
        let limits = cones(&rig, dice.roll(5, 40));
        let world = SpringWorld3d {
            limits: Some((&rig, &limits)),
            ..SpringWorld3d::default()
        };
        let tilt = dice.roll(-90, 90);
        let mut state = SpringState3d::new();
        let (mut last, mut since) = (None, 0);
        for tick in 0..2_000 {
            let mut pose = rig.setup_pose_eval();
            let root = at(vec(tick.min(30) * 2, 0, 0), tilt);
            springs.step_in(&mut state, root, &mut pose, &world);
            let now = Some((pose, state.clone()));
            if now != last {
                since = tick;
            }
            last = now;
        }
        assert!(since < 1_500, "{seed}: {since}");
    }
}

fn hash(springs: &SpringRig3d) -> StateHash {
    let mut h = StateHasher::new();
    springs.hash_into(&mut h);
    h.finish()
}

#[test]
fn it_is_a_setting_that_is_saved_and_hashed() {
    let rig = rig(2, 45);
    let hard = springs(&rig, 45, loose(), &[pole()]);
    let soft = hard.clone().with_soft_limits([Bone3dId(FIRST)]).unwrap();
    assert_ne!(hash(&hard), hash(&soft));
    let text = serde_json::to_string(&soft).unwrap();
    let back: SpringRig3d = serde_json::from_str(&text).unwrap();
    assert_eq!(back, soft);
    // One saved before there was a choice.
    let mut old = serde_json::to_value(&hard).unwrap();
    for spring in old["springs"].as_array_mut().unwrap() {
        spring.as_object_mut().unwrap().remove("soft").unwrap();
    }
    assert_eq!(serde_json::from_value::<SpringRig3d>(old).unwrap(), hard);
    for bone in [ROOT, Bone3dId(60_000)] {
        let refused = hard.clone().with_soft_limits([bone]);
        assert!(matches!(refused, Err(Skel3dError::BadJoint { bone: b, .. }) if b == bone));
    }
}
