use fixed::{CHUNK_SHIFT, Fx, WorldPos};
use serde::{Deserialize, Serialize};

pub const CHUNK_SIZE: usize = 16;
const CHUNK_WIDTH: i32 = CHUNK_SIZE as i32;
const MIN_CHUNK: i32 = i32::MIN / CHUNK_WIDTH;
const MAX_CHUNK: i32 = i32::MAX / CHUNK_WIDTH;
const POS_CHUNK: i64 = 1 << CHUNK_SHIFT;
pub(crate) const UNIT: i64 = Fx::ONE.raw() as i64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TileCoord {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ChunkCoord {
    pub x: i32,
    pub y: i32,
}

impl TileCoord {
    pub fn split(self) -> (ChunkCoord, [u8; 2]) {
        let chunk = ChunkCoord {
            x: self.x.div_euclid(CHUNK_WIDTH),
            y: self.y.div_euclid(CHUNK_WIDTH),
        };
        let local = [self.x, self.y].map(|v| v.rem_euclid(CHUNK_WIDTH) as u8);
        (chunk, local)
    }

    /// The tile holding `pos`, or `None` when its tile coordinates do not fit in `i32`
    /// (positions over two billion tiles from the origin).
    pub fn from_world_pos(pos: WorldPos) -> Option<Self> {
        let [x, y] = raw_pos(pos).map(|v| v.div_euclid(UNIT));
        Some(Self {
            x: x.try_into().ok()?,
            y: y.try_into().ok()?,
        })
    }

    /// The tile holding `pos`, clamping coordinates that do not fit in `i32` to its range.
    /// It equals `from_world_pos` wherever that returns `Some`.
    pub fn from_world_pos_saturating(pos: WorldPos) -> Self {
        let [x, y] = raw_pos(pos).map(|v| {
            v.div_euclid(UNIT)
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        });
        Self { x, y }
    }

    /// Steps between `self` and `other` moving only along the axes (saturating).
    pub fn manhattan(self, other: Self) -> u32 {
        self.x
            .abs_diff(other.x)
            .saturating_add(self.y.abs_diff(other.y))
    }

    /// Steps between `self` and `other` when diagonal steps are allowed.
    pub fn chebyshev(self, other: Self) -> u32 {
        self.x.abs_diff(other.x).max(self.y.abs_diff(other.y))
    }

    pub fn center(self) -> WorldPos {
        world_pos([self.x, self.y].map(|v| i64::from(v) * UNIT + UNIT / 2))
    }
}

impl ChunkCoord {
    pub(crate) fn is_valid(self) -> bool {
        [self.x, self.y]
            .into_iter()
            .all(|v| (MIN_CHUNK..=MAX_CHUNK).contains(&v))
    }

    pub(crate) fn nearby(self, radius: u8) -> impl Iterator<Item = Self> {
        let radius = i32::from(radius);
        let span = move |v: i32| (v - radius).max(MIN_CHUNK)..=(v + radius).min(MAX_CHUNK);
        span(self.x).flat_map(move |x| span(self.y).map(move |y| Self { x, y }))
    }
}

pub(crate) fn raw_pos(pos: WorldPos) -> [i64; 2] {
    std::array::from_fn(|axis| {
        i64::from(pos.chunk[axis]) * POS_CHUNK + i64::from(pos.local[axis].raw())
    })
}

pub(crate) fn world_pos(raw: [i64; 2]) -> WorldPos {
    WorldPos {
        chunk: raw.map(|v| v.div_euclid(POS_CHUNK) as i32),
        local: raw.map(|v| Fx(v.rem_euclid(POS_CHUNK) as i32)),
    }
}

/// `x` then `y`.
impl game::HashState for TileCoord {
    fn hash(&self, h: &mut game::StateHasher) {
        h.write_i32(self.x);
        h.write_i32(self.y);
    }
}
