//! `HashState` writes common values into a `StateHasher` with one call, in the same words a game
//! would write by hand, and a game type implements it instead of an inherent `hash` method.

use std::collections::BTreeMap;

use fixed::{Angle, Fx, StateHash, Vec2Fx, WorldPos};
use game::{HashState, StateHasher};

fn by_hand(f: impl FnOnce(&mut StateHasher)) -> StateHash {
    let mut h = StateHasher::new();
    f(&mut h);
    h.finish()
}

fn written<T: HashState + ?Sized>(value: &T) -> StateHash {
    let mut h = StateHasher::new();
    h.write(value);
    h.finish()
}

#[test]
fn integers_and_bools_are_one_or_two_words() {
    assert_eq!(written(&true), by_hand(|h| h.write_u32(1)));
    assert_eq!(written(&false), by_hand(|h| h.write_u32(0)));
    assert_eq!(written(&7u8), by_hand(|h| h.write_u32(7)));
    assert_eq!(written(&-3i16), by_hand(|h| h.write_i32(-3)));
    assert_eq!(written(&-3i32), by_hand(|h| h.write_i32(-3)));
    assert_eq!(written(&9usize), by_hand(|h| h.write_u32(9)));
    let big = 0x1234_5678_9abc_def0u64;
    let lanes = |h: &mut StateHasher| {
        h.write_u32(0x9abc_def0);
        h.write_u32(0x1234_5678);
    };
    assert_eq!(written(&big), by_hand(lanes));
    assert_eq!(written(&(big as i64)), by_hand(lanes));
}

#[test]
fn fixed_point_values_match_the_existing_writers() {
    let pos = WorldPos::from_units(Fx::from_int(3), Fx::from_int(-2));
    assert_eq!(
        written(&Fx::ratio(1, 2)),
        by_hand(|h| h.write_fx(Fx::ratio(1, 2)))
    );
    assert_eq!(written(&pos), by_hand(|h| h.write_pos(pos)));
    let v = Vec2Fx::new(Fx::ONE, Fx::from_int(-4));
    assert_eq!(
        written(&v),
        by_hand(|h| {
            h.write_fx(v.x);
            h.write_fx(v.y);
        })
    );
    assert_eq!(written(&Angle(77)), by_hand(|h| h.write_u32(77)));
}

#[test]
fn collections_write_a_length_then_items() {
    let items = vec![4i32, 5, 6];
    let expected = by_hand(|h| {
        h.write_u32(3);
        h.write_i32(4);
        h.write_i32(5);
        h.write_i32(6);
    });
    assert_eq!(written(&items), expected);
    assert_eq!(written(items.as_slice()), expected);
    assert_eq!(
        written(&[1i32, 2]),
        by_hand(|h| {
            h.write_i32(1);
            h.write_i32(2);
        })
    );
    assert_eq!(written(&None::<i32>), by_hand(|h| h.write_u32(0)));
    assert_eq!(
        written(&Some(5i32)),
        by_hand(|h| {
            h.write_u32(1);
            h.write_i32(5);
        })
    );
    assert_eq!(
        written(&(1u32, false)),
        by_hand(|h| {
            h.write_u32(1);
            h.write_u32(0);
        })
    );
    let map = BTreeMap::from([(2u32, true), (1, false)]);
    assert_eq!(
        written(&map),
        by_hand(|h| {
            h.write_u32(2);
            h.write_u32(1);
            h.write_u32(0);
            h.write_u32(2);
            h.write_u32(1);
        })
    );
    assert_ne!(written("ab"), written("ba"));
    assert_eq!(written("ab"), written(&"ab".to_string()));
}

struct Guard {
    pos: WorldPos,
    alert: bool,
    path: Vec<[i32; 2]>,
}

impl HashState for Guard {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.pos);
        h.write(&self.alert);
        h.write(&self.path);
    }
}

#[test]
fn a_game_type_hashes_through_the_trait() {
    let guard = Guard {
        pos: WorldPos::from_units(Fx::ONE, Fx::ONE),
        alert: true,
        path: vec![[1, 2]],
    };
    let mut h = StateHasher::new();
    guard.hash(&mut h);
    let direct = h.finish();
    assert_eq!(
        direct,
        by_hand(|h| {
            h.write_pos(WorldPos::from_units(Fx::ONE, Fx::ONE));
            h.write_u32(1);
            h.write_u32(1);
            h.write_i32(1);
            h.write_i32(2);
        })
    );
}
