//! Typed indices into one `SkeletonData`. Each carries the low 32 bits of the data's fingerprint, so a debug build
//! can catch an id used with another skeleton.

use crate::data::SkeletonData;
use std::marker::PhantomData;

/// An index of kind `K` into one skeleton's data, tagged with that data's fingerprint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id<K> {
    index: u16,
    tag: u32,
    kind: PhantomData<K>,
}

impl<K> Id<K> {
    pub(crate) fn new(index: usize, data: &SkeletonData) -> Id<K> {
        Id {
            index: index as u16,
            tag: data.fingerprint as u32,
            kind: PhantomData,
        }
    }

    /// The position in the data's list.
    pub fn index(self) -> usize {
        usize::from(self.index)
    }

    /// The low 32 bits of the fingerprint of the data it came from.
    pub fn tag(self) -> u32 {
        self.tag
    }

    /// Whether the id came from `data`.
    pub fn belongs_to(self, data: &SkeletonData) -> bool {
        self.tag == data.fingerprint as u32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BoneKind {}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SlotKind {}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AnimKind {}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SkinKind {}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IkKind {}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EventKind {}

pub type BoneId = Id<BoneKind>;
pub type SlotId = Id<SlotKind>;
pub type AnimId = Id<AnimKind>;
pub type SkinId = Id<SkinKind>;
pub type IkId = Id<IkKind>;
pub type EventId = Id<EventKind>;

impl SkeletonData {
    fn find<K>(&self, i: Option<usize>) -> Option<Id<K>> {
        i.map(|i| Id::new(i, self))
    }

    pub fn bone(&self, name: &str) -> Option<BoneId> {
        self.find(self.bones.iter().position(|b| b.name == name))
    }

    pub fn slot(&self, name: &str) -> Option<SlotId> {
        self.find(self.slots.iter().position(|s| s.name == name))
    }

    /// Animations are sorted by name, so this is a binary search.
    pub fn animation(&self, name: &str) -> Option<AnimId> {
        let i = self
            .animations
            .binary_search_by(|a| a.name.as_str().cmp(name));
        self.find(i.ok())
    }

    pub fn skin(&self, name: &str) -> Option<SkinId> {
        self.find(self.skins.iter().position(|s| s.name == name))
    }

    pub fn ik_constraint(&self, name: &str) -> Option<IkId> {
        self.find(self.ik.iter().position(|k| k.name == name))
    }

    pub fn event(&self, name: &str) -> Option<EventId> {
        self.find(self.events.iter().position(|e| e.name == name))
    }
}
