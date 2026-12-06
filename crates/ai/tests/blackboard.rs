use ai::{Blackboard, Value};
use fixed::{Fx, WorldPos};
use game::StateHasher;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Key {
    Alert,
    Target,
    Count,
    Last,
}

#[test]
fn typed_values_round_trip_and_remove() {
    let mut board: Blackboard<Key> = Blackboard::new();
    assert!(board.is_empty());

    assert_eq!(board.insert(Key::Alert, true), None);
    assert_eq!(board.insert(Key::Count, 7_i32), None);
    assert_eq!(board.insert(Key::Target, 42_u64), None);
    let at = WorldPos::from_units(Fx::from_int(3), Fx::from_int(-2));
    assert_eq!(board.insert(Key::Last, at), None);
    board.insert(Key::Alert, Fx::ONE);

    assert_eq!(board.get_bool(&Key::Alert), None);
    assert_eq!(board.get_fx(&Key::Alert), Some(Fx::ONE));
    assert_eq!(board.get_i32(&Key::Count), Some(7));
    assert_eq!(board.get_id(&Key::Target), Some(42));
    assert_eq!(board.get_pos(&Key::Last), Some(at));
    assert_eq!(board.get(&Key::Count), Some(Value::Int(7)));
    assert_eq!(board.len(), 4);
    assert!(board.contains_key(&Key::Target));

    assert_eq!(board.remove(&Key::Count), Some(Value::Int(7)));
    assert_eq!(board.remove(&Key::Count), None);
    assert_eq!(board.get_i32(&Key::Count), None);
    assert_eq!(board.len(), 3);
}

#[test]
fn iteration_follows_key_order() {
    let mut board: Blackboard<Key> = Blackboard::new();
    board.insert(Key::Count, 1_i32);
    board.insert(Key::Last, 2_i32);
    board.insert(Key::Alert, 3_i32);
    let keys: Vec<Key> = board.iter().map(|(key, _)| *key).collect();
    assert_eq!(keys, [Key::Alert, Key::Count, Key::Last]);

    let mut text: Blackboard<String> = Blackboard::new();
    text.insert("zulu".to_string(), 1_i32);
    text.insert("alpha".to_string(), 2_i32);
    text.insert("mike".to_string(), 3_i32);
    let words: Vec<&str> = text.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(words, ["alpha", "mike", "zulu"]);
}

#[test]
fn board_round_trips_through_serde_and_hashes_identically() {
    let mut board: Blackboard<Key> = Blackboard::new();
    board.insert(Key::Alert, true);
    board.insert(Key::Count, 9_i32);
    board.insert(Key::Target, 123_u64);
    board.insert(Key::Last, WorldPos::from_units(Fx::ONE, Fx::ZERO));

    let json = serde_json::to_string(&board).unwrap();
    let restored: Blackboard<Key> = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, board);

    let mut before = StateHasher::new();
    board.hash(&mut before);
    let before = before.finish();
    let mut after = StateHasher::new();
    restored.hash(&mut after);
    assert_eq!(before, after.finish());

    let mut other: Blackboard<Key> = Blackboard::new();
    other.insert(Key::Alert, false);
    other.insert(Key::Count, 9_i32);
    other.insert(Key::Target, 123_u64);
    other.insert(Key::Last, WorldPos::from_units(Fx::ONE, Fx::ZERO));
    let mut changed = StateHasher::new();
    other.hash(&mut changed);
    assert_ne!(before, changed.finish());
}
