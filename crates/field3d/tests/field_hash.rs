//! The hash of a field: the same for the same ground, whatever way it was dug, and on every platform.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Fx, Rng, StateHash, Vec3Fx, WorldPos3};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn def() -> FieldDef3 {
    let hill = Shape3::ball(m(5))
        .at(Vec3Fx::new(m(2), m(-3), m(0)))
        .made_of(2);
    FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [64, 32, 48],
        origin: WorldPos3::from_units(m(-8), m(-4), m(-6)),
        base: Shape3::ground(Fx::ZERO).made_of(1).union(hill, m(1)),
        edited_chunks: 500,
    }
}

fn random_edit(r: &mut Rng) -> FieldEdit3 {
    let mut at = |most: i32| Fx(r.range(-most, most));
    let a = Vec3Fx::new(at(8 << 16), at(4 << 16), at(6 << 16));
    let b = a.add(Vec3Fx::new(at(1 << 16), at(1 << 16), at(1 << 16)));
    let shape = Shape3::capsule(a, b, Fx(r.range(1 << 14, 2 << 16))).made_of(r.below(4) as u8);
    match r.below(3) {
        0 => FieldEdit3::fill(shape).blended(Fx(r.range(0, 1 << 14))),
        1 => FieldEdit3::paint(shape),
        _ => FieldEdit3::carve(shape),
    }
}

/// Every platform must give this. If a formula or an edit changes it, old saves and replays no longer fit.
const PINNED: &str = "758c16c58fb47219";

#[test]
fn many_edits_give_the_pinned_hash() {
    let (mut field, mut r) = (Field3::new(def()).unwrap(), Rng::new(77));
    let mut all = field.hash();
    for _ in 0..300 {
        field.edit(&random_edit(&mut r)).unwrap();
        all = StateHash::slot(all.a ^ all.b, &[field.hash().a, field.hash().b]);
    }
    assert_eq!(all.to_hex(), PINNED);
}

#[test]
fn equal_ground_has_an_equal_hash_however_it_was_dug() {
    let hole = |x: i32| FieldEdit3::carve(Shape3::ball(m(1)).at(Vec3Fx::new(m(x), m(0), m(0))));
    let dug = |xs: &[i32]| {
        let mut field = Field3::new(def()).unwrap();
        for x in xs {
            field.edit(&hole(*x)).unwrap();
        }
        field
    };
    let (one, two) = (dug(&[-5, 0, 5]), dug(&[5, -5, 0, 5]));
    assert_eq!(one, two);
    assert_eq!(one.hash(), two.hash());
    assert_ne!(one.hash(), dug(&[-5, 0]).hash());
    assert_ne!(dug(&[-5]).hash(), dug(&[5]).hash());
}

#[test]
fn undone_edits_leave_the_hash_of_the_base() {
    let mut field = Field3::new(def()).unwrap();
    let fresh = field.hash();
    // Deep under the hill, all of one material.
    let spot = Shape3::ball(m(1)).at(Vec3Fx::new(m(-6), m(-3), m(-4)));
    field
        .edit(&FieldEdit3::paint(spot.clone().made_of(9)))
        .unwrap();
    assert_ne!(field.hash(), fresh);
    field.edit(&FieldEdit3::paint(spot.made_of(1))).unwrap();
    assert_eq!(field.hash(), fresh);
}

#[test]
fn a_different_grid_or_ground_is_a_different_hash() {
    let hash = |def: FieldDef3| Field3::new(def).unwrap().hash();
    let base = hash(def());
    let solid = Shape3::ground(m(100));
    assert_ne!(
        hash(FieldDef3 {
            samples: [48, 32, 64],
            ..def()
        }),
        base
    );
    assert_ne!(
        hash(FieldDef3 {
            edited_chunks: 499,
            ..def()
        }),
        base
    );
    let all = FieldDef3 {
        base: solid.clone(),
        ..def()
    };
    assert_ne!(
        hash(FieldDef3 {
            base: solid.made_of(1),
            ..def()
        }),
        hash(all.clone())
    );
    assert_ne!(
        hash(FieldDef3 {
            base: Shape3::ground(m(-100)),
            ..def()
        }),
        hash(all)
    );
}
