//! A field is its formula, sampled.

use field3d::{CellSize3, Field3, FieldDef3, FieldError3, Shape3};
use fixed::{Angle, Fx, QuatFx, Rng, Vec3Fx, WorldPos3};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

fn def(base: Shape3) -> FieldDef3 {
    FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [64, 32, 48],
        origin: WorldPos3::from_units(m(-8), m(-4), m(-6)),
        base,
        edited_chunks: 100,
    }
}

/// Hills, caves and veins of ore, with enough parts that chunks see different ones.
fn land(seed: u32) -> Shape3 {
    let mut r = Rng::new(seed);
    let mut land = Shape3::ground(Fx::ZERO).made_of(1);
    for i in 0..40 {
        let at = Vec3Fx::new(
            Fx(r.range(-9 << 16, 9 << 16)),
            Fx(r.range(-4 << 16, 2 << 16)),
            Fx(r.range(-7 << 16, 7 << 16)),
        );
        let size = Fx(r.range(1 << 15, 2 << 16));
        let turn = QuatFx::from_axis_angle(Vec3Fx::ONE, Angle(r.next_u32()));
        let block =
            Shape3::block(Vec3Fx::new(size, Fx(size.0 / 2), size), Fx(size.0 / 8)).turned(turn);
        let blend = Fx(r.range(0, 1 << 15));
        land = match i % 4 {
            0 => land.union(Shape3::ball(size).at(at).made_of(2), blend),
            1 => land.subtract(Shape3::capsule(at, Vec3Fx::ZERO, Fx(size.0 / 2)), blend),
            2 => land.union(block.at(at).made_of(3), blend),
            _ => land.inlay(Shape3::ball(size).at(at).made_of(4)),
        };
    }
    land
}

/// What a sample must be: the nearest 64th of a cell, at most 127 of them.
fn expected(d: Fx, cell: Fx) -> i8 {
    let step = cell.0 / 64;
    (d.0 + step / 2).div_euclid(step).clamp(-127, 127) as i8
}

#[test]
fn every_sample_is_the_formula() {
    for (seed, cell) in [
        (1, CellSize3::Quarter),
        (2, CellSize3::Eighth),
        (3, CellSize3::Half),
        (4, CellSize3::One),
    ] {
        let base = land(seed);
        let field = Field3::new(FieldDef3 {
            cell,
            ..def(base.clone())
        })
        .unwrap();
        // Every sample of one field. The others skip some, and a stride of 3 still meets each place in a chunk.
        let stride = if seed == 1 { 1 } else { 3 };
        for z in (0..48).step_by(stride) {
            for y in (0..32).step_by(stride) {
                for x in (0..64).step_by(stride) {
                    let step = |i: i32| Fx(cell.size().0 * i);
                    let p = v(-8, -4, -6).add(Vec3Fx::new(step(x), step(y), step(z)));
                    let (d, material) = field.sample([x, y, z]).unwrap();
                    let want = expected(base.distance(p), cell.size());
                    assert_eq!(d, want, "{cell:?} {x} {y} {z}");
                    if d < 127 {
                        assert_eq!(material, base.material_at(p), "{cell:?} {x} {y} {z}");
                    }
                }
            }
        }
    }
}

#[test]
fn between_samples_the_distance_is_blended() {
    let field = Field3::new(def(Shape3::ground(Fx::ZERO).made_of(5))).unwrap();
    let up = |y: Fx| Vec3Fx::new(Fx::ratio(1, 3), y, Fx::ratio(1, 7));
    for (n, d) in [(0, 1), (1, 10), (-1, 10), (1, 5), (-1, 7)] {
        let got = field.distance(up(Fx::ratio(n, d)));
        assert!((got.0 - Fx::ratio(n, d).0).abs() <= 2, "{n}/{d}: {got:?}");
    }
    let far = Fx::ratio(127, 256);
    assert_eq!(field.distance(up(m(2))), far, "at least that far");
    assert_eq!(field.distance(up(m(-2))), far.neg());
    assert_eq!(field.material_at(up(m(-1))), Some(5));
    assert_eq!(field.material_at(up(m(1))), None, "air is made of nothing");
}

#[test]
fn outside_there_is_nothing() {
    let field = Field3::new(def(Shape3::ground(m(100)))).unwrap();
    let far = Fx::ratio(127, 256);
    assert_eq!(field.sample([63, 31, 47]), Some((-127, 0)));
    for out in [[-1, 0, 0], [64, 0, 0], [0, 32, 0], [0, 0, 48]] {
        assert_eq!(field.sample(out), None);
    }
    let last = Vec3Fx::new(Fx::ratio(31, 4), Fx::ratio(15, 4), Fx::ratio(23, 4));
    assert_eq!(
        field.distance(last),
        far.neg(),
        "the last sample is part of the field"
    );
    assert_eq!(
        field.distance(last.add(Vec3Fx::new(Fx(1), Fx::ZERO, Fx::ZERO))),
        far
    );
    for p in [
        v(-9, 0, 0),
        v(0, 9, 0),
        Vec3Fx::splat(Fx(i32::MIN)),
        Vec3Fx::splat(Fx(i32::MAX)),
    ] {
        assert_eq!((field.distance(p), field.material_at(p)), (far, None));
    }
}

#[test]
fn too_much_surface_is_refused() {
    // A floor in every second chunk of the largest field is more surface than a base may have.
    let floors = (0..16).fold(Shape3::ground(m(0)), |s, i| {
        let floor = Shape3::block(
            v(200, 0, 200).add(Vec3Fx::new(m(0), Fx::ratio(1, 4), m(0))),
            Fx::ZERO,
        );
        s.union(floor.at(v(64, 4 * i + 2, 64)), Fx::ZERO)
    });
    let most = FieldDef3 {
        samples: FieldDef3::MOST_SAMPLES,
        origin: WorldPos3::ORIGIN,
        ..def(floors)
    };
    assert_eq!(Field3::new(most).unwrap_err(), FieldError3::BaseChunks);
}

#[test]
fn the_same_definition_makes_the_same_field() {
    let def = def(land(8));
    let field = Field3::new(def.clone()).unwrap();
    assert_eq!(field, Field3::new(def.clone()).unwrap());
    assert_eq!(field.def(), &def);
}
