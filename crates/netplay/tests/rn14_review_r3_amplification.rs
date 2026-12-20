//! Review R3: repeated `Hello` and `RecordDigest` messages are counted hostile instead of answered or rehashed.
//! A peer could otherwise grow the host's reliable send queue with `Welcome`s, or make a slot owner hash its whole
//! confirmed history once per message.

use game::{Game, Netplay};
use netplay::conformance::Counter;
use netplay::control::{ControlMessage, encode_control};
use netplay::peer::Peer;
use netplay::reliable::ReliableChannel;
use netplay::start::{
    DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup, PROTOCOL_VERSION,
};
use netplay::wire::{Datagram, DatagramKind, Header, encode_datagram};
use netplay::{MatchStart, PeerId, Roster, fingerprint};
use serde_json::json;

fn send_ctrl(
    ch: &mut ReliableChannel,
    from: PeerId,
    match_id: u64,
    msg: &ControlMessage,
    now_ms: u64,
) -> Vec<Vec<u8>> {
    ch.send(encode_control(msg).unwrap()).unwrap();
    let mut segs = Vec::new();
    ch.poll_outgoing(now_ms, 20, &mut segs);
    segs.into_iter()
        .map(|s| {
            let hdr = Header {
                protocol: PROTOCOL_VERSION,
                kind: DatagramKind::Segment,
                flags: 0,
                match_id_low: match_id as u32,
                sender: from,
            };
            encode_datagram(&hdr, &Datagram::Segment(s)).unwrap()
        })
        .collect()
}

#[test]
fn a_repeated_hello_is_counted_hostile_and_not_answered_again() {
    let match_id = 0xCC03_0001u64;
    let host_id = PeerId(1);
    let join_id = PeerId(2);
    let mut seq = 1u64;
    let setup = HostSetup {
        config: json!(null),
        seed: 7,
        launch: None,
        delay: DelayPolicy::Fixed(2),
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Netplay::players(2, 4),
        random: Box::new(move || {
            seq += 1;
            seq
        }),
    };
    let mut host =
        Peer::<Counter>::host(setup, match_id, host_id, &[(host_id, 1), (join_id, 1)]).unwrap();
    let mut ch = ReliableChannel::new();
    let hello = ControlMessage::Hello {
        protocol: PROTOCOL_VERSION,
        engine_version: "test".into(),
        game: Counter::NAME.into(),
    };
    for now in [100, 200, 300] {
        for raw in send_ctrl(&mut ch, join_id, match_id, &hello, now) {
            host.receive(join_id, &raw, now);
        }
    }
    assert_eq!(
        host.status().links.get(&join_id).map(|l| l.hostile_dropped),
        Some(2),
        "only the first Hello is answered"
    );
}

#[test]
fn a_repeated_record_digest_is_counted_hostile() {
    let match_id = 0xCC03_0002u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let roster = Roster::start(p1, &[(p1, 1), (p2, 1)]).unwrap();
    let cfg = json!(null);
    let ms = MatchStart {
        match_id,
        game: Counter::NAME.into(),
        config: cfg.clone(),
        seed: 44,
        launch: None,
        roster,
        input_delay: 2,
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: fingerprint::<Counter>(cfg, 44, None).unwrap(),
        protocol: PROTOCOL_VERSION,
    };
    let state = Counter::init(&None, 44).unwrap();
    let mut peer1 = Peer::<Counter>::resumed(ms, p1, 0, state).unwrap();
    let mut ch = ReliableChannel::new();
    let digest = ControlMessage::RecordDigest { blocks: Vec::new() };
    for now in [100, 200, 300, 400] {
        for raw in send_ctrl(&mut ch, p2, match_id, &digest, now) {
            peer1.receive(p2, &raw, now);
        }
    }
    assert!(peer1.outcome().is_none());
    assert_eq!(
        peer1.status().links.get(&p2).map(|l| l.hostile_dropped),
        Some(3),
        "only the first RecordDigest is compared"
    );
}
