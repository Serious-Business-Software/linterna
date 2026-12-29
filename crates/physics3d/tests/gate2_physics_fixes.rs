use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::{Convex3, HeightField3};
use physics3d::{
    Body3dDef, Body3dId, BodyKind3d, Character3dConfig, Character3dState, Collider3dDef,
    ColliderShape3d, CollisionFilter, FixedPhysics3d, Physics3dBackend, Physics3dConfig, Pose3,
    Velocity3, move_character_3d,
};

fn box_def(body: Body3dId, half_extents: Vec3Fx) -> Collider3dDef {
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

fn char_cfg() -> Character3dConfig {
    Character3dConfig {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(2, 5),
        max_slope: Angle::from_degrees(45),
        max_step_height: Fx::ratio(2, 5),
        snap_down: Fx::ratio(1, 4),
        skin_width: Fx::ratio(1, 100),
    }
}

#[test]
fn remove_body_wakes_sleeping_stack() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let floor = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(box_def(
        floor,
        Vec3Fx::new(Fx::from_int(10), Fx::ratio(1, 2), Fx::from_int(10)),
    ));
    let dyn_kind = BodyKind3d::Dynamic {
        mass: Fx::ONE,
        ccd: false,
        can_sleep: true,
    };
    let b1 = w.add_body(Body3dDef {
        kind: dyn_kind,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(box_def(b1, Vec3Fx::splat(Fx::ratio(1, 2))));
    let b2 = w.add_body(Body3dDef {
        kind: dyn_kind,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(3, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(box_def(b2, Vec3Fx::splat(Fx::ratio(1, 2))));

    for _ in 0..240 {
        w.step();
    }
    assert!(w.body_state(b1).expect("b1").sleeping);
    assert!(w.body_state(b2).expect("b2").sleeping);
    let y_before = WorldPos3::ORIGIN
        .delta_to(w.body_state(b2).expect("b2").pose.position)
        .y;

    assert!(w.remove_body(b1));
    assert!(
        !w.body_state(b2).expect("b2").sleeping,
        "removing supporting body must wake sleeping b2"
    );
    for _ in 0..120 {
        w.step();
    }
    let y_after = WorldPos3::ORIGIN
        .delta_to(w.body_state(b2).expect("b2").pose.position)
        .y;
    assert!(
        y_after < y_before - Fx::ratio(1, 2),
        "b2 should fall onto floor after b1 is removed (before={y_before:?}, after={y_after:?})"
    );
}

#[test]
fn idle_kinematic_clears_displacement_and_allows_sleeping() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let plat = w.add_body(Body3dDef {
        kind: BodyKind3d::Kinematic,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(box_def(
        plat,
        Vec3Fx::new(Fx::from_int(5), Fx::ratio(1, 2), Fx::from_int(5)),
    ));
    let crate_b = w.add_body(Body3dDef {
        kind: BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: true,
        },
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(box_def(crate_b, Vec3Fx::splat(Fx::ratio(1, 2))));

    assert!(w.set_kinematic_target(
        plat,
        Pose3 {
            position: WorldPos3::from_units(Fx::ratio(1, 5), Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
    ));
    assert_eq!(
        w.body_frame_displacement(plat),
        Vec3Fx::new(Fx::ratio(1, 5), Fx::ZERO, Fx::ZERO)
    );
    w.step();
    assert_eq!(
        w.body_frame_displacement(plat),
        Vec3Fx::ZERO,
        "displacement must reset after step when kinematic stops moving"
    );

    for _ in 0..240 {
        w.step();
    }
    assert!(
        w.body_state(crate_b).expect("crate").sleeping,
        "dynamic crate on idle kinematic platform must be allowed to sleep"
    );
}

#[test]
fn character_v_wedge_never_embeds() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let floor = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(box_def(
        floor,
        Vec3Fx::new(Fx::from_int(20), Fx::ratio(1, 2), Fx::from_int(20)),
    ));
    for (x, deg) in [(Fx::from_int(-2), 30), (Fx::from_int(2), -30)] {
        let wall = w.add_body(Body3dDef {
            kind: BodyKind3d::Static,
            pose: Pose3 {
                position: WorldPos3::from_units(x, Fx::ZERO, Fx::ZERO),
                rotation: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(deg)),
            },
            velocity: Velocity3::default(),
        });
        w.add_collider(box_def(
            wall,
            Vec3Fx::new(Fx::ratio(1, 2), Fx::from_int(2), Fx::from_int(5)),
        ));
    }

    let cfg = char_cfg();
    let cap = Convex3::CapsuleY {
        half_height: cfg.half_height,
        radius: cfg.radius,
    };
    let mut st = Character3dState::new(WorldPos3::from_units(
        Fx::ratio(1, 20),
        Fx::ONE,
        Fx::ratio(7, 5),
    ));
    for _ in 0..40 {
        move_character_3d(
            &w,
            &cfg,
            &mut st,
            Vec3Fx::new(Fx::ratio(1, 50), Fx::ratio(-1, 20), Fx::ratio(1, 5)),
            CollisionFilter::ALL,
        );
    }
    let pose = Pose3 {
        position: st.position,
        rotation: QuatFx::IDENTITY,
    };
    for probe in [
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::ratio(-1, 100)),
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::ratio(1, 100)),
        Vec3Fx::new(Fx::ratio(-1, 100), Fx::ZERO, Fx::ZERO),
        Vec3Fx::new(Fx::ratio(1, 100), Fx::ZERO, Fx::ZERO),
    ] {
        if let Some(hit) = w.shape_cast(&cap, pose, probe, CollisionFilter::ALL) {
            assert!(
                hit.fraction > Fx::ZERO,
                "character capsule must not end embedded in wedge wall (pos={:?}, probe={probe:?}, hit={hit:?})",
                WorldPos3::ORIGIN.delta_to(st.position)
            );
        }
    }
}

#[test]
fn character_platform_carry_applies_rotation() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let plat = w.add_body(Body3dDef {
        kind: BodyKind3d::Kinematic,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::from_int(20)),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(box_def(
        plat,
        Vec3Fx::new(Fx::from_int(5), Fx::ratio(1, 2), Fx::from_int(5)),
    ));
    let cfg = char_cfg();
    let mut st = Character3dState::new(WorldPos3::from_units(
        Fx::from_int(2),
        Fx::from_int(1),
        Fx::from_int(20),
    ));
    move_character_3d(
        &w,
        &cfg,
        &mut st,
        Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
        CollisionFilter::ALL,
    );
    assert_eq!(st.ground_body, Some(plat));

    assert!(w.set_kinematic_target(
        plat,
        Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::from_int(21)),
            rotation: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(90)),
        },
    ));
    move_character_3d(
        &w,
        &cfg,
        &mut st,
        Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 20), Fx::ZERO),
        CollisionFilter::ALL,
    );
    let p = WorldPos3::ORIGIN.delta_to(st.position);
    assert!(
        p.x.abs() < Fx::ratio(1, 5) && (p.z - Fx::from_int(19)).abs() < Fx::ratio(1, 5),
        "expected rotated carry near (0, y, 19), got {p:?}"
    );
}

#[test]
fn set_body_velocity_unknown_id_does_not_mutate_hash() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let mut h1 = StateHasher::new();
    w.hash_into(&mut h1);
    let before = h1.finish();
    let json_before = serde_json::to_vec(&w).expect("serialize");

    assert!(!Physics3dBackend::set_body_velocity(
        &mut w,
        Body3dId(999_999),
        Velocity3::default()
    ));

    let mut h2 = StateHasher::new();
    w.hash_into(&mut h2);
    assert_eq!(before, h2.finish());
    assert_eq!(json_before, serde_json::to_vec(&w).expect("serialize"));
}

#[test]
fn cast_hf_clamps_internal_seam_normal() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let hf_b = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::ORIGIN,
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let heights = vec![
        Fx::ZERO,
        Fx::ZERO,
        Fx::from_int(-2),
        Fx::ZERO,
        Fx::ZERO,
        Fx::from_int(-2),
        Fx::ZERO,
        Fx::ZERO,
        Fx::from_int(-2),
    ];
    let hf = HeightField3::new(3, 3, Fx::from_int(2), heights).expect("valid hf");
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

    let sphere = Convex3::Sphere {
        radius: Fx::ratio(1, 2),
    };
    let hit = w
        .shape_cast(
            &sphere,
            Pose3 {
                position: WorldPos3::from_units(
                    Fx::ratio(23, 10),
                    Fx::ratio(1, 5),
                    Fx::from_int(-1),
                ),
                rotation: QuatFx::IDENTITY,
            },
            Vec3Fx::new(Fx::ratio(-1, 2), Fx::ZERO, Fx::ZERO),
            CollisionFilter::ALL,
        )
        .expect("hit heightfield internal seam");
    assert_eq!(hit.normal, Vec3Fx::Y);
}

#[test]
fn removing_compound_wakes_both_ends_but_not_the_gap() {
    let mut cfg = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
    cfg.gravity = Vec3Fx::ZERO;
    let mut w = FixedPhysics3d::new(cfg);
    let body = |x, kind| Body3dDef {
        kind,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    };
    let [left, middle, right] = [-10, 0, 10].map(|x| {
        let id = w.add_body(body(
            x,
            BodyKind3d::Dynamic {
                mass: Fx::ONE,
                ccd: false,
                can_sleep: true,
            },
        ));
        w.add_collider(box_def(id, Vec3Fx::ONE)).unwrap();
        id
    });
    for _ in 0..90 {
        w.step();
    }
    for id in [left, middle, right] {
        assert!(w.body_state(id).unwrap().sleeping);
    }
    // Remove before the next solve so only the proximity check can wake them.
    let support = w.add_body(body(0, BodyKind3d::Static));
    for x in [-8, 8] {
        let mut shape = box_def(support, Vec3Fx::ONE);
        shape.local_pos.x = Fx::from_int(x);
        w.add_collider(shape).unwrap();
    }
    assert!(w.remove_body(support));
    assert!(!w.body_state(left).unwrap().sleeping);
    assert!(w.body_state(middle).unwrap().sleeping);
    assert!(!w.body_state(right).unwrap().sleeping);
    assert!(!w.remove_body(support));
}
