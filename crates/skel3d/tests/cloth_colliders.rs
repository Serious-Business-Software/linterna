//! Which colliders a rig of cloth takes, and that they are a part of its settings (cloth contract, CLO-17 and CLO-28).

mod cloth_kit;

use cloth_kit::{bone, id, ring, vec};
use fixed::{Fx, StateHash, Vec3Fx};
use game::StateHasher;
use skel3d::{Bone3dId, ClothFeel3d, ClothRig3d, Skel3dError, SkeletonData3d, SpringCollider3d};

const SPARE: Bone3dId = Bone3dId(1);

/// A ring that the first group pushes, with one more bone below the end of its first row.
fn given() -> (SkeletonData3d, ClothRig3d) {
    let feel = ClothFeel3d {
        groups: 1,
        ..ClothFeel3d::cloak()
    };
    let (rig, sheet) = ring(5, 3, feel);
    let mut bones = rig.bones().to_vec();
    bones.push(bone(Some(id(0, 2, 3)), vec(0, -30, 0)));
    let rig = SkeletonData3d::new(bones).unwrap();
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
    (rig, cloth)
}

fn ball(bone: Bone3dId) -> SpringCollider3d {
    SpringCollider3d::sphere(bone, vec(0, 40, 10), Fx::ratio(1, 5))
}

fn hash(cloth: &ClothRig3d) -> StateHash {
    let mut h = StateHasher::new();
    cloth.hash_into(&mut h);
    h.finish()
}

#[test]
fn it_refuses_what_the_cloth_itself_moves() {
    let (rig, cloth) = given();
    let last = Bone3dId(rig.bones().len() as u16 - 1);
    let refused = |c: SpringCollider3d| match cloth.clone().with_colliders(&rig, vec![c]) {
        Err(Skel3dError::BadJoint { bone, .. }) => Some(bone),
        _ => None,
    };
    for bone in [id(0, 0, 3), id(3, 2, 3), last] {
        assert_eq!(refused(ball(bone)), Some(bone));
        // Whatever its groups are.
        assert_eq!(refused(ball(bone).in_groups(2)), Some(bone));
    }
    assert_eq!(refused(ball(SPARE)), None);
    assert_eq!(refused(ball(Bone3dId(0))), None);
}

#[test]
fn it_refuses_a_bone_that_is_not_there_and_a_radius_of_nothing() {
    let (rig, cloth) = given();
    let bad = [
        ball(Bone3dId(999)),
        SpringCollider3d::sphere(SPARE, Vec3Fx::ZERO, Fx::ZERO),
        SpringCollider3d::sphere(SPARE, Vec3Fx::ZERO, Fx(-1)),
    ];
    for c in bad {
        assert!(
            cloth.clone().with_colliders(&rig, vec![c]).is_err(),
            "{c:?}"
        );
    }
}

#[test]
fn colliders_are_settings_and_those_of_other_groups_are_not_there() {
    let (rig, plain) = given();
    let with =
        |colliders: Vec<SpringCollider3d>| plain.clone().with_colliders(&rig, colliders).unwrap();
    let (one, two) = (ball(SPARE), ball(Bone3dId(0)));
    let both = with(vec![one, two]);
    assert_ne!(hash(&both), hash(&plain));
    // They push in the order given, so the order is a setting too.
    assert_ne!(hash(&both), hash(&with(vec![two, one])));
    let foreign = ball(SPARE).in_groups(!1);
    assert_eq!(with(vec![one, foreign, two]), both);
    assert_eq!(hash(&with(vec![foreign])), hash(&plain));
    // They take the place of those before.
    assert_eq!(both.clone().with_colliders(&rig, vec![]).unwrap(), plain);
    let text = serde_json::to_string(&both).unwrap();
    let loaded: ClothRig3d = serde_json::from_str(&text).unwrap();
    assert_eq!(loaded, both);
    assert_eq!(hash(&loaded), hash(&both));
}
