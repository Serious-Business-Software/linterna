//! Ground that can be dug is part of the world: of its hash, its saves, its rays and its sleeping bodies.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, FieldError3, Shape3};
use fixed::{Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::SpatialWorld3d;
use geom3d::Convex3;
use physics3d::{
    Body3dDef, Body3dId, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter,
    FixedPhysics3d, Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

/// Flat ground at the height 0 of the world, 32 metres wide around its zero point.
fn ground() -> Field3 {
    Field3::new(FieldDef3 {
        cell: CellSize3::Half,
        samples: [64, 32, 64],
        origin: WorldPos3::from_units(m(-16), m(-8), m(-16)),
        base: Shape3::ground(Fx::ZERO),
        edited_chunks: 20,
    })
    .unwrap()
}

fn world(origin: WorldPos3) -> FixedPhysics3d {
    FixedPhysics3d::new(Physics3dConfig::standard(60, origin))
}

fn body(w: &mut FixedPhysics3d, kind: BodyKind3d, at: Vec3Fx) -> Body3dId {
    w.add_body(Body3dDef {
        kind,
        pose: Pose3 {
            position: WorldPos3::from_units(at.x, at.y, at.z),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    })
}

fn collider(body: Body3dId, shape: ColliderShape3d) -> Collider3dDef {
    Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape,
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(3, 5),
        restitution: Fx::ZERO,
        is_sensor: false,
    }
}

fn cube(half: Vec3Fx) -> ColliderShape3d {
    ColliderShape3d::Convex(Convex3::Box3 { half_extents: half })
}

fn hole(at: Vec3Fx) -> FieldEdit3 {
    FieldEdit3::carve(Shape3::ball(m(2)).at(at))
}

fn hash(w: &FixedPhysics3d) -> StateHash {
    let mut h = StateHasher::new();
    w.hash_into(&mut h);
    h.finish()
}

#[test]
fn it_is_in_the_hash_and_in_the_save() {
    let mut w = world(WorldPos3::ORIGIN);
    let id = w.add_field(ground(), Fx::ONE).unwrap();
    let before = w.clone();
    let done = w.edit_field(id, &hole(Vec3Fx::ZERO)).unwrap();
    assert!(done.ground.taken(0) > m(10));
    assert_ne!(hash(&w), hash(&before));
    assert_eq!(
        w.bytes_beside(&before),
        u64::from(done.ground.chunks) * 8_200
    );
    assert_eq!(before.bytes_beside(&w), 0);

    let text = serde_json::to_string(&w).unwrap();
    let back: FixedPhysics3d = serde_json::from_str(&text).unwrap();
    assert!(back == w);
    assert_eq!(hash(&back), hash(&w));
    assert_eq!(back.field(id), w.field(id));
}

#[test]
fn it_stands_still_and_alone() {
    let mut w = world(WorldPos3::ORIGIN);
    let shape = ColliderShape3d::Field(ground());
    let dynamic = BodyKind3d::Dynamic {
        mass: m(1),
        ccd: false,
        can_sleep: true,
    };
    for (kind, at) in [
        (dynamic, v(0, 0, 0)),
        (BodyKind3d::Kinematic, v(0, 0, 0)),
        (BodyKind3d::Static, v(1, 0, 0)),
    ] {
        let id = body(&mut w, kind, at);
        assert!(w.add_collider(collider(id, shape.clone())).is_none());
    }
    let id = body(&mut w, BodyKind3d::Static, v(0, 0, 0));
    let mut off = collider(id, shape.clone());
    off.local_pos = v(0, 1, 0);
    assert!(w.add_collider(off).is_none());
    let mut sensor = collider(id, shape.clone());
    sensor.is_sensor = true;
    assert!(w.add_collider(sensor).is_none());
    assert!(w.add_collider(collider(id, shape.clone())).is_some());
    assert!(w.add_collider(collider(id, shape)).is_none(), "a second");
    let other = collider(id, cube(Vec3Fx::ONE));
    assert!(w.add_collider(other).is_none(), "beside it");
    assert!(!w.set_kinematic_target(id, Pose3::default()));
    let far = WorldPos3::ORIGIN.offset(v(16_000, 0, 0));
    assert!(world(far).add_field(ground(), Fx::ONE).is_some());
    let far = far.offset(v(16_000, 0, 0));
    assert!(world(far).add_field(ground(), Fx::ONE).is_none());

    let mut seen = SpatialWorld3d::default();
    w.describe_spatial(&mut seen);
    assert!(seen.bodies.is_empty());
}

#[test]
fn rays_and_edits_know_where_the_world_begins() {
    for origin in [
        WorldPos3::ORIGIN,
        WorldPos3::from_units(m(700), m(40), m(-90)),
    ] {
        let mut w = world(origin);
        let id = w.add_field(ground(), Fx::ONE).unwrap();
        let from = WorldPos3::from_units(m(5), m(6), m(3));
        let down = Vec3Fx::Y.neg();
        let hit = w.raycast(from, down, m(20), CollisionFilter::ALL).unwrap();
        assert_eq!((hit.body, hit.distance, hit.normal), (id, m(6), Vec3Fx::Y));
        assert_eq!(hit.point, WorldPos3::from_units(m(5), Fx::ZERO, m(3)));

        // Two crates asleep on slabs in the ground. Digging wakes the one beside the hole.
        let mut crates = [-6, 6].map(|x| {
            let slab = body(&mut w, BodyKind3d::Static, v(x, 0, 0));
            w.add_collider(collider(slab, cube(Vec3Fx::ONE))).unwrap();
            let dynamic = BodyKind3d::Dynamic {
                mass: m(1),
                ccd: false,
                can_sleep: true,
            };
            let id = body(&mut w, dynamic, v(x, 2, 0));
            w.add_collider(collider(id, cube(Vec3Fx::ONE))).unwrap();
            (slab, id)
        });
        for _ in 0..90 {
            w.step_world();
        }
        crates.reverse();
        let [(slab, near), (_, far)] = crates;
        let asleep = |w: &FixedPhysics3d, id| w.body_state(id).unwrap().sleeping;
        assert!(asleep(&w, near) && asleep(&w, far));
        assert!(
            w.edit_field(id, &hole(v(6, 30, 0)))
                .unwrap()
                .bodies
                .is_empty()
        );
        assert!(asleep(&w, near), "nothing changed");
        let done = w.edit_field(id, &hole(v(9, 0, 0))).unwrap();
        assert_eq!(done.bodies, [slab, near]);
        assert!(!asleep(&w, near) && asleep(&w, far));
    }
}

#[test]
fn a_body_without_ground_says_so() {
    let mut w = world(WorldPos3::ORIGIN);
    let id = body(&mut w, BodyKind3d::Static, v(0, 0, 0));
    let edit = hole(Vec3Fx::ZERO);
    assert_eq!(w.edit_field(id, &edit), Err(FieldError3::Missing));
    assert!(w.field(id).is_none());
    assert!(!FieldError3::Missing.to_string().is_empty());
    let id = w.add_field(ground(), Fx::ONE).unwrap();
    let before = w.clone();
    let huge = FieldEdit3::carve(Shape3::ball(m(15)));
    assert_eq!(w.edit_field(id, &huge), Err(FieldError3::Full));
    assert!(w == before);
}
