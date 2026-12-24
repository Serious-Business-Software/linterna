use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::{Convex3, HeightField3, TriMesh3};
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Physics3dConfig, Pose3, Velocity3,
};

#[test]
fn fixed_physics3d_roundtrips_json_checkpoint_with_meshes_and_manifolds() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let floor = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::ORIGIN,
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let tri = TriMesh3::build(
        vec![
            Vec3Fx::new(Fx::from_int(-5), Fx::ZERO, Fx::from_int(-5)),
            Vec3Fx::new(Fx::from_int(5), Fx::ZERO, Fx::from_int(-5)),
            Vec3Fx::new(Fx::from_int(5), Fx::ZERO, Fx::from_int(5)),
            Vec3Fx::new(Fx::from_int(-5), Fx::ZERO, Fx::from_int(5)),
        ],
        vec![[0, 2, 1], [0, 3, 2]],
    )
    .unwrap();
    let hf = HeightField3::new(2, 2, Fx::from_int(4), vec![Fx::ZERO; 4]).unwrap();
    w.add_collider(Collider3dDef {
        body: floor,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::TriMesh(tri),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(1, 2),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    let hf_b = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::from_int(20), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: hf_b,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::HeightField(hf),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(1, 2),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    let bx = w.add_body(Body3dDef {
        kind: BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: true,
        },
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(2, 5), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: bx,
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
    w.step_simulation();

    let json = serde_json::to_vec(&w).expect("serialize FixedPhysics3d");
    let mut restored: FixedPhysics3d =
        serde_json::from_slice(&json).expect("deserialize FixedPhysics3d");
    assert_eq!(restored, w);

    for _ in 0..30 {
        w.step_simulation();
        restored.step_simulation();
    }
    assert_eq!(restored.body_state(bx), w.body_state(bx));
}
