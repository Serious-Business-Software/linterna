use crate::{
    Body3dDef, Body3dId, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter,
    Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
};
use fixed::{Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::Convex3;

fn box_collider(body: Body3dId, half_extents: Vec3Fx) -> Collider3dDef {
    Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 { half_extents }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(3, 5),
        restitution: Fx::ZERO,
        is_sensor: false,
    }
}

pub fn spawn_three_box_stack<B: Physics3dBackend>(world: &mut B) -> Vec<Body3dId> {
    let floor = world.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    world.add_collider(box_collider(
        floor,
        Vec3Fx::new(Fx::from_int(10), Fx::ratio(1, 2), Fx::from_int(10)),
    ));
    let mut ids = Vec::with_capacity(3);
    for i in 0..3 {
        let y = Fx::ratio(1, 2) + Fx::from_int(i);
        let id = world.add_body(Body3dDef {
            kind: BodyKind3d::Dynamic {
                mass: Fx::ONE,
                ccd: false,
                can_sleep: true,
            },
            pose: Pose3 {
                position: WorldPos3::from_units(Fx::ZERO, y, Fx::ZERO),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3::default(),
        });
        world.add_collider(box_collider(id, Vec3Fx::splat(Fx::ratio(1, 2))));
        ids.push(id);
    }
    ids
}

pub fn run_three_box_stack_ticks<B: Physics3dBackend>(ticks: u32) -> Fx {
    let mut world = B::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let ids = spawn_three_box_stack(&mut world);
    for _ in 0..ticks {
        world.step();
    }
    let top = world
        .body_state(*ids.last().expect("three boxes"))
        .expect("top body");
    WorldPos3::ORIGIN.delta_to(top.pose.position).y
}

pub fn verify_three_box_stack_checkpoint<B: Physics3dBackend>(
    split_tick: u32,
    total_ticks: u32,
) -> (StateHash, StateHash) {
    let mut full = B::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let _ = spawn_three_box_stack(&mut full);
    for _ in 0..total_ticks {
        full.step();
    }
    let mut h_full = StateHasher::new();
    full.hash_into(&mut h_full);

    let mut half = B::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let _ = spawn_three_box_stack(&mut half);
    for _ in 0..split_tick {
        half.step();
    }
    let bytes = serde_json::to_vec(&half).expect("serialize world");
    let mut restored: B = serde_json::from_slice(&bytes).expect("deserialize world");
    for _ in split_tick..total_ticks {
        restored.step();
    }
    let mut h_restored = StateHasher::new();
    restored.hash_into(&mut h_restored);
    (h_full.finish(), h_restored.finish())
}

pub fn verify_sleeping_pile_settles<B: Physics3dBackend>(hasher: &mut StateHasher) {
    let mut world = B::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let ids = spawn_three_box_stack(&mut world);
    for _ in 0..240 {
        world.step();
    }
    for id in ids {
        let st = world.body_state(id).expect("stack body exists");
        assert!(st.sleeping, "body {id:?} should settle into sleep");
    }
    world.hash_into(hasher);
}
