//! Short-lived hit effects of a game's own type, kept in a bounded list that saves and hashes with the state.

use crate::prelude::*;
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};

use crate::{HashState, StateHasher};

/// A hit effect that knows the tick it was born on.
pub trait Spark {
    /// The tick (or update count) the effect started on.
    fn born(&self) -> u64;
}

/// At most `CAP` live effects, oldest first. Pushing past the cap drops the oldest.
///
/// The cap is part of the type, never state: nothing about it is saved or hashed, and a save holding more than
/// `CAP` items fails to load. It serializes as a plain sequence of the items.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct HitSparks<T: Spark, const CAP: usize> {
    items: Vec<T>,
}

impl<T: Spark, const CAP: usize> Default for HitSparks<T, CAP> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Spark, const CAP: usize> HitSparks<T, CAP> {
    /// An empty list.
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    /// Adds `item` as the newest, dropping the oldest first when the list is full. With a cap of zero nothing is
    /// kept.
    pub fn push(&mut self, item: T) {
        if CAP == 0 {
            return;
        }
        if self.items.len() >= CAP {
            self.items.remove(0);
        }
        self.items.push(item);
    }

    /// Keeps each item only while `now < born + lifetime(item)`.
    pub fn expire(&mut self, now: u64, lifetime: impl Fn(&T) -> u64) {
        self.items
            .retain(|item| now < item.born().saturating_add(lifetime(item)));
    }

    /// The items, oldest first.
    pub fn iter(&self) -> core::slice::Iter<'_, T> {
        self.items.iter()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl<T: Spark + HashState, const CAP: usize> HitSparks<T, CAP> {
    /// Each item in order, with no length written first.
    pub fn hash_into(&self, h: &mut StateHasher) {
        for item in &self.items {
            item.hash(h);
        }
    }
}

impl<'a, T: Spark, const CAP: usize> IntoIterator for &'a HitSparks<T, CAP> {
    type Item = &'a T;
    type IntoIter = core::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'de, T: Spark + Deserialize<'de>, const CAP: usize> Deserialize<'de> for HitSparks<T, CAP> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let items = Vec::<T>::deserialize(d)?;
        if items.len() > CAP {
            return Err(D::Error::custom(format!(
                "{} hit sparks, more than the cap of {CAP}",
                items.len()
            )));
        }
        Ok(Self { items })
    }
}
