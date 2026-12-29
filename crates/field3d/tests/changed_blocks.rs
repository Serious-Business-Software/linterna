//! Which blocks an edit makes a renderer build again: every one that differs, and none that reads no changed sample.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Fx, Rng, Vec3Fx, WorldPos3};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

const SAMPLES: [i32; 3] = [64, 48, 48];

fn field() -> Field3 {
    Field3::new(FieldDef3 {
        cell: CellSize3::One,
        samples: SAMPLES.map(|n| n as u32),
        origin: WorldPos3::ORIGIN,
        base: Shape3::ground(m(24)).made_of(1),
        edited_chunks: 100,
    })
    .unwrap()
}

fn all_blocks(field: &Field3) -> Vec<[u32; 3]> {
    let [nx, ny, nz] = field.blocks();
    (0..nz)
        .flat_map(|z| (0..ny).flat_map(move |y| (0..nx).map(move |x| [x, y, z])))
        .collect()
}

/// The blocks that read a sample which differs: from two before the block to two after it.
fn readers(a: &Field3, b: &Field3) -> Vec<[u32; 3]> {
    let reads = |block: &[u32; 3]| {
        let [xs, ys, zs] = block.map(|b| 16 * b as i32 - 2..16 * b as i32 + 18);
        zs.into_iter().any(|z| {
            ys.clone().any(|y| {
                xs.clone()
                    .any(|x| a.sample([x, y, z]) != b.sample([x, y, z]))
            })
        })
    };
    all_blocks(a).into_iter().filter(reads).collect()
}

#[test]
fn a_dig_marks_exactly_the_blocks_that_read_a_changed_sample() {
    let (mut now, mut r) = (field(), Rng::new(8));
    for _ in 0..25 {
        let before = now.clone();
        let at = Vec3Fx::new(m(r.range(0, 64)), m(r.range(12, 34)), m(r.range(0, 48)));
        let shape = Shape3::ball(m(r.range(1, 6)))
            .at(at)
            .made_of(r.below(3) as u8);
        let edit = if r.chance(1, 3) {
            FieldEdit3::fill(shape)
        } else {
            FieldEdit3::carve(shape)
        };
        now.edit(&edit).unwrap();
        let marked = now.changed_blocks(&before).unwrap();
        assert_eq!(marked, readers(&now, &before));
        assert_eq!(
            before.changed_blocks(&now).unwrap(),
            marked,
            "the same way back"
        );
        for block in all_blocks(&now) {
            let same = now.surface(block) == before.surface(block);
            assert!(same || marked.contains(&block), "{block:?} differs");
        }
    }
}

#[test]
fn equal_ground_marks_nothing_even_when_it_was_dug_apart() {
    let dug = |mut field: Field3| {
        field
            .edit(&FieldEdit3::carve(
                Shape3::ball(m(5)).at(Vec3Fx::splat(m(24))),
            ))
            .unwrap();
        field
    };
    let base = field();
    let (one, two) = (dug(base.clone()), dug(base.clone()));
    assert_eq!(one.changed_blocks(&two), Some(vec![]));
    assert_eq!(
        one.changed_blocks(&dug(field())),
        Some(vec![]),
        "ground made twice from one formula"
    );
    assert!(!one.changed_blocks(&base).unwrap().is_empty());
}

#[test]
fn other_ground_has_no_answer() {
    let other = FieldDef3 {
        edited_chunks: 99,
        ..field().def().clone()
    };
    assert_eq!(field().changed_blocks(&Field3::new(other).unwrap()), None);
}
