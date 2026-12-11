//! Residency around focus points (shapes and maps contract, fixed rule 10): which tile chunks are
//! loaded, with hysteresis between each focus's `load` and `keep` radii. A plan is a pure function
//! of the committed resident set and the given focuses; `commit` is the only mutation.

use crate::shapes::ChunkBounds;
pub use crate::vault::ChunkVault;
use crate::{ChunkCoord, TileCoord};
use fixed::{Fx, WorldPos};
use game::{HashState, StateHasher};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The largest `keep` radius, in tile chunks.
pub const MAX_RADIUS: u8 = 32;

/// A game-chosen name for one focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FocusId(pub u32);

/// A point chunks load around: Chebyshev radii in tile chunks, `load <= keep <= 32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Focus {
    pub at: WorldPos,
    pub load: u8,
    pub keep: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamConfig {
    pub max_focuses: u8,
    pub max_resident: u32,
    pub min_load: u8,
    pub bounds: Option<ChunkBounds>,
}

/// A computed change of residency, ready to commit. `unloaded` and `loaded` ascend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamPlan {
    pub focuses: BTreeMap<FocusId, Focus>,
    pub resident: BTreeSet<ChunkCoord>,
    pub unloaded: Vec<ChunkCoord>,
    pub loaded: Vec<ChunkCoord>,
    pub from_revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamError {
    InvalidFocus(FocusId),
    TooManyFocuses,
    LoadTooSmall(FocusId),
    TooManyResident { worst: u64, max: u32 },
    OutsideBounds(FocusId),
    InvalidConfig,
    StalePlan,
}

impl std::fmt::Display for StreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for StreamError {}

/// The committed focuses and resident chunks. Equality, saves and the hash cover the config,
/// focuses and resident set; `revision` only guards against stale plans.
#[derive(Clone, Debug)]
pub struct Residency {
    config: StreamConfig,
    focuses: BTreeMap<FocusId, Focus>,
    resident: BTreeSet<ChunkCoord>,
    revision: u64,
}

impl PartialEq for Residency {
    fn eq(&self, other: &Self) -> bool {
        (self.config, &self.focuses, &self.resident)
            == (other.config, &other.focuses, &other.resident)
    }
}

impl Eq for Residency {}

fn cheb(a: ChunkCoord, b: ChunkCoord) -> u32 {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))
}

/// The tile chunk holding a rebased position, or `None` off the world grid.
fn focus_chunk(at: WorldPos) -> Option<ChunkCoord> {
    (at.rebase() == at).then_some(())?;
    Some(TileCoord::from_world_pos(at)?.split().0)
}

fn valid_bounds(bounds: ChunkBounds) -> bool {
    bounds.min.is_valid()
        && bounds.end.is_valid()
        && bounds.min.x < bounds.end.x
        && bounds.min.y < bounds.end.y
}

impl Residency {
    pub fn new(config: StreamConfig) -> Result<Residency, StreamError> {
        let bad = config.max_focuses == 0
            || config.max_resident == 0
            || config.min_load > MAX_RADIUS
            || config.bounds.is_some_and(|b| !valid_bounds(b));
        if bad {
            return Err(StreamError::InvalidConfig);
        }
        Ok(Residency {
            config,
            focuses: BTreeMap::new(),
            resident: BTreeSet::new(),
            revision: 0,
        })
    }

    /// Checks every focus and returns each one's chunk.
    fn centers(
        &self,
        focuses: &BTreeMap<FocusId, Focus>,
    ) -> Result<Vec<(ChunkCoord, Focus)>, StreamError> {
        if focuses.len() > usize::from(self.config.max_focuses) {
            return Err(StreamError::TooManyFocuses);
        }
        let mut centers = Vec::with_capacity(focuses.len());
        let mut worst = 0u64;
        for (&id, &focus) in focuses {
            let center = focus_chunk(focus.at).ok_or(StreamError::InvalidFocus(id))?;
            if focus.load > focus.keep || focus.keep > MAX_RADIUS {
                return Err(StreamError::InvalidFocus(id));
            }
            if focus.load < self.config.min_load {
                return Err(StreamError::LoadTooSmall(id));
            }
            let r = i32::from(focus.keep);
            let corner = |d: i32| {
                let (x, y) = (center.x.checked_add(d)?, center.y.checked_add(d)?);
                Some(ChunkCoord { x, y }).filter(|c| c.is_valid())
            };
            let (Some(lo), Some(hi)) = (corner(-r), corner(r)) else {
                return Err(StreamError::InvalidFocus(id));
            };
            let within = |b: ChunkBounds| {
                lo.x >= b.min.x && lo.y >= b.min.y && hi.x < b.end.x && hi.y < b.end.y
            };
            if !self.config.bounds.is_none_or(within) {
                return Err(StreamError::OutsideBounds(id));
            }
            worst += (2 * u64::from(focus.keep) + 1).pow(2);
            centers.push((center, focus));
        }
        if worst > u64::from(self.config.max_resident) {
            let max = self.config.max_resident;
            return Err(StreamError::TooManyResident { worst, max });
        }
        Ok(centers)
    }

    /// `resident' = want ∪ (resident ∩ keep)` for the given focuses (fixed rule 10). Pure.
    pub fn plan(&self, focuses: &BTreeMap<FocusId, Focus>) -> Result<StreamPlan, StreamError> {
        let centers = self.centers(focuses)?;
        let kept = |chunk: &ChunkCoord| {
            (centers.iter()).any(|(c, f)| cheb(*chunk, *c) <= u32::from(f.keep))
        };
        let mut resident: BTreeSet<ChunkCoord> =
            self.resident.iter().copied().filter(kept).collect();
        for (center, focus) in &centers {
            resident.extend(center.nearby(focus.load));
        }
        Ok(StreamPlan {
            focuses: focuses.clone(),
            unloaded: self.resident.difference(&resident).copied().collect(),
            loaded: resident.difference(&self.resident).copied().collect(),
            resident,
            from_revision: self.revision,
        })
    }

    /// Applies a plan made from the current revision; anything else is `StalePlan`.
    pub fn commit(&mut self, plan: StreamPlan) -> Result<(), StreamError> {
        if plan.from_revision != self.revision || self.plan(&plan.focuses)? != plan {
            return Err(StreamError::StalePlan);
        }
        self.focuses = plan.focuses;
        self.resident = plan.resident;
        self.revision += 1;
        Ok(())
    }

    pub fn focuses(&self) -> &BTreeMap<FocusId, Focus> {
        &self.focuses
    }

    pub fn is_resident(&self, chunk: ChunkCoord) -> bool {
        self.resident.contains(&chunk)
    }

    /// Resident chunks, ascending.
    pub fn resident(&self) -> impl Iterator<Item = ChunkCoord> + '_ {
        self.resident.iter().copied()
    }

    /// Chunks within `load + ring` of a committed focus that are not resident, nearest first, then
    /// by coordinate. A host hint only: the simulation never sees it.
    pub fn prefetch(&self, ring: u8) -> Vec<ChunkCoord> {
        let mut near: BTreeMap<ChunkCoord, u32> = BTreeMap::new();
        for focus in self.focuses.values() {
            let Some(center) = focus_chunk(focus.at) else {
                continue;
            };
            for chunk in center.nearby(focus.load.saturating_add(ring)) {
                let inside = self.config.bounds.is_none_or(|b| {
                    (b.min.x..b.end.x).contains(&chunk.x) && (b.min.y..b.end.y).contains(&chunk.y)
                });
                if inside && !self.resident.contains(&chunk) {
                    let d = cheb(chunk, center);
                    near.entry(chunk)
                        .and_modify(|e| *e = (*e).min(d))
                        .or_insert(d);
                }
            }
        }
        let mut list: Vec<(u32, ChunkCoord)> = near.into_iter().map(|(c, d)| (d, c)).collect();
        list.sort_unstable();
        list.into_iter().map(|(_, c)| c).collect()
    }
}

/// The `STR1` tag, the config, the focuses and the resident set.
impl HashState for Residency {
    fn hash(&self, h: &mut StateHasher) {
        h.write_u32(u32::from_le_bytes(*b"STR1"));
        let c = &self.config;
        h.write(&(c.max_focuses, c.max_resident, c.min_load));
        let bounds = c.bounds.map(|b| [b.min.x, b.min.y, b.end.x, b.end.y]);
        h.write(&bounds);
        h.write(&self.focuses.len());
        for (id, focus) in &self.focuses {
            h.write(&(id.0, focus.at, focus.load, focus.keep));
        }
        h.write(&self.resident.len());
        for chunk in &self.resident {
            h.write(&(chunk.x, chunk.y));
        }
    }
}

type RawPos = [[i32; 2]; 2];

#[derive(Serialize, Deserialize)]
struct ResidencyRepr {
    config: StreamConfig,
    focuses: Vec<(FocusId, RawPos, u8, u8)>,
    resident: Vec<ChunkCoord>,
}

impl Serialize for Residency {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let focuses = (self.focuses.iter())
            .map(|(&id, f)| (id, [f.at.chunk, f.at.local.map(Fx::raw)], f.load, f.keep))
            .collect();
        let resident = self.resident.iter().copied().collect();
        let config = self.config;
        ResidencyRepr {
            config,
            focuses,
            resident,
        }
        .serialize(serializer)
    }
}

/// Loading checks the config and focuses as `plan` does and requires the resident set to be one
/// a committed plan can leave: unchanged by planning again with the same focuses.
impl<'de> Deserialize<'de> for Residency {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Residency, D::Error> {
        let repr = ResidencyRepr::deserialize(deserializer)?;
        let invalid = |e: StreamError| serde::de::Error::custom(e);
        let mut residency = Residency::new(repr.config).map_err(invalid)?;
        let mut focuses = BTreeMap::new();
        for (id, [chunk, local], load, keep) in repr.focuses {
            let at = WorldPos {
                chunk,
                local: local.map(Fx),
            };
            if focuses.insert(id, Focus { at, load, keep }).is_some() {
                return Err(invalid(StreamError::InvalidFocus(id)));
            }
        }
        let count = repr.resident.len();
        residency.resident = repr.resident.into_iter().collect();
        let plan = residency.plan(&focuses).map_err(invalid)?;
        if residency.resident.len() != count || !plan.loaded.is_empty() || !plan.unloaded.is_empty()
        {
            return Err(invalid(StreamError::InvalidConfig));
        }
        residency.focuses = focuses;
        Ok(residency)
    }
}
