use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use geom3d::Convex3;
use physics3d::CollisionFilter;
use physics3d::ragdoll::{
    RAGDOLL_DEFAULT_FILTER, RagdollBodyDef, RagdollDef, RagdollError, RagdollJoint, RagdollShape,
};
use skel3d::{Bone3dId, BoneData3d, SkeletonData3d};

fn bone(name: &str, parent: Option<u16>, pos: [i32; 3]) -> BoneData3d {
    BoneData3d {
        name: name.into(),
        parent: parent.map(Bone3dId),
        rest_pos: Vec3Fx::new(
            Fx::ratio(pos[0], 100),
            Fx::ratio(pos[1], 100),
            Fx::ratio(pos[2], 100),
        ),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    }
}

fn sample_rig() -> SkeletonData3d {
    SkeletonData3d::new(vec![
        bone("pelvis", None, [0, 90, 0]),
        bone("torso", Some(0), [0, 45, 0]),
        bone("head", Some(1), [0, 35, 0]),
        bone("thigh_l", Some(0), [-14, -5, 0]),
        bone("shin_l", Some(3), [0, -42, 0]),
    ])
    .expect("rig")
    .bound_at_rest()
    .expect("bound")
}

fn hash_def(def: &RagdollDef) -> fixed::StateHash {
    let mut h = StateHasher::new();
    def.hash_into(&mut h);
    h.finish()
}

#[test]
fn plain_data_roundtrips_json_hashes_and_converts_shapes() {
    let rig = sample_rig();
    let def = RagdollDef {
        bodies: vec![
            RagdollBodyDef {
                bone: Bone3dId(0),
                shape: RagdollShape::Box3 {
                    half_extents: Vec3Fx::new(Fx::ratio(1, 5), Fx::ratio(1, 4), Fx::ratio(3, 20)),
                },
                mass: Fx::from_int(8),
                local_offset: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                joint: None,
                friction: Fx::ratio(3, 5),
                restitution: Fx::ZERO,
            },
            RagdollBodyDef {
                bone: Bone3dId(2),
                shape: RagdollShape::Sphere {
                    radius: Fx::ratio(3, 20),
                },
                mass: Fx::from_int(2),
                local_offset: Vec3Fx::new(Fx::ZERO, Fx::ratio(3, 20), Fx::ZERO),
                local_rot: QuatFx::IDENTITY,
                joint: Some(RagdollJoint::Hinge {
                    axis: Vec3Fx::X,
                    limits: Some([Angle::from_degrees(-40), Angle::from_degrees(40)]),
                }),
                friction: Fx::ratio(1, 2),
                restitution: Fx::ZERO,
            },
            RagdollBodyDef {
                bone: Bone3dId(3),
                shape: RagdollShape::Capsule {
                    half_height: Fx::ratio(1, 5),
                    radius: Fx::ratio(2, 25),
                },
                mass: Fx::from_int(4),
                local_offset: Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 5), Fx::ZERO),
                local_rot: QuatFx::from_axis_angle(Vec3Fx::X, Angle::HALF_TURN),
                joint: Some(RagdollJoint::Ball),
                friction: Fx::ratio(1, 2),
                restitution: Fx::ZERO,
            },
        ],
        filter: RAGDOLL_DEFAULT_FILTER,
        can_sleep: true,
        ccd: false,
    };
    assert_eq!(def.validate(&rig), Ok(()));
    assert!(RAGDOLL_DEFAULT_FILTER.allows(CollisionFilter::ALL));
    assert!(!RAGDOLL_DEFAULT_FILTER.allows(RAGDOLL_DEFAULT_FILTER));
    assert_eq!(
        def.bodies[2].shape.to_convex(),
        Convex3::CapsuleY {
            half_height: Fx::ratio(1, 5),
            radius: Fx::ratio(2, 25),
        }
    );

    let json = serde_json::to_string(&def).expect("serialize");
    let decoded: RagdollDef = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(def, decoded);
    assert_eq!(hash_def(&def), hash_def(&decoded));

    let mut changed = def.clone();
    changed.bodies[1].mass = Fx::from_int(3);
    assert_ne!(hash_def(&def), hash_def(&changed));
}

#[test]
fn validation_rejects_bad_definitions_and_parent_lookup_skips_unbodied_bones() {
    let rig = sample_rig();
    let empty = RagdollDef {
        bodies: Vec::new(),
        filter: RAGDOLL_DEFAULT_FILTER,
        can_sleep: true,
        ccd: false,
    };
    assert_eq!(empty.validate(&rig), Err(RagdollError::EmptyBodies));

    let mut def = RagdollDef {
        bodies: vec![
            RagdollBodyDef {
                bone: Bone3dId(0),
                shape: RagdollShape::Box3 {
                    half_extents: Vec3Fx::splat(Fx::ratio(1, 5)),
                },
                mass: Fx::from_int(6),
                local_offset: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                joint: None,
                friction: Fx::ratio(1, 2),
                restitution: Fx::ZERO,
            },
            RagdollBodyDef {
                bone: Bone3dId(2),
                shape: RagdollShape::Sphere {
                    radius: Fx::ratio(3, 20),
                },
                mass: Fx::from_int(2),
                local_offset: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                joint: Some(RagdollJoint::Hinge {
                    axis: Vec3Fx::X,
                    limits: Some([Angle::from_degrees(-40), Angle::from_degrees(40)]),
                }),
                friction: Fx::ratio(1, 2),
                restitution: Fx::ZERO,
            },
        ],
        filter: RAGDOLL_DEFAULT_FILTER,
        can_sleep: true,
        ccd: false,
    };
    assert_eq!(def.validate(&rig), Ok(()));
    assert_eq!(def.parent_body_index(&rig, 0), None);
    assert_eq!(
        def.parent_body_index(&rig, 1),
        Some(0),
        "head should find pelvis across unbodied torso"
    );

    let mut dup = def.clone();
    dup.bodies[1].bone = Bone3dId(0);
    assert_eq!(
        dup.validate(&rig),
        Err(RagdollError::DuplicateBone { bone: Bone3dId(0) })
    );

    let mut unknown = def.clone();
    unknown.bodies[1].bone = Bone3dId(99);
    assert_eq!(
        unknown.validate(&rig),
        Err(RagdollError::UnknownBone { bone: Bone3dId(99) })
    );

    let mut zero_mass = def.clone();
    zero_mass.bodies[1].mass = Fx::ZERO;
    assert_eq!(
        zero_mass.validate(&rig),
        Err(RagdollError::InvalidMass { bone: Bone3dId(2) })
    );

    let mut bad_shape = def.clone();
    bad_shape.bodies[1].shape = RagdollShape::Capsule {
        half_height: Fx::from_int(-1),
        radius: Fx::ratio(1, 10),
    };
    assert_eq!(
        bad_shape.validate(&rig),
        Err(RagdollError::InvalidShape { bone: Bone3dId(2) })
    );

    def.bodies[1].joint = Some(RagdollJoint::Hinge {
        axis: Vec3Fx::ZERO,
        limits: None,
    });
    assert_eq!(
        def.validate(&rig),
        Err(RagdollError::InvalidJointAxis { bone: Bone3dId(2) })
    );
}
