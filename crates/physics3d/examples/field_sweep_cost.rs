//! What a swept shape and a ray against dug ground cost: `cargo run --release -p physics3d --example field_sweep_cost`.
use field3d::*;
use fixed::{Fx, QuatFx, Rng, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;
use std::time::Instant;

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn mm(v: i32) -> Fx {
    Fx::ratio(v, 1000)
}

fn main() {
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
        let at = Vec3Fx::new(
            mm(r.range(-14_000, 14_000)),
            mm(1250),
            mm(r.range(-14_000, 14_000)),
        );
        field
            .edit(&FieldEdit3::carve(Shape3::ball(mm(1500)).at(at)))
            .unwrap();
    }
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    w.add_field(field, mm(600)).unwrap();
    let capsule = Convex3::CapsuleY {
        half_height: mm(500),
        radius: mm(400),
    };
    let ball = Convex3::Sphere { radius: mm(250) };
    let pose = |position| Pose3 {
        position,
        rotation: QuatFx::IDENTITY,
    };
    // Places on the ground, a skin above it, as a character stands.
    let places: Vec<WorldPos3> = (0..64)
        .map(|i| {
            let at = WorldPos3::from_units(m(i % 8 * 3 - 10), m(3), m(i / 8 * 3 - 10));
            let down = Vec3Fx::new(Fx::ZERO, m(-5), Fx::ZERO);
            let hit = w
                .shape_cast(&capsule, pose(at), down, CollisionFilter::ALL)
                .unwrap();
            at.offset(down.scale_sat(hit.fraction))
                .offset(Vec3Fx::new(Fx::ZERO, mm(10), Fx::ZERO))
        })
        .collect();
    let ways = [
        ("a step of 0.1 m", &capsule, [mm(100), Fx::ZERO]),
        ("down 0.3 m", &capsule, [Fx::ZERO, mm(-300)]),
        ("a ball over 2 m", &ball, [m(2), Fx::ZERO]),
        ("a ball over 20 m", &ball, [m(20), Fx::ZERO]),
    ];
    for (name, shape, [x, y]) in ways {
        let by = Vec3Fx::new(x, y, Fx::ZERO);
        let mut hits = 0;
        let time = |_| {
            hits = 0;
            let start = Instant::now();
            for at in &places {
                hits += w
                    .shape_cast(shape, pose(*at), by, CollisionFilter::ALL)
                    .iter()
                    .count();
            }
            start.elapsed().as_nanos() / 64
        };
        let ns = (0..30).map(time).min().unwrap();
        println!("{name}: {ns} ns, {hits} of 64 hit");
    }
    let way = Vec3Fx::new(m(3), m(-1), m(1));
    let time = |_| {
        let start = Instant::now();
        for at in &places {
            std::hint::black_box(w.raycast(*at, way, m(20), CollisionFilter::ALL));
        }
        start.elapsed().as_nanos() / 64
    };
    println!("a ray over 20 m: {} ns", (0..30).map(time).min().unwrap());
    let cfg = Character3dConfig {
        half_height: mm(500),
        radius: mm(400),
        max_slope: fixed::Angle::from_bits(1 << 29),
        max_step_height: mm(300),
        snap_down: mm(200),
        skin_width: mm(10),
    };
    let time = |_| {
        let mut all: Vec<_> = places.iter().map(|at| Character3dState::new(*at)).collect();
        let start = Instant::now();
        for state in &mut all {
            for _ in 0..4 {
                let by = Vec3Fx::new(mm(80), mm(-10), mm(30));
                move_character_3d(&w, &cfg, state, by, CollisionFilter::ALL);
            }
        }
        start.elapsed().as_nanos() / 256
    };
    println!(
        "a tick of a walking character: {} ns",
        (0..10).map(time).min().unwrap()
    );
}
