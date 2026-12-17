//! RN-8a: datagram header encoding, decoding, and bounds checks (rules 25, 36).

use netplay::PeerId;
use netplay::start::PROTOCOL_VERSION;
use netplay::wire::{
    DatagramKind, HEADER_LEN, Header, MAGIC, MAX_DATAGRAM, WireError, decode_header, encode_header,
};
use proptest::prelude::*;

fn arb_kind() -> impl Strategy<Value = DatagramKind> {
    prop_oneof![
        Just(DatagramKind::Inputs),
        Just(DatagramKind::Ping),
        Just(DatagramKind::Pong),
        Just(DatagramKind::Confirmed),
        Just(DatagramKind::ConfirmedAck),
        Just(DatagramKind::Segment),
    ]
}

proptest! {
    #[test]
    fn header_round_trips(
        kind in arb_kind(),
        flags in any::<u8>(),
        match_id_low in any::<u32>(),
        sender_raw in 0u16..0xFFFDu16,
    ) {
        let hdr = Header {
            protocol: PROTOCOL_VERSION,
            kind,
            flags,
            match_id_low,
            sender: PeerId(sender_raw),
        };
        let mut buf = Vec::new();
        encode_header(&hdr, &mut buf);
        prop_assert_eq!(buf.len(), HEADER_LEN);
        prop_assert_eq!(&buf[0..2], &MAGIC);
        prop_assert_eq!(decode_header(&buf).unwrap(), hdr);
    }

    #[test]
    fn random_bytes_never_panic_header_decoder(bytes in prop::collection::vec(any::<u8>(), 0..=64)) {
        let _ = decode_header(&bytes);
    }
}

#[test]
fn header_rejects_malformed_inputs() {
    assert_eq!(HEADER_LEN, 12);
    assert_eq!(MAX_DATAGRAM, 1200);
    let hdr = Header {
        protocol: PROTOCOL_VERSION,
        kind: DatagramKind::Ping,
        flags: 0,
        match_id_low: 0x1234_5678,
        sender: PeerId(3),
    };
    let mut valid = Vec::new();
    encode_header(&hdr, &mut valid);

    // Truncation at every prefix length.
    for len in 0..HEADER_LEN {
        assert!(matches!(
            decode_header(&valid[..len]),
            Err(WireError::Truncated { .. })
        ));
    }

    // Trailing byte.
    let mut trailing = valid.clone();
    trailing.push(0);
    assert!(matches!(
        decode_header(&trailing),
        Err(WireError::TrailingBytes {
            offset: 12,
            count: 1
        })
    ));

    // Wrong magic.
    let mut bad_magic = valid.clone();
    bad_magic[1] = b'X';
    assert!(matches!(
        decode_header(&bad_magic),
        Err(WireError::BadMagic {
            found: [b'L', b'X']
        })
    ));

    // Wrong protocol version.
    let mut bad_ver = valid.clone();
    bad_ver[2..4].copy_from_slice(&(PROTOCOL_VERSION + 1).to_le_bytes());
    assert!(matches!(
        decode_header(&bad_ver),
        Err(WireError::UnsupportedVersion { .. })
    ));

    // Unknown kind.
    let mut bad_kind = valid.clone();
    bad_kind[4] = 99;
    assert!(matches!(
        decode_header(&bad_kind),
        Err(WireError::UnknownKind {
            offset: 4,
            kind: 99
        })
    ));

    // Reserved sender PeerId.
    let mut reserved = valid.clone();
    reserved[10..12].copy_from_slice(&0xFFFFu16.to_le_bytes());
    assert!(matches!(
        decode_header(&reserved),
        Err(WireError::InvalidValue { offset: 10, .. })
    ));
}
