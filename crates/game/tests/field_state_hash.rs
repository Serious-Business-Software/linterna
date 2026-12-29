//! A field folds into the hash of a state as the two words of its own.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Fx, WorldPos3};
use game::StateHasher;

#[test]
fn a_field_is_two_words_of_the_state_hash() {
    let mut field = Field3::new(FieldDef3 {
        cell: CellSize3::Half,
        samples: [32, 32, 32],
        origin: WorldPos3::ORIGIN,
        base: Shape3::ground(Fx::from_int(8)),
        edited_chunks: 8,
    })
    .unwrap();
    let state = |field: &Field3| {
        let mut h = StateHasher::new();
        h.write(field);
        h.finish()
    };
    let words = |field: &Field3| {
        let mut h = StateHasher::new();
        h.write_u32(field.hash().a);
        h.write_u32(field.hash().b);
        h.finish()
    };
    let before = state(&field);
    assert_eq!(before, words(&field));
    field
        .edit(&FieldEdit3::carve(Shape3::ball(Fx::from_int(9))))
        .unwrap();
    assert_eq!(state(&field), words(&field));
    assert_ne!(state(&field), before, "digging changes the state");
}
