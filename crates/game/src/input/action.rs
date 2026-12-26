//! The recorded UI action: one semantic action per tick, naming a widget by its stable id.

use alloc::borrow::Cow;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A widget's stable name. `of` is FNV-1a 32 over the key's UTF-8 bytes, then the index's four little-endian
/// bytes, with offset basis 0x811C9DC5 and prime 0x01000193. Same value on every platform; usable in consts.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(transparent)]
pub struct WidgetId(pub u32);

impl WidgetId {
    pub const fn of(key: &str, index: u32) -> WidgetId {
        let mut h: u32 = 0x811C_9DC5;
        let bytes = key.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            h = (h ^ bytes[i] as u32).wrapping_mul(0x0100_0193);
            i += 1;
        }
        let index = index.to_le_bytes();
        let mut i = 0;
        while i < 4 {
            h = (h ^ index[i] as u32).wrapping_mul(0x0100_0193);
            i += 1;
        }
        WidgetId(h)
    }
}

/// Up to 23 bytes of UTF-8 that always end on a character boundary.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct UiText {
    len: u8,
    bytes: [u8; 23],
}

impl UiText {
    pub const CAPACITY: usize = 23;

    /// `None` when `s` is longer than 23 bytes.
    pub fn new(s: &str) -> Option<UiText> {
        if s.len() > Self::CAPACITY {
            return None;
        }
        let mut bytes = [0; 23];
        bytes[..s.len()].copy_from_slice(s.as_bytes());
        Some(UiText {
            len: s.len() as u8,
            bytes,
        })
    }

    /// Greedy chunks of at most 23 bytes, split only between characters; `""` gives one empty chunk.
    pub fn chunks(s: &str) -> impl Iterator<Item = UiText> + '_ {
        let mut rest = Some(s);
        core::iter::from_fn(move || {
            let left = rest?;
            let mut end = left.len().min(Self::CAPACITY);
            while !left.is_char_boundary(end) {
                end -= 1;
            }
            let (chunk, tail) = left.split_at(end);
            rest = (!tail.is_empty()).then_some(tail);
            UiText::new(chunk)
        })
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }
}

impl core::fmt::Debug for UiText {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "UiText({:?})", self.as_str())
    }
}

impl Serialize for UiText {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for UiText {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<UiText, D::Error> {
        let s = Cow::<str>::deserialize(d)?;
        UiText::new(&s).ok_or_else(|| {
            let message = format!("a text chunk of {} bytes; at most 23 are allowed", s.len());
            serde::de::Error::custom(message)
        })
    }
}

impl JsonSchema for UiText {
    fn schema_name() -> Cow<'static, str> {
        "UiText".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type": "string", "description": "At most 23 bytes of UTF-8."})
    }
}

/// A direction for UI navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum UiDir {
    Up,
    Down,
    Left,
    Right,
}

/// One semantic UI action for one tick. JSON: {"focus": 7}, {"activate": 7}, {"alternate": 7},
/// {"set": [7, 30]}, {"move": [3, 9]}, {"text": [7, "chunk", true]}, "back".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Wire", into = "Wire")]
pub enum UiAction {
    Focus(WidgetId),
    Activate(WidgetId),
    Alternate(WidgetId),
    Set(WidgetId, i32),
    Move {
        from: WidgetId,
        to: WidgetId,
    },
    Text {
        field: WidgetId,
        chunk: UiText,
        last: bool,
    },
    Back,
}

/// The wire form of [`UiAction`].
#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Wire {
    Focus(WidgetId),
    Activate(WidgetId),
    Alternate(WidgetId),
    Set(WidgetId, i32),
    Move(WidgetId, WidgetId),
    Text(WidgetId, UiText, bool),
    Back,
}

impl From<Wire> for UiAction {
    fn from(w: Wire) -> UiAction {
        match w {
            Wire::Focus(id) => UiAction::Focus(id),
            Wire::Activate(id) => UiAction::Activate(id),
            Wire::Alternate(id) => UiAction::Alternate(id),
            Wire::Set(id, v) => UiAction::Set(id, v),
            Wire::Move(from, to) => UiAction::Move { from, to },
            Wire::Text(field, chunk, last) => UiAction::Text { field, chunk, last },
            Wire::Back => UiAction::Back,
        }
    }
}

impl From<UiAction> for Wire {
    fn from(a: UiAction) -> Wire {
        match a {
            UiAction::Focus(id) => Wire::Focus(id),
            UiAction::Activate(id) => Wire::Activate(id),
            UiAction::Alternate(id) => Wire::Alternate(id),
            UiAction::Set(id, v) => Wire::Set(id, v),
            UiAction::Move { from, to } => Wire::Move(from, to),
            UiAction::Text { field, chunk, last } => Wire::Text(field, chunk, last),
            UiAction::Back => Wire::Back,
        }
    }
}

impl JsonSchema for UiAction {
    fn schema_name() -> Cow<'static, str> {
        "UiAction".into()
    }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        Wire::json_schema(g)
    }
}
