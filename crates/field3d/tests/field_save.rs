//! A field in a save: the same field after loading, and an error for anything else.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Fx, Rng, Vec3Fx, WorldPos3};
use serde_json::{Value, json};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn new() -> Field3 {
    let hill = Shape3::ball(m(5))
        .at(Vec3Fx::new(m(2), m(-3), m(0)))
        .made_of(2);
    Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [64, 32, 48],
        origin: WorldPos3::from_units(m(-8), m(-4), m(-6)),
        base: Shape3::ground(Fx::ZERO).made_of(1).union(hill, m(1)),
        edited_chunks: 24,
    })
    .unwrap()
}

fn dug(edits: u32) -> Field3 {
    let (mut field, mut r) = (new(), Rng::new(5));
    for _ in 0..edits {
        let mut at = |most: i32| Fx(r.range(-most, most));
        let a = Vec3Fx::new(at(8 << 16), at(4 << 16), at(6 << 16));
        let shape = Shape3::ball(Fx(r.range(1 << 14, 2 << 16)))
            .at(a)
            .made_of(r.below(4) as u8);
        let edit = match r.below(3) {
            0 => FieldEdit3::fill(shape),
            1 => FieldEdit3::paint(shape),
            _ => FieldEdit3::carve(shape),
        };
        field.edit(&edit).unwrap();
    }
    field
}

fn load(saved: Value) -> Result<Field3, String> {
    serde_json::from_value(saved).map_err(|e| e.to_string())
}

#[test]
fn a_loaded_field_is_the_field_that_was_saved() {
    for edits in [0, 1, 20, 2_000] {
        let field = dug(edits);
        let loaded = load(serde_json::to_value(&field).unwrap()).unwrap();
        assert_eq!(loaded, field);
        // The loaded one counted its hash afresh, the other after each edit.
        assert_eq!(loaded.hash(), field.hash());
    }
}

#[test]
fn a_loaded_field_takes_the_same_edits() {
    let mut field = dug(20);
    let mut loaded = load(serde_json::to_value(&field).unwrap()).unwrap();
    let hole = FieldEdit3::carve(Shape3::ball(m(2)));
    assert_eq!(loaded.edit(&hole), field.edit(&hole));
    assert_eq!(loaded, field);
}

#[test]
fn a_chunk_is_short_in_a_save() {
    let field = dug(20);
    let long =
        serde_json::to_string(&field).unwrap().len() - serde_json::to_string(&new()).unwrap().len();
    let each = long / field.edited_chunks() as usize;
    assert!(each < 2_500, "{each} bytes a chunk");
}

#[test]
fn ground_that_the_formula_no_longer_makes_is_refused() {
    let mut saved = serde_json::to_value(dug(3)).unwrap();
    saved["def"]["edited_chunks"] = json!(23);
    assert!(
        load(saved.clone())
            .unwrap_err()
            .contains("different ground")
    );
    saved["def"]["edited_chunks"] = json!(9_999);
    assert!(load(saved.clone()).unwrap_err().contains("at most 2048"));
    saved["def"]["edited_chunks"] = json!(24);
    assert!(load(saved.clone()).is_ok());
    saved["base"] = json!("short");
    assert!(load(saved).unwrap_err().contains("different ground"));
}

#[test]
fn damaged_edits_are_refused() {
    let saved = serde_json::to_value(dug(3)).unwrap();
    let with = |edits: Value| {
        let mut saved = saved.clone();
        saved["edits"] = edits;
        load(saved)
    };
    let first = saved["edits"][0].clone();
    let text = first[1].as_str().unwrap();
    assert!(with(json!([first])).is_ok());
    for bad in [
        "",
        "A",
        "Ag",
        "Aw",
        "AAA",
        "!!!!",
        "AQ",
        &text[..text.len() / 2],
        &format!("{text}AAAA"),
    ] {
        let error = with(json!([[first[0], bad]])).unwrap_err();
        assert!(error.contains("damaged"), "{bad}: {error}");
    }
    assert!(
        with(json!([first, first])).unwrap_err().contains("damaged"),
        "twice the same chunk"
    );
    assert!(
        with(json!([[24, text]])).unwrap_err().contains("damaged"),
        "past the last chunk"
    );
    let many: Vec<_> = (0..25).map(|i| json!([i, "AA"])).collect();
    assert!(with(json!(many)).unwrap_err().contains("edited_chunks"));
}

#[test]
fn no_change_of_one_letter_makes_loading_panic() {
    let saved = serde_json::to_value(dug(2)).unwrap();
    let text = saved["edits"][0][1].as_str().unwrap().to_string();
    let mut r = Rng::new(3);
    for _ in 0..200 {
        let mut letters = text.clone().into_bytes();
        let at = r.below(letters.len() as u32) as usize;
        letters[at] = b"AB-_z9"[r.below(6) as usize];
        let mut saved = saved.clone();
        saved["edits"][0][1] = json!(String::from_utf8(letters).unwrap());
        if let Ok(field) = load(saved) {
            let again = load(serde_json::to_value(&field).unwrap()).unwrap();
            assert_eq!(again, field);
        }
    }
}
