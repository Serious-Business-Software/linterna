//! What the tests of bodies on dug ground share.
#![allow(dead_code)]

use field3d::{CellSize3, Field3, FieldDef3, Shape3};
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::{
    Body3dDef, Body3dId, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter,
    FixedPhysics3d, Physics3dConfig, Pose3, Velocity3,
};

pub fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

pub fn mm(v: i32) -> Fx {
    Fx::ratio(v, 1000)
}

/// A place in thousandths of a metre.
pub fn at(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(mm(x), mm(y), mm(z))
}

/// Ground 16 metres wide and 8 high around the zero point, with cells of a quarter of a metre.
pub fn ground(base: Shape3) -> Field3 {
    Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [64, 32, 64],
        origin: WorldPos3::from_units(m(-8), m(-4), m(-8)),
        base,
        edited_chunks: 32,
    })
    .unwrap()
}

pub fn flat() -> Field3 {
    ground(Shape3::ground(Fx::ZERO))
}

pub fn world() -> FixedPhysics3d {
    FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN))
}

/// A cube from its half side in thousandths of a metre.
pub fn cube(half: i32) -> Convex3 {
    Convex3::Box3 {
        half_extents: Vec3Fx::splat(mm(half)),
    }
}

pub fn ball(radius: i32) -> Convex3 {
    Convex3::Sphere { radius: mm(radius) }
}

/// As high as a person.
pub fn capsule() -> Convex3 {
    Convex3::CapsuleY {
        half_height: mm(500),
        radius: mm(400),
    }
}

pub fn body(w: &mut FixedPhysics3d, kind: BodyKind3d, shape: Convex3, pose: Pose3) -> Body3dId {
    let body = w.add_body(Body3dDef {
        kind,
        pose,
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(shape),
        filter: CollisionFilter::ALL,
        friction: mm(600),
        restitution: Fx::ZERO,
        is_sensor: false,
    })
    .unwrap();
    body
}

/// A body of one kilogram that can sleep.
pub fn drop(w: &mut FixedPhysics3d, shape: Convex3, at: Vec3Fx, rotation: QuatFx) -> Body3dId {
    let kind = BodyKind3d::Dynamic {
        mass: m(1),
        ccd: false,
        can_sleep: true,
    };
    let position = WorldPos3::ORIGIN.offset(at);
    body(w, kind, shape, Pose3 { position, rotation })
}

/// A body that is stopped by thin things however fast it is.
pub fn shoot(w: &mut FixedPhysics3d, shape: Convex3, at: Vec3Fx, velocity: Vec3Fx) -> Body3dId {
    let kind = BodyKind3d::Dynamic {
        mass: m(1),
        ccd: true,
        can_sleep: true,
    };
    let position = WorldPos3::ORIGIN.offset(at);
    let rotation = QuatFx::IDENTITY;
    let id = body(w, kind, shape, Pose3 { position, rotation });
    w.set_body_velocity(
        id,
        Velocity3 {
            linear: velocity,
            angular: Vec3Fx::ZERO,
        },
    );
    id
}

pub fn place(w: &FixedPhysics3d, id: Body3dId) -> Vec3Fx {
    WorldPos3::ORIGIN.delta_to(w.body_state(id).unwrap().pose.position)
}

pub fn asleep(w: &FixedPhysics3d, id: Body3dId) -> bool {
    w.body_state(id).unwrap().sleeping
}

pub fn run(w: &mut FixedPhysics3d, ticks: u32) {
    for _ in 0..ticks {
        w.step_world();
    }
}

/// Fails if two places are more than `by` thousandths of a metre apart.
pub fn near(got: Vec3Fx, want: Vec3Fx, by: i32) {
    assert!(got.sub(want).length() <= mm(by), "{got:?} is not {want:?}");
}
