use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::{Convex3, HeightField3};
use physics3d::*;

#[test]
fn batch_matches_single_casts() {
    let centre = WorldPos3::from_units(Fx::from_int(1023), Fx::ZERO, Fx::ZERO);
    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, centre));
    for i in 0..86 {
        let x = match i {
            0..=2 => 0,
            3 => 3,
            4 => -5,
            5 => 7,
            6 => -8,
            _ => i * 3,
        };
        let angle = if i == 3 { 17 } else { 0 };
        let body = w.add_body(Body3dDef {
            kind: BodyKind3d::Static,
            pose: Pose3 {
                position: centre.offset(Vec3Fx::X.scale(Fx::from_int(x))),
                rotation: QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(angle)),
            },
            velocity: Velocity3::default(),
        });
        let shape = match i {
            4 => ColliderShape3d::HeightField(
                HeightField3::new_positive_z(
                    4,
                    4,
                    Fx::ONE,
                    (0..16).map(|n| Fx::ratio(n % 4, 8)).collect(),
                )
                .unwrap(),
            ),
            5 => ColliderShape3d::Convex(Convex3::Sphere { radius: Fx::ONE }),
            _ => ColliderShape3d::Convex(Convex3::Box3 {
                half_extents: Vec3Fx::ONE,
            }),
        };
        w.add_collider(Collider3dDef {
            body,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape,
            filter: CollisionFilter {
                layers: if i == 6 { 2 } else { 1 },
                mask: u32::MAX,
            },
            friction: Fx::ONE,
            restitution: Fx::ZERO,
            is_sensor: i == 0,
        })
        .unwrap();
    }
    let mut hits = 0;
    for i in 0..64 {
        let origins = [0, 3, -4, 7, -8, 11].map(|x| {
            centre.offset(Vec3Fx::new(
                Fx::from_int(x),
                Fx::from_int(3),
                Fx::ratio(i % 8, 10),
            ))
        });
        let dir = Vec3Fx::new(Fx::ratio(i % 7 - 3, 35), -Fx::ONE, Fx::ratio(i % 3, 21));
        let filter = CollisionFilter {
            layers: u32::MAX,
            mask: 1 + (i % 3) as u32,
        };
        let result = w.raycast_parallel(origins, dir, Fx::from_int(6), filter);
        assert_eq!(
            result,
            origins.map(|o| w.raycast(o, dir, Fx::from_int(6), filter))
        );
        if i == 0 {
            assert_eq!(result[0].unwrap().collider, Collider3dId(2));
            assert!(result[2].is_some());
        }
        hits += result.iter().flatten().count();
    }
    assert!(hits > 150);
    for (dir, length) in [(Vec3Fx::ZERO, Fx::ONE), (Vec3Fx::X, -Fx::ONE)] {
        assert_eq!(
            w.raycast_parallel([centre; 4], dir, length, CollisionFilter::ALL),
            [None; 4]
        );
    }
    assert_eq!(
        w.raycast_parallel([], Vec3Fx::Y, Fx::ONE, CollisionFilter::ALL),
        []
    );
}
