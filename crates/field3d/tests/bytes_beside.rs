//! What a field keeps for itself, for a session that weighs the states it can go back to.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Fx, Vec3Fx, WorldPos3};

fn field() -> Field3 {
    Field3::new(FieldDef3 {
        cell: CellSize3::One,
        samples: [64, 32, 64],
        origin: WorldPos3::ORIGIN,
        base: Shape3::ground(Fx::from_int(16)),
        edited_chunks: 32,
    })
    .unwrap()
}

fn dig(field: &mut Field3, x: i32) -> u64 {
    let at = Vec3Fx::new(Fx::from_int(x), Fx::from_int(8), Fx::from_int(24));
    let ball = Shape3::ball(Fx::from_int(3)).at(at);
    field.edit(&FieldEdit3::carve(ball)).unwrap().chunks.into()
}

#[test]
fn a_field_weighs_what_it_does_not_share() {
    let old = field();
    let mut now = old.clone();
    assert_eq!(now.bytes_beside(&old), 0);
    let chunks = dig(&mut now, 24);
    let one = now.bytes_beside(&old) / chunks;
    // Two lists of 4,096 bytes, and a hash.
    assert_eq!((one, now.bytes_beside(&old)), (8_200, 8_200 * chunks));
    let later = now.clone();
    assert_eq!(later.bytes_beside(&now), 0);
    dig(&mut now, 24);
    assert_eq!(now.bytes_beside(&later), 0, "digging air changes nothing");
    let more = dig(&mut now, 56);
    assert_eq!(now.bytes_beside(&later), more * one);
    assert_eq!(now.bytes_beside(&old), (chunks + more) * one);
    assert_eq!(
        old.bytes_beside(&now),
        0,
        "the ground from the formula is shared"
    );
    // Ground made again shares nothing: 16 chunks hold the surface, or are next to it.
    let apart = field().bytes_beside(&old);
    assert!(apart >= 16 * one && apart.is_multiple_of(one), "{apart}");
}
