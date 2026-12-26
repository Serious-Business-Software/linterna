//! RN-10b: full 28-kind control message round-trip, rule 36 role table, binary bounds, and proptest (rules 27, 27a, 36).

use fixed::StateHash;
use game::{Inputs, NetInputs, PlayerInput};
use netplay::control::{
    AllowedSenders, CONTROL_ROLES, ControlError, ControlKind, ControlMessage, SenderKind,
    decode_control, encode_control,
};
use netplay::start::{DEFAULT_CHECKSUM_EVERY, PROTOCOL_VERSION};
use netplay::wire::WireError;
use netplay::{Fingerprint, MatchStart, PeerId, Roster, SlotInput};
use proptest::prelude::*;
use serde_json::json;

fn sample_roster() -> Roster {
    Roster::start(PeerId(1), &[(PeerId(1), 1), (PeerId(2), 1)]).unwrap()
}

fn sample_start() -> MatchStart {
    MatchStart {
        match_id: 99,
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

fn sample_merged(axis_x: i8) -> Inputs {
    let mut players = [PlayerInput::default(); 4];
    players[0] = PlayerInput {
        axis: [axis_x, 0],
        buttons: 1,
    };
    Inputs {
        players,
        mouse: None,
        aim: [None; 4],
        ui: None,
        net: Some(NetInputs {
            present: 0b0011,
            ui_player: 0,
            pointers: [None; 4],
        }),
        signal: None,
        motion: None,
        fingers: [None; 5],
        face: None,
        crank: None,
    }
}

fn example_for(kind: ControlKind) -> ControlMessage {
    // Exhaustive match naming all 28 kinds from rule 27a so adding a kind without updating the test fails to compile.
    match kind {
        ControlKind::Hello => ControlMessage::Hello {
            protocol: PROTOCOL_VERSION,
            engine_version: "0.7.0".into(),
            game: "counter".into(),
        },
        ControlKind::Welcome => ControlMessage::Welcome {
            config: json!(null),
            seed: 7,
            launch: None,
            roster: sample_roster(),
            start: Some(Box::new(sample_start())),
        },
        ControlKind::Ready => ControlMessage::Ready {
            fingerprint: sample_start().fingerprint,
            rtt_ms: vec![(PeerId(1), 18)],
        },
        ControlKind::Refused => ControlMessage::Refused {
            reason: "fingerprint mismatch".into(),
        },
        ControlKind::MatchStart => ControlMessage::MatchStart(Box::new(sample_start())),
        ControlKind::Seat => ControlMessage::Seat {
            slots: 0b0010,
            token: 0x0102_0304_0506_0708,
            roster: sample_roster(),
        },
        ControlKind::Checksum => ControlMessage::Checksum {
            tick: 30,
            hash: StateHash { a: 10, b: 20 },
        },
        ControlKind::Desync => ControlMessage::Desync {
            tick: 60,
            reason: "hash differed".into(),
        },
        ControlKind::ReplayChunk => ControlMessage::ReplayChunk {
            start_tick: 30,
            hashes: vec![StateHash { a: 1, b: 2 }, StateHash { a: 3, b: 4 }],
        },
        ControlKind::RecordDigest => ControlMessage::RecordDigest {
            blocks: vec![(0, 0x1234), (30, 0x5678)],
        },
        ControlKind::DropSuspect => ControlMessage::DropSuspect {
            epoch: 1,
            peer: PeerId(2),
        },
        ControlKind::DropQuery => ControlMessage::DropQuery {
            epoch: 1,
            query: 1,
            peers: vec![PeerId(2)],
        },
        ControlKind::DropReply => ControlMessage::DropReply {
            epoch: 1,
            query: 1,
            held: vec![(1, Some(45))],
        },
        ControlKind::DropAt => ControlMessage::DropAt {
            epoch: 1,
            slots: 0b0010,
            ticks: vec![(1, 46)],
        },
        ControlKind::InputRequest => ControlMessage::InputRequest {
            slot: 1,
            from_tick: 40,
            to_tick: 45,
        },
        ControlKind::InputReply => ControlMessage::InputReply {
            slot: 1,
            first_tick: 40,
            inputs: vec![SlotInput::default()],
        },
        ControlKind::Leave => ControlMessage::Leave { frontier: Some(50) },
        ControlKind::Suspend => ControlMessage::Suspend,
        ControlKind::Resume => ControlMessage::Resume,
        ControlKind::Ended => ControlMessage::Ended {
            tick: Some(120),
            reason: "host left".into(),
        },
        ControlKind::SpectateRequest => ControlMessage::SpectateRequest { joining: 0 },
        ControlKind::SpectateAccept => ControlMessage::SpectateAccept {
            confirmed_frontier: Some(60),
            history_bytes: 2048,
            start: Box::new(sample_start()),
        },
        ControlKind::HistoryRequest => ControlMessage::HistoryRequest { from_tick: 0 },
        ControlKind::HistoryChunk => ControlMessage::HistoryChunk {
            first_tick: 0,
            inputs: vec![sample_merged(1), sample_merged(1), sample_merged(-1)],
            checksums: vec![(0, StateHash { a: 7, b: 8 })],
        },
        ControlKind::JoinRequest => ControlMessage::JoinRequest {
            slots: 0b0010,
            token: Some(0xDEAD_BEEF),
        },
        ControlKind::JoinRefused => ControlMessage::JoinRefused {
            reason: "wrong token".into(),
        },
        ControlKind::JoinAt => ControlMessage::JoinAt {
            epoch: 2,
            slots: 0b0010,
            peer: PeerId(3),
            tick: 70,
        },
        ControlKind::StateChunk => ControlMessage::StateChunk {
            tick: 60,
            total_bytes: 10,
            offset: 0,
            data: b"0123456789".to_vec(),
        },
    }
}

#[test]
fn all_28_control_messages_round_trip_and_role_table_matches_rule_36() {
    assert_eq!(ControlKind::ALL.len(), 28);
    assert_eq!(CONTROL_ROLES.len(), 28);

    for (idx, &kind) in ControlKind::ALL.iter().enumerate() {
        let msg = example_for(kind);
        assert_eq!(msg.kind(), kind);
        let bytes = encode_control(&msg).unwrap();
        assert_eq!(bytes[0], kind as u8);
        assert_eq!(decode_control(&bytes).unwrap(), msg);
        for cut in 0..bytes.len() {
            assert!(
                decode_control(&bytes[..cut]).is_err(),
                "{kind:?} truncated at {cut} must fail"
            );
        }
        let mut with_extra = bytes.clone();
        with_extra.push(0xAB);
        assert!(
            decode_control(&with_extra).is_err(),
            "{kind:?} with trailing byte must fail"
        );
        assert_eq!(CONTROL_ROLES[idx].0, kind);

        // Verify rule 36 role check matches expected policy.
        let policy = kind.allowed_senders();
        assert!(policy.permits(SenderKind::Host, false));
        match policy {
            AllowedSenders::HostOnly => {
                assert!(!policy.permits(SenderKind::SlotOwner, true));
                assert!(!policy.permits(SenderKind::Watcher, true));
            }
            AllowedSenders::AnyPeer => {
                assert!(policy.permits(SenderKind::Watcher, true));
            }
            AllowedSenders::HostOrMember | AllowedSenders::SlotOwnerOnly => {
                assert!(policy.permits(SenderKind::SlotOwner, true));
                assert!(!policy.permits(SenderKind::Watcher, true));
            }
            AllowedSenders::HostOrReplyingOwner => {
                assert!(policy.permits(SenderKind::SlotOwner, true));
                assert!(policy.permits(SenderKind::LeavingSlotOwner, true));
                assert!(!policy.permits(SenderKind::SlotOwner, false));
                assert!(!policy.permits(SenderKind::Watcher, true));
            }
        }
    }

    // Binary bodies check lengths before allocating (u32::MAX -> WireError::TooLong).
    let mut bad_replay = vec![ControlKind::ReplayChunk as u8];
    bad_replay.extend_from_slice(&0u32.to_le_bytes()); // start_tick
    bad_replay.extend_from_slice(&u32::MAX.to_le_bytes()); // claimed hashes
    assert!(matches!(
        decode_control(&bad_replay),
        Err(ControlError::Wire(WireError::TooLong { .. }))
    ));

    let mut bad_hist = vec![ControlKind::HistoryChunk as u8];
    bad_hist.extend_from_slice(&0u32.to_le_bytes()); // first_tick
    bad_hist.extend_from_slice(&u32::MAX.to_le_bytes()); // claimed RLE entries
    assert!(matches!(
        decode_control(&bad_hist),
        Err(ControlError::Wire(WireError::TooLong { .. }))
    ));

    let mut bad_state = vec![ControlKind::StateChunk as u8];
    bad_state.extend_from_slice(&0u32.to_le_bytes()); // tick
    bad_state.extend_from_slice(&100u32.to_le_bytes()); // total_bytes
    bad_state.extend_from_slice(&0u32.to_le_bytes()); // offset
    bad_state.extend_from_slice(&u32::MAX.to_le_bytes()); // claimed data len
    assert!(matches!(
        decode_control(&bad_state),
        Err(ControlError::Wire(WireError::TooLong { .. }))
    ));

    // Hostile JSON cannot smuggle a binary variant under a JSON tag or binary tag.
    let mut bad_bin_json = vec![ControlKind::Hello as u8];
    bad_bin_json
        .extend_from_slice(br#"{"StateChunk":{"tick":0,"total_bytes":0,"offset":0,"data":[]}}"#);
    assert!(decode_control(&bad_bin_json).is_err());

    // HistoryChunk with cs_count > inputs.len() returns ControlError::Invalid (not WireError::TooLong).
    let mut bad_cs_count = encode_control(&ControlMessage::HistoryChunk {
        first_tick: 0,
        inputs: vec![sample_merged(1)],
        checksums: Vec::new(),
    })
    .unwrap();
    let len = bad_cs_count.len();
    bad_cs_count[len - 4..len].copy_from_slice(&2u32.to_le_bytes());
    bad_cs_count.extend_from_slice(&[0u8; 24]); // 24 bytes present for 2 checksums, but only 1 tick!
    assert!(matches!(
        decode_control(&bad_cs_count),
        Err(ControlError::Invalid(_))
    ));

    // Empty StateChunk (zero total_bytes or empty payload) is rejected.
    assert!(matches!(
        encode_control(&ControlMessage::StateChunk {
            tick: 1,
            total_bytes: 0,
            offset: 0,
            data: Vec::new(),
        }),
        Err(ControlError::Invalid(_))
    ));
    assert!(matches!(
        encode_control(&ControlMessage::StateChunk {
            tick: 1,
            total_bytes: 16,
            offset: 0,
            data: Vec::new(),
        }),
        Err(ControlError::Invalid(_))
    ));

    // Tick-range u32 overflow rejected on ReplayChunk, HistoryChunk, and InputReply.
    assert!(matches!(
        encode_control(&ControlMessage::ReplayChunk {
            start_tick: u32::MAX,
            hashes: vec![StateHash { a: 1, b: 2 }, StateHash { a: 3, b: 4 }],
        }),
        Err(ControlError::Invalid(_))
    ));
    assert!(matches!(
        encode_control(&ControlMessage::HistoryChunk {
            first_tick: u32::MAX,
            inputs: vec![sample_merged(1), sample_merged(-1)],
            checksums: Vec::new(),
        }),
        Err(ControlError::Invalid(_))
    ));
    assert!(matches!(
        encode_control(&ControlMessage::InputReply {
            slot: 0,
            first_tick: u32::MAX,
            inputs: vec![SlotInput::default(), SlotInput::default()],
        }),
        Err(ControlError::Invalid(_))
    ));

    // Protocol-invariant validation rejects malformed control bodies on both encode and decode.
    for invalid in [
        ControlMessage::DropAt {
            epoch: 1,
            slots: 0,
            ticks: Vec::new(),
        },
        ControlMessage::DropAt {
            epoch: 1,
            slots: 0b0011,
            ticks: vec![(0, 10)],
        },
        ControlMessage::DropReply {
            epoch: 1,
            query: 0,
            held: vec![(1, Some(5)), (1, Some(6))],
        },
        ControlMessage::DropQuery {
            epoch: 1,
            query: 0,
            peers: Vec::new(),
        },
        ControlMessage::DropQuery {
            epoch: 1,
            query: 0,
            peers: vec![PeerId(2), PeerId(2)],
        },
        ControlMessage::SpectateRequest { joining: 5 },
        ControlMessage::JoinRequest {
            slots: 0,
            token: None,
        },
        ControlMessage::JoinRequest {
            slots: 5,
            token: None,
        },
        ControlMessage::JoinRequest {
            slots: 0x10,
            token: Some(7),
        },
        ControlMessage::Seat {
            slots: 0,
            token: 7,
            roster: sample_roster(),
        },
        ControlMessage::JoinAt {
            epoch: 1,
            slots: 0,
            peer: PeerId(3),
            tick: 10,
        },
    ] {
        assert!(
            matches!(encode_control(&invalid), Err(ControlError::Invalid(_))),
            "expected Invalid for {invalid:?}"
        );
    }
}

proptest! {
    #[test]
    fn random_bytes_never_decode_without_error_or_panic(
        bytes in prop::collection::vec(any::<u8>(), 0..=512),
    ) {
        prop_assert!(decode_control(&bytes).is_err());
    }
}
