//! RN-10a-1: `SegmentDatagram` wire encoding, decoding, and bounds checks (rules 25, 27, 27a, 36).

use netplay::PeerId;
use netplay::start::PROTOCOL_VERSION;
use netplay::wire::{
    Datagram, DatagramKind, HEADER_LEN, Header, MAX_DATAGRAM, MAX_SEGMENT_PAYLOAD, SEG_FIRST,
    SEG_LAST, SEGMENT_OVERHEAD, SegmentDatagram, WireError, decode_datagram, encode_datagram,
};
use proptest::prelude::*;

fn seg_header() -> Header {
    Header {
        protocol: PROTOCOL_VERSION,
        kind: DatagramKind::Segment,
        flags: 0,
        match_id_low: 0x1122_3344,
        sender: PeerId(5),
    }
}

proptest! {
    #[test]
    fn segment_datagram_round_trips(
        seq in 1u32..u32::MAX,
        ack in any::<u32>(),
        frag_flags in 0u8..=3u8,
        payload in prop::collection::vec(any::<u8>(), 0..=MAX_SEGMENT_PAYLOAD),
    ) {
        let seg = SegmentDatagram {
            seq,
            ack,
            frag_flags,
            payload,
        };
        let hdr = seg_header();
        let bytes = encode_datagram(&hdr, &Datagram::Segment(seg.clone())).unwrap();
        prop_assert!(bytes.len() <= MAX_DATAGRAM);
        prop_assert_eq!(decode_datagram(&bytes).unwrap(), (hdr, Datagram::Segment(seg)));
    }
}

#[test]
fn segment_datagram_bounds_and_ack_only() {
    assert_eq!(
        HEADER_LEN + SEGMENT_OVERHEAD + MAX_SEGMENT_PAYLOAD,
        MAX_DATAGRAM
    );
    let hdr = seg_header();

    // Pure ACK segment (seq = 0, flags = 0, empty payload) round-trips.
    let ack_only = SegmentDatagram {
        seq: 0,
        ack: 42,
        frag_flags: 0,
        payload: Vec::new(),
    };
    let bytes = encode_datagram(&hdr, &Datagram::Segment(ack_only.clone())).unwrap();
    assert_eq!(
        decode_datagram(&bytes).unwrap(),
        (hdr, Datagram::Segment(ack_only))
    );

    // Payload claiming > remaining returns WireError::TooLong before allocation.
    let mut bad_len = Vec::new();
    netplay::wire::encode_header(&hdr, &mut bad_len);
    bad_len.extend_from_slice(&1u32.to_le_bytes()); // seq
    bad_len.extend_from_slice(&0u32.to_le_bytes()); // ack
    bad_len.push(SEG_FIRST | SEG_LAST);
    bad_len.extend_from_slice(&u16::MAX.to_le_bytes());
    assert!(matches!(
        decode_datagram(&bad_len),
        Err(WireError::TooLong { .. })
    ));

    // Unknown frag_flags bits refused.
    let mut bad_flags = Vec::new();
    netplay::wire::encode_header(&hdr, &mut bad_flags);
    bad_flags.extend_from_slice(&1u32.to_le_bytes());
    bad_flags.extend_from_slice(&0u32.to_le_bytes());
    bad_flags.push(0x80);
    bad_flags.extend_from_slice(&0u16.to_le_bytes());
    assert!(matches!(
        decode_datagram(&bad_flags),
        Err(WireError::InvalidValue { .. })
    ));

    // ACK-only segment (seq = 0) with payload or flags refused.
    let mut bad_ack = Vec::new();
    netplay::wire::encode_header(&hdr, &mut bad_ack);
    bad_ack.extend_from_slice(&0u32.to_le_bytes());
    bad_ack.extend_from_slice(&1u32.to_le_bytes());
    bad_ack.push(SEG_FIRST);
    bad_ack.extend_from_slice(&0u16.to_le_bytes());
    assert!(matches!(
        decode_datagram(&bad_ack),
        Err(WireError::InvalidValue { .. })
    ));
}
