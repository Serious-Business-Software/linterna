//! Per-link reliable ordered channel over datagram segments (rollback netcode rules 15, 17, 27, 46).

mod recv;

use crate::wire::{MAX_SEGMENT_PAYLOAD, SEG_FIRST, SEG_LAST, SegmentDatagram};
use std::collections::{BTreeMap, VecDeque};

/// Maximum unacknowledged bytes in flight on one link (rule 27: 64 KiB).
pub const MAX_IN_FLIGHT_BYTES: usize = 64 * 1024;
/// Maximum size of one reliable message (rule 27: 8 MiB).
pub const MAX_MESSAGE_BYTES: usize = 8 * 1024 * 1024;
/// Maximum reliable segments emitted per second per destination (rule 17).
pub const MAX_SEGMENTS_PER_SEC: usize = 60;
/// Minimum retransmission timeout in milliseconds (rule 27).
pub const MIN_RTO_MS: u64 = 50;
/// Maximum backoff retransmission timeout in milliseconds (rule 27).
pub const MAX_RTO_MS: u64 = 1000;
/// Default silence threshold in milliseconds (rules 15, 27).
pub const DEFAULT_DROP_AFTER_MS: u64 = 5000;

const MAX_IN_FLIGHT_SEGS: usize = 256;

/// Errors returned by [`ReliableChannel`].
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum ReliableError {
    #[error("reliable message length {len} exceeds maximum {max} bytes")]
    MessageTooLarge { len: usize, max: usize },
    #[error("reliable sequence space exhausted")]
    SequenceExhausted,
    #[error("invalid reliable message framing: {0}")]
    BadFraming(&'static str),
}

struct PendingSeg {
    seq: u32,
    frag_flags: u8,
    payload: Vec<u8>,
}

pub(crate) struct InFlightSeg {
    pub(crate) seq: u32,
    frag_flags: u8,
    pub(crate) payload: Vec<u8>,
    first_sent_ms: u64,
    next_retry_ms: u64,
    rto_ms: u64,
}

/// Ordered, fragmented, retransmitting reliable byte-message channel for one link (rule 27).
pub struct ReliableChannel {
    next_send_seq: u32,
    pending: VecDeque<PendingSeg>,
    pub(crate) in_flight: VecDeque<InFlightSeg>,
    pub(crate) in_flight_bytes: usize,
    pub(crate) last_ack_ms: Option<u64>,
    sent_times: VecDeque<u64>,
    pub(crate) recv_ack: u32,
    pub(crate) ack_dirty: bool,
    pub(crate) recv_oo: BTreeMap<u32, (u8, Vec<u8>)>,
    pub(crate) recv_oo_bytes: usize,
    pub(crate) reassembling: bool,
    pub(crate) reassembly: Vec<u8>,
}

impl Default for ReliableChannel {
    fn default() -> Self {
        Self::new()
    }
}

impl ReliableChannel {
    /// Creates an empty reliable channel starting at sequence 1.
    pub fn new() -> Self {
        Self {
            next_send_seq: 1,
            pending: VecDeque::new(),
            in_flight: VecDeque::new(),
            in_flight_bytes: 0,
            last_ack_ms: None,
            sent_times: VecDeque::new(),
            recv_ack: 0,
            ack_dirty: false,
            recv_oo: BTreeMap::new(),
            recv_oo_bytes: 0,
            reassembling: false,
            reassembly: Vec::new(),
        }
    }

    /// Enqueues an opaque byte message (at most 8 MiB), fragmenting it into datagram-sized segments.
    pub fn send(&mut self, msg: Vec<u8>) -> Result<(), ReliableError> {
        if msg.len() > MAX_MESSAGE_BYTES {
            return Err(ReliableError::MessageTooLarge {
                len: msg.len(),
                max: MAX_MESSAGE_BYTES,
            });
        }
        let chunk_count = msg.len().div_ceil(MAX_SEGMENT_PAYLOAD).max(1);
        self.next_send_seq
            .checked_add(chunk_count as u32)
            .ok_or(ReliableError::SequenceExhausted)?;
        if msg.is_empty() {
            let seq = self.next_send_seq;
            self.next_send_seq += 1;
            self.pending.push_back(PendingSeg {
                seq,
                frag_flags: SEG_FIRST | SEG_LAST,
                payload: Vec::new(),
            });
            return Ok(());
        }
        let mut iter = msg.chunks(MAX_SEGMENT_PAYLOAD).enumerate().peekable();
        while let Some((idx, chunk)) = iter.next() {
            let seq = self.next_send_seq;
            self.next_send_seq += 1;
            let mut flags = 0u8;
            if idx == 0 {
                flags |= SEG_FIRST;
            }
            if iter.peek().is_none() {
                flags |= SEG_LAST;
            }
            self.pending.push_back(PendingSeg {
                seq,
                frag_flags: flags,
                payload: chunk.to_vec(),
            });
        }
        Ok(())
    }

    /// Emits due retransmissions, new in-flight segments (within 64 KiB in flight), or a pure ACK,
    /// respecting the 60 segments/second sliding-window cap (rules 17, 27).
    pub fn poll_outgoing(&mut self, now_ms: u64, rtt_ms: u64, out: &mut Vec<SegmentDatagram>) {
        self.poll_outgoing_capped(now_ms, rtt_ms, usize::MAX, out);
    }

    /// Like [`Self::poll_outgoing`], emitting at most `max_segments` segments so callers with a
    /// tighter outer sending budget never drop segments or clear `ack_dirty` locally (rules 17, 27).
    pub fn poll_outgoing_capped(
        &mut self,
        now_ms: u64,
        rtt_ms: u64,
        max_segments: usize,
        out: &mut Vec<SegmentDatagram>,
    ) {
        while self
            .sent_times
            .front()
            .is_some_and(|&t| now_ms.saturating_sub(t) >= 1000)
        {
            self.sent_times.pop_front();
        }
        let mut emitted = 0usize;
        for seg in &mut self.in_flight {
            if emitted >= max_segments || self.sent_times.len() >= MAX_SEGMENTS_PER_SEC {
                return;
            }
            if now_ms >= seg.next_retry_ms {
                seg.rto_ms = seg.rto_ms.saturating_mul(2).min(MAX_RTO_MS);
                seg.next_retry_ms = now_ms.saturating_add(seg.rto_ms);
                self.sent_times.push_back(now_ms);
                self.ack_dirty = false;
                emitted += 1;
                out.push(SegmentDatagram {
                    seq: seg.seq,
                    ack: self.recv_ack,
                    frag_flags: seg.frag_flags,
                    payload: seg.payload.clone(),
                });
            }
        }
        let init_rto = rtt_ms.saturating_mul(2).clamp(MIN_RTO_MS, MAX_RTO_MS);
        while emitted < max_segments
            && self.sent_times.len() < MAX_SEGMENTS_PER_SEC
            && self.in_flight.len() < MAX_IN_FLIGHT_SEGS
        {
            let Some(next) = self.pending.front() else {
                break;
            };
            if !self.in_flight.is_empty()
                && self.in_flight_bytes.saturating_add(next.payload.len()) > MAX_IN_FLIGHT_BYTES
            {
                break;
            }
            let seg = self.pending.pop_front().expect("checked non-empty");
            self.in_flight_bytes = self.in_flight_bytes.saturating_add(seg.payload.len());
            self.sent_times.push_back(now_ms);
            self.ack_dirty = false;
            emitted += 1;
            out.push(SegmentDatagram {
                seq: seg.seq,
                ack: self.recv_ack,
                frag_flags: seg.frag_flags,
                payload: seg.payload.clone(),
            });
            self.in_flight.push_back(InFlightSeg {
                seq: seg.seq,
                frag_flags: seg.frag_flags,
                payload: seg.payload,
                first_sent_ms: now_ms,
                next_retry_ms: now_ms.saturating_add(init_rto),
                rto_ms: init_rto,
            });
        }
        if self.ack_dirty && emitted < max_segments && self.sent_times.len() < MAX_SEGMENTS_PER_SEC
        {
            self.sent_times.push_back(now_ms);
            self.ack_dirty = false;
            out.push(SegmentDatagram {
                seq: 0,
                ack: self.recv_ack,
                frag_flags: 0,
                payload: Vec::new(),
            });
        }
    }

    /// True when unacknowledged data has made no delivery progress (measured from the later of
    /// the oldest unacked segment's first send and the last advancing cumulative ack) for at least
    /// `drop_after_ms` (rules 15, 27).
    pub fn is_silent(&self, now_ms: u64, drop_after_ms: u64) -> bool {
        self.in_flight.front().is_some_and(|seg| {
            let since = self
                .last_ack_ms
                .map_or(seg.first_sent_ms, |ack_ms| seg.first_sent_ms.max(ack_ms));
            now_ms.saturating_sub(since) >= drop_after_ms
        })
    }

    /// Resets unacknowledged delivery timers to `now_ms` after resuming from suspension (rule 46).
    pub fn reset_delivery_timers(&mut self, now_ms: u64) {
        self.last_ack_ms = Some(self.last_ack_ms.map_or(now_ms, |prev| prev.max(now_ms)));
        for seg in &mut self.in_flight {
            seg.first_sent_ms = now_ms;
            seg.next_retry_ms = now_ms.saturating_add(seg.rto_ms);
        }
    }

    /// Current unacknowledged payload bytes in flight.
    pub fn in_flight_bytes(&self) -> usize {
        self.in_flight_bytes
    }

    /// Segments queued but not yet promoted to in-flight.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Highest contiguous segment sequence number received from the peer.
    pub fn recv_ack(&self) -> u32 {
        self.recv_ack
    }
}
