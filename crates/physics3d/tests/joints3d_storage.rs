use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::Convex3;
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Joint3dDef, Joint3dId, JointKind3d, Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
};

#[test]
fn joint_storage_validation_cleanup_wake_and_serde_roundtrip() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let floor = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: floor,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 {
            half_extents: Vec3Fx::new(Fx::from_int(10), Fx::ratio(1, 2), Fx::from_int(10)),
        }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(1, 2),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    let add_dyn = |w: &mut FixedPhysics3d, y: Fx| {
        let id = w.add_body(Body3dDef {
            kind: BodyKind3d::Dynamic {
                mass: Fx::ONE,
                ccd: false,
                can_sleep: true,
            },
            pose: Pose3 {
                position: WorldPos3::from_units(Fx::ZERO, y, Fx::ZERO),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3::default(),
        });
        w.add_collider(Collider3dDef {
            body: id,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Box3 {
                half_extents: Vec3Fx::splat(Fx::ratio(1, 2)),
            }),
            filter: CollisionFilter::ALL,
            friction: Fx::ratio(1, 2),
            restitution: Fx::ZERO,
            is_sensor: false,
        });
        id
    };
    let a = add_dyn(&mut w, Fx::ratio(1, 2));
    let b = add_dyn(&mut w, Fx::from_int(4));

    assert!(
        w.add_joint(Joint3dDef {
            body_a: a,
            body_b: a,
            anchor_a: Vec3Fx::ZERO,
            anchor_b: Vec3Fx::ZERO,
            kind: JointKind3d::Ball,
        })
        .is_none()
    );
    assert!(
        w.add_joint(Joint3dDef {
            body_a: a,
            body_b: b,
            anchor_a: Vec3Fx::ZERO,
            anchor_b: Vec3Fx::ZERO,
            kind: JointKind3d::Hinge {
                axis: Vec3Fx::ZERO,
                limits: None,
            },
        })
        .is_none()
    );

    let hash_of = |world: &FixedPhysics3d| {
        let mut h = StateHasher::new();
        world.hash_into(&mut h);
        h.finish()
    };
    let h0 = hash_of(&w);
    let j_hinge = w
        .add_joint(Joint3dDef {
            body_a: floor,
            body_b: a,
            anchor_a: Vec3Fx::Y,
            anchor_b: Vec3Fx::ZERO,
            kind: JointKind3d::Hinge {
                axis: Vec3Fx::Y,
                limits: Some([Angle::from_degrees(-45), Angle::from_degrees(90)]),
            },
        })
        .expect("valid hinge");
    let h1 = hash_of(&w);
    assert_ne!(h0, h1);

    let json = serde_json::to_vec(&w).expect("serialize");
    let restored: FixedPhysics3d = serde_json::from_slice(&json).expect("deserialize");
    assert_eq!(hash_of(&restored), h1);

    assert!(w.remove_joint(j_hinge));
    assert!(!w.remove_joint(j_hinge));
    assert!(!w.remove_joint(Joint3dId(999_999)));

    for _ in 0..240 {
        w.step();
    }
    assert!(w.body_state(b).expect("b").sleeping);
    let _j_slider = w
        .add_joint(Joint3dDef {
            body_a: a,
            body_b: b,
            anchor_a: Vec3Fx::ZERO,
            anchor_b: Vec3Fx::ZERO,
            kind: JointKind3d::Slider {
                axis: Vec3Fx::X,
                limits: Some([Fx::ONE.neg(), Fx::ONE]),
            },
        })
        .expect("valid slider");
    assert!(!w.body_state(b).expect("b wakes on add_joint").sleeping);

    for _ in 0..240 {
        w.step();
    }
    assert!(w.body_state(b).expect("b").sleeping);
    assert!(w.remove_body(a));
    assert!(
        !w.body_state(b)
            .expect("b wakes on connected body remove")
            .sleeping
    );
}
