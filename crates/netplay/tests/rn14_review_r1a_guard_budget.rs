//! Regression tests for RN-14 R1a: reliable send capping, rule 17 priority under ping flood,
//! hostile-peer channel isolation, pre-start and atomic input validation, and control body caps.

use game::{ConfigError, DrawList, Game, Inputs, Netplay, StateHasher, TickCtx, View};
use netplay::conformance::Counter;
use netplay::control::{
    ControlError, ControlMessage, MAX_RECORD_DIGEST_BLOCKS, decode_control, encode_control,
};
use netplay::peer::{Dest, JoinRole, LinkCaps, MAX_DATAGRAMS_PER_SEC, Peer, RoomMember};
use netplay::start::{
    DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup, PROTOCOL_VERSION,
};
use netplay::wire::{
    Datagram, DatagramKind, Header, InputsDatagram, MAX_SEGMENT_PAYLOAD, SlotAck, SlotRun,
    decode_datagram, encode_datagram,
};
use netplay::{MatchStart, PeerId, Roster, SlotInput, fingerprint};
use serde_json::json;

struct BigCfgCounter;

impl Game for BigCfgCounter {
    type Config = String;
    type State = <Counter as Game>::State;
    const NAME: &'static str = "big-cfg-counter";
    const TICK_RATE: u32 = Counter::TICK_RATE;
    const NETPLAY: Netplay = Netplay::players(2, 4);

    fn init(_config: &Self::Config, seed: u32) -> Result<Self::State, ConfigError> {
        Counter::init(&None, seed)
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        Counter::tick(state, inputs, ctx);
    }

    fn hash(state: &Self::State, hasher: &mut StateHasher) {
        Counter::hash(state, hasher);
    }

    fn draw(state: &Self::State, out: &mut DrawList) {
        Counter::draw(state, out);
    }

    fn view(state: &Self::State) -> View {
        Counter::view(state)
    }
}

fn header(match_id: u64, kind: DatagramKind, sender: PeerId) -> Header {
    Header {
        protocol: PROTOCOL_VERSION,
        kind,
        flags: 0,
        match_id_low: match_id as u32,
        sender,
    }
}

fn raw_ping(match_id: u64, sender: PeerId, stamp: u32) -> Vec<u8> {
    encode_datagram(
        &header(match_id, DatagramKind::Ping, sender),
        &Datagram::Ping { stamp },
    )
    .unwrap()
}

fn raw_inputs(match_id: u64, sender: PeerId, dg: InputsDatagram) -> Vec<u8> {
    encode_datagram(
        &header(match_id, DatagramKind::Inputs, sender),
        &Datagram::Inputs(dg),
    )
    .unwrap()
}

fn two_peer_start(match_id: u64, p1: PeerId, p2: PeerId) -> MatchStart {
    let roster = Roster::start(p1, &[(p1, 1), (p2, 1)]).unwrap();
    let fp = fingerprint::<Counter>(json!(null), 1, None).unwrap();
    MatchStart {
        match_id,
        game: Counter::NAME.into(),
        config: json!(null),
        seed: 1,
        launch: None,
        roster,
        input_delay: 2,
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: fp,
        protocol: PROTOCOL_VERSION,
    }
}

#[test]
fn ping_flood_cannot_starve_priority_one_inputs_or_reliable_control() {
    let match_id = 0xAA01_0001u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let ms = two_peer_start(match_id, p1, p2);
    let s = Counter::init(&None, 1).unwrap();
    let mut p1_peer = Peer::<Counter>::resumed(ms, p1, 10, s).unwrap();

    // Flood p1 with 250 Pings from multiple peers within one update cycle.
    // Rule 17: Pongs are lowest priority and must NOT exhaust the 200/s budget before Inputs!
    let now_ms = 1000;
    for i in 0..250u32 {
        let sender = PeerId(100 + (i % 80) as u16);
        p1_peer.receive(sender, &raw_ping(match_id, sender, i + 1), now_ms);
    }
    let mut sample = |_: &_| vec![SlotInput::default()];
    p1_peer.update(1, now_ms, &mut sample);
    let mut out = Vec::new();
    p1_peer.drain(&mut out);

    assert!(
        out.len() <= MAX_DATAGRAMS_PER_SEC,
        "must not exceed 200/s total budget, got {}",
        out.len()
    );
    let first_is_inputs = out
        .first()
        .is_some_and(|(_, raw)| matches!(decode_datagram(raw), Ok((_, Datagram::Inputs(_)))));
    assert!(
        first_is_inputs,
        "Priority 1 Inputs must be emitted ahead of Pong replies under ping flood"
    );
}

#[test]
fn hostile_attacker_never_receives_checksum_segments() {
    let match_id = 0xAA01_0002u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let attacker = PeerId(99);
    let ms = two_peer_start(match_id, p1, p2);
    let s = Counter::init(&None, 1).unwrap();
    let mut peer = Peer::<Counter>::resumed(ms, p1, 29, s).unwrap();

    peer.receive(attacker, &[0xFF, 0x00, 0x01], 100);
    assert_eq!(peer.status().links[&attacker].hostile_dropped, 1);

    // Feed p2 inputs for ticks 29..=32 so tick 30 confirms and emits Checksum.
    let inp_dg = InputsDatagram {
        roster_epoch: 0,
        current_tick: 32,
        ping_stamp: 1,
        advantage: 0,
        acks: Vec::new(),
        echoes: Vec::new(),
        runs: vec![SlotRun {
            slot: 1,
            first_tick: 29,
            inputs: vec![SlotInput::default(); 4],
        }],
    };
    peer.receive(p2, &raw_inputs(match_id, p2, inp_dg), 120);
    let mut sample = |_: &_| vec![SlotInput::default()];
    peer.update(4, 120, &mut sample);
    let mut out = Vec::new();
    peer.drain(&mut out);

    let sent_to_attacker = out.iter().any(|(dest, _)| *dest == Dest::Peer(attacker));
    assert!(
        !sent_to_attacker,
        "honest peer must never send Checksum or reliable segments to a hostile attacker"
    );
    let sent_to_p2 = out.iter().any(|(dest, _)| *dest == Dest::Peer(p2));
    assert!(sent_to_p2, "honest peer must still send Checksum to p2");
}

#[test]
fn prestart_inputs_for_spectator_or_from_host_are_not_counted_hostile() {
    let match_id = 0xAA01_0003u64;
    let host = PeerId(1);
    let joiner = PeerId(2);
    let spec = PeerId(3);
    let unknown = PeerId(77);
    let members = vec![
        RoomMember {
            peer: host,
            name: "host".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
        RoomMember {
            peer: joiner,
            name: "joiner".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
    ];

    let mut spec_peer = Peer::<Counter>::join(match_id, host, spec, JoinRole::Spectate, &members);
    let mut join_peer = Peer::<Counter>::join(match_id, host, joiner, JoinRole::Start, &members);

    let host_inp = raw_inputs(
        match_id,
        host,
        InputsDatagram {
            roster_epoch: 0,
            current_tick: 0,
            ping_stamp: 1,
            advantage: 0,
            acks: Vec::new(),
            echoes: Vec::new(),
            runs: vec![SlotRun {
                slot: 0,
                first_tick: 2,
                inputs: vec![SlotInput::default()],
            }],
        },
    );
    let unknown_inp = raw_inputs(
        match_id,
        unknown,
        InputsDatagram {
            roster_epoch: 0,
            current_tick: 0,
            ping_stamp: 1,
            advantage: 0,
            acks: Vec::new(),
            echoes: Vec::new(),
            runs: vec![SlotRun {
                slot: 0,
                first_tick: 2,
                inputs: vec![SlotInput::default()],
            }],
        },
    );

    // Spectator ignores pre-start Inputs without counting even from unknown/host.
    spec_peer.receive(host, &host_inp, 100);
    spec_peer.receive(unknown, &unknown_inp, 101);
    assert_eq!(spec_peer.status().links[&host].hostile_dropped, 0);
    assert!(
        !spec_peer.status().links.contains_key(&unknown)
            || spec_peer.status().links[&unknown].hostile_dropped == 0
    );

    // Starting joiner ignores racing host Inputs before MatchStart, but still counts unknown Inputs.
    join_peer.receive(host, &host_inp, 100);
    join_peer.receive(unknown, &unknown_inp, 101);
    assert_eq!(join_peer.status().links[&host].hostile_dropped, 0);
    assert_eq!(join_peer.status().links[&unknown].hostile_dropped, 1);
}

#[test]
fn hostile_inputs_with_invalid_run_do_not_mutate_sync_or_acks() {
    let match_id = 0xAA01_0004u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let ms = two_peer_start(match_id, p1, p2);
    let s = Counter::init(&None, 1).unwrap();
    let mut peer = Peer::<Counter>::resumed(ms, p1, 0, s).unwrap();

    // p2 sends a datagram containing a valid ack + high current_tick + an unowned slot 0 run.
    let bad = raw_inputs(
        match_id,
        p2,
        InputsDatagram {
            roster_epoch: 0,
            current_tick: 50,
            ping_stamp: 9,
            advantage: 7,
            acks: vec![SlotAck {
                peer: p1,
                slot: 0,
                tick: 40,
            }],
            echoes: Vec::new(),
            runs: vec![SlotRun {
                slot: 0, // unowned by p2!
                first_tick: 2,
                inputs: vec![SlotInput::default()],
            }],
        },
    );
    peer.receive(p2, &bad, 100);
    let link = &peer.status().links[&p2];
    assert_eq!(link.hostile_dropped, 1);
    assert_eq!(
        link.last_tick_heard, None,
        "dropped hostile Inputs must not update last_tick_heard"
    );
    assert_eq!(
        link.advantage, 0,
        "dropped hostile Inputs must not mutate advantage"
    );

    // Also test far-ahead run (> current + P + 64) from owned slot 1.
    let far = raw_inputs(
        match_id,
        p2,
        InputsDatagram {
            roster_epoch: 0,
            current_tick: 999,
            ping_stamp: 10,
            advantage: 12,
            acks: vec![],
            echoes: vec![],
            runs: vec![SlotRun {
                slot: 1,
                first_tick: 1000,
                inputs: vec![SlotInput::default()],
            }],
        },
    );
    peer.receive(p2, &far, 110);
    let link = &peer.status().links[&p2];
    assert_eq!(link.hostile_dropped, 2);
    assert_eq!(link.last_tick_heard, None);
    assert_eq!(link.advantage, 0);
}

#[test]
fn control_at_cap_record_digest_and_seat_roundtrip_and_encode_checks_caps() {
    // Worst-case at-cap RecordDigest: 65,536 entries with 10-digit ticks and 20-digit hashes (~2.2 MiB).
    let blocks: Vec<(u32, u64)> = (0..MAX_RECORD_DIGEST_BLOCKS as u32)
        .map(|i| (1_000_000_000 + i * 30, u64::MAX - u64::from(i)))
        .collect();
    let rd = ControlMessage::RecordDigest { blocks };
    let encoded_rd = encode_control(&rd).expect("at-cap RecordDigest must encode");
    let decoded_rd = decode_control(&encoded_rd).expect("at-cap RecordDigest must decode");
    assert_eq!(decoded_rd, rd);

    // Worst-case at-cap Seat: 4 slots each with 1024 roster changes (~78 KiB).
    let mut roster = Roster::start(PeerId(1), &[(PeerId(1), 4)]).unwrap();
    for i in 0..1023u32 {
        let tick = 100_000_000 + i * 10;
        let present = i % 2 == 1;
        for slot in 0..4usize {
            roster.changes[slot].push((tick, present));
        }
    }
    let seat = ControlMessage::Seat {
        slots: 0b1111,
        token: u64::MAX,
        roster,
    };
    let encoded_seat = encode_control(&seat).expect("at-cap Seat must encode");
    let decoded_seat = decode_control(&encoded_seat).expect("at-cap Seat must decode");
    assert_eq!(decoded_seat, seat);

    // encode_control must reject JSON bodies exceeding the per-kind cap (e.g., Hello > 1024 bytes).
    let oversized_hello = ControlMessage::Hello {
        protocol: PROTOCOL_VERSION,
        engine_version: "v".repeat(2000),
        game: "counter".into(),
    };
    assert!(
        matches!(
            encode_control(&oversized_hello),
            Err(ControlError::TooLarge { .. })
        ),
        "encode_control must enforce per-kind JSON body cap"
    );
}

#[test]
fn tight_budget_preserves_pending_reliable_segments_before_rto() {
    let match_id = 0xAA01_0006u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let big_setup = HostSetup {
        config: json!("x".repeat(MAX_SEGMENT_PAYLOAD * 16)),
        seed: 7,
        launch: None,
        delay: DelayPolicy::Fixed(2),
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Netplay::players(2, 4),
        random: Box::new(|| 42),
    };
    let mut host =
        Peer::<BigCfgCounter>::host(big_setup, match_id, p1, &[(p1, 1), (p2, 1)]).unwrap();
    let mut s = |_: &_| vec![];
    // Consume 195 slots at t = 200..394 (they age out at t = 1200..1394).
    for i in 0..195u32 {
        let sender = PeerId(500 + (i % 60) as u16);
        let t = 200 + u64::from(i);
        host.receive(sender, &raw_ping(match_id, sender, i + 1), t);
        host.update(0, t, &mut s);
    }
    let mut discard = Vec::new();
    host.drain(&mut discard);

    // At t = 1195, only 5 total budget slots remain! Deliver Hello from p2 -> queues 17+ Welcome segments.
    let mut joiner = Peer::<BigCfgCounter>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &[
            RoomMember {
                peer: p1,
                name: "p1".into(),
                slots: 1,
                links: LinkCaps::RELAY_ONLY,
            },
            RoomMember {
                peer: p2,
                name: "p2".into(),
                slots: 1,
                links: LinkCaps::RELAY_ONLY,
            },
        ],
    );
    joiner.update(0, 1195, &mut s);
    let mut j_out = Vec::new();
    joiner.drain(&mut j_out);
    for (_, raw) in j_out {
        host.receive(p2, &raw, 1195);
    }

    host.update(0, 1195, &mut s);
    let mut h_out1 = Vec::new();
    host.drain(&mut h_out1);

    // 25 ms later (t = 1220, strictly < 2*50=100ms initial RTO!), 21 budget slots have refilled.
    // Unsent segments must still be pending and emit immediately with contiguous seq numbers!
    host.update(0, 1220, &mut s);
    let mut h_out2 = Vec::new();
    host.drain(&mut h_out2);

    let mut seqs = Vec::new();
    for (_, raw) in h_out1.into_iter().chain(h_out2) {
        if let Ok((_, Datagram::Segment(seg))) = decode_datagram(&raw)
            && seg.seq > 0
        {
            seqs.push(seg.seq);
        }
    }
    assert!(
        seqs.len() >= 15,
        "segments beyond budget must remain pending and emit once budget refills (before RTO), got {seqs:?}"
    );
    for (idx, &seq) in seqs.iter().enumerate() {
        assert_eq!(seq, (idx + 1) as u32, "expected contiguous seqs: {seqs:?}");
    }
}

#[test]
fn poll_outgoing_capped_preserves_pending_and_ack_dirty() {
    use netplay::reliable::ReliableChannel;
    use netplay::wire::{SEG_FIRST, SEG_LAST, SegmentDatagram};

    let mut ch = ReliableChannel::new();
    // Receive a segment so ack_dirty becomes true.
    let mut delivered = Vec::new();
    ch.receive(
        SegmentDatagram {
            seq: 1,
            ack: 0,
            frag_flags: SEG_FIRST | SEG_LAST,
            payload: vec![1, 2, 3],
        },
        10,
        &mut delivered,
    )
    .unwrap();
    // Cap 0 must leave ack_dirty intact so cap 1 emits the pure ACK!
    let mut out = Vec::new();
    ch.poll_outgoing_capped(10, 50, 0, &mut out);
    assert!(out.is_empty());
    ch.poll_outgoing_capped(10, 50, 1, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].seq, 0);
    assert_eq!(out[0].ack, 1);

    // Queue a 4-segment message, poll with cap 2, confirm 2 remain pending (not dropped).
    ch.send(vec![0xAB; MAX_SEGMENT_PAYLOAD * 3 + 10]).unwrap();
    assert_eq!(ch.pending_count(), 4);
    out.clear();
    ch.poll_outgoing_capped(20, 50, 2, &mut out);
    assert_eq!(out.len(), 2);
    assert_eq!(ch.pending_count(), 2);
    out.clear();
    ch.poll_outgoing_capped(20, 50, 2, &mut out);
    assert_eq!(out.len(), 2);
    assert_eq!(ch.pending_count(), 0);
    assert_eq!((out[0].seq, out[1].seq), (3, 4));
}
