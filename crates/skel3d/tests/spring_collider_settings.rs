//! What colliders and the springs that feel them may be, and that a rig saves and hashes them.

use fixed::{Affine3, Fx, QuatFx, StateHash, Vec3Fx};
use game::StateHasher;
use skel3d::{
    Bone3dId, BoneData3d, Skel3dError, SkeletonData3d, SpringBone3d, SpringCollider3d,
    SpringFeel3d, SpringRig3d,
};

const BODY: Bone3dId = Bone3dId(0);
const ARM: Bone3dId = Bone3dId(1);

/// A body, an arm on it, and a row of two bones with springs.
fn rig() -> SkeletonData3d {
    let bone = |i: u16| BoneData3d {
        name: format!("b{i}"),
        parent: [None, Some(0), Some(0), Some(2)][usize::from(i)].map(Bone3dId),
        rest_pos: Vec3Fx::Y,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new((0..4).map(bone).collect()).unwrap()
}

fn links() -> impl Iterator<Item = Bone3dId> {
    [2, 3].into_iter().map(Bone3dId)
}

fn free(rig: &SkeletonData3d) -> SpringRig3d {
    SpringRig3d::new(rig, 60, links().map(SpringBone3d::new)).unwrap()
}

fn thick(bone: Bone3dId) -> SpringFeel3d {
    SpringFeel3d {
        radius: Fx::ratio(2, 100),
        groups: 1,
        ..SpringFeel3d::new(bone)
    }
}

fn leg() -> SpringCollider3d {
    SpringCollider3d::capsule(BODY, Vec3Fx::X, Vec3Fx::Z, Fx::ratio(12, 100))
}

fn among(rig: &SkeletonData3d, colliders: &[SpringCollider3d]) -> SpringRig3d {
    let springs = free(rig).with_colliders(rig, colliders.iter().copied());
    springs.unwrap().feeling(rig, links().map(thick)).unwrap()
}

fn rig_hash(springs: &SpringRig3d) -> StateHash {
    let mut h = StateHasher::new();
    springs.hash_into(&mut h);
    h.finish()
}

#[test]
fn colliders_and_feels_that_say_nothing_sensible_are_refused() {
    let rig = rig();
    let collider = |bone, radius| {
        let ball = SpringCollider3d::sphere(Bone3dId(bone), Vec3Fx::ZERO, radius);
        free(&rig).with_colliders(&rig, [ball])
    };
    let feel = |bone, radius| {
        let feel = SpringFeel3d {
            radius,
            ..SpringFeel3d::new(Bone3dId(bone))
        };
        free(&rig).feeling(&rig, [feel])
    };
    let named = |bad: Result<SpringRig3d, Skel3dError>| match bad {
        Err(Skel3dError::BadJoint { bone, .. }) => bone.0,
        other => panic!("{other:?}"),
    };
    assert_eq!(named(collider(9, Fx::ONE)), 9);
    assert_eq!(named(collider(1, Fx::ZERO)), 1);
    assert_eq!(named(collider(1, -Fx::ONE)), 1);
    assert_eq!(named(feel(9, Fx::ONE)), 9);
    assert_eq!(named(feel(2, Fx(-1))), 2);
    assert_eq!(named(feel(1, Fx::ONE)), 1, "it has no spring");
    let twice = free(&rig).feeling(&rig, [thick(Bone3dId(2)); 2]);
    assert_eq!(named(twice), 2);
    assert!(collider(1, Fx(1)).is_ok() && feel(2, Fx::ZERO).is_ok());
}

#[test]
fn colliders_and_feels_are_in_the_hash_of_the_settings_only_where_there_are_any() {
    let rig = rig();
    let plain = rig_hash(&free(&rig));
    let nothing = free(&rig).with_colliders(&rig, []).unwrap();
    let nothing = nothing.feeling(&rig, links().map(SpringFeel3d::new));
    assert_eq!(rig_hash(&nothing.unwrap()), plain);
    let c = leg();
    let mut hashes = vec![plain, rig_hash(&among(&rig, &[c]))];
    for other in [
        SpringCollider3d { bone: ARM, ..c },
        SpringCollider3d { from: c.to, ..c },
        SpringCollider3d { to: c.from, ..c },
        SpringCollider3d {
            radius: Fx::ONE,
            ..c
        },
        c.in_groups(3),
    ] {
        hashes.push(rig_hash(&among(&rig, &[other])));
    }
    for feel in [
        SpringFeel3d {
            radius: Fx::ONE,
            ..thick(Bone3dId(2))
        },
        SpringFeel3d {
            groups: 5,
            ..thick(Bone3dId(2))
        },
    ] {
        hashes.push(rig_hash(&among(&rig, &[c]).feeling(&rig, [feel]).unwrap()));
    }
    for (i, a) in hashes.iter().enumerate() {
        assert!(!hashes[..i].contains(a), "{i}");
    }
}

#[test]
fn the_order_of_the_calls_does_not_matter_and_later_ones_replace() {
    let rig = rig();
    let made = among(&rig, &[leg()]);
    let other_way = free(&rig).feeling(&rig, links().map(thick)).unwrap();
    let other_way = other_way.with_colliders(&rig, [leg()]).unwrap();
    assert_eq!(other_way, made);
    let ball = SpringCollider3d::sphere(ARM, Vec3Fx::ZERO, Fx::ONE);
    let again = among(&rig, &[ball, ball]).with_colliders(&rig, [leg()]);
    assert_eq!(again.unwrap(), made);
    let one = free(&rig).with_colliders(&rig, [leg()]).unwrap();
    let one = links().fold(one, |s, b| s.feeling(&rig, [thick(b)]).unwrap());
    assert_eq!(one, made);
}

#[test]
fn a_rig_comes_back_from_a_save_and_one_from_before_has_no_colliders() {
    let rig = rig();
    let made = among(&rig, &[leg(), leg().in_groups(6)]);
    let saved = serde_json::to_string(&made).unwrap();
    assert_eq!(serde_json::from_str::<SpringRig3d>(&saved).unwrap(), made);
    let mut old = serde_json::to_value(free(&rig)).unwrap();
    for field in ["colliders", "touches"] {
        old.as_object_mut().unwrap().remove(field).unwrap();
    }
    for spring in old["springs"].as_array_mut().unwrap() {
        for field in ["radius", "groups", "touches"] {
            spring.as_object_mut().unwrap().remove(field).unwrap();
        }
    }
    let old: SpringRig3d = serde_json::from_value(old).unwrap();
    assert_eq!(old, free(&rig));
}
