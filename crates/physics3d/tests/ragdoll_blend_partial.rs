use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use geom3d::Convex3;
use physics3d::ragdoll::{RagdollState, blend_poses, propose_ragdoll, subtree_bones};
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

fn biped_rig() -> SkeletonData3d {
    SkeletonData3d::new(vec![
        bone("pelvis", None, [0, 90, 0]),
        bone("torso", Some(0), [0, 45, 0]),
        bone("head", Some(1), [0, 30, 0]),
        bone("arm_r", Some(1), [25, 35, 0]),
        bone("forearm_r", Some(3), [30, 0, 0]),
        bone("hand_r", Some(4), [25, 0, 0]),
        bone("thigh_l", Some(0), [-14, -5, 0]),
        bone("shin_l", Some(6), [0, -42, 0]),
    ])
    .expect("biped")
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
fn blend_back_moves_smoothly_from_fallen_ragdoll_to_animation_and_cleans_up() {
    let rig = biped_rig();
    let def = propose_ragdoll(&rig).expect("propose");
    let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    add_floor(&mut world);

    let root = Pose3d {
        pos: WorldPos3::from_units(Fx::ZERO, Fx::ratio(1, 2), Fx::ZERO),
        rot: QuatFx::IDENTITY,
    };
    let anim = rig.setup_pose_eval();
    let mut ragdoll =
        RagdollState::start(&mut world, &rig, &def, root, &anim, root, &anim).expect("start");

    for _ in 0..90 {
        world.step();
    }
    let fallen = ragdoll.read_pose(&world, &rig, &def, root, &anim);
    let fallen_dist = fallen
        .world_pos(Bone3dId(0))
        .sub_sat(anim.world_pos(Bone3dId(0)))
        .length();
    assert!(
        fallen_dist > Fx::ratio(3, 10),
        "ragdoll should have fallen before recovery: dist={fallen_dist:?}"
    );

    // Pure blend_poses endpoints match from / to exactly.
    assert_eq!(blend_poses(&fallen, &anim, Fx::ZERO), fallen);
    assert_eq!(blend_poses(&fallen, &anim, Fx::ONE), anim);

    ragdoll.begin_blend_from_snapshot(&mut world, fallen.clone(), 20);
    assert!(ragdoll.is_blending());
    assert!(
        !ragdoll.is_active(),
        "snapshot recovery removes physics bodies right away"
    );

    let mut prev_dist = fallen_dist;
    for step in 1..=20 {
        let alpha = ragdoll.step_blend(&mut world);
        let blended = ragdoll.evaluate_pose(&world, &rig, &def, root, &anim);
        let dist = blended
            .world_pos(Bone3dId(0))
            .sub_sat(anim.world_pos(Bone3dId(0)))
            .length();
        assert!(
            dist <= prev_dist.add_sat(Fx::ratio(1, 100)),
            "distance to anim should shrink monotonically at step {step}: {dist:?} vs {prev_dist:?}"
        );
        prev_dist = dist;
        if step == 10 {
            assert!(alpha > Fx::ratio(2, 5) && alpha < Fx::ratio(3, 5));
            let json = serde_json::to_string(&ragdoll).expect("serialize mid-blend");
            let decoded: RagdollState = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(ragdoll, decoded);
            let (mut h1, mut h2) = (StateHasher::new(), StateHasher::new());
            ragdoll.hash_into(&mut h1);
            decoded.hash_into(&mut h2);
            assert_eq!(h1.finish(), h2.finish());
        }
    }
    assert!(!ragdoll.is_blending());
    assert_eq!(ragdoll.evaluate_pose(&world, &rig, &def, root, &anim), anim);
}

#[test]
fn partial_ragdoll_drives_arm_dynamically_while_torso_and_legs_keep_animating() {
    let rig = biped_rig();
    let def = propose_ragdoll(&rig).expect("propose");
    let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));

    let arm_root = rig.bone_id("arm_r").unwrap();
    let arm_bones = subtree_bones(&rig, arm_root);
    assert_eq!(
        arm_bones,
        vec![
            rig.bone_id("arm_r").unwrap(),
            rig.bone_id("forearm_r").unwrap(),
            rig.bone_id("hand_r").unwrap(),
        ]
    );

    let pose_at = |tick: i32| {
        let mut p = rig.setup_pose_eval();
        let stride = Angle::from_degrees((tick * 4) % 40 - 20);
        p.local[usize::from(rig.bone_id("thigh_l").unwrap().0)].rot =
            QuatFx::from_axis_angle(Vec3Fx::X, stride);
        let root = Pose3d {
            pos: WorldPos3::from_units(Fx::ratio(tick, 30), Fx::from_int(1), Fx::ZERO),
            rot: QuatFx::IDENTITY,
        };
        (root, p)
    };

    let (r0, p0) = pose_at(0);
    let (r1, p1) = pose_at(1);
    let mut ragdoll =
        RagdollState::start_partial(&mut world, &rig, &def, &arm_bones, r0, &p0, r1, &p1)
            .expect("start partial");

    // Torso should be spawned as a kinematic anchor; pelvis and legs should NOT be spawned.
    let torso = rig.bone_id("torso").unwrap();
    let thigh = rig.bone_id("thigh_l").unwrap();
    assert!(
        ragdoll
            .entries()
            .iter()
            .any(|e| e.bone == torso && !e.dynamic),
        "torso must be a kinematic anchor for the dynamic right arm"
    );
    assert!(ragdoll.body_for_bone(thigh).is_none());

    let (mut prev_r, mut prev_p) = (r1, p1);
    for t in 2..=60 {
        let (curr_r, curr_p) = pose_at(t);
        ragdoll.sync_kinematic(&mut world, &rig, &def, prev_r, &prev_p, curr_r, &curr_p);
        world.step();
        (prev_r, prev_p) = (curr_r, curr_p);
    }

    let read = ragdoll.evaluate_pose(&world, &rig, &def, prev_r, &prev_p);
    // Animated non-ragdoll bones are bit-identical to the animation pose.
    for name in ["pelvis", "torso", "head", "thigh_l", "shin_l"] {
        let bi = usize::from(rig.bone_id(name).unwrap().0);
        assert_eq!(
            read.local[bi], prev_p.local[bi],
            "{name} must stay animated"
        );
    }
    // Dynamic right arm sagged downward under gravity relative to the horizontal rest pose.
    let hand = rig.bone_id("hand_r").unwrap();
    assert!(
        read.world_pos(hand).y < prev_p.world_pos(hand).y.sub_sat(Fx::ratio(1, 5)),
        "partial ragdoll hand should sag under gravity: read={:?} anim={:?}",
        read.world_pos(hand),
        prev_p.world_pos(hand)
    );
    // Dynamic arm stayed attached to the moving torso (not left behind at x=0).
    let arm_origin = read.world_pos(arm_root);
    let anim_arm_origin = prev_p.world_pos(arm_root);
    assert!(
        arm_origin.sub_sat(anim_arm_origin).length() < Fx::ratio(1, 5),
        "dynamic arm should follow moving kinematic shoulder anchor"
    );

    // Live blend back to animation finishes cleanly and removes both dynamic and kinematic bodies.
    let first_body = ragdoll.entries()[0].body;
    ragdoll.begin_blend_back(10);
    for _ in 0..10 {
        ragdoll.step_blend(&mut world);
    }
    assert!(!ragdoll.is_active());
    assert!(!ragdoll.is_blending());
    assert!(world.body_state(first_body).is_none());
}
