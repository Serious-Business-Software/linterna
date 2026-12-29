//! What a field is made from, and why one can be refused.

use crate::edit::FieldEdit3;
use crate::raw;
use crate::shape::Shape3;
use core::fmt;
use fixed::{Fx, Vec3Fx, WorldPos3};
use serde::{Deserialize, Serialize};

/// The distance between two samples of a field. Detail smaller than about two cells is lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellSize3 {
    /// An eighth of a metre: small arenas. Four times the triangles of `Quarter`.
    Eighth,
    /// A quarter of a metre: the usual choice.
    Quarter,
    /// Half a metre: large landscapes.
    Half,
    /// A whole metre.
    One,
}

impl CellSize3 {
    /// The size in metres.
    pub fn size(self) -> Fx {
        Fx(1 << self.shift())
    }

    pub(crate) fn shift(self) -> u32 {
        match self {
            CellSize3::Eighth => 13,
            CellSize3::Quarter => 14,
            CellSize3::Half => 15,
            CellSize3::One => 16,
        }
    }
}

/// What a [`Field3`](crate::Field3) is made from. The formula `base` gives the ground before anyone digs in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldDef3 {
    pub cell: CellSize3,
    /// How many samples each way: multiples of 16, at most [`FieldDef3::MOST_SAMPLES`]. The field ends at the last
    /// one, so 256 samples have 255 cells between them.
    pub samples: [u32; 3],
    /// The lowest corner. `base` and every edit use metres from the zero point of the world, and the whole field must
    /// lie within 16,384 metres of that point.
    #[serde(with = "raw::pos3")]
    pub origin: WorldPos3,
    pub base: Shape3,
    /// How many chunks of 16 by 16 by 16 samples edits may change, at most [`FieldDef3::MOST_EDITED_CHUNKS`]. Each
    /// takes 8 KB. An edit that would need more is refused.
    pub edited_chunks: u32,
}

impl FieldDef3 {
    pub const MOST_SAMPLES: [u32; 3] = [512, 256, 512];
    pub const MOST_EDITED_CHUNKS: u32 = 2_048;
    /// Chunks of the base that are not all air or all one solid. Each takes 8 KB.
    pub const MOST_BASE_CHUNKS: u32 = 4_096;
    pub const MOST_BASE_NODES: usize = 1_024;

    /// Whether the definition is within its limits. The one thing it cannot tell is [`FieldError3::BaseChunks`],
    /// which takes making the field.
    pub fn check(&self) -> Result<(), FieldError3> {
        self.corner().map(|_| ())
    }

    /// The lowest corner in metres from the zero point of the world, if the definition is within its limits.
    pub(crate) fn corner(&self) -> Result<Vec3Fx, FieldError3> {
        let most = FieldDef3::MOST_SAMPLES;
        if (0..3).any(|i| {
            self.samples[i] == 0 || !self.samples[i].is_multiple_of(16) || self.samples[i] > most[i]
        }) {
            return Err(FieldError3::Samples(self.samples));
        }
        if self.edited_chunks > FieldDef3::MOST_EDITED_CHUNKS {
            return Err(FieldError3::EditedChunks(self.edited_chunks));
        }
        if self.base.node_count() > FieldDef3::MOST_BASE_NODES {
            return Err(FieldError3::BaseNodes(self.base.node_count()));
        }
        let low = WorldPos3::ORIGIN.delta_raw(self.origin);
        let far = 1i64 << 30;
        let inside = |i: usize| {
            let high = low[i] + (i64::from(self.samples[i]) << self.cell.shift());
            low[i] >= -far && high <= far
        };
        if !(0..3).all(inside) {
            return Err(FieldError3::TooFar);
        }
        let [x, y, z] = low.map(|v| Fx(v as i32));
        Ok(Vec3Fx::new(x, y, z))
    }
}

/// Why a field or an edit was refused. Nothing has changed then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FieldError3 {
    /// `samples` must be multiples of 16 and at most [`FieldDef3::MOST_SAMPLES`].
    Samples([u32; 3]),
    /// `edited_chunks` is above [`FieldDef3::MOST_EDITED_CHUNKS`].
    EditedChunks(u32),
    /// The base has more than [`FieldDef3::MOST_BASE_NODES`] solids and joins.
    BaseNodes(usize),
    /// The base has more than [`FieldDef3::MOST_BASE_CHUNKS`] chunks with a surface or a change of material.
    BaseChunks,
    /// The field reaches farther than 16,384 metres from the zero point of the world.
    TooFar,
    /// The shape of an edit has more than [`FieldEdit3::MOST_NODES`](crate::FieldEdit3::MOST_NODES) solids and joins.
    EditNodes(usize),
    /// The blend of an edit is wider than one and a half cells, more than the stored distances can answer for.
    Blend,
    /// The edit reaches into more than [`FieldEdit3::MOST_CHUNKS`](crate::FieldEdit3::MOST_CHUNKS) chunks. Split it.
    TooLarge(usize),
    /// The edit needs more chunks than are left of `edited_chunks`.
    Full,
    /// The body of a physics world has no field.
    Missing,
}

impl fmt::Display for FieldError3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FieldError3::Samples(got) => write!(
                f,
                "a field needs samples in multiples of 16, at most {:?}, not {got:?}",
                FieldDef3::MOST_SAMPLES
            ),
            FieldError3::EditedChunks(got) => {
                write!(
                    f,
                    "edited_chunks can be at most {}, not {got}",
                    FieldDef3::MOST_EDITED_CHUNKS
                )
            }
            FieldError3::BaseNodes(got) => write!(
                f,
                "the base of a field can have at most {} solids and joins, not {got}",
                FieldDef3::MOST_BASE_NODES
            ),
            FieldError3::BaseChunks => write!(
                f,
                "the base of the field has more than {} chunks with a surface: use larger cells or fewer samples",
                FieldDef3::MOST_BASE_CHUNKS
            ),
            FieldError3::EditNodes(got) => write!(
                f,
                "the shape of an edit can have at most {} solids and joins, not {got}",
                FieldEdit3::MOST_NODES
            ),
            FieldError3::Blend => write!(
                f,
                "the blend of an edit can be at most one and a half cells"
            ),
            FieldError3::TooLarge(got) => write!(
                f,
                "an edit can reach into at most {} chunks, not {got}: split it",
                FieldEdit3::MOST_CHUNKS
            ),
            FieldError3::Full => write!(
                f,
                "no chunks are left that edits may change: see edited_chunks"
            ),
            FieldError3::Missing => f.write_str("this body has no ground that can be dug"),
            FieldError3::TooFar => {
                write!(
                    f,
                    "a field must lie within 16384 metres of the zero point of the world"
                )
            }
        }
    }
}

impl core::error::Error for FieldError3 {}
