use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use physics3d::ragdoll::{
    RAGDOLL_DEFAULT_FILTER, RagdollBodyDef, RagdollDef, RagdollError, RagdollShape, RagdollState,
    propose_ragdoll, propose_ragdoll_with, subtree_bones,
};
use physics3d::{
    Body3dDef, Body3dId, Body3dState, Collider3dDef, Collider3dId, CollisionFilter, FixedPhysics3d,
    Joint3dDef, Joint3dId, Physics3dBackend, Physics3dConfig, Physics3dEvent, Pose3, Velocity3,
    WorldCastHit3, WorldRayHit3,
};
use serde::{Deserialize, Serialize};
use skel3d::{Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, SkeletonData3d};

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

#[derive(Clone, Serialize, Deserialize)]
struct FailingWorld {
    inner: FixedPhysics3d,
    fail_collider_at: usize,
    collider_calls: usize,
    fail_joint_at: usize,
    joint_calls: usize,
    added_bodies: Vec<Body3dId>,
    added_joints: Vec<Joint3dId>,
}

impl Physics3dBackend for FailingWorld {
    fn new_world(cfg: Physics3dConfig) -> Self {
        Self {
            inner: FixedPhysics3d::new_world(cfg),
            fail_collider_at: usize::MAX,
            collider_calls: 0,
            fail_joint_at: usize::MAX,
            joint_calls: 0,
            added_bodies: Vec::new(),
            added_joints: Vec::new(),
        }
    }

    fn config(&self) -> &Physics3dConfig {
        self.inner.config()
    }

    fn add_body(&mut self, def: Body3dDef) -> Body3dId {
        let id = self.inner.add_body(def);
        self.added_bodies.push(id);
        id
    }

    fn remove_body(&mut self, id: Body3dId) -> bool {
        self.inner.remove_body(id)
    }

    fn add_collider(&mut self, def: Collider3dDef) -> Option<Collider3dId> {
        self.collider_calls += 1;
        if self.collider_calls == self.fail_collider_at {
            return None;
        }
        self.inner.add_collider(def)
    }

    fn add_joint(&mut self, def: Joint3dDef) -> Option<Joint3dId> {
        self.joint_calls += 1;
        if self.joint_calls == self.fail_joint_at {
            return None;
        }
        let id = self.inner.add_joint(def)?;
        self.added_joints.push(id);
        Some(id)
    }

    fn remove_joint(&mut self, id: Joint3dId) -> bool {
        self.inner.remove_joint(id)
    }

    fn set_kinematic_target(&mut self, id: Body3dId, target: Pose3) -> bool {
        self.inner.set_kinematic_target(id, target)
    }

    fn set_body_velocity(&mut self, id: Body3dId, vel: Velocity3) -> bool {
        self.inner.set_body_velocity(id, vel)
    }

    fn body_state(&self, id: Body3dId) -> Option<Body3dState> {
        self.inner.body_state(id)
    }

    fn step(&mut self) -> Vec<Physics3dEvent> {
        self.inner.step()
    }

    fn raycast(&self, o: WorldPos3, d: Vec3Fx, m: Fx, f: CollisionFilter) -> Option<WorldRayHit3> {
        self.inner.raycast(o, d, m, f)
    }

    fn shape_cast(
        &self,
        s: &geom3d::Convex3,
        p: Pose3,
        d: Vec3Fx,
        f: CollisionFilter,
    ) -> Option<WorldCastHit3> {
        self.inner.shape_cast(s, p, d, f)
    }

    fn body_frame_displacement(&self, id: Body3dId) -> Vec3Fx {
        self.inner.body_frame_displacement(id)
    }

    fn hash_into(&self, h: &mut game::StateHasher) {
        self.inner.hash_into(h);
    }
}

#[test]
fn propose_aligns_rotated_leaf_branching_torso_and_scaled_rig() {
    // 1. Rotated leaf bone offset must be expressed in the leaf's own local frame.
    let mut head = bone("head", Some(0), [0, 40, 0]);
    head.rest_rot = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(90));
    let leaf_rig = SkeletonData3d::new(vec![bone("spine", None, [0, 100, 0]), head])
        .expect("leaf rig")
        .bound_at_rest()
        .expect("bound");
    let leaf_def = propose_ragdoll(&leaf_rig).expect("propose leaf");
    let head_body = leaf_def
        .bodies
        .iter()
        .find(|b| b.bone == Bone3dId(1))
        .expect("head body");
    let rest_world = leaf_rig.setup_world_transforms();
    let delta = rest_world[1]
        .apply(head_body.local_offset)
        .sub_sat(rest_world[1].translation);
    assert!(
        delta.y > Fx::ratio(1, 20) && delta.x.abs() < Fx::ratio(1, 100),
        "rotated leaf sphere should extend along +Y in world, got delta={delta:?}"
    );

    // 2. Branching torso with head and wider shoulder children aligns capsule along the spine.
    let torso_rig = SkeletonData3d::new(vec![
        bone("pelvis", None, [0, 92, 0]),
        bone("torso", Some(0), [0, 42, 0]),
        bone("head", Some(1), [0, 34, 0]),
        bone("arm_l", Some(1), [-26, 30, 0]),
        bone("arm_r", Some(1), [26, 30, 0]),
    ])
    .expect("torso rig")
    .bound_at_rest()
    .expect("bound");
    let torso_def = propose_ragdoll(&torso_rig).expect("propose torso");
    let torso_body = torso_def
        .bodies
        .iter()
        .find(|b| b.bone == Bone3dId(1))
        .expect("torso body");
    assert!(
        torso_body.local_offset.x.abs() < Fx::ratio(1, 20),
        "branching torso capsule should stay centered on spine, got {:?}",
        torso_body.local_offset
    );

    // 3. Scaled root_transform produces world-metres body sizes and midpoint offsets.
    let scaled_rig = SkeletonData3d::new(vec![
        bone("pelvis", None, [0, 200, 0]),
        bone("torso", Some(0), [0, 100, 0]),
        bone("head", Some(1), [0, 80, 0]),
    ])
    .expect("scaled rig")
    .with_root_transform(Affine3::from_trs(
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        Vec3Fx::splat(Fx::ratio(1, 2)),
    ))
    .bound_at_rest()
    .expect("bound");
    let scaled_def = propose_ragdoll(&scaled_rig).expect("propose scaled");
    let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let pose = scaled_rig.setup_pose_eval();
    let rag = RagdollState::start(
        &mut world,
        &scaled_rig,
        &scaled_def,
        Pose3d::default(),
        &pose,
        Pose3d::default(),
        &pose,
    )
    .expect("start scaled");
    let pelvis_st = world
        .body_state(rag.body_for_bone(Bone3dId(0)).expect("pelvis"))
        .expect("state");
    let pelvis_y = WorldPos3::ORIGIN.delta_to(pelvis_st.pose.position).y;
    assert!(
        (pelvis_y - Fx::ratio(5, 4)).abs() < Fx::ratio(1, 10),
        "scaled pelvis body center should sit at midpoint 1.25 m, got {pelvis_y:?}"
    );
}

#[test]
fn hinge_limit_at_180_degrees_stays_on_positive_side() {
    let rig = SkeletonData3d::new(vec![
        bone("upper", None, [0, 100, 0]),
        bone("lower", Some(0), [0, -40, 0]),
        bone("tip", Some(1), [0, -40, 0]),
    ])
    .expect("rig")
    .bound_at_rest()
    .expect("bound");
    let limits = JointLimits3d::new(
        &rig,
        [(Bone3dId(1), JointLimit3d::hinge(Vec3Fx::X, 0, 180))],
    )
    .expect("limits");
    let mut def = propose_ragdoll_with(&rig, Some(&limits)).expect("propose");
    def.bodies[0].mass = Fx::from_int(50);
    def.bodies[1].mass = Fx::ONE;

    let run_push = |ang_x: i32| {
        let mut cfg = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
        cfg.gravity = Vec3Fx::ZERO;
        let mut world = FixedPhysics3d::new_world(cfg);
        let root = Pose3d {
            pos: WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
            rot: QuatFx::IDENTITY,
        };
        let pose = rig.setup_pose_eval();
        let rag =
            RagdollState::start(&mut world, &rig, &def, root, &pose, root, &pose).expect("start");
        let upper = rag.body_for_bone(Bone3dId(0)).expect("upper");
        let lower = rag.body_for_bone(Bone3dId(1)).expect("lower");
        for _ in 0..30 {
            world.set_body_velocity(
                lower,
                Velocity3 {
                    linear: Vec3Fx::ZERO,
                    angular: Vec3Fx::new(Fx::from_int(ang_x), Fx::ZERO, Fx::ZERO),
                },
            );
            world.step();
        }
        let qa = world.body_state(upper).expect("qa").pose.rotation;
        let qb = world.body_state(lower).expect("qb").pose.rotation;
        qa.conjugate().mul(qb).rotate(Vec3Fx::Y.neg())
    };
    // Right-hand rule about +X rotates -Y toward -Z.
    let pos_down = run_push(6);
    assert!(
        pos_down.z < Fx::ratio(-2, 5),
        "hinge [0, 180] should allow +X rotation (-Y swings toward -Z), got {pos_down:?}"
    );
    let neg_down = run_push(-6);
    assert!(
        neg_down.z < Fx::ratio(1, 5),
        "hinge [0, 180] should block -X rotation past 0 deg, got {neg_down:?}"
    );
}

#[test]
fn out_of_order_bodies_empty_fallback_and_multi_root_work() {
    let rig = SkeletonData3d::new(vec![
        bone("pelvis", None, [0, 100, 0]),
        bone("torso", Some(0), [0, 50, 0]),
        bone("head", Some(1), [0, 40, 0]),
        bone("drone", None, [100, 150, 0]),
    ])
    .expect("multi-root rig")
    .bound_at_rest()
    .expect("bound");
    let mut def = propose_ragdoll(&rig).expect("propose");
    def.bodies.reverse();

    let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let root = Pose3d::default();
    let anim = rig.setup_pose_eval();
    let rag = RagdollState::start(&mut world, &rig, &def, root, &anim, root, &anim).expect("start");

    // root_pose returns the root-most dynamic body (pelvis at y=1.0), not the last-listed leaf.
    let rp = rag.root_pose(&world, &def).expect("root pose");
    let y = WorldPos3::ORIGIN.delta_to(rp.pos).y;
    assert!(
        (y - Fx::ONE).abs() < Fx::ratio(1, 20),
        "root_pose should resolve pelvis at y=1.0 regardless of def.bodies order, got y={y:?}"
    );

    // Passing a mismatched shorter fallback still yields a valid full-rig parent hierarchy.
    let tiny_rig = SkeletonData3d::new(vec![bone("only", None, [0, 0, 0])])
        .expect("tiny rig")
        .bound_at_rest()
        .expect("bound");
    let read = rag.read_pose(&world, &rig, &def, root, &tiny_rig.setup_pose_eval());
    let head_y = read.world_pos(Bone3dId(2)).y;
    assert!(
        (head_y - Fx::ratio(19, 10)).abs() < Fx::ratio(1, 20),
        "read_pose with shorter fallback should preserve full parent chain (head y=1.9), got {head_y:?}"
    );
}

#[test]
fn start_and_start_partial_roll_back_on_backend_failure() {
    let rig = SkeletonData3d::new(vec![
        bone("pelvis", None, [0, 100, 0]),
        bone("torso", Some(0), [0, 50, 0]),
        bone("head", Some(1), [0, 50, 0]),
    ])
    .expect("rig")
    .bound_at_rest()
    .expect("bound");
    let def = propose_ragdoll(&rig).expect("propose");
    let pose = rig.setup_pose_eval();

    let mut w1 = FailingWorld::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    w1.fail_collider_at = 2;
    let err1 = RagdollState::start(
        &mut w1,
        &rig,
        &def,
        Pose3d::default(),
        &pose,
        Pose3d::default(),
        &pose,
    );
    assert!(matches!(err1, Err(RagdollError::BodySpawnFailed { .. })));
    assert!(
        w1.added_bodies
            .iter()
            .all(|&id| w1.inner.body_state(id).is_none()),
        "start must remove all previously spawned bodies when a collider fails"
    );

    let mut w2 = FailingWorld::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    w2.fail_joint_at = 2;
    let err2 = RagdollState::start(
        &mut w2,
        &rig,
        &def,
        Pose3d::default(),
        &pose,
        Pose3d::default(),
        &pose,
    );
    assert!(matches!(err2, Err(RagdollError::JointSpawnFailed { .. })));
    assert!(
        w2.added_bodies
            .iter()
            .all(|&id| w2.inner.body_state(id).is_none()),
        "start must roll back spawned bodies when a joint fails"
    );

    let mut w3 = FailingWorld::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    w3.fail_joint_at = 1;
    let sub = subtree_bones(&rig, Bone3dId(1));
    let err3 = RagdollState::start_partial(
        &mut w3,
        &rig,
        &def,
        &sub,
        Pose3d::default(),
        &pose,
        Pose3d::default(),
        &pose,
    );
    assert!(matches!(err3, Err(RagdollError::JointSpawnFailed { .. })));
    assert!(
        w3.added_bodies
            .iter()
            .all(|&id| w3.inner.body_state(id).is_none()),
        "start_partial must roll back spawned bodies when a joint fails"
    );
}

#[test]
fn blend_and_remove_lifecycle_and_crossing_half_turn_velocity() {
    // Inactive ragdoll does not enter blending state.
    let mut idle = RagdollState::default();
    idle.begin_blend_back(10);
    assert!(!idle.is_blending());
    assert_eq!(idle.blend_alpha(), Fx::ONE);

    let rig = SkeletonData3d::new(vec![bone("root", None, [0, 0, 0])])
        .expect("rig")
        .bound_at_rest()
        .expect("bound");
    let def = RagdollDef {
        bodies: vec![RagdollBodyDef {
            bone: Bone3dId(0),
            shape: RagdollShape::Box3 {
                half_extents: Vec3Fx::splat(Fx::ratio(1, 5)),
            },
            mass: Fx::ONE,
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

    let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let pose = rig.setup_pose_eval();
    let prev_root = Pose3d {
        pos: WorldPos3::ORIGIN,
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(178)),
    };
    let curr_root = Pose3d {
        pos: WorldPos3::ORIGIN,
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(-179)),
    };
    let mut rag = RagdollState::start(&mut world, &rig, &def, prev_root, &pose, curr_root, &pose)
        .expect("start");
    let st = world
        .body_state(rag.body_for_bone(Bone3dId(0)).expect("body"))
        .expect("state");
    assert!(
        (st.velocity.angular.y - Fx::ratio(314, 100)).abs() < Fx::ratio(1, 5),
        "crossing 180 deg (+3 deg/tick) should yield ~pi rad/s, got {:?}",
        st.velocity.angular
    );

    // remove() mid-snapshot-blend cancels blending cleanly.
    rag.begin_blend_from_snapshot(&mut world, pose.clone(), 20);
    rag.step_blend(&mut world);
    assert!(rag.is_blending());
    rag.remove(&mut world);
    assert!(!rag.is_blending());
    assert_eq!(rag.blend_alpha(), Fx::ONE);
    assert_eq!(
        rag.evaluate_pose(&world, &rig, &def, curr_root, &pose),
        pose
    );

    // Zero-duration live blend completes cleanly in one step.
    let mut rag2 = RagdollState::start(&mut world, &rig, &def, curr_root, &pose, curr_root, &pose)
        .expect("start2");
    rag2.begin_blend_back(0);
    assert_eq!(rag2.step_blend(&mut world), Fx::ONE);
    assert!(!rag2.is_active());
    assert!(!rag2.is_blending());
}

#[test]
fn partial_ragdoll_handles_disconnected_subtrees_duplicates_and_unbodied_bones() {
    let rig = SkeletonData3d::new(vec![
        bone("pelvis", None, [0, 90, 0]),
        bone("torso", Some(0), [0, 45, 0]),
        bone("arm_l", Some(1), [-25, 30, 0]),
        bone("forearm_l", Some(2), [-25, 0, 0]),
        bone("arm_r", Some(1), [25, 30, 0]),
        bone("forearm_r", Some(4), [25, 0, 0]),
        bone("crest", Some(1), [0, 40, 0]),
    ])
    .expect("rig")
    .bound_at_rest()
    .expect("bound");
    let mut def = propose_ragdoll(&rig).expect("propose");
    let crest = rig.bone_id("crest").expect("crest");
    def.bodies.retain(|b| b.bone != crest);

    let mut dyn_bones = subtree_bones(&rig, rig.bone_id("arm_l").expect("arm_l"));
    dyn_bones.extend(subtree_bones(&rig, rig.bone_id("arm_r").expect("arm_r")));
    dyn_bones.push(rig.bone_id("arm_l").expect("arm_l"));
    dyn_bones.push(crest);

    let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let pose = rig.setup_pose_eval();
    let root = Pose3d {
        pos: WorldPos3::from_units(Fx::ZERO, Fx::ONE, Fx::ZERO),
        rot: QuatFx::IDENTITY,
    };
    let mut rag =
        RagdollState::start_partial(&mut world, &rig, &def, &dyn_bones, root, &pose, root, &pose)
            .expect("start partial");
    let torso = rig.bone_id("torso").expect("torso");
    assert_eq!(rag.entries().iter().filter(|e| e.bone == torso).count(), 1);
    assert_eq!(rag.entries().iter().filter(|e| e.dynamic).count(), 4);
    assert_eq!(rag.joints().len(), 4);

    // Live blend back while gravity runs for 20 ticks completes and removes all bodies.
    rag.begin_blend_back(20);
    for _ in 0..20 {
        rag.sync_kinematic(&mut world, &rig, &def, root, &pose, root, &pose);
        world.step();
        rag.step_blend(&mut world);
        let _ = rag.evaluate_pose(&world, &rig, &def, root, &pose);
    }
    assert!(!rag.is_active());
    assert!(!rag.is_blending());
}
