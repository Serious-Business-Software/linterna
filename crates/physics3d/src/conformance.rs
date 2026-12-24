use crate::{
    Body3dDef, Body3dId, BodyKind3d, Character3dConfig, Character3dState, Collider3dDef,
    ColliderShape3d, CollisionFilter, Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
    move_character_3d,
};
use fixed::{Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::{Convex3, TriMesh3};

fn box_collider(body: Body3dId, half_extents: Vec3Fx) -> Collider3dDef {
    Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 { half_extents }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(3, 5),
        restitution: Fx::ZERO,
        is_sensor: false,
    }
}

pub fn spawn_three_box_stack<B: Physics3dBackend>(world: &mut B) -> Vec<Body3dId> {
    let floor = world.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    world.add_collider(box_collider(
        floor,
        Vec3Fx::new(Fx::from_int(10), Fx::ratio(1, 2), Fx::from_int(10)),
    ));
    let mut ids = Vec::with_capacity(3);
    for i in 0..3 {
        let y = Fx::ratio(1, 2) + Fx::from_int(i);
        let id = world.add_body(Body3dDef {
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
        world.add_collider(box_collider(id, Vec3Fx::splat(Fx::ratio(1, 2))));
        ids.push(id);
    }
    ids
}

pub fn run_three_box_stack_ticks<B: Physics3dBackend>(ticks: u32) -> Fx {
    let mut world = B::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let ids = spawn_three_box_stack(&mut world);
    for _ in 0..ticks {
        world.step();
    }
    let top = world
        .body_state(*ids.last().expect("three boxes"))
        .expect("top body");
    WorldPos3::ORIGIN.delta_to(top.pose.position).y
}

pub fn verify_three_box_stack_checkpoint<B: Physics3dBackend>(
    split_tick: u32,
    total_ticks: u32,
) -> (StateHash, StateHash) {
    let mut full = B::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let _ = spawn_three_box_stack(&mut full);
    for _ in 0..total_ticks {
        full.step();
    }
    let mut h_full = StateHasher::new();
    full.hash_into(&mut h_full);

    let mut half = B::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let _ = spawn_three_box_stack(&mut half);
    for _ in 0..split_tick {
        half.step();
    }
    let bytes = serde_json::to_vec(&half).expect("serialize world");
    let mut restored: B = serde_json::from_slice(&bytes).expect("deserialize world");
    for _ in split_tick..total_ticks {
        restored.step();
    }
    let mut h_restored = StateHasher::new();
    restored.hash_into(&mut h_restored);
    (h_full.finish(), h_restored.finish())
}

pub fn verify_sleeping_pile_settles<B: Physics3dBackend>(hasher: &mut StateHasher) {
    let mut world = B::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let ids = spawn_three_box_stack(&mut world);
    for _ in 0..240 {
        world.step();
    }
    for id in ids {
        let st = world.body_state(id).expect("stack body exists");
        assert!(st.sleeping, "body {id:?} should settle into sleep");
    }
    world.hash_into(hasher);
}

pub fn verify_character_stairs_platforms_walls_and_slopes<B: Physics3dBackend>(
    cfg: &Character3dConfig,
) {
    let mut w = B::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    fn add_box<B: Physics3dBackend>(
        w: &mut B,
        kind: BodyKind3d,
        pos: Vec3Fx,
        half: Vec3Fx,
    ) -> Body3dId {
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
            cfg,
            &mut st,
            Vec3Fx::new(Fx::ratio(3, 20), Fx::ratio(-1, 10), Fx::ZERO),
            CollisionFilter::ALL,
        );
    }
    assert!(st.grounded && WorldPos3::ORIGIN.delta_to(st.position).y >= Fx::ratio(11, 10));
    move_character_3d(
        &w,
        cfg,
        &mut st,
        Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::ratio(1, 2)),
        CollisionFilter::ALL,
    );
    assert!(st.hit_wall && WorldPos3::ORIGIN.delta_to(st.position).z > Fx::ZERO);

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
        cfg,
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
        cfg,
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
    .expect("valid ramp");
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
            cfg,
            &mut rs,
            Vec3Fx::new(Fx::ratio(3, 20), Fx::ratio(-1, 10), Fx::ZERO),
            CollisionFilter::ALL,
        );
    }
    let rp = WorldPos3::ORIGIN.delta_to(rs.position);
    assert!(rp.x < Fx::from_int(2) && rp.y < Fx::ratio(3, 2));
}
