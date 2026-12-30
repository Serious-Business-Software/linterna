//! Hills from a seed: how high they are, that they repeat, and the rule that keeps skipping safe.

use field3d::{CellSize3, Field3, FieldDef3, Shape3};
use fixed::{Angle, Fx, QuatFx, Rng, Vec3Fx, WorldPos3};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn point(r: &mut Rng, most: i32) -> Vec3Fx {
    let [x, y, z] = [0; 3].map(|_| Fx(r.range(-most, most)));
    Vec3Fx::new(x, y, z)
}

/// How high the ground is at a place, by halving.
fn top(hills: &Shape3, x: Fx, z: Fx) -> Fx {
    let (mut low, mut high) = (m(-64), m(64));
    while high.0 - low.0 > 1 {
        let middle = Fx(low.0 + (high.0 - low.0) / 2);
        if hills.distance(Vec3Fx::new(x, middle, z)) < Fx::ZERO {
            low = middle;
        } else {
            high = middle;
        }
    }
    high
}

#[test]
fn hills_rise_from_the_ground_to_their_height() {
    let hills = Shape3::hills(7, m(6), m(20));
    let (mut lowest, mut highest) = (m(99), m(-99));
    for i in 0..60 * 60 {
        let height = top(&hills, m(5 * (i % 60) - 150), m(5 * (i / 60) - 150));
        (lowest, highest) = (lowest.min(height), highest.max(height));
    }
    assert!(
        lowest >= Fx::ZERO && highest <= m(6),
        "{lowest:?} to {highest:?}"
    );
    assert!(lowest < Fx::ONE, "valleys come near the ground: {lowest:?}");
    assert!(highest > m(5), "tops come near the height: {highest:?}");
}

#[test]
fn a_seed_gives_the_same_hills_and_another_gives_others() {
    let height = |seed: u32| top(&Shape3::hills(seed, m(6), m(20)), m(13), m(-4));
    assert_eq!(height(1), height(1));
    let all: Vec<Fx> = (0..8).map(height).collect();
    assert!(all.windows(2).all(|two| two[0] != two[1]), "{all:?}");
}

#[test]
fn hills_without_a_height_or_a_width_are_flat_ground() {
    let flat = Shape3::ground(Fx::ZERO);
    let mut r = Rng::new(3);
    for hills in [
        Shape3::hills(1, Fx::ZERO, m(9)),
        Shape3::hills(1, m(-4), m(9)),
        Shape3::hills(1, m(4), Fx::ZERO),
        Shape3::hills(1, m(4), m(-9)),
    ] {
        for _ in 0..200 {
            let p = point(&mut r, 50 << 16);
            assert_eq!(hills.distance(p), flat.distance(p));
        }
    }
}

#[test]
fn no_hill_claims_to_be_farther_than_it_is() {
    let mut r = Rng::new(29);
    for round in 0..12_000 {
        let most = [40, 1 << 12, 30 << 16, 2_000 << 16][round % 4];
        let (high, wide) = (Fx(r.range(0, most)), Fx(r.range(0, most)));
        let hills = Shape3::hills(r.next_u32(), high, wide);
        let p = point(&mut r, [50 << 16, i32::MAX / 2][round % 2]);
        for reach in [3, 1 << 12, 8 << 16] {
            let q = p.add_sat(point(&mut r, reach));
            let moved = p.sub(q).length().0;
            let change = (hills.distance(p).0 - hills.distance(q).0).abs();
            assert!(
                change <= moved + 4,
                "{hills:?} from {p:?} to {q:?}: {change} over {moved}"
            );
        }
    }
}

#[test]
fn hills_move_turn_and_grow_as_one_piece() {
    let hills = Shape3::hills(5, m(4), m(16));
    let by = Vec3Fx::new(m(3), m(2), m(-7));
    let quarter = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(90));
    let mut r = Rng::new(31);
    for _ in 0..500 {
        let p = point(&mut r, 40 << 16);
        assert_eq!(hills.clone().at(by).distance(p.add(by)), hills.distance(p));
        let turned = hills.clone().turned(quarter).distance(quarter.rotate(p));
        assert!((turned.0 - hills.distance(p).0).abs() <= 6);
        let twice = hills.clone().scaled(m(2)).distance(p.scale(m(2)));
        assert!((twice.0 - 2 * hills.distance(p).0).abs() <= 6);
    }
    let text = serde_json::to_string(&hills).unwrap();
    assert_eq!(serde_json::from_str::<Shape3>(&text).unwrap(), hills);
    for p in [Fx(i32::MIN), Fx(i32::MAX)].map(Vec3Fx::splat) {
        Shape3::hills(u32::MAX, Fx(i32::MAX), Fx(i32::MAX)).distance(p);
        Shape3::hills(0, Fx(i32::MAX), Fx(1)).distance(p);
    }
}

/// The formula of hills is part of the format: a save keeps only what was dug. This also holds the round solids.
#[test]
fn the_formulas_are_pinned() {
    let base = Shape3::hills(42, m(4), m(12))
        .union(
            Shape3::cylinder(m(2), m(5)).at(Vec3Fx::new(m(5), m(1), m(4))),
            Fx::ONE,
        )
        .union(
            Shape3::cone(m(3), m(6))
                .at(Vec3Fx::new(m(-4), m(2), m(5)))
                .made_of(2),
            Fx::ZERO,
        )
        .subtract(
            Shape3::torus(m(4), Fx::ONE).at(Vec3Fx::new(m(-3), m(3), m(-4))),
            Fx::ZERO,
        );
    let field = Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [80, 64, 80],
        origin: WorldPos3::from_units(m(-10), m(-4), m(-10)),
        base,
        edited_chunks: 4,
    })
    .unwrap();
    assert_eq!(field.hash().to_hex(), "5baa2b9dcb5ed7b0");
}
