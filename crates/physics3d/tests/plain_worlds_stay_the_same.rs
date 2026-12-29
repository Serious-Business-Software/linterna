//! Worlds without dug ground keep the hashes and the saves they had before there was any.

use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::{Convex3, HeightField3, TriMesh3};
use physics3d::{
    Body3dDef, Body3dId, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter,
    FixedPhysics3d, Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn add(w: &mut FixedPhysics3d, kind: BodyKind3d, at: [Fx; 3], shape: ColliderShape3d) -> Body3dId {
    let body = w.add_body(Body3dDef {
        kind,
        pose: Pose3 {
            position: WorldPos3::from_units(at[0], at[1], at[2]),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let collider = Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape,
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(3, 5),
        restitution: Fx::ratio(1, 10),
        is_sensor: false,
    };
    w.add_collider(collider).unwrap();
    body
}

fn hash(w: &FixedPhysics3d) -> String {
    let mut h = StateHasher::new();
    w.hash_into(&mut h);
    h.finish().to_hex()
}

#[test]
fn hashes_and_saves_are_pinned() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let heights = (0..81).map(|i| Fx::ratio(i * 7 % 11, 30)).collect();
    let hills = HeightField3::new_positive_z(9, 9, m(1), heights).unwrap();
    let still = BodyKind3d::Static;
    let zero = Fx::ZERO;
    add(
        &mut w,
        still,
        [zero; 3],
        ColliderShape3d::HeightField(hills),
    );
    let ramp = vec![
        Vec3Fx::ZERO,
        Vec3Fx::new(zero, zero, m(8)),
        Vec3Fx::new(m(8), m(2), zero),
    ];
    let ramp = TriMesh3::build(ramp, vec![[0, 1, 2]]).unwrap();
    let ramp = ColliderShape3d::TriMesh(ramp);
    add(&mut w, still, [m(-9), m(1), zero], ramp);
    let half = Fx::ratio(1, 2);
    let shapes = [
        Convex3::Box3 {
            half_extents: Vec3Fx::splat(half),
        },
        Convex3::Sphere { radius: half },
        Convex3::CapsuleY {
            half_height: half,
            radius: Fx::ratio(1, 3),
        },
    ];
    for i in 0..9 {
        let kind = BodyKind3d::Dynamic {
            mass: m(1 + i % 2),
            ccd: i % 3 == 1,
            can_sleep: true,
        };
        let at = [m(i % 5) + m(1), m(3 + i), m(2 + i % 3)];
        let shape = shapes[i as usize % 3].clone();
        add(&mut w, kind, at, ColliderShape3d::Convex(shape));
    }
    add(
        &mut w,
        BodyKind3d::Dynamic {
            mass: m(1),
            ccd: true,
            can_sleep: true,
        },
        [m(-8), m(4), m(1)],
        ColliderShape3d::Convex(shapes[1].clone()),
    );
    let mut hashes = Vec::new();
    for tick in 1..=240 {
        w.step_world();
        if tick % 80 == 0 {
            hashes.push(hash(&w));
        }
    }
    let save = serde_json::to_string(&w).unwrap();
    let mut h = StateHasher::new();
    save.bytes().for_each(|b| h.write_u32(b.into()));
    let got = (hashes, save.len(), h.finish().to_hex());
    let pins = ["4ba0902ff1452202", "fb4c73379935acee", "3fc78f7f66d151de"];
    let pins = pins.map(String::from).to_vec();
    assert_eq!(got, (pins, 9_237, "793b05318fef3477".to_string()));
}
