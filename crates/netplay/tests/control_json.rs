//! RN-10b-2: all 25 JSON reliable control messages, tag framing, and deny_unknown_fields (rules 27, 27a, 36).

use fixed::StateHash;
use game::PlayerInput;
use netplay::control::{ControlError, ControlKind, ControlMessage, decode_control, encode_control};
use netplay::start::{DEFAULT_CHECKSUM_EVERY, PROTOCOL_VERSION};
use netplay::{Fingerprint, MatchStart, PeerId, Roster, SlotInput};
use proptest::prelude::*;
use serde_json::json;

fn sample_roster() -> Roster {
    Roster::start(PeerId(1), &[(PeerId(1), 1), (PeerId(2), 1)]).unwrap()
}

fn sample_start() -> MatchStart {
    MatchStart {
        match_id: 42,
        game: "counter".into(),
        config: json!(null),
        seed: 7,
        launch: None,
        roster: sample_roster(),
        input_delay: 2,
        prediction: 8,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: Fingerprint(StateHash {
            a: 0x1122_3344,
            b: 0x5566_7788,
        }),
        protocol: PROTOCOL_VERSION,
    }
}

fn sample_slot() -> SlotInput {
    SlotInput {
        player: PlayerInput {
            axis: [1, -1],
            buttons: 3,
        },
        aim: Some([500, -500]),
        pointer: None,
        ui: None,
    }
}

#[test]
fn all_json_control_messages_round_trip_and_reject_unknown_fields() {
    let cases: Vec<(ControlKind, ControlMessage)> = vec![
        (
            ControlKind::Hello,
            ControlMessage::Hello {
                protocol: PROTOCOL_VERSION,
                engine_version: "0.7.0".into(),
                game: "counter".into(),
            },
        ),
        (
            ControlKind::Welcome,
            ControlMessage::Welcome {
                config: json!(null),
                seed: 7,
                launch: None,
                roster: sample_roster(),
                start: Some(Box::new(sample_start())),
            },
        ),
        (
            ControlKind::Ready,
            ControlMessage::Ready {
                fingerprint: sample_start().fingerprint,
                rtt_ms: vec![(PeerId(1), 24)],
            },
        ),
        (
            ControlKind::Refused,
            ControlMessage::Refused {
                reason: "wrong game".into(),
            },
        ),
        (
            ControlKind::MatchStart,
            ControlMessage::MatchStart(Box::new(sample_start())),
        ),
        (
            ControlKind::Seat,
            ControlMessage::Seat {
                slots: 0b0010,
                token: 0xCAFE_BABE_1234_5678,
                roster: sample_roster(),
            },
        ),
        (
            ControlKind::Checksum,
            ControlMessage::Checksum {
                tick: 30,
                hash: StateHash { a: 1, b: 2 },
            },
        ),
        (
            ControlKind::Desync,
            ControlMessage::Desync {
                tick: 60,
                reason: "checksum mismatch".into(),
            },
        ),
        (
            ControlKind::RecordDigest,
            ControlMessage::RecordDigest {
                blocks: vec![(0, 0xAAAA), (30, 0xBBBB)],
            },
        ),
        (
            ControlKind::DropSuspect,
            ControlMessage::DropSuspect {
                epoch: 1,
                peer: PeerId(2),
            },
        ),
        (
            ControlKind::DropQuery,
            ControlMessage::DropQuery {
                epoch: 1,
                query: 0,
                peers: vec![PeerId(2)],
            },
        ),
        (
            ControlKind::DropReply,
            ControlMessage::DropReply {
                epoch: 1,
                query: 0,
                held: vec![(1, Some(100))],
            },
        ),
        (
            ControlKind::DropAt,
            ControlMessage::DropAt {
                epoch: 1,
                slots: 0b0010,
                ticks: vec![(1, 101)],
            },
        ),
        (
            ControlKind::InputRequest,
            ControlMessage::InputRequest {
                slot: 1,
                from_tick: 90,
                to_tick: 100,
            },
        ),
        (
            ControlKind::InputReply,
            ControlMessage::InputReply {
                slot: 1,
                first_tick: 90,
                inputs: vec![sample_slot()],
            },
        ),
        (
            ControlKind::Leave,
            ControlMessage::Leave { frontier: Some(50) },
        ),
        (ControlKind::Suspend, ControlMessage::Suspend),
        (ControlKind::Resume, ControlMessage::Resume),
        (
            ControlKind::Ended,
            ControlMessage::Ended {
                tick: Some(120),
                reason: "match finished".into(),
            },
        ),
        (
            ControlKind::SpectateRequest,
            ControlMessage::SpectateRequest { joining: 0 },
        ),
        (
            ControlKind::SpectateAccept,
            ControlMessage::SpectateAccept {
                confirmed_frontier: Some(40),
                history_bytes: 1024,
                start: Box::new(sample_start()),
            },
        ),
        (
            ControlKind::HistoryRequest,
            ControlMessage::HistoryRequest { from_tick: 0 },
        ),
        (
            ControlKind::JoinRequest,
            ControlMessage::JoinRequest {
                slots: 1,
                token: None,
            },
        ),
        (
            ControlKind::JoinRefused,
            ControlMessage::JoinRefused {
                reason: "drop_in disabled".into(),
            },
        ),
        (
            ControlKind::JoinAt,
            ControlMessage::JoinAt {
                epoch: 2,
                slots: 0b0100,
                peer: PeerId(3),
                tick: 150,
            },
        ),
    ];

    assert_eq!(cases.len(), 25);
    for (kind, msg) in cases {
        assert_eq!(msg.kind(), kind);
        let bytes = encode_control(&msg).unwrap();
        assert_eq!(bytes[0], kind as u8);
        let decoded = decode_control(&bytes).unwrap();
        assert_eq!(decoded, msg);
    }

    // Unknown field inside a JSON variant is refused (deny_unknown_fields).
    let mut bad_json = vec![ControlKind::Hello as u8];
    bad_json.extend_from_slice(
        br#"{"Hello":{"protocol":1,"engine_version":"0.7.0","game":"counter","extra":99}}"#,
    );
    assert!(matches!(
        decode_control(&bad_json),
        Err(ControlError::Json(_))
    ));

    // Tag byte mismatch with JSON variant is refused.
    let mut mismatched = encode_control(&ControlMessage::Suspend).unwrap();
    mismatched[0] = ControlKind::Resume as u8;
    assert!(matches!(
        decode_control(&mismatched),
        Err(ControlError::TagMismatch { .. })
    ));

    // Reserved PeerId in JSON body is refused.
    assert!(
        encode_control(&ControlMessage::DropSuspect {
            epoch: 0,
            peer: PeerId(0xFFFF),
        })
        .is_err()
    );
}

proptest! {
    #[test]
    fn random_bytes_never_panic_json_control_decoder(bytes in prop::collection::vec(any::<u8>(), 0..=256)) {
        let _ = decode_control(&bytes);
    }
}
