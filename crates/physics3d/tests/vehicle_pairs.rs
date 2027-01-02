use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;

fn add(
    w: &mut FixedPhysics3d,
    x: i32,
    dynamic: bool,
    sensor: bool,
    layer: u32,
) -> (Body3dId, Collider3dId) {
    let body = w.add_body(Body3dDef {
        kind: if dynamic {
            BodyKind3d::Dynamic {
                mass: Fx::ONE,
                ccd: true,
                can_sleep: false,
            }
        } else {
            BodyKind3d::Static
        },
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::ZERO),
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
            filter: CollisionFilter {
                layers: layer,
                mask: layer,
            },
            friction: Fx::ZERO,
            restitution: Fx::ZERO,
            is_sensor: sensor,
        })
        .unwrap();
    (body, id)
}

#[test]
fn ordered_pairs_match_exhaustive_scan() {
    for stride in [1, 5, 9, 25, 80] {
        let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
        let mut all = Vec::new();
        for i in 0..120 {
            let x = i * 17 % 11;
            let dynamic = i % stride == 2 % stride;
            let sensor = i % 37 == 0;
            let layer = if i % 5 == 0 { 2 } else { 1 };
            let (body, cid) = add(&mut w, x, dynamic, sensor, layer);
            if i % 13 == 1 {
                assert!(w.remove_body(body));
            } else {
                all.push((cid, x, dynamic || sensor, layer));
            }
        }
        let mut expected = Vec::new();
        for &(a, x, active, l) in &all {
            for &(b, y, other, m) in &all {
                if a < b && (active || other) && l == m && (x - y).abs() <= 2 {
                    expected.push((a, b));
                }
            }
        }
        let mut seen = Vec::new();
        w.visit_broadphase_pairs(|a, b| seen.push((a, b)));
        assert_eq!(seen, expected);
        assert_eq!(w.broadphase_pairs(), expected);
    }
}

#[test]
fn continuous_hits_keep_the_same_order_among_scenery() {
    let run = |extra| {
        let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
        add(&mut w, 0, false, false, 1);
        let (left, _) = add(&mut w, -4, true, false, 1);
        add(&mut w, 0, false, false, 1);
        let (right, _) = add(&mut w, 4, true, false, 1);
        for i in 0..extra {
            add(&mut w, 20 + i * 3, false, false, 1);
        }
        for (id, v) in [(left, 180), (right, -180)] {
            w.set_body_velocity(
                id,
                Velocity3 {
                    linear: Vec3Fx::X.scale(Fx::from_int(v)),
                    ..Default::default()
                },
            );
        }
        let events = w.step();
        assert!(!events.is_empty());
        (events, w.body_state(left), w.body_state(right))
    };
    assert_eq!(run(0), run(256));
}
