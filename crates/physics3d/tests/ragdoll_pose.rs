use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use geom3d::Convex3;
use physics3d::ragdoll::{
    RAGDOLL_DEFAULT_FILTER, RagdollBodyDef, RagdollDef, RagdollJoint, RagdollShape, RagdollState,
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

/// 5-bone rig where bone 0 (armature root), bone 2 (neck), and bone 4 (hat/tip) have NO physics body,
/// while bone 1 (chest) and bone 3 (head) DO have physics bodies.
fn mixed_rig() -> SkeletonData3d {
    SkeletonData3d::new(vec![
        bone("armature", None, [0, 0, 0]),
        bone("chest", Some(0), [0, 100, 0]),
        bone("neck", Some(1), [0, 40, 0]),
        bone("head", Some(2), [0, 20, 0]),
        bone("crest", Some(3), [0, 25, 0]),
    ])
    .expect("mixed rig")
    .bound_at_rest()
    .expect("bound")
}

fn mixed_def() -> RagdollDef {
    RagdollDef {
        bodies: vec![
            RagdollBodyDef {
                bone: Bone3dId(1),
                shape: RagdollShape::Box3 {
                    half_extents: Vec3Fx::new(Fx::ratio(1, 5), Fx::ratio(1, 5), Fx::ratio(3, 20)),
                },
                mass: Fx::from_int(6),
                local_offset: Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 5), Fx::ZERO),
                local_rot: QuatFx::IDENTITY,
                joint: None,
                friction: Fx::ratio(3, 5),
                restitution: Fx::ZERO,
            },
            RagdollBodyDef {
                bone: Bone3dId(3),
                shape: RagdollShape::Sphere {
                    radius: Fx::ratio(3, 20),
                },
                mass: Fx::from_int(2),
                local_offset: Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 10), Fx::ZERO),
                local_rot: QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(15)),
                joint: Some(RagdollJoint::Hinge {
                    axis: Vec3Fx::X,
                    limits: Some([Angle::from_degrees(-45), Angle::from_degrees(45)]),
                }),
                friction: Fx::ratio(3, 5),
                restitution: Fx::ZERO,
            },
        ],
        filter: RAGDOLL_DEFAULT_FILTER,
        can_sleep: false,
        ccd: false,
    }
}

#[test]
fn read_pose_roundtrips_posed_rotated_character_with_unbodied_root_mid_and_leaf() {
    let rig = mixed_rig();
    let def = mixed_def();
    let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));

    let root = Pose3d {
        pos: WorldPos3::from_units(Fx::from_int(3), Fx::ratio(1, 2), Fx::from_int(-2)),
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(37)),
    };
    let mut anim = rig.setup_pose_eval();
    anim.local[1].rot = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(18));
    anim.local[2].rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(22));
    anim.local[3].rot = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(-25));
    anim.local[4].rot = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(-12));

    let ragdoll =
        RagdollState::start(&mut world, &rig, &def, root, &anim, root, &anim).expect("start");
    let read = ragdoll.read_pose(&world, &rig, &def, root, &anim);

    // Unbodied bones keep their fallback local TRS exactly.
    for unbodied in [0usize, 2, 4] {
        assert_eq!(read.local[unbodied], anim.local[unbodied]);
    }
    // Every bone's resulting character-space position and rotation matches the original pose.
    for bi in 0..rig.bones().len() {
        let id = Bone3dId(bi as u16);
        let dp = read.world_pos(id).sub_sat(anim.world_pos(id)).length();
        assert!(
            dp < Fx::ratio(1, 100),
            "bone {bi} position drift too large: {dp:?}"
        );
        let dq = read.world_rot(id).conjugate().mul(anim.world_rot(id));
        let [qx, qy, qz, _] = dq.components_q30();
        for c in [qx, qy, qz] {
            assert!(
                c.abs() < (1 << 22),
                "bone {bi} rotation drift too large: dq={dq:?}"
            );
        }
    }
}

#[test]
fn read_pose_tracks_fallen_bodies_and_carries_unbodied_children() {
    let rig = mixed_rig();
    let def = mixed_def();
    let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));

    let floor = world.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    world
        .add_collider(Collider3dDef {
            body: floor,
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

    let root = Pose3d {
        pos: WorldPos3::from_units(Fx::ZERO, Fx::from_int(1), Fx::ZERO),
        rot: QuatFx::IDENTITY,
    };
    let anim = rig.setup_pose_eval();
    let ragdoll =
        RagdollState::start(&mut world, &rig, &def, root, &anim, root, &anim).expect("start");
    let chest_y0 = ragdoll.root_pose(&world, &def).expect("root pose").pos;

    for _ in 0..90 {
        world.step();
    }
    let read = ragdoll.read_pose(&world, &rig, &def, root, &anim);
    let chest_after = ragdoll.root_pose(&world, &def).expect("root pose after");
    assert!(
        WorldPos3::ORIGIN.delta_to(chest_after.pos).y
            < WorldPos3::ORIGIN
                .delta_to(chest_y0)
                .y
                .sub_sat(Fx::ratio(1, 2)),
        "ragdoll root pose should fall under gravity"
    );

    // Check bodied head matches its rigid body world pose, and unbodied crest rode down with head.
    let head_body = world
        .body_state(ragdoll.body_for_bone(Bone3dId(3)).unwrap())
        .unwrap();
    let head_bdef = &def.bodies[1];
    let head_bone_rot = head_body.pose.rotation.mul(head_bdef.local_rot.conjugate());
    let head_bone_pos = head_body
        .pose
        .position
        .offset(head_bone_rot.rotate(head_bdef.local_offset).neg());
    let read_head_world = root.pos.offset(read.world_pos(Bone3dId(3)));
    let err = read_head_world.delta_to(head_bone_pos).length();
    assert!(
        err < Fx::ratio(1, 50),
        "head bone pose should match physics body across unbodied neck: err={err:?}"
    );
    assert!(
        read.world_pos(Bone3dId(4)).y < anim.world_pos(Bone3dId(4)).y.sub_sat(Fx::ratio(1, 2)),
        "unbodied crest bone should fall together with bodied head"
    );
}
