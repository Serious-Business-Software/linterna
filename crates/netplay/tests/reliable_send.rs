//! RN-10a-2: ReliableChannel outbound fragmentation, 64 KiB window, 60 seg/s rate limit, backoff, and silence (rules 15, 17, 27, 46).

use netplay::reliable::{
    DEFAULT_DROP_AFTER_MS, MAX_IN_FLIGHT_BYTES, MAX_MESSAGE_BYTES, MAX_SEGMENTS_PER_SEC,
    MIN_RTO_MS, ReliableChannel, ReliableError,
};
use netplay::wire::{MAX_SEGMENT_PAYLOAD, SEG_FIRST, SEG_LAST};

#[test]
fn reliable_outbound_window_rate_limit_backoff_and_silence() {
    let mut ch = ReliableChannel::new();

    // Message > 8 MiB refused.
    assert!(matches!(
        ch.send(vec![0u8; MAX_MESSAGE_BYTES + 1]),
        Err(ReliableError::MessageTooLarge { .. })
    ));

    // Fragment a 128 KiB message into MAX_SEGMENT_PAYLOAD chunks; in-flight capped at 64 KiB and 60 segs/sec.
    ch.send(vec![0xAB; 128 * 1024]).unwrap();
    let mut segs = Vec::new();
    ch.poll_outgoing(0, 10, &mut segs);
    assert!(segs.len() <= MAX_SEGMENTS_PER_SEC);
    assert!(ch.in_flight_bytes() <= MAX_IN_FLIGHT_BYTES);
    assert_eq!(segs[0].seq, 1);
    assert_eq!(segs[0].frag_flags, SEG_FIRST);
    assert_eq!(segs[0].payload.len(), MAX_SEGMENT_PAYLOAD);

    // Retransmit after MIN_RTO_MS (50 ms) with doubling backoff.
    let mut retry1 = Vec::new();
    ch.poll_outgoing(MIN_RTO_MS - 1, 10, &mut retry1);
    assert!(retry1.is_empty());
    ch.poll_outgoing(MIN_RTO_MS, 10, &mut retry1);
    assert!(!retry1.is_empty());
    assert_eq!(retry1[0].seq, 1);

    // Silence threshold at DEFAULT_DROP_AFTER_MS and reset on foregrounded.
    assert!(!ch.is_silent(DEFAULT_DROP_AFTER_MS - 1, DEFAULT_DROP_AFTER_MS));
    assert!(ch.is_silent(DEFAULT_DROP_AFTER_MS, DEFAULT_DROP_AFTER_MS));
    ch.reset_delivery_timers(DEFAULT_DROP_AFTER_MS);
    assert!(!ch.is_silent(DEFAULT_DROP_AFTER_MS, DEFAULT_DROP_AFTER_MS));

    // Single-segment small message sets both SEG_FIRST and SEG_LAST.
    let mut small = ReliableChannel::new();
    small.send(b"hi".to_vec()).unwrap();
    let mut out = Vec::new();
    small.poll_outgoing(0, 20, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].frag_flags, SEG_FIRST | SEG_LAST);
    assert_eq!(out[0].payload, b"hi");
}
