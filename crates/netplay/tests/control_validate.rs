//! RN-10b-3: protocol-invariant validation for reliable control messages (rules 27, 27a, 36).

use fixed::StateHash;
use netplay::control::{ControlError, ControlMessage, decode_control, encode_control};
use netplay::start::{DEFAULT_CHECKSUM_EVERY, PROTOCOL_VERSION};
use netplay::{Fingerprint, MatchStart, PeerId, Roster, SlotInput};
use serde_json::json;

fn valid_roster() -> Roster {
    Roster::start(PeerId(1), &[(PeerId(1), 1), (PeerId(2), 1)]).expect("valid roster")
}

fn invalid_roster() -> Roster {
    let mut r = valid_roster();
    r.host = PeerId(0);
    r
}

fn valid_start() -> MatchStart {
    MatchStart {
        match_id: 42,
        game: "counter".into(),
        config: json!(null),
        seed: 7,
        launch: None,
        roster: valid_roster(),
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

fn invalid_start() -> MatchStart {
    let mut s = valid_start();
    s.roster = invalid_roster();
    s
}

fn assert_invalid(msg: ControlMessage) {
    assert!(
        matches!(encode_control(&msg), Err(ControlError::Invalid(_))),
        "encode_control should reject {msg:?}"
    );
    let mut raw = vec![msg.kind() as u8];
    serde_json::to_writer(&mut raw, &msg).expect("json serialize");
    assert!(
        matches!(decode_control(&raw), Err(ControlError::Invalid(_))),
        "decode_control should reject {msg:?} with Invalid"
    );
}

fn assert_invalid_nested(msg: ControlMessage) {
    assert!(
        matches!(encode_control(&msg), Err(ControlError::Invalid(_))),
        "encode_control should reject {msg:?}"
    );
    let mut raw = vec![msg.kind() as u8];
    serde_json::to_writer(&mut raw, &msg).expect("json serialize");
    assert!(
        matches!(
            decode_control(&raw),
            Err(ControlError::Invalid(_) | ControlError::Json(_))
        ),
        "decode_control should reject {msg:?}"
    );
}

#[test]
fn control_validation_enforces_protocol_invariants() {
    assert_invalid_nested(ControlMessage::Welcome {
        config: json!({}),
        seed: 1,
        launch: None,
        roster: invalid_roster(),
        start: None,
    });
    assert_invalid_nested(ControlMessage::Welcome {
        config: json!({}),
        seed: 1,
        launch: None,
        roster: valid_roster(),
        start: Some(Box::new(invalid_start())),
    });
    assert_invalid_nested(ControlMessage::MatchStart(Box::new(invalid_start())));
    assert_invalid_nested(ControlMessage::SpectateAccept {
        confirmed_frontier: None,
        history_bytes: 0,
        start: Box::new(invalid_start()),
    });
    assert_invalid(ControlMessage::Ready {
        fingerprint: Fingerprint(StateHash { a: 1, b: 2 }),
        rtt_ms: vec![(PeerId(1), 5), (PeerId(1), 6)],
    });
    assert_invalid(ControlMessage::Ready {
        fingerprint: Fingerprint(StateHash { a: 1, b: 2 }),
        rtt_ms: vec![
            (PeerId(1), 5),
            (PeerId(2), 6),
            (PeerId(3), 7),
            (PeerId(4), 8),
            (PeerId(5), 9),
        ],
    });
    assert_invalid(ControlMessage::Seat {
        slots: 0,
        token: 1,
        roster: valid_roster(),
    });
    assert_invalid_nested(ControlMessage::Seat {
        slots: 0b0001,
        token: 1,
        roster: invalid_roster(),
    });
    assert_invalid(ControlMessage::DropQuery {
        epoch: 0,
        query: 1,
        peers: Vec::new(),
    });
    assert_invalid(ControlMessage::DropQuery {
        epoch: 0,
        query: 1,
        peers: vec![PeerId(1), PeerId(2), PeerId(3), PeerId(4), PeerId(5)],
    });
    assert_invalid(ControlMessage::DropQuery {
        epoch: 0,
        query: 1,
        peers: vec![PeerId(2), PeerId(2)],
    });
    assert_invalid(ControlMessage::DropReply {
        epoch: 0,
        query: 1,
        held: vec![(0, Some(1)), (0, Some(2))],
    });
    assert_invalid(ControlMessage::DropReply {
        epoch: 0,
        query: 1,
        held: vec![(0, None), (1, None), (2, None), (3, None), (0, None)],
    });
    assert_invalid(ControlMessage::DropAt {
        epoch: 0,
        slots: 0,
        ticks: Vec::new(),
    });
    assert_invalid(ControlMessage::DropAt {
        epoch: 0,
        slots: 0b0011,
        ticks: vec![(0, 10)],
    });
    assert_invalid(ControlMessage::DropAt {
        epoch: 0,
        slots: 0b0001,
        ticks: vec![(0, 10), (0, 11)],
    });
    assert_invalid(ControlMessage::InputReply {
        slot: 0,
        first_tick: u32::MAX,
        inputs: vec![SlotInput::default(), SlotInput::default()],
    });
    assert_invalid(ControlMessage::SpectateRequest { joining: 5 });
    assert_invalid(ControlMessage::JoinRequest {
        slots: 0,
        token: None,
    });
    assert_invalid(ControlMessage::JoinRequest {
        slots: 5,
        token: None,
    });
    assert_invalid(ControlMessage::JoinRequest {
        slots: 0,
        token: Some(7),
    });
    assert_invalid(ControlMessage::JoinRequest {
        slots: 0b1_0000,
        token: Some(7),
    });
    assert_invalid(ControlMessage::JoinAt {
        epoch: 0,
        slots: 0,
        peer: PeerId(2),
        tick: 10,
    });

    // Valid JoinRequest forms (count without token, bitmask with token) and u32::MAX single-tick InputReply.
    for msg in [
        ControlMessage::JoinRequest {
            slots: 2,
            token: None,
        },
        ControlMessage::JoinRequest {
            slots: 0b1010,
            token: Some(99),
        },
        ControlMessage::InputReply {
            slot: 0,
            first_tick: u32::MAX,
            inputs: vec![SlotInput::default()],
        },
    ] {
        let bytes = encode_control(&msg).expect("valid control message");
        assert_eq!(decode_control(&bytes).expect("decode valid"), msg);
    }
}
