//! Inbound acknowledgement processing, out-of-order buffering, and message reassembly (rule 27).

use crate::reliable::{MAX_IN_FLIGHT_BYTES, MAX_MESSAGE_BYTES, ReliableChannel, ReliableError};
use crate::wire::{MAX_SEGMENT_PAYLOAD, SEG_FIRST, SEG_LAST, SegmentDatagram};

const MAX_OO_WINDOW: u32 = 512;
const MAX_OO_BYTES: usize = MAX_IN_FLIGHT_BYTES * 4;

impl ReliableChannel {
    fn validate_next_framing(&self, flags: u8, payload_len: usize) -> Option<&'static str> {
        let is_first = (flags & SEG_FIRST) != 0;
        if is_first && self.reassembling {
            Some("SEG_FIRST mid-message")
        } else if !is_first && !self.reassembling {
            Some("continuation without SEG_FIRST")
        } else if self.reassembly.len().saturating_add(payload_len) > MAX_MESSAGE_BYTES {
            Some("reassembled message exceeds 8 MiB")
        } else {
            None
        }
    }

    /// Processes an incoming [`SegmentDatagram`], advancing cumulative acks and pushing any complete
    /// messages in order into `delivered`. Rejects malformed framing without acknowledging the bad
    /// segment, dropping outbound in-flight state, or losing prior reassembly / delivered messages.
    pub fn receive(
        &mut self,
        seg: SegmentDatagram,
        now_ms: u64,
        delivered: &mut Vec<Vec<u8>>,
    ) -> Result<(), ReliableError> {
        if (seg.frag_flags & !(SEG_FIRST | SEG_LAST)) != 0 {
            return Err(ReliableError::BadFraming("unknown segment frag_flags"));
        }
        if seg.payload.len() > MAX_SEGMENT_PAYLOAD {
            return Err(ReliableError::BadFraming(
                "segment payload exceeds MAX_SEGMENT_PAYLOAD",
            ));
        }
        if seg.seq == 0 && (seg.frag_flags != 0 || !seg.payload.is_empty()) {
            return Err(ReliableError::BadFraming(
                "ACK-only segment must have zero flags and empty payload",
            ));
        }
        if self.recv_ack.checked_add(1) == Some(seg.seq)
            && let Some(reason) = self.validate_next_framing(seg.frag_flags, seg.payload.len())
        {
            return Err(ReliableError::BadFraming(reason));
        }
        let mut acked_any = false;
        while let Some(front) = self.in_flight.front() {
            if front.seq <= seg.ack {
                let done = self.in_flight.pop_front().expect("checked non-empty");
                self.in_flight_bytes = self.in_flight_bytes.saturating_sub(done.payload.len());
                acked_any = true;
            } else {
                break;
            }
        }
        if acked_any {
            self.last_ack_ms = Some(self.last_ack_ms.map_or(now_ms, |prev| prev.max(now_ms)));
        }
        if seg.seq == 0 {
            return Ok(());
        }
        if seg.seq <= self.recv_ack || self.recv_oo.contains_key(&seg.seq) {
            self.ack_dirty = true;
            return Ok(());
        }
        if seg.seq.saturating_sub(self.recv_ack) > MAX_OO_WINDOW
            || self.recv_oo_bytes.saturating_add(seg.payload.len()) > MAX_OO_BYTES
        {
            self.ack_dirty = true;
            return Ok(());
        }
        let inserted_seq = seg.seq;
        self.recv_oo_bytes = self.recv_oo_bytes.saturating_add(seg.payload.len());
        self.recv_oo.insert(seg.seq, (seg.frag_flags, seg.payload));
        let mut accepted_any = seg.seq != self.recv_ack.wrapping_add(1);

        while let Some(next_seq) = self.recv_ack.checked_add(1) {
            let Some(&(flags, ref payload)) = self.recv_oo.get(&next_seq) else {
                break;
            };
            if let Some(reason) = self.validate_next_framing(flags, payload.len()) {
                if let Some((_, dropped)) = self.recv_oo.remove(&next_seq) {
                    self.recv_oo_bytes = self.recv_oo_bytes.saturating_sub(dropped.len());
                }
                if accepted_any || next_seq != inserted_seq {
                    self.ack_dirty = true;
                }
                return Err(ReliableError::BadFraming(reason));
            }
            let is_first = (flags & SEG_FIRST) != 0;
            let is_last = (flags & SEG_LAST) != 0;
            let (_, payload) = self.recv_oo.remove(&next_seq).expect("checked present");
            self.recv_ack = next_seq;
            self.recv_oo_bytes = self.recv_oo_bytes.saturating_sub(payload.len());
            accepted_any = true;
            if is_first {
                self.reassembling = true;
                self.reassembly.clear();
            }
            self.reassembly.extend_from_slice(&payload);
            if is_last {
                self.reassembling = false;
                delivered.push(std::mem::take(&mut self.reassembly));
            }
        }
        if accepted_any {
            self.ack_dirty = true;
        }
        Ok(())
    }
}
