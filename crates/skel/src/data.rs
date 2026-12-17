//! The immutable skeleton data a game shares between its characters (skeletal animation contract, "`skel` data").

use crate::anim::Animation;
use crate::serde_parts::{attachments, vec2s, weighted};
use fixed::{Fx, Vec2Fx};
use game::serde_fx;
use game::{Rgba, SpriteId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A loaded skeleton: bones parent before child (root first), slots in setup draw order, `skins[0]` the default
/// skin, animations sorted by name, IK constraints in application order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkeletonData {
    pub name: String,
    pub bones: Vec<BoneData>,
    pub slots: Vec<SlotData>,
    pub skins: Vec<Skin>,
    pub animations: Vec<Animation>,
    pub ik: Vec<IkData>,
    pub events: Vec<EventData>,
    /// The importer and source format version (rule 31); `None` for skeletons written directly.
    pub source: Option<String>,
    /// A hash of the canonical text and the sprite binding (rule 4); computed, never written to the file.
    pub fingerprint: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoneData {
    pub name: String,
    /// A lower index; `None` only for the root (bone 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u16>,
    #[serde(with = "serde_fx")]
    pub length: Fx,
    #[serde(default)]
    pub setup: Local,
    #[serde(default)]
    pub inherit: Inherit,
}

/// A local transform: translation in units, rotation and shear in degrees (raw `Fx`), scale as a factor.
/// Fields left out of a file take their `IDENTITY` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Local {
    #[serde(with = "serde_fx")]
    pub x: Fx,
    #[serde(with = "serde_fx")]
    pub y: Fx,
    #[serde(with = "serde_fx")]
    pub rotation: Fx,
    #[serde(with = "serde_fx")]
    pub scale_x: Fx,
    #[serde(with = "serde_fx")]
    pub scale_y: Fx,
    #[serde(with = "serde_fx")]
    pub shear_x: Fx,
    #[serde(with = "serde_fx")]
    pub shear_y: Fx,
}

impl Default for Local {
    fn default() -> Local {
        Local::IDENTITY
    }
}

impl Local {
    /// No translation, rotation or shear, and a scale of one.
    pub const IDENTITY: Local = Local {
        x: Fx::ZERO,
        y: Fx::ZERO,
        rotation: Fx::ZERO,
        scale_x: Fx::ONE,
        scale_y: Fx::ONE,
        shear_x: Fx::ZERO,
        shear_y: Fx::ZERO,
    };
}

/// What a bone takes from its parent's world transform (rule 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Inherit {
    #[default]
    Normal,
    OnlyTranslation,
    NoRotation,
    NoScale,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlotData {
    pub name: String,
    pub bone: u16,
    #[serde(with = "crate::serde_parts::rgba")]
    pub color: Rgba,
    /// The setup pose's attachment name, resolved through the skin set (rule 9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment: Option<String>,
}

/// A named map from (slot, attachment name) to attachment.
/// Written as a list of `{ slot, name, attachment }` in (slot, name) order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skin {
    pub name: String,
    #[serde(with = "attachments")]
    pub attachments: BTreeMap<(u16, String), Attachment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Attachment {
    /// One image as a quad of `half` extent around `local`, in the slot bone's space.
    Region {
        sprite: SpriteRef,
        frame: u16,
        local: Local,
        #[serde(with = "serde_fx::vec2")]
        half: Vec2Fx,
        #[serde(with = "crate::serde_parts::rgba")]
        color: Rgba,
    },
    /// A textured triangle list; `uvs` run 0..=65535 across the frame's atlas rectangle.
    Mesh {
        sprite: SpriteRef,
        frame: u16,
        uvs: Vec<[u16; 2]>,
        triangles: Vec<[u16; 3]>,
        vertices: MeshVertices,
        hull: u16,
        #[serde(with = "crate::serde_parts::rgba")]
        color: Rgba,
    },
    /// A position and angle, such as a muzzle.
    Point {
        #[serde(with = "serde_fx")]
        x: Fx,
        #[serde(with = "serde_fx")]
        y: Fx,
        #[serde(with = "serde_fx")]
        rotation: Fx,
    },
    /// A polygon for hit tests.
    BoundingBox { vertices: MeshVertices },
}

/// `{"plain": [[x, y], ...]}` or `{"weighted": [[[bone, x, y, weight], ...], ...]}`, raw `Fx`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeshVertices {
    /// Positions in the slot bone's space.
    Plain(#[serde(with = "vec2s")] Vec<Vec2Fx>),
    /// Per vertex, 1 to 4 (bone, position in that bone's space, weight); weights sum to `Fx::ONE` exactly.
    Weighted(#[serde(with = "weighted")] Vec<Vec<(u16, Vec2Fx, Fx)>>),
}

impl MeshVertices {
    /// The number of vertices.
    pub fn len(&self) -> usize {
        match self {
            MeshVertices::Plain(v) => v.len(),
            MeshVertices::Weighted(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// An image by name, bound to the game's atlas by `SkeletonData::bind` (rule 29); `None` until bound. Written as
/// the name alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteRef {
    pub name: String,
    pub id: Option<SpriteId>,
}

impl SpriteRef {
    pub fn unbound(name: &str) -> SpriteRef {
        SpriteRef {
            name: name.to_string(),
            id: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IkData {
    pub name: String,
    /// One bone, or a parent and its child.
    pub bones: Vec<u16>,
    pub target: u16,
    #[serde(with = "serde_fx")]
    pub mix: Fx,
    pub bend_positive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventData {
    pub name: String,
    #[serde(default)]
    pub int: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub string: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventValues {
    #[serde(default)]
    pub int: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub string: Option<String>,
}
