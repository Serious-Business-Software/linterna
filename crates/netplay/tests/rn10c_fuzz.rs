//! RN-10c: fuzzing that reaches body decoders via valid headers/tags and byte flips in valid encodings.

use fixed::StateHash;
use game::{Inputs, NetInputs, PlayerInput};
use netplay::control::{
    ControlKind, ControlMessage, MAX_HISTORY_CHUNK_TICKS, MAX_INPUT_REPLY_TICKS,
    MAX_RECORD_DIGEST_BLOCKS, MAX_REPLAY_CHUNK_HASHES, decode_control, encode_control,
};
use netplay::reliable::MAX_MESSAGE_BYTES;
use netplay::start::{DEFAULT_CHECKSUM_EVERY, PROTOCOL_VERSION};
use netplay::wire::{
    ConfirmedDatagram, Datagram, DatagramKind, Header, InputsDatagram, MAX_DATAGRAM, MAX_RUN_TICKS,
    PingEcho, SEG_FIRST, SEG_LAST, SegmentDatagram, SlotAck, SlotRun, decode_datagram,
    encode_datagram, encode_header,
};
use netplay::{Fingerprint, MatchStart, PeerId, Roster, SlotInput};
use proptest::prelude::*;
use serde_json::json;

const ALL_DATAGRAM_KINDS: [DatagramKind; 6] = [
    DatagramKind::Inputs,
    DatagramKind::Ping,
    DatagramKind::Pong,
    DatagramKind::Confirmed,
    DatagramKind::ConfirmedAck,
    DatagramKind::Segment,
];

fn valid_header(kind: DatagramKind) -> Header {
    Header {
        protocol: PROTOCOL_VERSION,
        kind,
        flags: 0,
        match_id_low: 0x1234_5678,
        sender: PeerId(1),
    }
}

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
        fingerprint: Fingerprint(StateHash { a: 1, b: 2 }),
        protocol: PROTOCOL_VERSION,
    }
}

fn sample_merged() -> Inputs {
    let mut players = [PlayerInput::default(); 4];
    players[0] = PlayerInput {
        axis: [1, 0],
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

fn valid_datagram_samples() -> Vec<Vec<u8>> {
    let samples = [
        Datagram::Inputs(InputsDatagram {
            roster_epoch: 1,
            current_tick: 10,
            ping_stamp: 5,
            advantage: 0,
            acks: vec![SlotAck {
                peer: PeerId(2),
                slot: 1,
                tick: 8,
            }],
            echoes: vec![PingEcho {
                peer: PeerId(2),
                stamp: 4,
                age_ms: 10,
            }],
            runs: vec![SlotRun {
                slot: 0,
                first_tick: 8,
                inputs: vec![SlotInput::default(); 3],
            }],
        }),
        Datagram::Ping { stamp: 42 },
        Datagram::Pong { stamp: 42 },
        Datagram::Confirmed(ConfirmedDatagram {
            first_tick: 0,
            inputs: vec![sample_merged(); 4],
            checksums: vec![(0, StateHash { a: 7, b: 8 })],
        }),
        Datagram::ConfirmedAck { ack_tick: Some(3) },
        Datagram::Segment(SegmentDatagram {
            seq: 1,
            ack: 0,
            frag_flags: SEG_FIRST | SEG_LAST,
            payload: b"hello".to_vec(),
        }),
    ];
    samples
        .iter()
        .map(|dg| encode_datagram(&valid_header(dg.kind()), dg).unwrap())
        .collect()
}

fn valid_control_sample(kind: ControlKind) -> Vec<u8> {
    let msg = match kind {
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
            rtt_ms: vec![(PeerId(1), 15)],
        },
        ControlKind::Refused => ControlMessage::Refused {
            reason: "mismatch".into(),
        },
        ControlKind::MatchStart => ControlMessage::MatchStart(Box::new(sample_start())),
        ControlKind::Seat => ControlMessage::Seat {
            slots: 0b0010,
            token: 42,
            roster: sample_roster(),
        },
        ControlKind::Checksum => ControlMessage::Checksum {
            tick: 30,
            hash: StateHash { a: 1, b: 2 },
        },
        ControlKind::Desync => ControlMessage::Desync {
            tick: 30,
            reason: "diff".into(),
        },
        ControlKind::ReplayChunk => ControlMessage::ReplayChunk {
            start_tick: 0,
            hashes: vec![StateHash { a: 1, b: 2 }],
        },
        ControlKind::RecordDigest => ControlMessage::RecordDigest {
            blocks: vec![(0, 0xABCD)],
        },
        ControlKind::DropSuspect => ControlMessage::DropSuspect {
            epoch: 0,
            peer: PeerId(2),
        },
        ControlKind::DropQuery => ControlMessage::DropQuery {
            epoch: 0,
            query: 1,
            peers: vec![PeerId(2)],
        },
        ControlKind::DropReply => ControlMessage::DropReply {
            epoch: 0,
            query: 1,
            held: vec![(1, Some(10))],
        },
        ControlKind::DropAt => ControlMessage::DropAt {
            epoch: 0,
            slots: 0b0010,
            ticks: vec![(1, 11)],
        },
        ControlKind::InputRequest => ControlMessage::InputRequest {
            slot: 1,
            from_tick: 0,
            to_tick: 5,
        },
        ControlKind::InputReply => ControlMessage::InputReply {
            slot: 1,
            first_tick: 0,
            inputs: vec![SlotInput::default()],
        },
        ControlKind::Leave => ControlMessage::Leave { frontier: Some(5) },
        ControlKind::Suspend => ControlMessage::Suspend,
        ControlKind::Resume => ControlMessage::Resume,
        ControlKind::Ended => ControlMessage::Ended {
            tick: Some(10),
            reason: "done".into(),
        },
        ControlKind::SpectateRequest => ControlMessage::SpectateRequest { joining: 0 },
        ControlKind::SpectateAccept => ControlMessage::SpectateAccept {
            confirmed_frontier: Some(10),
            history_bytes: 128,
            start: Box::new(sample_start()),
        },
        ControlKind::HistoryRequest => ControlMessage::HistoryRequest { from_tick: 0 },
        ControlKind::HistoryChunk => ControlMessage::HistoryChunk {
            first_tick: 0,
            inputs: vec![sample_merged(); 2],
            checksums: vec![(0, StateHash { a: 3, b: 4 })],
        },
        ControlKind::JoinRequest => ControlMessage::JoinRequest {
            slots: 1,
            token: None,
        },
        ControlKind::JoinRefused => ControlMessage::JoinRefused {
            reason: "full".into(),
        },
        ControlKind::JoinAt => ControlMessage::JoinAt {
            epoch: 1,
            slots: 0b0100,
            peer: PeerId(3),
            tick: 20,
        },
        ControlKind::StateChunk => ControlMessage::StateChunk {
            tick: 10,
            total_bytes: 4,
            offset: 0,
            data: vec![1, 2, 3, 4],
        },
    };
    encode_control(&msg).unwrap()
}

fn assert_datagram_bounded(dg: &Datagram) {
    match dg {
        Datagram::Inputs(i) => {
            assert!(i.acks.len() <= 4);
            assert!(i.runs.len() <= 4);
            for r in &i.runs {
                assert!(r.inputs.len() <= MAX_RUN_TICKS);
            }
        }
        Datagram::Confirmed(c) => {
            assert!(c.inputs.len() <= MAX_RUN_TICKS);
            assert!(c.checksums.len() <= MAX_RUN_TICKS);
        }
        Datagram::Segment(s) => {
            assert!(s.payload.len() <= MAX_DATAGRAM);
        }
        Datagram::Ping { .. } | Datagram::Pong { .. } | Datagram::ConfirmedAck { .. } => {}
    }
}

fn assert_control_bounded(msg: &ControlMessage) {
    match msg {
        ControlMessage::Ready { rtt_ms, .. } => assert!(rtt_ms.len() <= 4),
        ControlMessage::DropQuery { peers, .. } => assert!(peers.len() <= 4),
        ControlMessage::DropReply { held, .. } => assert!(held.len() <= 4),
        ControlMessage::DropAt { ticks, .. } => assert!(ticks.len() <= 4),
        ControlMessage::InputReply { inputs, .. } => assert!(inputs.len() <= MAX_INPUT_REPLY_TICKS),
        ControlMessage::RecordDigest { blocks } => {
            assert!(blocks.len() <= MAX_RECORD_DIGEST_BLOCKS)
        }
        ControlMessage::ReplayChunk { hashes, .. } => {
            assert!(hashes.len() <= MAX_REPLAY_CHUNK_HASHES)
        }
        ControlMessage::HistoryChunk {
            inputs, checksums, ..
        } => {
            assert!(inputs.len() <= MAX_HISTORY_CHUNK_TICKS);
            assert!(checksums.len() <= inputs.len());
        }
        ControlMessage::StateChunk { data, .. } => assert!(data.len() <= MAX_MESSAGE_BYTES),
        _ => {}
    }
}

proptest! {
    #[test]
    fn datagram_body_fuzz_with_valid_headers(
        kind_idx in 0..ALL_DATAGRAM_KINDS.len(),
        body in prop::collection::vec(any::<u8>(), 0..=MAX_DATAGRAM),
    ) {
        let mut buf = Vec::with_capacity(12 + body.len());
        encode_header(&valid_header(ALL_DATAGRAM_KINDS[kind_idx]), &mut buf);
        buf.extend_from_slice(&body);
        if let Ok((_, dg)) = decode_datagram(&buf) {
            assert_datagram_bounded(&dg);
        }
    }

    #[test]
    fn datagram_body_fuzz_by_flipping_valid_encodings(
        sample_idx in 0..6usize,
        flips in prop::collection::vec((any::<usize>(), any::<u8>()), 1..=8),
    ) {
        let samples = valid_datagram_samples();
        let mut buf = samples[sample_idx].clone();
        for (pos, mask) in flips {
            let idx = pos % buf.len();
            buf[idx] ^= mask;
        }
        if let Ok((_, dg)) = decode_datagram(&buf) {
            assert_datagram_bounded(&dg);
        }
    }

    #[test]
    fn control_body_fuzz_with_valid_tags(
        kind_idx in 0..ControlKind::ALL.len(),
        body in prop::collection::vec(any::<u8>(), 0..=1024),
    ) {
        let mut buf = Vec::with_capacity(1 + body.len());
        buf.push(ControlKind::ALL[kind_idx] as u8);
        buf.extend_from_slice(&body);
        if let Ok(msg) = decode_control(&buf) {
            assert_control_bounded(&msg);
        }
    }

    #[test]
    fn control_body_fuzz_by_flipping_valid_encodings(
        kind_idx in 0..ControlKind::ALL.len(),
        flips in prop::collection::vec((any::<usize>(), any::<u8>()), 1..=8),
    ) {
        let mut buf = valid_control_sample(ControlKind::ALL[kind_idx]);
        for (pos, mask) in flips {
            let idx = pos % buf.len();
            buf[idx] ^= mask;
        }
        if let Ok(msg) = decode_control(&buf) {
            assert_control_bounded(&msg);
        }
    }
}
