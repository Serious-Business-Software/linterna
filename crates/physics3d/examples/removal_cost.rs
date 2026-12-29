use std::{hint::black_box, time::Instant};
fn measure<T>(label: &str, mut f: impl FnMut() -> T) {
    black_box(f());
    let mut times = [0u128; 9];
    for t in &mut times {
        let s = Instant::now();
        black_box(f());
        *t = s.elapsed().as_nanos();
    }
    times.sort_unstable();
    println!("{label} {} ns", times[4]);
}
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use physics3d::*;
fn add(w: &mut FixedPhysics3d, x: i32, z: i32, count: i32) -> Body3dId {
    let body = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::from_int(z)),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    for j in 0..count {
        w.add_collider(Collider3dDef {
            body,
            local_pos: Vec3Fx::new(Fx::from_int(j * 3), Fx::ZERO, Fx::ZERO),
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(geom3d::Convex3::Box3 {
                half_extents: Vec3Fx::splat(Fx::ONE),
            }),
            filter: CollisionFilter::ALL,
            friction: Fx::ONE,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();
    }
    body
}
fn main() {
    for count in [1, 32, 128] {
        let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
        for i in 0..4096 {
            add(&mut w, (i % 64) * 8, (i / 64) * 8, 1);
        }
        let id = add(&mut w, 0, 512, count);
        // Prepare independent snapshots before timing and retain them until after sampling.
        let mut worlds = vec![w; 10];
        let mut cases = worlds.iter_mut();
        measure(&format!("{count} colliders"), || {
            assert!(cases.next().unwrap().remove_body(id))
        });
    }
}
