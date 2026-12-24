use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Joint3dDef, JointKind3d, Physics3dBackend, Physics3dConfig, Pose3, Velocity3, conformance,
};

#[test]
fn hinge_and_slider_joints_respect_angular_and_linear_limits() {
    conformance::verify_hinge_door_limits::<FixedPhysics3d>(WorldPos3::ORIGIN);
}

fn add_box(
    w: &mut FixedPhysics3d,
    kind: BodyKind3d,
    pos: Vec3Fx,
    half: Vec3Fx,
) -> physics3d::Body3dId {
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
fn ball_and_fixed_joints_hold_anchors_and_relative_pose() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));

    let pivot = add_box(
        &mut w,
        BodyKind3d::Static,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(5), Fx::ZERO),
        Vec3Fx::splat(Fx::ratio(1, 4)),
    );
    let bob = add_box(
        &mut w,
        BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: false,
        },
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
    .expect("ball joint");

    let base = add_box(
        &mut w,
        BodyKind3d::Static,
        Vec3Fx::new(Fx::from_int(10), Fx::from_int(5), Fx::ZERO),
        Vec3Fx::splat(Fx::ratio(1, 4)),
    );
    let welded = add_box(
        &mut w,
        BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: false,
        },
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
    .expect("fixed joint");

    for _ in 0..90 {
        w.step();
    }
    let bp = w.body_state(bob).expect("bob").pose;
    let bob_anchor =
        WorldPos3::ORIGIN
            .delta_to(bp.position)
            .add_sat(
                bp.rotation
                    .rotate(Vec3Fx::new(Fx::from_int(-2), Fx::ZERO, Fx::ZERO)),
            );
    let gap = bob_anchor
        .sub_sat(Vec3Fx::new(Fx::ZERO, Fx::from_int(5), Fx::ZERO))
        .length();
    assert!(gap < Fx::ratio(1, 10), "ball joint drifted: gap={gap:?}");
    let bob_y = WorldPos3::ORIGIN.delta_to(bp.position).y;
    assert!(
        bob_y < Fx::from_int(5),
        "ball pendulum should swing downward under gravity: y={bob_y:?}"
    );

    let ws = w.body_state(welded).expect("welded").pose;
    let w_pos = WorldPos3::ORIGIN.delta_to(ws.position);
    let drift = w_pos
        .sub_sat(Vec3Fx::new(Fx::from_int(11), Fx::from_int(5), Fx::ZERO))
        .length();
    assert!(drift < Fx::ratio(1, 20), "fixed joint drifted: {drift:?}");
    let rot_err = ws.rotation.rotate(Vec3Fx::X).sub_sat(Vec3Fx::X).length();
    assert!(
        rot_err < Fx::ratio(1, 20),
        "fixed joint rotated: {rot_err:?}"
    );
}
