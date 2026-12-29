//! A blend below zero is none at all, also when it is read from a level file or a saved edit.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Fx, Vec3Fx, WorldPos3};

fn m(x: i32) -> Fx {
    Fx::from_int(x)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

/// The JSON of a value whose only blend is `was`, read again with the blend `is`.
fn read_with<T: serde::Serialize + serde::de::DeserializeOwned>(value: &T, was: Fx, is: Fx) -> T {
    let text = serde_json::to_string(value).unwrap();
    let blend = |v: Fx| format!("\"blend\":{}", v.0);
    assert_eq!(text.matches(&blend(was)).count(), 1, "{text}");
    serde_json::from_str(&text.replace(&blend(was), &blend(is))).unwrap()
}

/// Every way to join two shapes that has a blend.
fn joins() -> [Shape3; 3] {
    let (a, b) = (Shape3::ball(m(5)), Shape3::ball(m(4)).at(v(4, 1, 0)));
    let (union, subtract) = (a.clone(), a.clone());
    [
        union.union(b.clone(), m(2)),
        subtract.subtract(b.clone(), m(2)),
        a.intersect(b, m(2)),
    ]
}

fn sharp_joins() -> [Shape3; 3] {
    joins().map(|shape| read_with(&shape, m(2), Fx::ZERO))
}

fn below_zero() -> [Fx; 4] {
    [Fx(-1), m(-1), m(-30), Fx(i32::MIN)]
}

fn field(base: Shape3) -> Field3 {
    Field3::new(FieldDef3 {
        cell: CellSize3::Half,
        samples: [48; 3],
        origin: WorldPos3::from_units(m(-12), m(-12), m(-12)),
        base,
        edited_chunks: 27,
    })
    .unwrap()
}

fn same(a: &Field3, b: &Field3, what: &str) {
    for z in 0..48 {
        for y in 0..48 {
            for x in 0..48 {
                let at = [x, y, z];
                assert_eq!(a.sample(at), b.sample(at), "{what} at {at:?}");
            }
        }
    }
}

#[test]
fn ground_is_as_without_a_blend() {
    for (shape, sharp) in joins().iter().zip(sharp_joins()) {
        let expected = field(sharp.clone());
        for blend in below_zero() {
            let read = read_with(shape, m(2), blend);
            same(&field(read), &expected, &format!("{blend:?}"));
        }
    }
}

#[test]
fn the_box_still_holds_all_that_is_solid() {
    for (shape, sharp) in joins().iter().zip(sharp_joins()) {
        for blend in below_zero() {
            assert_eq!(read_with(shape, m(2), blend).bounds(), sharp.bounds());
        }
    }
}

#[test]
fn an_edit_reaches_as_far_as_without_a_blend() {
    let ground = || Shape3::ground(m(1));
    let ball = Shape3::ball(m(3)).at(v(1, 1, 1));
    let quarter = Fx::ratio(1, 4);
    for edit in [FieldEdit3::carve(ball.clone()), FieldEdit3::fill(ball)] {
        let (mut expected, blended) = (field(ground()), edit.clone().blended(quarter));
        expected.edit(&edit).unwrap();
        for blend in below_zero() {
            let mut dug = field(ground());
            dug.edit(&read_with(&blended, quarter, blend)).unwrap();
            same(&dug, &expected, &format!("{blend:?}"));
        }
    }
}
