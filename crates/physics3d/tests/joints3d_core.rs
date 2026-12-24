use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::{
    Body3dDef, Body3dId, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter,
    FixedPhysics3d, Joint3dDef, JointKind3d, Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
};

fn add_box(w: &mut FixedPhysics3d, kind: BodyKind3d, pos: Vec3Fx, half: Vec3Fx) -> Body3dId {
    let id = w.add_body(Body3dDef {
        kind,
        pose: Pose3 {
            position: WorldPos3::from_units(pos.x, pos.y, pos.z),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: id,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 { half_extents: half }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(1, 2),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    id
}

#[test]
fn joints_enforce_ball_fixed_hinge_and_slider_constraints() {
    let mut cfg = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
    let mut w = FixedPhysics3d::new(cfg.clone());
    let pivot = add_box(
        &mut w,
        BodyKind3d::Static,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(5), Fx::ZERO),
        Vec3Fx::splat(Fx::ratio(1, 4)),
    );
    let dyn_k = BodyKind3d::Dynamic {
        mass: Fx::ONE,
        ccd: false,
        can_sleep: false,
    };
    let bob = add_box(
        &mut w,
        dyn_k,
        Vec3Fx::new(Fx::from_int(2), Fx::from_int(5), Fx::ZERO),
        Vec3Fx::splat(Fx::ratio(1, 4)),
    );
    w.add_joint(Joint3dDef {
        body_a: pivot,
        body_b: bob,
        anchor_a: Vec3Fx::ZERO,
        anchor_b: Vec3Fx::new(Fx::from_int(-2), Fx::ZERO, Fx::ZERO),
        kind: JointKind3d::Ball,
    })
    .expect("ball");

    let base = add_box(
        &mut w,
        BodyKind3d::Static,
        Vec3Fx::new(Fx::from_int(10), Fx::from_int(5), Fx::ZERO),
        Vec3Fx::splat(Fx::ratio(1, 4)),
    );
    let welded = add_box(
        &mut w,
        dyn_k,
        Vec3Fx::new(Fx::from_int(11), Fx::from_int(5), Fx::ZERO),
        Vec3Fx::splat(Fx::ratio(1, 4)),
    );
    w.add_joint(Joint3dDef {
        body_a: base,
        body_b: welded,
        anchor_a: Vec3Fx::X,
        anchor_b: Vec3Fx::ZERO,
        kind: JointKind3d::Fixed,
    })
    .expect("fixed");
    for _ in 0..90 {
        w.step();
    }
    let bp = w.body_state(bob).expect("bob").pose;
    let gap = WorldPos3::ORIGIN
        .delta_to(bp.position)
        .add_sat(
            bp.rotation
                .rotate(Vec3Fx::new(Fx::from_int(-2), Fx::ZERO, Fx::ZERO)),
        )
        .sub_sat(Vec3Fx::new(Fx::ZERO, Fx::from_int(5), Fx::ZERO))
        .length();
    assert!(gap < Fx::ratio(1, 10), "ball gap={gap:?}");
    let ws = w.body_state(welded).expect("welded").pose;
    let drift = WorldPos3::ORIGIN
        .delta_to(ws.position)
        .sub_sat(Vec3Fx::new(Fx::from_int(11), Fx::from_int(5), Fx::ZERO))
        .length();
    assert!(drift < Fx::ratio(1, 20), "fixed drift={drift:?}");

    cfg.gravity = Vec3Fx::ZERO;
    let mut w2 = FixedPhysics3d::new(cfg);
    let post = add_box(
        &mut w2,
        BodyKind3d::Static,
        Vec3Fx::ZERO,
        Vec3Fx::splat(Fx::ratio(1, 4)),
    );
    let door = add_box(
        &mut w2,
        dyn_k,
        Vec3Fx::X,
        Vec3Fx::new(Fx::ONE, Fx::ONE, Fx::ratio(1, 10)),
    );
    w2.add_joint(Joint3dDef {
        body_a: post,
        body_b: door,
        anchor_a: Vec3Fx::ZERO,
        anchor_b: Vec3Fx::X.neg(),
        kind: JointKind3d::Hinge {
            axis: Vec3Fx::Y,
            limits: Some([Angle::ZERO, Angle::QUARTER_TURN]),
        },
    })
    .expect("hinge");
    w2.set_body_velocity(
        door,
        Velocity3 {
            linear: Vec3Fx::ZERO,
            angular: Vec3Fx::new(Fx::ZERO, Fx::from_int(10), Fx::ZERO),
        },
    );
    for _ in 0..60 {
        w2.step();
    }
    let rx = w2
        .body_state(door)
        .expect("door")
        .pose
        .rotation
        .rotate(Vec3Fx::X);
    let deg =
        Angle(Angle::ZERO.shortest_delta(Angle::atan2(rx.z.neg(), rx.x)) as u32).to_degrees_fx();
    assert!(
        deg >= Fx::from_int(-5) && deg <= Fx::from_int(95),
        "hinge deg={deg:?}"
    );

    let rail = add_box(
        &mut w2,
        BodyKind3d::Static,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(5), Fx::ZERO),
        Vec3Fx::splat(Fx::ratio(1, 4)),
    );
    let slider = add_box(
        &mut w2,
        dyn_k,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(5), Fx::ZERO),
        Vec3Fx::splat(Fx::ratio(1, 4)),
    );
    w2.add_joint(Joint3dDef {
        body_a: rail,
        body_b: slider,
        anchor_a: Vec3Fx::ZERO,
        anchor_b: Vec3Fx::ZERO,
        kind: JointKind3d::Slider {
            axis: Vec3Fx::X,
            limits: Some([Fx::ONE.neg(), Fx::ONE]),
        },
    })
    .expect("slider");
    w2.set_body_velocity(
        slider,
        Velocity3 {
            linear: Vec3Fx::new(Fx::from_int(12), Fx::from_int(5), Fx::ZERO),
            angular: Vec3Fx::ZERO,
        },
    );
    for _ in 0..60 {
        w2.step();
    }
    let sp = WorldPos3::ORIGIN.delta_to(w2.body_state(slider).expect("slider").pose.position);
    assert!(
        sp.x >= Fx::ratio(-11, 10)
            && sp.x <= Fx::ratio(11, 10)
            && (sp.y - Fx::from_int(5)).abs() < Fx::ratio(1, 10),
        "slider sp={sp:?}"
    );
}
