//! The shapes and maps contract moves the convex kernels out of `physics` (SM0-2 and SM0-3). These
//! values were recorded before the move: contacts and casts through the `physics` paths, and the
//! per-tick state hashes of every fixture scene on the fixed backend, must never change. Pong,
//! Lantern and the horde keep their hashes through the frozen `app` test `legacy_physics_baseline`.

use game::StateHasher;
use physics::fixture::*;
use physics::*;
use std::sync::Arc;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn shapes() -> Vec<ConvexShape> {
    vec![
        ConvexShape::Circle { radius: Fx(40_000) },
        ConvexShape::Aabb {
            half_extents: v(70_000, 30_000),
        },
        ConvexShape::Box {
            half_extents: v(50_000, 90_000),
        },
        ConvexShape::Polygon {
            vertices: vec![v(-60_000, -40_000), v(70_000, -50_000), v(10_000, 80_000)],
        },
        ConvexShape::Capsule {
            half_segment: Fx(60_000),
            radius: Fx(20_000),
        },
    ]
}

fn write_vec(hasher: &mut StateHasher, value: Vec2Fx) {
    hasher.write_fx(value.x);
    hasher.write_fx(value.y);
}

fn kernel_hash() -> StateHash {
    let mut hasher = StateHasher::new();
    let local = LocalPose {
        offset: v(13_107, -6_554),
        rotation: Angle(0x1555_5555),
    };
    let placements = [
        (v(0, 0), Angle(0)),
        (v(98_304, 13_107), Angle(0x2000_0000)),
        (v(-45_000, 120_000), Angle(0xA123_4567)),
    ];
    for first in shapes() {
        for second in shapes() {
            for (index, &(at, turn)) in placements.iter().enumerate() {
                let a = place_shape(&first, v(0, 0), Angle(0x0400_0000), local);
                let b = place_shape(&second, at, turn, LocalPose::default());
                for vertex in a.core().iter().chain(b.core()) {
                    write_vec(&mut hasher, *vertex);
                }
                hasher.write_fx(a.radius());
                write_vec(&mut hasher, a.center());
                let (min, max) = b.bounds();
                write_vec(&mut hasher, min);
                write_vec(&mut hasher, max);
                match contact(&a, &b) {
                    Some(found) => {
                        hasher.write_u32(1);
                        write_vec(&mut hasher, found.point);
                        write_vec(&mut hasher, found.normal);
                        hasher.write_fx(found.depth);
                    }
                    None => hasher.write_u32(0),
                }
                let delta = v(400_000 - 150_000 * index as i32, 250_000);
                let moved = a.translate(v(-300_000, -200_000)).inflate(Fx(1_000));
                match cast(&moved, &b, delta) {
                    Some(hit) => {
                        hasher.write_u32(1);
                        hasher.write_fx(hit.toi);
                        match hit.normal {
                            Some(normal) => write_vec(&mut hasher, normal),
                            None => hasher.write_u32(2),
                        }
                    }
                    None => hasher.write_u32(0),
                }
            }
        }
    }
    hasher.finish()
}

fn scene_hash(name: SceneName) -> StateHash {
    let spec = scene(name);
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut world = PhysicsWorld::new(Arc::new(factory), id, PhysicsConfig::default()).unwrap();
    let mut hasher = StateHasher::new();
    for tick in 0..spec.ticks {
        world.step(&commands(spec, tick)).unwrap();
        world.hash_into(&mut hasher);
    }
    hasher.finish()
}

#[test]
fn physics_paths_and_legacy_hashes_hold() {
    assert_eq!(kernel_hash().to_hex(), "0de6390f693bf77e");
    let scenes: Vec<String> = [
        SceneName::Stack,
        SceneName::Joints,
        SceneName::Bullets,
        SceneName::Character,
    ]
    .into_iter()
    .map(|name| scene_hash(name).to_hex())
    .collect();
    assert_eq!(
        scenes,
        [
            "06dd1a0d9dd1e7ef",
            "c536fa37f40670c6",
            "73136ad98ab15fe9",
            "c165a7970b0acf4d"
        ]
    );
}
