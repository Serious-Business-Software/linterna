//! A typed per-agent key-value store with deterministic iteration.

use std::borrow::Borrow;
use std::collections::BTreeMap;

use fixed::{Fx, WorldPos};
use game::StateHasher;
use serde::{Deserialize, Serialize};

use crate::state::hash_json;

/// A blackboard value. The closed set keeps every stored value serializable and hashable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Value {
    Bool(bool),
    Int(i32),
    Fixed(#[serde(with = "crate::serde_fx")] Fx),
    /// An entity or body id.
    Id(u64),
    Pos(#[serde(with = "game::serde_pos")] WorldPos),
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Value::Bool(value)
    }
}

impl From<i32> for Value {
    fn from(value: i32) -> Self {
        Value::Int(value)
    }
}

impl From<Fx> for Value {
    fn from(value: Fx) -> Self {
        Value::Fixed(value)
    }
}

impl From<u64> for Value {
    fn from(value: u64) -> Self {
        Value::Id(value)
    }
}

impl From<WorldPos> for Value {
    fn from(value: WorldPos) -> Self {
        Value::Pos(value)
    }
}

impl Value {
    /// Folds the value, including its variant tag, into a state hash.
    #[allow(clippy::should_implement_trait)]
    pub fn hash(&self, h: &mut StateHasher) {
        match *self {
            Value::Bool(value) => {
                h.write_u32(0);
                h.write_u32(u32::from(value));
            }
            Value::Int(value) => {
                h.write_u32(1);
                h.write_i32(value);
            }
            Value::Fixed(value) => {
                h.write_u32(2);
                h.write_fx(value);
            }
            Value::Id(value) => {
                h.write_u32(3);
                h.write_u32(value as u32);
                h.write_u32((value >> 32) as u32);
            }
            Value::Pos(value) => {
                h.write_u32(4);
                h.write_pos(value);
            }
        }
    }
}

/// A typed key-value store for one agent. Keys are ordered, so iteration is deterministic.
///
/// Reads take any borrowed form of the key, like `BTreeMap`, so a `Blackboard<String>` is
/// read with a `&str` and no key is allocated.
///
/// ```
/// use ai::Blackboard;
///
/// let mut board: Blackboard<String> = Blackboard::new();
/// board.insert("alert".to_string(), true);
/// assert_eq!(board.get_bool(&"alert".to_string()), Some(true));
/// assert_eq!(board.get_bool("alert"), Some(true));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "K: Ord + Deserialize<'de>"))]
pub struct Blackboard<K = String> {
    values: BTreeMap<K, Value>,
}

impl<K> Default for Blackboard<K> {
    fn default() -> Self {
        Self {
            values: BTreeMap::new(),
        }
    }
}

impl<K: Ord> Blackboard<K> {
    /// An empty board.
    pub fn new() -> Self {
        Self::default()
    }

    /// Stores a value and returns the previous value for the key, if any.
    pub fn insert(&mut self, key: K, value: impl Into<Value>) -> Option<Value> {
        self.values.insert(key, value.into())
    }

    /// Reads a value, copying it out of the board.
    pub fn get<Q>(&self, key: &Q) -> Option<Value>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.values.get(key).copied()
    }

    /// Reads a boolean.
    pub fn get_bool<Q>(&self, key: &Q) -> Option<bool>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        match self.get(key) {
            Some(Value::Bool(value)) => Some(value),
            _ => None,
        }
    }

    /// Reads an integer.
    pub fn get_i32<Q>(&self, key: &Q) -> Option<i32>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        match self.get(key) {
            Some(Value::Int(value)) => Some(value),
            _ => None,
        }
    }

    /// Reads a fixed-point number.
    pub fn get_fx<Q>(&self, key: &Q) -> Option<Fx>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        match self.get(key) {
            Some(Value::Fixed(value)) => Some(value),
            _ => None,
        }
    }

    /// Reads an entity or body id.
    pub fn get_id<Q>(&self, key: &Q) -> Option<u64>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        match self.get(key) {
            Some(Value::Id(value)) => Some(value),
            _ => None,
        }
    }

    /// Reads a world position.
    pub fn get_pos<Q>(&self, key: &Q) -> Option<WorldPos>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        match self.get(key) {
            Some(Value::Pos(value)) => Some(value),
            _ => None,
        }
    }

    /// Removes a value and returns it.
    pub fn remove<Q>(&mut self, key: &Q) -> Option<Value>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.values.remove(key)
    }

    /// Whether the key has a value.
    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.values.contains_key(key)
    }

    /// The number of stored keys.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether the board has no keys.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Removes every key.
    pub fn clear(&mut self) {
        self.values.clear();
    }

    /// Iterates keys in ascending order.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &Value)> {
        self.values.iter()
    }
}

impl<K: Ord + Serialize> Blackboard<K> {
    /// Folds keys and values in key order into a state hash.
    #[allow(clippy::should_implement_trait)]
    pub fn hash(&self, h: &mut StateHasher) {
        h.write_u32(self.values.len() as u32);
        for (key, value) in &self.values {
            hash_json(key, h);
            value.hash(h);
        }
    }
}

impl game::HashState for Value {
    fn hash(&self, h: &mut StateHasher) {
        Value::hash(self, h);
    }
}

impl<K: Ord + Serialize> game::HashState for Blackboard<K> {
    fn hash(&self, h: &mut StateHasher) {
        Blackboard::hash(self, h);
    }
}
