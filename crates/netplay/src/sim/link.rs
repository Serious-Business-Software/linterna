//! Directed link impairment model, scripted events, schedule record, and seeded xorshift64 RNG (rule 51).

use crate::PeerId;
use crate::wire::MAX_DATAGRAM;

/// Extra delay applied to reordered datagrams so following packets (including at 60 Hz / 16,667 us cadence)
/// overtake them deterministically.
pub(crate) const REORDER_DELAY_US: u64 = 25_000;
/// Delay offset applied to duplicate copies so they arrive just after the original.
pub(crate) const DUPLICATE_OFFSET_US: u64 = 100;

/// Deterministic xorshift64* generator (no OS randomness, no floats).
#[derive(Clone, Debug)]
pub(crate) struct SimRng {
    state: u64,
}

impl SimRng {
    pub(crate) fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    pub(crate) fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub(crate) fn hit_per_mille(&mut self, per_mille: u16) -> bool {
        per_mille >= 1000 || (per_mille > 0 && (self.next_u64() % 1000) < u64::from(per_mille))
    }
}

/// Per-directed-link impairment parameters (rule 51, integer-only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkModel {
    pub latency_ms: u32,
    pub jitter_ms: u32,
    pub loss_per_mille: u16,
    pub duplicate_per_mille: u16,
    pub reorder_per_mille: u16,
    /// Serialization cap in bytes per millisecond; `0` means unlimited.
    pub bandwidth_bytes_per_ms: u32,
    /// Maximum datagram size accepted on this link (default [`MAX_DATAGRAM`]).
    pub mtu: usize,
}

impl Default for LinkModel {
    fn default() -> Self {
        Self {
            latency_ms: 0,
            jitter_ms: 0,
            loss_per_mille: 0,
            duplicate_per_mille: 0,
            reorder_per_mille: 0,
            bandwidth_bytes_per_ms: 0,
            mtu: MAX_DATAGRAM,
        }
    }
}

/// Scripted network impairment event scheduled on a simulated network (rule 51).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SimEvent {
    /// Drops all datagrams from `from` to `to` sent during `[start_us, end_us)`.
    LinkDown {
        from: PeerId,
        to: PeerId,
        start_us: u64,
        end_us: u64,
    },
    /// Marks `peer` frozen (as if backgrounded) during `[start_us, end_us)`.
    FreezePeer {
        peer: PeerId,
        start_us: u64,
        end_us: u64,
    },
    /// Drops all datagrams crossing between `side_a` and `side_b` during `[start_us, end_us)`.
    Partition {
        side_a: Vec<PeerId>,
        side_b: Vec<PeerId>,
        start_us: u64,
        end_us: u64,
    },
}

/// One scheduled delivery recorded by the network simulator for reproducibility checks (test 16).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScheduleEntry {
    pub from: PeerId,
    pub to: PeerId,
    pub send_us: u64,
    pub deliver_us: u64,
    pub len: usize,
}

/// Deterministic FNV-1a 64 digest over a delivery schedule (test 16).
pub fn schedule_digest(entries: &[ScheduleEntry]) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01B3);
        }
    };
    for e in entries {
        mix(&e.from.0.to_le_bytes());
        mix(&e.to.0.to_le_bytes());
        mix(&e.send_us.to_le_bytes());
        mix(&e.deliver_us.to_le_bytes());
        mix(&(e.len as u64).to_le_bytes());
    }
    h
}
