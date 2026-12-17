//! Animation data: single-channel timelines of keys with curves (rules 8 and 10).

use crate::data::EventValues;
use crate::serde_parts::vec2s;
use fixed::Vec2Fx;
use serde::{Deserialize, Serialize};

/// Named timelines over time in integer microseconds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Animation {
    pub name: String,
    pub duration_us: u32,
    pub timelines: Vec<Timeline>,
}

/// Every numeric timeline has one channel, with its own keys and curves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Timeline {
    Bone {
        bone: u16,
        channel: BoneChannel,
        keys: Vec<Key>,
    },
    /// Values 0..=255 as raw integers.
    Color {
        slot: u16,
        channel: ColorChannel,
        keys: Vec<Key>,
    },
    Attachment {
        slot: u16,
        keys: Vec<(u32, Option<String>)>,
    },
    Deform {
        slot: u16,
        skin: u16,
        attachment: String,
        keys: Vec<DeformKey>,
    },
    /// `None` restores the setup order.
    DrawOrder {
        keys: Vec<(u32, Option<Vec<u16>>)>,
    },
    IkMix {
        constraint: u16,
        keys: Vec<Key>,
    },
    IkBend {
        constraint: u16,
        keys: Vec<(u32, bool)>,
    },
    Event {
        keys: Vec<(u32, u16, EventValues)>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoneChannel {
    Rotate,
    X,
    Y,
    ScaleX,
    ScaleY,
    ShearX,
    ShearY,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorChannel {
    R,
    G,
    B,
    A,
}

/// One channel's key: its time, its value in the channel's unit (raw `Fx` for bone channels and IK mix, 0..=255 for
/// colour), and the curve from this key to the next.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub time_us: u32,
    pub value: i64,
    #[serde(default, skip_serializing_if = "Curve::is_linear")]
    pub curve: Curve,
}

/// One offset per mesh vertex; the curve's values run 0..=65536.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeformKey {
    pub time_us: u32,
    #[serde(with = "vec2s")]
    pub offsets: Vec<Vec2Fx>,
    #[serde(default, skip_serializing_if = "Curve::is_linear")]
    pub curve: Curve,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Curve {
    #[default]
    Linear,
    Stepped,
    /// A cubic Bezier to the next key, boxed so linear and stepped keys stay small.
    Bezier(Box<Bezier>),
}

/// `control` holds the two absolute control points `(time_us, value)` the file stores, and `baked` the 15 points
/// derived from them at load (rule 8), never written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bezier {
    pub control: [(u32, i64); 2],
    #[serde(skip)]
    pub baked: [(u32, i64); 15],
}

impl Curve {
    pub fn is_linear(&self) -> bool {
        *self == Curve::Linear
    }
}
