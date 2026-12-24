use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Physics3dConfig, Pose3, Velocity3,
};

fn add_box(
    w: &mut FixedPhysics3d,
    kind: BodyKind3d,
    pos: WorldPos3,
    half: Vec3Fx,
    friction: Fx,
    restitution: Fx,
) -> physics3d::Body3dId {
    let body = w.add_body(Body3dDef {
        kind,
        pose: Pose3 {
            position: pos,
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 { half_extents: half }),
        filter: CollisionFilter::ALL,
        friction,
        restitution,
        is_sensor: false,
    });
    body
}

#[test]
fn sequential_impulse_solver_stabilizes_three_box_stack_friction_and_bounce() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    add_box(
        &mut w,
        BodyKind3d::Static,
        WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
        Vec3Fx::new(Fx::from_int(10), Fx::ratio(1, 2), Fx::from_int(10)),
        Fx::ratio(3, 5),
        Fx::ZERO,
    );
    let mut stack = Vec::new();
    for i in 0..3 {
        let y = Fx::ratio(1, 2) + Fx::from_int(i);
        let id = add_box(
            &mut w,
            BodyKind3d::Dynamic {
                mass: Fx::ONE,
                ccd: false,
                can_sleep: true,
            },
            WorldPos3::from_units(Fx::ZERO, y, Fx::ZERO),
            Vec3Fx::splat(Fx::ratio(1, 2)),
            Fx::ratio(3, 5),
            Fx::ZERO,
        );
        stack.push(id);
    }
    for _ in 0..180 {
        w.step_simulation();
    }
    let top = w.body_state(stack[2]).expect("top box").pose.position;
    let top_rel = WorldPos3::ORIGIN.delta_to(top);
    assert!(
        (top_rel.y - Fx::ratio(5, 2)).abs() <= Fx::ratio(1, 10),
        "top_y={:?}",
        top_rel.y
    );
    assert!(top_rel.x.abs() <= Fx::ratio(1, 20));
    assert!(top_rel.z.abs() <= Fx::ratio(1, 20));

    let slider = add_box(
        &mut w,
        BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: false,
        },
        WorldPos3::from_units(Fx::from_int(4), Fx::ratio(1, 2), Fx::ZERO),
        Vec3Fx::splat(Fx::ratio(1, 2)),
        Fx::ratio(4, 5),
        Fx::ZERO,
    );
    w.set_body_velocity(
        slider,
        Velocity3 {
            linear: Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::ZERO),
            angular: Vec3Fx::ZERO,
        },
    );
    for _ in 0..90 {
        w.step_simulation();
    }
    let sv = w.body_state(slider).expect("slider").velocity.linear;
    assert!(sv.x.abs() <= Fx::ratio(1, 5), "friction failed: {sv:?}");
}
