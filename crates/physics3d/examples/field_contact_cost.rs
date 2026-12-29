//! What it costs to stand on dug ground: `cargo run --release -p physics3d --example field_contact_cost`.
use field3d::*;
use fixed::{Aabb3, Angle, Fx, QuatFx, Rng, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;
use std::time::Instant;

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: Fx, y: Fx, z: Fx) -> Vec3Fx {
    Vec3Fx::new(x, y, z)
}

fn field() -> Field3 {
    let mut field = Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [128, 64, 128],
        origin: WorldPos3::from_units(m(-16), m(-8), m(-16)),
        base: Shape3::ground(Fx::ZERO),
        edited_chunks: 200,
    })
    .unwrap();
    let mut r = Rng::new(1);
    for _ in 0..150 {
        let mut at = |most: i32| Fx(r.range(-(most << 16), most << 16));
        let a = v(at(14), Fx::ZERO, at(14));
        let hole = Shape3::ball(Fx::ratio(3, 2)).at(a.add(v(Fx::ZERO, Fx::ratio(5, 4), Fx::ZERO)));
        field.edit(&FieldEdit3::carve(hole)).unwrap();
    }
    field
}

/// The least of some times, since other programs can only add to one.
fn least(mut f: impl FnMut()) -> u128 {
    let time = |_| {
        let start = Instant::now();
        f();
        start.elapsed().as_nanos()
    };
    (0..40).map(time).min().unwrap()
}

fn main() {
    let ground = field();
    for half in [Fx::ratio(1, 2), m(1)] {
        let (mut tris, mut count) = (Vec::new(), 0);
        let ns = least(|| {
            count = 0;
            for i in 0..64 {
                tris.clear();
                let at = v(m(i % 8 * 3 - 10), Fx::ZERO, m(i / 8 * 3 - 10));
                ground.faces_in(
                    Aabb3::from_center_half_extents(at, Vec3Fx::splat(half)),
                    &mut tris,
                );
                count += tris.len();
            }
        });
        println!(
            "the triangles in a box of {} m: {}, {} ns",
            half.0 >> 15,
            count / 64,
            ns / 64
        );
    }
    let half = Fx::ratio(1, 2);
    let shapes = [
        ("ball 1 m", Convex3::Sphere { radius: half }),
        (
            "capsule 1.8 m",
            Convex3::CapsuleY {
                half_height: half,
                radius: Fx::ratio(2, 5),
            },
        ),
        (
            "box 1 m",
            Convex3::Box3 {
                half_extents: Vec3Fx::splat(half),
            },
        ),
        (
            "box 2 m",
            Convex3::Box3 {
                half_extents: Vec3Fx::splat(m(1)),
            },
        ),
    ];
    for (name, shape) in shapes {
        for count in [64] {
            let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
            w.add_field(ground.clone(), Fx::ratio(3, 5)).unwrap();
            for i in 0..count {
                let body = w.add_body(Body3dDef {
                    kind: BodyKind3d::Dynamic {
                        mass: m(1),
                        ccd: false,
                        can_sleep: false,
                    },
                    pose: Pose3 {
                        position: WorldPos3::from_units(m(i % 8 * 3 - 10), m(2), m(i / 8 * 3 - 10)),
                        rotation: QuatFx::from_axis_angle(
                            Vec3Fx::X,
                            Angle::from_bits(i as u32 * 9_999_999),
                        ),
                    },
                    velocity: Velocity3::default(),
                });
                w.add_collider(Collider3dDef {
                    body,
                    local_pos: Vec3Fx::ZERO,
                    local_rot: QuatFx::IDENTITY,
                    shape: ColliderShape3d::Convex(shape.clone()),
                    filter: CollisionFilter::ALL,
                    friction: Fx::ratio(3, 5),
                    restitution: Fx::ZERO,
                    is_sensor: false,
                });
            }
            for _ in 0..180 {
                w.step_world();
            }
            let pairs = w.broadphase_pairs().len();
            let contacts = least(|| {
                w.collect_manifolds();
            });
            let step = least(|| {
                w.step_world();
            });
            let each = contacts / (count as u128).max(1);
            println!(
                "{name}, {count} bodies, {pairs} pairs: contacts {each} ns a body, a step {step} ns"
            );
        }
    }
}
