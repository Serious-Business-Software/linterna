use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Physics3dBackend, Physics3dConfig, Physics3dEvent, Pose3, Velocity3,
};

#[test]
fn ccd_catches_head_on_fast_boxes_and_thin_wall_sphere() {
    let mut cfg = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
    cfg.gravity = Vec3Fx::ZERO;
    let mut w = FixedPhysics3d::new(cfg.clone());
    let dyn_b = |w: &mut FixedPhysics3d, x: Fx, linear: Vec3Fx, shape: Convex3| {
        let b = w.add_body(Body3dDef {
            kind: BodyKind3d::Dynamic {
                mass: Fx::ONE,
                ccd: true,
                can_sleep: false,
            },
            pose: Pose3 {
                position: WorldPos3::from_units(x, Fx::ZERO, Fx::ZERO),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3 {
                linear,
                angular: Vec3Fx::ZERO,
            },
        });
        w.add_collider(Collider3dDef {
            body: b,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(shape),
            filter: CollisionFilter::ALL,
            friction: Fx::ratio(1, 2),
            restitution: Fx::ZERO,
            is_sensor: false,
        });
        b
    };

    let bshape = Convex3::Box3 {
        half_extents: Vec3Fx::splat(Fx::ratio(1, 5)),
    };
    let a = dyn_b(
        &mut w,
        Fx::ONE.neg(),
        Vec3Fx::new(Fx::from_int(40), Fx::ZERO, Fx::ZERO),
        bshape.clone(),
    );
    let b = dyn_b(
        &mut w,
        Fx::ONE,
        Vec3Fx::new(Fx::from_int(-40), Fx::ZERO, Fx::ZERO),
        bshape,
    );
    let mut collided = false;
    for _ in 0..10 {
        collided |= w
            .step()
            .iter()
            .any(|e| matches!(e, Physics3dEvent::Contact { .. }));
        let xa = WorldPos3::ORIGIN
            .delta_to(w.body_state(a).expect("a").pose.position)
            .x;
        let xb = WorldPos3::ORIGIN
            .delta_to(w.body_state(b).expect("b").pose.position)
            .x;
        assert!(xa <= xb, "head-on CCD boxes tunneled: xa={xa:?} xb={xb:?}");
    }
    assert!(collided, "head-on CCD pair should emit Contact event");

    let mut w2 = FixedPhysics3d::new(cfg);
    let wall = w2.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::ORIGIN,
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w2.add_collider(Collider3dDef {
        body: wall,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 {
            half_extents: Vec3Fx::new(Fx::ratio(1, 20), Fx::from_int(5), Fx::from_int(5)),
        }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(1, 2),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    let ball = dyn_b(
        &mut w2,
        Fx::ratio(-1, 2),
        Vec3Fx::new(Fx::from_int(50), Fx::ZERO, Fx::ZERO),
        Convex3::Sphere {
            radius: Fx::ratio(1, 5),
        },
    );
    let mut wall_hit = false;
    for _ in 0..10 {
        wall_hit |= w2
            .step()
            .iter()
            .any(|e| matches!(e, Physics3dEvent::Contact { .. }));
        let x = WorldPos3::ORIGIN
            .delta_to(w2.body_state(ball).expect("ball").pose.position)
            .x;
        assert!(x < Fx::ZERO, "50 m/s sphere tunneled thin wall: x={x:?}");
    }
    assert!(wall_hit, "50 m/s sphere should emit Contact event");
}
