//! Colliders that a step is given in the world push springs as those on the character's own bones do.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, Pose3dEval, SkeletonData3d, SpringBone3d,
    SpringCollider3d, SpringFeel3d, SpringRig3d, SpringState3d, SpringWorld3d, WorldCollider3d,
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

fn among(colliders: &[WorldCollider3d]) -> SpringWorld3d<'_> {
    SpringWorld3d {
        colliders,
        ..SpringWorld3d::default()
    }
}

/// Far from the origin of the world, on its way and turning.
fn walk(tick: i32) -> Pose3d {
    let far = WorldPos3::from_units(Fx::from_int(9_000), Fx::from_int(-40), Fx::from_int(7_000));
    let axis = vec(30, 80, 50).normalize_or_zero();
    Pose3d {
        pos: far.offset(vec(tick * 2, 0, -tick)),
        rot: QuatFx::from_axis_angle(axis, Angle::from_degrees(tick)),
    }
}

fn leg() -> SpringCollider3d {
    SpringCollider3d::capsule(ROOT, vec(6, 80, 3), vec(12, -20, -4), Fx::ratio(9, 100))
}

#[test]
fn one_in_the_world_is_as_good_as_one_on_a_bone() {
    as_good(&rig(3, 45));
    // A model that lies on its side, is half as large and stands beside its origin.
    let side = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(90));
    let root = Affine3::from_trs(vec(20, 10, -30), side, Vec3Fx::splat(Fx::ratio(1, 2)));
    as_good(&rig(3, 45).with_root_transform(root));
}

fn as_good(rig: &SkeletonData3d) {
    let own = springs(rig, 45, loose(), &[leg()]);
    let bare = springs(rig, 45, loose(), &[]);
    let [mut a, mut b] = [0; 2].map(|_| SpringState3d::new());
    let mut pushed = false;
    for tick in 0..200 {
        let root = walk(tick);
        let animated = rig.setup_pose_eval();
        let given: Vec<_> = own.colliders_in_world(rig, root, &animated).collect();
        assert_eq!(given.len(), 1);
        let [mut p, mut q] = [0; 2].map(|_| animated.clone());
        own.step(&mut a, root, &mut p);
        bare.step_in(&mut b, root, &mut q, &among(&given));
        for bone in links(rig) {
            let i = usize::from(bone.0);
            let off = p.local[i].rot.angle_between(q.local[i].rot);
            let off = off.to_degrees_fx().abs();
            assert!(off < Fx::ratio(1, 2), "{tick}: {bone:?} {off:?}");
            let [start, near] = nearest(rig, &q, bone, &leg(), 45);
            let least = start.min(leg().radius + THICK);
            assert!(near >= least - SLACK, "{tick}: {bone:?} {near:?}");
            pushed |= near < leg().radius + THICK + SLACK;
        }
    }
    assert!(pushed);
}

#[test]
fn the_arm_of_one_character_pushes_the_cloth_of_another() {
    let (cloth, other) = (rig(1, 100), rig(1, 100));
    let arm = SpringCollider3d::capsule(ARM, vec(0, 0, 0), vec(0, 0, 160), Fx::ratio(4, 100));
    let arms = springs(&other, 100, loose(), &[arm]);
    let limits = JointLimits3d::new(
        &cloth,
        [(Bone3dId(FIRST), JointLimit3d::cone(Vec3Fx::Y.neg(), 5, 5))],
    )
    .unwrap();
    let cloth_springs = springs(&cloth, 100, loose(), &[]);
    let soft = cloth_springs
        .clone()
        .with_soft_limits(links(&cloth))
        .unwrap();
    for (springs, limits) in [(cloth_springs, None), (soft, Some((&cloth, &limits)))] {
        let mut state = SpringState3d::new();
        for tick in 0..60 {
            // It stands behind the cloth, looks the other way and holds its arm through where the cloth hangs.
            let turned = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::HALF_TURN);
            let behind = WorldPos3::ORIGIN.offset(vec(0, 0, 80));
            let mut pose = other.setup_pose_eval();
            pose.local[1].pos = vec(30 - tick, 50, 0);
            let there = Pose3d {
                pos: behind,
                rot: turned,
            };
            let given: Vec<_> = arms.colliders_in_world(&other, there, &pose).collect();
            let world = SpringWorld3d {
                limits,
                ..among(&given)
            };
            let mut pose = cloth.setup_pose_eval();
            springs.step_in(&mut state, at(Vec3Fx::ZERO, 0), &mut pose, &world);
            // The same arm as the cloth sees it.
            let seen = SpringCollider3d::capsule(
                ROOT,
                vec(tick - 30, 50, 80),
                vec(tick - 30, 50, -80),
                arm.radius,
            );
            let [_, near] = nearest(&cloth, &pose, Bone3dId(FIRST), &seen, 100);
            assert!(near >= arm.radius + THICK - SLACK, "{tick}: {near:?}");
        }
    }
}

#[test]
fn one_that_a_spring_does_not_feel_changes_no_bit() {
    let rig = rig(3, 45);
    let made = springs(&rig, 45, loose(), &[leg()]);
    let at_leg = |radius: Fx, groups: u32| WorldCollider3d {
        from: WorldPos3::ORIGIN,
        to: WorldPos3::ORIGIN.offset(Vec3Fx::Y),
        radius,
        groups,
    };
    let run = |given: &[WorldCollider3d]| {
        let mut state = SpringState3d::new();
        let step = |tick| {
            let mut pose = rig.setup_pose_eval();
            let root = at(vec(tick, 0, 0), tick);
            made.step_in(&mut state, root, &mut pose, &among(given));
            (pose, state.clone())
        };
        (0..100).map(step).collect::<Vec<_>>()
    };
    let alone = run(&[]);
    let thick = Fx::ratio(20, 100);
    // Another group. One that has no size. One without a group.
    assert_eq!(run(&[at_leg(thick, 0b10), at_leg(thick, 0)]), alone);
    for radius in [Fx::ZERO, Fx(-9), Fx(i32::MIN)] {
        assert_eq!(run(&[at_leg(radius, 1)]), alone);
    }
    let felt = run(&[at_leg(thick, 0b11)]);
    assert_ne!(felt, alone);
    assert_eq!(run(&[at_leg(thick, 0b11)]), felt);
}

#[test]
fn any_numbers_are_no_trouble() {
    let rig = rig(2, 45);
    let made = springs(&rig, 45, loose(), &[]);
    let soft = made.with_soft_limits(links(&rig)).unwrap();
    let mut state = SpringState3d::new();
    let end = |chunk: i32| WorldPos3 {
        chunk: [chunk; 3],
        local: [Fx::ONE; 3],
    };
    let given: Vec<_> = [i32::MIN, -1, 0, 1, i32::MAX]
        .into_iter()
        .flat_map(|chunk| [Fx(1), Fx::ONE, Fx(i32::MAX)].map(|r| (chunk, r)))
        .map(|(chunk, radius)| WorldCollider3d {
            from: end(chunk),
            to: end(0),
            radius,
            groups: u32::MAX,
        })
        .collect();
    for tick in 0..20 {
        let mut pose = rig.setup_pose_eval();
        soft.step_in(&mut state, walk(tick), &mut pose, &among(&given));
        let near = at(vec(tick, 0, 0), tick);
        soft.step_in(&mut state, near, &mut pose, &among(&given));
    }
}
