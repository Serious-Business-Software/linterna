//! Failing example showing `JointKind3d::Ball` has no swing limits yet while a limited hinge holds.
//! Run with `cargo run -p physics3d --example ball_swing_limit`.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Joint3dDef, JointKind3d, Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
};

fn simulate(kind: JointKind3d) -> Vec3Fx {
    let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let add = |w: &mut FixedPhysics3d, bk: BodyKind3d, x: Fx| {
        let id = w.add_body(Body3dDef {
            kind: bk,
            pose: Pose3 {
                position: WorldPos3::from_units(x, Fx::from_int(3), Fx::ZERO),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3::default(),
        });
        w.add_collider(Collider3dDef {
            body: id,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Box3 {
                half_extents: Vec3Fx::new(Fx::ratio(2, 5), Fx::ratio(1, 10), Fx::ratio(1, 10)),
            }),
            filter: CollisionFilter { layers: 1, mask: 0 },
            friction: Fx::ratio(1, 2),
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .expect("collider");
        id
    };
    let torso = add(&mut world, BodyKind3d::Static, Fx::ZERO);
    let arm = add(
        &mut world,
        BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: false,
        },
        Fx::ratio(1, 2),
    );
    world
        .add_joint(Joint3dDef {
            body_a: torso,
            body_b: arm,
            anchor_a: Vec3Fx::ZERO,
            anchor_b: Vec3Fx::new(Fx::ratio(-1, 2), Fx::ZERO, Fx::ZERO),
            kind,
        })
        .expect("joint");
    for _ in 0..90 {
        world.step();
    }
    world
        .body_state(arm)
        .expect("arm")
        .pose
        .rotation
        .rotate(Vec3Fx::X)
}

fn main() {
    let hinge = JointKind3d::Hinge {
        axis: Vec3Fx::Z,
        limits: Some([Angle::from_degrees(-45), Angle::from_degrees(45)]),
    };
    let hinge_dir = simulate(hinge);
    let ball_dir = simulate(JointKind3d::Ball);
    let cos45 = Fx::ratio(707, 1000);
    assert!(
        hinge_dir.dot(Vec3Fx::X) >= cos45.sub_sat(Fx::ratio(1, 10)),
        "limited hinge should hold within ~45 deg: dir={hinge_dir:?}"
    );
    assert!(
        ball_dir.dot(Vec3Fx::X) >= cos45,
        "JointKind3d::Ball lacks swing limits: arm swung to dir={ball_dir:?} (dot {:?} < cos 45 deg); use limited Hinge meanwhile",
        ball_dir.dot(Vec3Fx::X)
    );
}
