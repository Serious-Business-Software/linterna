//! Match peer identifiers, slot ownership and per-tick presence history (rollback netcode rules 13 to 16).

use crate::NetError;
use serde::{Deserialize, Deserializer, Serialize};

/// Maximum presence changes stored per slot in a [`Roster`] (rule 36 allocation bound).
pub const MAX_ROSTER_CHANGES_PER_SLOT: usize = 1024;

/// A peer's room-scoped identifier, assigned by the lobby and never reused within a match. Values `0xFFFD..=0xFFFF`
/// are reserved for relay groups (rule 31).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PeerId(pub u16);

impl PeerId {
    /// Whether this id lies in `0xFFFD..=0xFFFF`, reserved for relay groups (rule 31).
    pub const fn is_reserved(self) -> bool {
        self.0 >= 0xFFFD
    }
}

/// Who owns which slot. Fixed at the start and changed only at agreed ticks (rules 14 to 16).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawRoster")]
pub struct Roster {
    /// Current owner of each player slot `0..4`.
    pub slots: [Option<PeerId>; 4],
    /// Per slot, its presence changes in tick order: `(tick, true)` for a start or join, `(tick, false)` for a drop.
    pub changes: [Vec<(u32, bool)>; 4],
    /// Roster epoch, incremented on every agreed roster change (rule 16a).
    pub epoch: u32,
    /// The match host, the only member that decides roster changes (rule 15).
    pub host: PeerId,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRoster {
    slots: [Option<PeerId>; 4],
    #[serde(deserialize_with = "de_changes")]
    changes: [Vec<(u32, bool)>; 4],
    epoch: u32,
    host: PeerId,
}

fn de_changes<'de, D: Deserializer<'de>>(d: D) -> Result<[Vec<(u32, bool)>; 4], D::Error> {
    struct SlotLog(Vec<(u32, bool)>);
    impl<'de> Deserialize<'de> for SlotLog {
        fn deserialize<D2: Deserializer<'de>>(d2: D2) -> Result<Self, D2::Error> {
            struct V;
            impl<'de> serde::de::Visitor<'de> for V {
                type Value = Vec<(u32, bool)>;
                fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    write!(f, "at most {MAX_ROSTER_CHANGES_PER_SLOT} presence changes")
                }
                fn visit_seq<A: serde::de::SeqAccess<'de>>(
                    self,
                    mut seq: A,
                ) -> Result<Self::Value, A::Error> {
                    let cap = seq
                        .size_hint()
                        .unwrap_or(0)
                        .min(MAX_ROSTER_CHANGES_PER_SLOT);
                    let mut out = Vec::with_capacity(cap);
                    while let Some(item) = seq.next_element()? {
                        if out.len() >= MAX_ROSTER_CHANGES_PER_SLOT {
                            return Err(serde::de::Error::custom("netplay_cap_exceeded"));
                        }
                        out.push(item);
                    }
                    Ok(out)
                }
            }
            d2.deserialize_seq(V).map(SlotLog)
        }
    }
    let [a, b, c, e] = <[SlotLog; 4]>::deserialize(d)?;
    Ok([a.0, b.0, c.0, e.0])
}

impl TryFrom<RawRoster> for Roster {
    type Error = NetError;

    fn try_from(raw: RawRoster) -> Result<Self, Self::Error> {
        let roster = Roster {
            slots: raw.slots,
            changes: raw.changes,
            epoch: raw.epoch,
            host: raw.host,
        };
        roster.validate()?;
        Ok(roster)
    }
}

impl Roster {
    /// Builds the match-start roster (tick 0, epoch 0), assigning slots in member order, lowest free slot first
    /// (rule 13). Refuses reserved or duplicate peers, empty or >4-slot rosters, or a host without a slot.
    pub fn start(host: PeerId, members: &[(PeerId, u8)]) -> Result<Roster, NetError> {
        if host.is_reserved() {
            return Err(NetError::ReservedPeerId { peer: host });
        }
        let mut total = 0usize;
        for (i, &(peer, count)) in members.iter().enumerate() {
            if peer.is_reserved() {
                return Err(NetError::ReservedPeerId { peer });
            }
            if members[..i].iter().any(|&(other, _)| other == peer) {
                return Err(NetError::DuplicatePeer { peer });
            }
            total = total.saturating_add(usize::from(count));
        }
        if total == 0 {
            return Err(NetError::EmptyRoster);
        }
        if total > 4 {
            return Err(NetError::TooManySlots { requested: total });
        }

        let mut slots = [None; 4];
        let mut changes: [Vec<(u32, bool)>; 4] = Default::default();
        let mut next = 0usize;
        for &(peer, count) in members {
            for _ in 0..count {
                slots[next] = Some(peer);
                changes[next].push((0, true));
                next += 1;
            }
        }
        let roster = Roster {
            slots,
            changes,
            epoch: 0,
            host,
        };
        roster.validate()?;
        Ok(roster)
    }

    /// Verifies that the roster satisfies rules 13 to 15 and 31: no reserved `PeerId`s, non-empty slots with
    /// `host` owning at least one slot, every owned slot having presence history, no unowned slot left present, and strictly increasing ticks in
    /// every slot's presence log.
    pub fn validate(&self) -> Result<(), NetError> {
        if self.host.is_reserved() {
            return Err(NetError::ReservedPeerId { peer: self.host });
        }
        for (slot, owner) in self.slots.iter().enumerate() {
            if let Some(peer) = *owner {
                if peer.is_reserved() {
                    return Err(NetError::ReservedPeerId { peer });
                }
                if self.changes[slot].is_empty() {
                    return Err(NetError::MissingPresence { slot });
                }
            }
        }
        if self.slots.iter().all(Option::is_none) {
            return Err(NetError::EmptyRoster);
        }
        if !self.slots.contains(&Some(self.host)) {
            return Err(NetError::HostHasNoSlot { host: self.host });
        }
        for (slot, log) in self.changes.iter().enumerate() {
            if log.len() > MAX_ROSTER_CHANGES_PER_SLOT {
                return Err(NetError::Config(format!(
                    "slot {slot} presence history exceeds {MAX_ROSTER_CHANGES_PER_SLOT}"
                )));
            }
            if self.slots[slot].is_none() && log.last().is_some_and(|&(_, on)| on) {
                return Err(NetError::UnownedPresent { slot });
            }
        }
        for (slot, log) in self.changes.iter().enumerate() {
            for pair in log.windows(2) {
                if pair[1].0 < pair[0].0 {
                    return Err(NetError::OutOfOrderChange {
                        slot,
                        tick: pair[1].0,
                        latest: pair[0].0,
                    });
                }
                if pair[1].0 == pair[0].0 {
                    return Err(NetError::DuplicateChangeTick {
                        slot,
                        tick: pair[1].0,
                    });
                }
            }
        }
        Ok(())
    }

    /// Presence bitmask for `tick` (rule 14): bit `s` is set when slot `s`'s latest change at or before `tick` is
    /// `true`, and clear when there is no change at or before `tick`.
    pub fn present_at(&self, tick: u32) -> u8 {
        let mut mask = 0u8;
        for (slot, log) in self.changes.iter().enumerate() {
            let present = log
                .iter()
                .rev()
                .find(|&&(at, _)| at <= tick)
                .is_some_and(|&(_, on)| on);
            if present {
                mask |= 1 << slot;
            }
        }
        mask
    }

    /// Records a presence change for `slot` at `tick` in tick order (rule 14). A change at the same tick as the
    /// latest recorded change replaces it; an earlier tick is rejected.
    pub fn set_present(&mut self, slot: usize, tick: u32, present: bool) -> Result<(), NetError> {
        let log = self
            .changes
            .get_mut(slot)
            .ok_or(NetError::InvalidSlot { slot })?;
        if present && self.slots[slot].is_none() {
            return Err(NetError::UnownedPresent { slot });
        }
        if let Some(last) = log.last_mut() {
            if tick < last.0 {
                return Err(NetError::OutOfOrderChange {
                    slot,
                    tick,
                    latest: last.0,
                });
            }
            if tick == last.0 {
                last.1 = present;
                return Ok(());
            }
        }
        log.push((tick, present));
        Ok(())
    }

    /// Four-bit mask of slots currently owned by `peer`.
    pub fn owned_mask(&self, peer: PeerId) -> u8 {
        let mut mask = 0u8;
        for (slot, owner) in self.slots.iter().enumerate() {
            if *owner == Some(peer) {
                mask |= 1 << slot;
            }
        }
        mask
    }
}
