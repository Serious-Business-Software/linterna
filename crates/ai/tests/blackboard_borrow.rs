//! A `Blackboard<String>` is read and edited with a `&str`, like a std map, without allocating a key.

use ai::{Blackboard, Value};
use fixed::{Fx, WorldPos};

#[test]
fn string_keys_are_read_with_str() {
    let mut board: Blackboard<String> = Blackboard::new();
    board.insert("alert".to_string(), true);
    board.insert("count".to_string(), 3);
    board.insert("speed".to_string(), Fx::ONE);
    board.insert("target".to_string(), 7u64);
    board.insert("seen".to_string(), WorldPos::from_units(Fx::ONE, Fx::ZERO));

    assert_eq!(board.get("alert"), Some(Value::Bool(true)));
    assert_eq!(board.get_bool("alert"), Some(true));
    assert_eq!(board.get_i32("count"), Some(3));
    assert_eq!(board.get_fx("speed"), Some(Fx::ONE));
    assert_eq!(board.get_id("target"), Some(7));
    assert_eq!(
        board.get_pos("seen"),
        Some(WorldPos::from_units(Fx::ONE, Fx::ZERO))
    );
    assert!(board.contains_key("count"));
    assert_eq!(board.remove("count"), Some(Value::Int(3)));
    assert!(!board.contains_key("count"));
    assert_eq!(board.get_i32("missing"), None);
}

#[test]
fn owned_key_references_still_work() {
    let mut board: Blackboard<String> = Blackboard::new();
    let key = "alert".to_string();
    board.insert(key.clone(), false);
    assert_eq!(board.get_bool(&key), Some(false));

    let mut ids: Blackboard<u32> = Blackboard::new();
    ids.insert(4, 9);
    assert_eq!(ids.get_i32(&4), Some(9));
}
