use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use geom3d::Convex3;
use physics3d::ragdoll::{
    RAGDOLL_DEFAULT_FILTER, RagdollBodyDef, RagdollDef, RagdollJoint, RagdollShape, RagdollState,
    propose_ragdoll,
};
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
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

fn two_bone_rig() -> SkeletonData3d {
    SkeletonData3d::new(vec![
        bone("upper", None, [0, 0, 0]),
        bone("lower", Some(0), [0, -50, 0]),
        bone("tip", Some(1), [0, -50, 0]),
    ])
    .expect("rig")
    .bound_at_rest()
    .expect("bound")
}

fn add_floor(world: &mut FixedPhysics3d) {
    let body = world.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    world
        .add_collider(Collider3dDef {
            body,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Box3 {
                half_extents: Vec3Fx::new(Fx::from_int(6), Fx::ratio(1, 2), Fx::from_int(6)),
            }),
            filter: CollisionFilter::ALL,
            friction: Fx::ratio(3, 5),
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .expect("floor");
}

#[test]
fn start_transfers_linear_and_angular_velocity_from_animation_tick() {
    let rig = two_bone_rig();
    let def = RagdollDef {
        bodies: vec![RagdollBodyDef {
            bone: Bone3dId(0),
            shape: RagdollShape::Box3 {
                half_extents: Vec3Fx::splat(Fx::ratio(1, 5)),
            },
            mass: Fx::from_int(2),
            local_offset: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            joint: None,
            friction: Fx::ratio(1, 2),
            restitution: Fx::ZERO,
        }],
        filter: RAGDOLL_DEFAULT_FILTER,
        can_sleep: false,
        ccd: false,
    };

    let mut cfg = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
    cfg.gravity = Vec3Fx::ZERO;
    let mut world = FixedPhysics3d::new_world(cfg);

    // Character translates +0.05 m/tick along +X (3.0 m/s) and rotates +3 deg/tick about Y (~3.14 rad/s).
    let prev_root = Pose3d {
        pos: WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
        rot: QuatFx::IDENTITY,
    };
    let curr_root = Pose3d {
        pos: WorldPos3::from_units(Fx::ratio(1, 20), Fx::from_int(2), Fx::ZERO),
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(3)),
    };
    let pose = rig.setup_pose_eval();

    let state = RagdollState::start(&mut world, &rig, &def, prev_root, &pose, curr_root, &pose)
        .expect("start");
    let body_id = state.body_for_bone(Bone3dId(0)).expect("body");
    let st = world.body_state(body_id).expect("state");
    assert!(
        (st.velocity.linear.x - Fx::from_int(3)).abs() < Fx::ratio(1, 20),
        "expected linear.x ~ 3.0, got {:?}",
        st.velocity.linear
    );
    // 180 deg/s = pi rad/s ~ 3.14159
    assert!(
        (st.velocity.angular.y - Fx::ratio(314, 100)).abs() < Fx::ratio(1, 10),
        "expected angular.y ~ pi, got {:?}",
        st.velocity.angular
    );

    for _ in 0..10 {
        world.step();
    }
    let after = world.body_state(body_id).expect("after");
    let dx = WorldPos3::ORIGIN.delta_to(after.pose.position).x;
    assert!(
        dx > Fx::ratio(4, 10),
        "body should keep moving forward from animation velocity, x={dx:?}"
    );
    let forward = after.pose.rotation.rotate(Vec3Fx::NEG_Z);
    assert!(
        forward.x < Fx::ratio(-1, 5),
        "body should keep rotating from animation angular velocity, forward={forward:?}"
    );
}

#[test]
fn started_ragdoll_falls_settles_on_ordinary_floor_and_cleans_up() {
    let rig = two_bone_rig();
    let def = propose_ragdoll(&rig).expect("propose");
    let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    add_floor(&mut world);

    let root = Pose3d {
        pos: WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
        rot: QuatFx::IDENTITY,
    };
    let pose = rig.setup_pose_eval();
    let mut ragdoll =
        RagdollState::start(&mut world, &rig, &def, root, &pose, root, &pose).expect("start");
    assert!(ragdoll.is_active());
    assert_eq!(ragdoll.entries().len(), def.bodies.len());
    assert_eq!(ragdoll.joints().len(), def.bodies.len() - 1);

    let json = serde_json::to_string(&ragdoll).expect("serialize");
    let decoded: RagdollState = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(ragdoll, decoded);

    let mut h1 = StateHasher::new();
    ragdoll.hash_into(&mut h1);
    let mut h2 = StateHasher::new();
    decoded.hash_into(&mut h2);
    assert_eq!(h1.finish(), h2.finish());

    for _ in 0..120 {
        world.step();
    }
    for entry in ragdoll.entries() {
        let st = world.body_state(entry.body).expect("body exists");
        let y = WorldPos3::ORIGIN.delta_to(st.pose.position).y;
        assert!(
            y > Fx::ratio(-1, 5) && y < Fx::ratio(3, 2),
            "body {:?} should settle on floor, y={y:?}",
            entry.bone
        );
    }

    let first_body = ragdoll.entries()[0].body;
    ragdoll.remove(&mut world);
    assert!(!ragdoll.is_active());
    assert!(world.body_state(first_body).is_none());
}

#[test]
fn start_shifts_hinge_limits_when_bone_is_already_bent_at_spawn() {
    let rig = two_bone_rig();
    let def = RagdollDef {
        bodies: vec![
            RagdollBodyDef {
                bone: Bone3dId(0),
                shape: RagdollShape::Box3 {
                    half_extents: Vec3Fx::splat(Fx::ratio(1, 5)),
                },
                mass: Fx::from_int(50),
                local_offset: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                joint: None,
                friction: Fx::ratio(1, 2),
                restitution: Fx::ZERO,
            },
            RagdollBodyDef {
                bone: Bone3dId(1),
                shape: RagdollShape::Box3 {
                    half_extents: Vec3Fx::new(Fx::ratio(1, 10), Fx::ratio(1, 4), Fx::ratio(1, 10)),
                },
                mass: Fx::ONE,
                local_offset: Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 4), Fx::ZERO),
                local_rot: QuatFx::IDENTITY,
                joint: Some(RagdollJoint::Hinge {
                    axis: Vec3Fx::X,
                    limits: Some([Angle::from_degrees(-90), Angle::from_degrees(0)]),
                }),
                friction: Fx::ratio(1, 2),
                restitution: Fx::ZERO,
            },
        ],
        filter: RAGDOLL_DEFAULT_FILTER,
        can_sleep: false,
        ccd: false,
    };

    let mut cfg = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
    cfg.gravity = Vec3Fx::ZERO;
    let mut world = FixedPhysics3d::new_world(cfg);

    let root = Pose3d {
        pos: WorldPos3::from_units(Fx::ZERO, Fx::from_int(3), Fx::ZERO),
        rot: QuatFx::IDENTITY,
    };
    let mut bent = rig.setup_pose_eval();
    bent.local[1].rot = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(-80));

    let ragdoll =
        RagdollState::start(&mut world, &rig, &def, root, &bent, root, &bent).expect("start bent");
    let upper_id = ragdoll.body_for_bone(Bone3dId(0)).unwrap();
    let lower_id = ragdoll.body_for_bone(Bone3dId(1)).unwrap();

    // Push lower limb hard toward more negative X rotation; limit is -90 from rest (only 10 deg left).
    world.set_body_velocity(
        lower_id,
        Velocity3 {
            linear: Vec3Fx::ZERO,
            angular: Vec3Fx::new(Fx::from_int(-8), Fx::ZERO, Fx::ZERO),
        },
    );
    for _ in 0..45 {
        world.step();
    }
    let qa = world.body_state(upper_id).unwrap().pose.rotation;
    let qb = world.body_state(lower_id).unwrap().pose.rotation;
    let rel = qa.conjugate().mul(qb);
    let down = rel.rotate(Vec3Fx::Y.neg());
    // At -90 deg about X, -Y maps to (0, 0, -1). Past -115 deg, down.y becomes > +0.42.
    assert!(
        down.y < Fx::ratio(2, 5),
        "bent limb over-rotated past rest limit -90 deg: down={down:?}"
    );
}
