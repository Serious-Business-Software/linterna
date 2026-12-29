//! [`HashState`]: values that fold themselves into a [`StateHasher`], so a game writes a field
//! with one call whatever its type.

use crate::prelude::*;
use alloc::collections::BTreeMap;

use field3d::Field3;
use fixed::{Angle, Fx, Vec2Fx, WorldPos};

use crate::StateHasher;

/// A value that folds itself, in a fixed order, into a [`StateHasher`].
///
/// Implement it for your own state types instead of writing an inherent `pub fn hash(&self, h)`
/// method, which clippy's `should_implement_trait` lint flags. Callers keep writing
/// `guard.hash(h)` with the trait in scope (it is in `linterna::prelude`), or `h.write(&guard)`.
///
/// ```
/// use game::{HashState, StateHasher, WorldPos};
///
/// struct Guard {
///     pos: WorldPos,
///     alert: bool,
///     path: Vec<[i32; 2]>,
/// }
///
/// impl HashState for Guard {
///     fn hash(&self, h: &mut StateHasher) {
///         h.write(&self.pos);
///         h.write(&self.alert);
///         h.write(&self.path);
///     }
/// }
/// ```
///
/// The words written: `bool` is 0 or 1, integers up to 32 bits are one word, `u64` and `i64`
/// are the low word then the high word, and `usize` is one word (truncated, so 32-bit and 64-bit
/// targets agree). `Fx`, `Angle` and `WorldPos` match `write_fx`, `write_u32` and `write_pos`;
/// `Vec2Fx` is x then y. A
/// `Field3` is the two words of its own hash, however large it is. A slice, `Vec`, `str` or `BTreeMap` writes its length then its items in
/// order; an array writes only its items; `Option` writes 0, or 1 then the value; a tuple writes
/// its fields in order.
pub trait HashState {
    /// Folds the value into `h`.
    fn hash(&self, h: &mut StateHasher);
}

impl StateHasher {
    /// Folds any [`HashState`] value: `h.write(&self.path)`.
    pub fn write<T: HashState + ?Sized>(&mut self, value: &T) {
        value.hash(self);
    }
}

macro_rules! one_word {
    ($($t:ty),*) => {$(
        impl HashState for $t {
            fn hash(&self, h: &mut StateHasher) {
                h.write_u32(*self as u32);
            }
        }
    )*};
}

one_word!(u8, u16, u32, usize, i8, i16, i32);

impl HashState for bool {
    fn hash(&self, h: &mut StateHasher) {
        h.write_u32(u32::from(*self));
    }
}

impl HashState for u64 {
    fn hash(&self, h: &mut StateHasher) {
        h.write_u32(*self as u32);
        h.write_u32((*self >> 32) as u32);
    }
}

impl HashState for i64 {
    fn hash(&self, h: &mut StateHasher) {
        (*self as u64).hash(h);
    }
}

impl HashState for Fx {
    fn hash(&self, h: &mut StateHasher) {
        h.write_fx(*self);
    }
}

impl HashState for Angle {
    fn hash(&self, h: &mut StateHasher) {
        h.write_u32(self.0);
    }
}

impl HashState for Vec2Fx {
    fn hash(&self, h: &mut StateHasher) {
        h.write_fx(self.x);
        h.write_fx(self.y);
    }
}

impl HashState for WorldPos {
    fn hash(&self, h: &mut StateHasher) {
        h.write_pos(*self);
    }
}

impl HashState for Field3 {
    fn hash(&self, h: &mut StateHasher) {
        let ground = Field3::hash(self);
        h.write_u32(ground.a);
        h.write_u32(ground.b);
    }
}

impl HashState for str {
    fn hash(&self, h: &mut StateHasher) {
        h.write_u32(self.len() as u32);
        for chunk in self.as_bytes().chunks(4) {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            h.write_u32(u32::from_le_bytes(word));
        }
    }
}

impl HashState for String {
    fn hash(&self, h: &mut StateHasher) {
        self.as_str().hash(h);
    }
}

impl<T: HashState> HashState for [T] {
    fn hash(&self, h: &mut StateHasher) {
        h.write_u32(self.len() as u32);
        for item in self {
            item.hash(h);
        }
    }
}

impl<T: HashState> HashState for Vec<T> {
    fn hash(&self, h: &mut StateHasher) {
        self.as_slice().hash(h);
    }
}

impl<T: HashState, const N: usize> HashState for [T; N] {
    fn hash(&self, h: &mut StateHasher) {
        for item in self {
            item.hash(h);
        }
    }
}

impl<T: HashState> HashState for Option<T> {
    fn hash(&self, h: &mut StateHasher) {
        match self {
            None => h.write_u32(0),
            Some(value) => {
                h.write_u32(1);
                value.hash(h);
            }
        }
    }
}

impl<K: HashState, V: HashState> HashState for BTreeMap<K, V> {
    fn hash(&self, h: &mut StateHasher) {
        h.write_u32(self.len() as u32);
        for (key, value) in self {
            key.hash(h);
            value.hash(h);
        }
    }
}

impl<T: HashState + ?Sized> HashState for &T {
    fn hash(&self, h: &mut StateHasher) {
        (**self).hash(h);
    }
}

macro_rules! tuple {
    ($($name:ident),+) => {
        impl<$($name: HashState),+> HashState for ($($name,)+) {
            #[allow(non_snake_case)]
            fn hash(&self, h: &mut StateHasher) {
                let ($($name,)+) = self;
                $($name.hash(h);)+
            }
        }
    };
}

tuple!(A);
tuple!(A, B);
tuple!(A, B, C);
tuple!(A, B, C, D);
