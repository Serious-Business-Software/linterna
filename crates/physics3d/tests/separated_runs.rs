//! Compare broad-phase output with exhaustive closed box intersections.
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;

#[test]
fn spatial_runs_keep_touching_pairs_across_wraps_and_edits() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let mut boxes = Vec::new();
    for (x, z) in [
        (0, 0),
        (8, 0),
        (16, 0),
        (0, 8),
        (8, 8),
        (16, 8),
        (10, 0),
        (0, 10),
        (16, 8),
        (-9, -9),
    ] {
        let body = w.add_body(Body3dDef {
            kind: BodyKind3d::Dynamic {
                mass: Fx::ONE,
                can_sleep: false,
                ccd: false,
            },
            pose: Pose3 {
                position: WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::from_int(z)),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3::default(),
        });
        let id = w
            .add_collider(Collider3dDef {
                body,
                local_pos: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                shape: ColliderShape3d::Convex(Convex3::Box3 {
                    half_extents: Vec3Fx::splat(Fx::ONE),
                }),
                filter: CollisionFilter::ALL,
                friction: Fx::ONE,
                restitution: Fx::ZERO,
                is_sensor: false,
            })
            .unwrap();
        boxes.push((id, x, z));
        let mut expected = Vec::new();
        for (i, &(a, ax, az)) in boxes.iter().enumerate() {
            for &(b, bx, bz) in &boxes[i + 1..] {
                if (bx - ax).abs() <= 2 && (bz - az).abs() <= 2 {
                    expected.push((a, b));
                }
            }
        }
        assert_eq!(w.broadphase_pairs(), expected);
    }
}
