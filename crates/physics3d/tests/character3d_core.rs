use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::{Convex3, TriMesh3};
use physics3d::{
    Body3dDef, Body3dId, BodyKind3d, Character3dConfig, Character3dState, Collider3dDef,
    ColliderShape3d, CollisionFilter, FixedPhysics3d, Physics3dBackend, Physics3dConfig, Pose3,
    Velocity3, move_character_3d,
};

fn add_box(w: &mut FixedPhysics3d, kind: BodyKind3d, pos: Vec3Fx, half: Vec3Fx) -> Body3dId {
    let b = w.add_body(Body3dDef {
        kind,
        pose: Pose3 {
            position: WorldPos3::from_units(pos.x, pos.y, pos.z),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: b,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 { half_extents: half }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(1, 2),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    b
}

#[test]
fn character3d_climbs_stairs_slides_walls_rides_platforms_and_rejects_steep_slopes() {
    let cfg = Character3dConfig {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(2, 5),
        max_slope: Angle::from_degrees(45),
        max_step_height: Fx::ratio(35, 100),
        snap_down: Fx::ratio(2, 5),
        skin_width: Fx::ratio(1, 50),
    };
    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    add_box(
        &mut w,
        BodyKind3d::Static,
        Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
        Vec3Fx::new(Fx::from_int(20), Fx::ratio(1, 2), Fx::from_int(20)),
    );
    add_box(
        &mut w,
        BodyKind3d::Static,
        Vec3Fx::new(Fx::from_int(3), Fx::ratio(1, 8), Fx::ZERO),
        Vec3Fx::new(Fx::ratio(3, 2), Fx::ratio(1, 8), Fx::from_int(3)),
    );
    add_box(
        &mut w,
        BodyKind3d::Static,
        Vec3Fx::new(Fx::from_int(5), Fx::from_int(2), Fx::ZERO),
        Vec3Fx::new(Fx::ratio(1, 2), Fx::from_int(2), Fx::from_int(5)),
    );

    let mut st = Character3dState::new(WorldPos3::from_units(Fx::ZERO, Fx::from_int(1), Fx::ZERO));
    for _ in 0..25 {
        move_character_3d(
            &w,
            &cfg,
            &mut st,
            Vec3Fx::new(Fx::ratio(3, 20), Fx::ratio(-1, 10), Fx::ZERO),
            CollisionFilter::ALL,
        );
    }
    assert!(st.grounded);
    assert!(WorldPos3::ORIGIN.delta_to(st.position).y >= Fx::ratio(11, 10));

    move_character_3d(
        &w,
        &cfg,
        &mut st,
        Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::ratio(1, 2)),
        CollisionFilter::ALL,
    );
    assert!(st.hit_wall);
    assert!(WorldPos3::ORIGIN.delta_to(st.position).z > Fx::ZERO);

    let plat = add_box(
        &mut w,
        BodyKind3d::Kinematic,
        Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 2), Fx::from_int(25)),
        Vec3Fx::new(Fx::from_int(2), Fx::ratio(1, 2), Fx::from_int(2)),
    );
    let mut ps = Character3dState::new(WorldPos3::from_units(
        Fx::ZERO,
        Fx::from_int(1),
        Fx::from_int(25),
    ));
    move_character_3d(
        &w,
        &cfg,
        &mut ps,
        Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
        CollisionFilter::ALL,
    );
    assert_eq!(ps.ground_body, Some(plat));
    assert!(w.set_kinematic_target(
        plat,
        Pose3 {
            position: WorldPos3::from_units(Fx::ratio(1, 5), Fx::ratio(-1, 2), Fx::from_int(25)),
            rotation: QuatFx::IDENTITY,
        }
    ));
    move_character_3d(
        &w,
        &cfg,
        &mut ps,
        Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 20), Fx::ZERO),
        CollisionFilter::ALL,
    );
    assert!(WorldPos3::ORIGIN.delta_to(ps.position).x >= Fx::ratio(3, 20));

    let ramp_b = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-15)),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let ramp = TriMesh3::build(
        vec![
            Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::from_int(-2)),
            Vec3Fx::new(Fx::from_int(3), Fx::from_int(4), Fx::from_int(-2)),
            Vec3Fx::new(Fx::from_int(3), Fx::from_int(4), Fx::from_int(2)),
            Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::from_int(2)),
        ],
        vec![[0, 2, 1], [0, 3, 2]],
    )
    .unwrap();
    w.add_collider(Collider3dDef {
        body: ramp_b,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::TriMesh(ramp),
        filter: CollisionFilter::ALL,
        friction: Fx::ZERO,
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    let mut rs = Character3dState::new(WorldPos3::from_units(
        Fx::ZERO,
        Fx::from_int(1),
        Fx::from_int(-15),
    ));
    for _ in 0..10 {
        move_character_3d(
            &w,
            &cfg,
            &mut rs,
            Vec3Fx::new(Fx::ratio(1, 5), Fx::ratio(-1, 10), Fx::ZERO),
            CollisionFilter::ALL,
        );
    }
    assert!(WorldPos3::ORIGIN.delta_to(rs.position).x < Fx::from_int(2));

    let mut h1 = StateHasher::new();
    st.hash_into(&mut h1);
    let mut h2 = StateHasher::new();
    st.hash_into(&mut h2);
    assert_eq!(h1.finish(), h2.finish());
}
