//! What a rig of springs takes, what it brings into range and what it refuses.

use fixed::{Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx};
use game::StateHasher;
use skel3d::{Bone3dId, BoneData3d, Skel3dError, SkeletonData3d, SpringBone3d, SpringRig3d};

const LOWEST: Fx = Fx(i32::MIN);
const HIGHEST: Fx = Fx(i32::MAX);

fn along_x(v: Fx) -> Vec3Fx {
    Vec3Fx::new(v, Fx::ZERO, Fx::ZERO)
}

/// Bones along x of a half, a half and a quarter of a unit, and one on the first that lies where that starts.
fn rig() -> SkeletonData3d {
    let bone = |name: &str, parent: Option<u16>, length: Fx| BoneData3d {
        name: name.into(),
        parent: parent.map(Bone3dId),
        rest_pos: along_x(length),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    let half = Fx::ratio(1, 2);
    SkeletonData3d::new(vec![
        bone("a", None, half),
        bone("b", Some(0), half),
        bone("c", Some(1), Fx::ratio(1, 4)),
        bone("point", Some(0), Fx::ZERO),
    ])
    .unwrap()
}

fn spring(bone: u16) -> SpringBone3d {
    SpringBone3d {
        gravity: Fx::from_int(5),
        ..SpringBone3d::new(Bone3dId(bone))
    }
}

fn made(rate: u32, springs: &[SpringBone3d]) -> SpringRig3d {
    SpringRig3d::new(&rig(), rate, springs.iter().copied()).unwrap()
}

fn hash(springs: &SpringRig3d) -> StateHash {
    let mut h = StateHasher::new();
    springs.hash_into(&mut h);
    h.finish()
}

#[test]
fn settings_outside_their_range_are_brought_into_it() {
    let lowest = SpringBone3d {
        hertz: LOWEST,
        damping: LOWEST,
        gravity: LOWEST,
        drag: LOWEST,
        ..spring(0)
    };
    let low = SpringBone3d {
        hertz: Fx::ratio(1, 10),
        damping: Fx::ratio(1, 20),
        gravity: Fx::from_int(-200),
        drag: Fx::ZERO,
        ..spring(0)
    };
    let highest = SpringBone3d {
        hertz: HIGHEST,
        damping: HIGHEST,
        gravity: HIGHEST,
        drag: HIGHEST,
        max_angle: Angle(u32::MAX),
        ..spring(0)
    };
    let high = SpringBone3d {
        hertz: Fx::from_int(20),
        damping: Fx::from_int(4),
        gravity: Fx::from_int(200),
        drag: Fx::ONE,
        max_angle: Angle::HALF_TURN,
        ..spring(0)
    };
    assert_eq!(made(120, &[lowest]), made(120, &[low]));
    assert_eq!(made(120, &[highest]), made(120, &[high]));
    assert_ne!(made(120, &[highest]), made(120, &[low]));
    let quarter = SpringBone3d {
        hertz: Fx::from_int(2),
        ..spring(0)
    };
    assert_eq!(made(8, &[spring(0)]), made(8, &[quarter]));
    assert_eq!(made(u32::MAX, &[high]), made(1_000, &[high]));
    assert_eq!(made(0, &[high]), made(1, &[high]));
}

#[test]
fn a_bone_ends_at_its_first_child_or_as_far_again_from_its_parent() {
    let ends = |bone: u16, tail: Fx| SpringBone3d {
        tail: along_x(tail),
        ..spring(bone)
    };
    assert_eq!(
        made(60, &[spring(1)]),
        made(60, &[ends(1, Fx::ratio(1, 4))])
    );
    assert_eq!(
        made(60, &[spring(2)]),
        made(60, &[ends(2, Fx::ratio(1, 4))])
    );
    assert_ne!(made(60, &[spring(1)]), made(60, &[ends(1, Fx::ONE)]));
}

#[test]
fn a_bone_that_cannot_swing_is_refused_by_name() {
    let refused = |springs: &[SpringBone3d]| {
        let error = SpringRig3d::new(&rig(), 60, springs.iter().copied()).unwrap_err();
        match error {
            Skel3dError::BadJoint { bone, .. } => bone.0,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(refused(&[spring(1), spring(9)]), 9);
    assert_eq!(refused(&[spring(2), spring(1), spring(2)]), 2);
    assert_eq!(refused(&[spring(1), spring(3)]), 3);
    let with_tail = SpringBone3d {
        tail: Vec3Fx::Y,
        ..spring(3)
    };
    made(60, &[with_tail]);
}

#[test]
fn a_rig_does_not_depend_on_the_order_and_is_saved_and_hashed() {
    let rig = made(60, &[spring(0), spring(1), spring(2)]);
    assert_eq!(made(60, &[spring(2), spring(0), spring(1)]), rig);
    let text = serde_json::to_string(&rig).unwrap();
    assert_eq!(serde_json::from_str::<SpringRig3d>(&text).unwrap(), rig);

    let one = spring(1);
    let others = [
        made(50, &[one]),
        made(60, &[]),
        made(60, &[spring(2)]),
        made(
            60,
            &[SpringBone3d {
                tail: Vec3Fx::Y,
                ..one
            }],
        ),
        made(
            60,
            &[SpringBone3d {
                hertz: Fx::ONE,
                ..one
            }],
        ),
        made(
            60,
            &[SpringBone3d {
                damping: Fx::ONE,
                ..one
            }],
        ),
        made(
            60,
            &[SpringBone3d {
                gravity: Fx::ONE,
                ..one
            }],
        ),
        made(
            60,
            &[SpringBone3d {
                max_angle: Angle::ZERO,
                ..one
            }],
        ),
        made(
            60,
            &[SpringBone3d {
                drag: Fx::ONE,
                ..one
            }],
        ),
    ];
    let same = hash(&made(60, &[one]));
    for (i, other) in others.iter().enumerate() {
        assert_ne!(hash(other), same, "{i}");
    }
}
