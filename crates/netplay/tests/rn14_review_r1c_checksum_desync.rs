//! Regression tests for RN-14 R1c: RecordDigest full-block desync window, ReplayChunk absolute-tick
//! alignment and truncation, 10s desync exchange timeout partial flag, spectator local-only desync
//! and forged Desync rejection, and checksum alignment/replay guards.

use fixed::StateHash;
use game::{Game, Netplay};
use netplay::conformance::{Counter, CounterDrift};
use netplay::control::{ControlMessage, decode_control, encode_control};
use netplay::peer::{DESYNC_EXCHANGE_TIMEOUT_MS, MatchEnd, Peer};
use netplay::reliable::ReliableChannel;
use netplay::start::{DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, PROTOCOL_VERSION};
use netplay::wire::{
    Datagram, DatagramKind, Header, InputsDatagram, SlotRun, decode_datagram, encode_datagram,
};
use netplay::{MatchStart, PeerId, Roster, SlotInput, fingerprint};
use serde_json::json;

fn make_start(match_id: u64, p1: PeerId, p2: PeerId, drift_at: Option<u32>) -> MatchStart {
    let roster = Roster::start(p1, &[(p1, 1), (p2, 1)]).unwrap();
    let cfg = json!(drift_at);
    let fp = fingerprint::<Counter>(cfg.clone(), 44, None).unwrap();
    MatchStart {
        match_id,
        game: Counter::NAME.into(),
        config: cfg,
        seed: 44,
        launch: None,
        roster,
        input_delay: 2,
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: fp,
        protocol: PROTOCOL_VERSION,
    }
}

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

fn feed_inputs(
    peer: &mut Peer<impl Game>,
    match_id: u64,
    from: PeerId,
    slot: u8,
    from_t: u32,
    count: usize,
    now_ms: u64,
) {
    let dg = InputsDatagram {
        roster_epoch: 0,
        current_tick: from_t + count as u32,
        ping_stamp: 1,
        advantage: 0,
        acks: Vec::new(),
        echoes: Vec::new(),
        runs: vec![SlotRun {
            slot,
            first_tick: from_t,
            inputs: vec![SlotInput::default(); count],
        }],
    };
    let raw = encode_datagram(
        &Header {
            protocol: PROTOCOL_VERSION,
            kind: DatagramKind::Inputs,
            flags: 0,
            match_id_low: match_id as u32,
            sender: from,
        },
        &Datagram::Inputs(dg),
    )
    .unwrap();
    peer.receive(from, &raw, now_ms);
}

#[test]
fn record_digest_mismatch_inside_block_finds_exact_differing_tick() {
    let match_id = 0xCC01_0001u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    // Drift at tick 45, strictly inside aligned block 30..=59 (checksum_every = 30).
    let ms = make_start(match_id, p1, p2, Some(45));
    let s1 = Counter::init(&Some(45), 44).unwrap();
    let s2 = CounterDrift::init(&Some(45), 44).unwrap();
    let mut peer1 = Peer::<Counter>::resumed(ms.clone(), p1, 30, s1).unwrap();
    let mut peer2 = Peer::<CounterDrift>::resumed(ms, p2, 30, s2).unwrap();
    let mut sample = |_: &_| vec![SlotInput::default()];

    // Confirm ticks 30..=59 on both peers WITHOUT delivering tick-30 Checksum yet (only Inputs).
    feed_inputs(&mut peer1, match_id, p2, 1, 30, 32, 100);
    feed_inputs(&mut peer2, match_id, p1, 0, 30, 32, 100);
    for step in 0..30u64 {
        peer1.update(1, 100 + step * 17, &mut sample);
        peer2.update(1, 100 + step * 17, &mut sample);
    }
    let mut out1 = Vec::new();
    let mut out2 = Vec::new();
    peer1.drain(&mut out1);
    peer2.drain(&mut out2);
    assert_eq!(peer1.timeline().unwrap().confirmed(), Some(59));
    assert_eq!(peer2.timeline().unwrap().confirmed(), Some(59));

    // Now exchange RecordDigest over block 30..=59 (and reliable segments thereafter).
    // Reset channels by sending only the RecordDigest from peer2 -> peer1 and pumping full exchange.
    peer2.send_record_digest(Some(59));
    // Re-deliver any earlier reliable segments (tick 30 Checksum matches!) plus RecordDigest.
    for (_, raw) in out1 {
        if matches!(decode_datagram(&raw), Ok((_, Datagram::Segment(_)))) {
            peer2.receive(p1, &raw, 700);
        }
    }
    for (_, raw) in out2 {
        if matches!(decode_datagram(&raw), Ok((_, Datagram::Segment(_)))) {
            peer1.receive(p2, &raw, 700);
        }
    }
    for step in 0..40u64 {
        let t = 720 + step * 20;
        peer1.update(1, t, &mut sample);
        peer2.update(1, t, &mut sample);
        let mut o1 = Vec::new();
        let mut o2 = Vec::new();
        peer1.drain(&mut o1);
        peer2.drain(&mut o2);
        for (_, raw) in o1 {
            peer2.receive(p1, &raw, t + 5);
        }
        for (_, raw) in o2 {
            peer1.receive(p2, &raw, t + 5);
        }
        if peer1.outcome().is_some() && peer2.outcome().is_some() {
            break;
        }
    }

    assert!(
        matches!(peer1.outcome(), Some(MatchEnd::Desync { tick: 59, .. })),
        "RecordDigest mismatch in 30..=59 must desync at block end 59, got {:?}",
        peer1.outcome()
    );
    let rep = peer1.desync_report().expect("peer1 DesyncReport");
    assert_eq!(
        rep.first_differing_tick,
        Some(45),
        "must capture exact divergence at tick 45 inside block 30..=59, got {rep:?}"
    );
    assert!(!rep.partial);
}

#[test]
fn replay_chunk_alignment_handles_late_start_and_trailing_hashes() {
    let match_id = 0xCC01_0002u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let ms = make_start(match_id, p1, p2, None);
    let s1 = Counter::init(&None, 44).unwrap();
    let mut peer1 = Peer::<Counter>::resumed(ms, p1, 30, s1).unwrap();
    let mut sample = |_: &_| vec![SlotInput::default()];

    // Confirm ticks 30..=59 on peer1.
    feed_inputs(&mut peer1, match_id, p2, 1, 30, 32, 100);
    for step in 0..30u64 {
        peer1.update(1, 100 + step * 17, &mut sample);
    }
    let mut discard = Vec::new();
    peer1.drain(&mut discard);

    // Build remote hashes starting LATE at tick 40 (win_start is 30), matching 40..=44,
    // differing at 45, plus 10 bogus trailing hashes past desync_tick 59!
    let mut remote_hashes = Vec::new();
    for t in 40..=59u32 {
        let mut h = peer1.timeline().unwrap().confirmed_hash(t).unwrap();
        if t >= 45 {
            h.a = h.a.wrapping_add(1);
        }
        remote_hashes.push(h);
    }
    for extra in 0..10u32 {
        remote_hashes.push(StateHash { a: extra, b: 99 });
    }

    let mut ch = ReliableChannel::new();
    for raw in send_ctrl(
        &mut ch,
        p2,
        match_id,
        &ControlMessage::Desync {
            tick: 59,
            reason: "test alignment".into(),
        },
        700,
    ) {
        peer1.receive(p2, &raw, 700);
    }
    for raw in send_ctrl(
        &mut ch,
        p2,
        match_id,
        &ControlMessage::ReplayChunk {
            start_tick: 40,
            hashes: remote_hashes,
        },
        710,
    ) {
        peer1.receive(p2, &raw, 710);
    }
    // Pump reliable acks back to peer1 so exchange finishes cleanly.
    for step in 0..20u64 {
        let t = 720 + step * 20;
        peer1.update(0, t, &mut sample);
        let mut o1 = Vec::new();
        peer1.drain(&mut o1);
        let mut delivered = Vec::new();
        for (_, raw) in o1 {
            if let Ok((_, Datagram::Segment(seg))) = decode_datagram(&raw) {
                let _ = ch.receive(seg, t, &mut delivered);
            }
        }
        let mut ack_segs = Vec::new();
        ch.poll_outgoing(t, 20, &mut ack_segs);
        for seg in ack_segs {
            let raw = encode_datagram(
                &Header {
                    protocol: PROTOCOL_VERSION,
                    kind: DatagramKind::Segment,
                    flags: 0,
                    match_id_low: match_id as u32,
                    sender: p2,
                },
                &Datagram::Segment(seg),
            )
            .unwrap();
            peer1.receive(p2, &raw, t);
        }
        if peer1.outcome().is_some() {
            break;
        }
    }

    let rep = peer1.desync_report().expect("peer1 DesyncReport");
    assert!(rep.partial, "late-starting chunk must set partial = true");
    assert_eq!(
        rep.window_start, 40,
        "aligned window_start must advance to 40"
    );
    assert_eq!(rep.desync_tick, 59);
    assert_eq!(
        rep.first_differing_tick,
        Some(45),
        "must not shift tick indices; divergence is at tick 45, got {rep:?}"
    );
    assert_eq!(rep.hashes[&p1].len(), 20);
    assert_eq!(
        rep.hashes[&p2].len(),
        20,
        "trailing hashes past desync_tick must be truncated"
    );
}

#[test]
fn desync_exchange_timeout_after_10s_sets_partial_report() {
    let match_id = 0xCC01_0003u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let ms = make_start(match_id, p1, p2, None);
    let s1 = Counter::init(&None, 44).unwrap();
    let mut peer1 = Peer::<Counter>::resumed(ms, p1, 0, s1).unwrap();
    let mut sample = |_: &_| vec![SlotInput::default()];

    // Trigger desync via Desync from p2, then never send ReplayChunk or ACKs.
    let mut ch = ReliableChannel::new();
    for raw in send_ctrl(
        &mut ch,
        p2,
        match_id,
        &ControlMessage::Desync {
            tick: 30,
            reason: "silent remote".into(),
        },
        1000,
    ) {
        peer1.receive(p2, &raw, 1000);
    }
    peer1.update(0, 1000 + DESYNC_EXCHANGE_TIMEOUT_MS - 1, &mut sample);
    assert!(peer1.outcome().is_none(), "must not time out before 10s");

    peer1.update(0, 1000 + DESYNC_EXCHANGE_TIMEOUT_MS, &mut sample);
    assert!(matches!(
        peer1.outcome(),
        Some(MatchEnd::Desync { tick: 30, .. })
    ));
    let rep = peer1.desync_report().expect("partial report on timeout");
    assert!(
        rep.partial,
        "10s desync exchange timeout must mark report partial"
    );
}

#[test]
fn spectator_stops_locally_without_sending_desync_and_forged_desync_is_counted_hostile() {
    let match_id = 0xCC01_0004u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let spec = PeerId(3);
    let ms = make_start(match_id, p1, p2, None);
    let s = Counter::init(&None, 44).unwrap();

    // Part A: Spectator (owns 0 slots) advances tick 0 (pre-seeded by input_delay=2) so tick 0 confirms,
    // then receives a mismatched Checksum from host p1.
    let mut watcher = Peer::<Counter>::resumed(ms.clone(), spec, 0, s.clone()).unwrap();
    let mut sample = |_: &_| Vec::new();
    watcher.update(1, 100, &mut sample);
    assert_eq!(watcher.timeline().unwrap().confirmed(), Some(0));
    let mut hc = ReliableChannel::new();
    let bad_hash = StateHash {
        a: 0xDEAD,
        b: 0xBEEF,
    };
    for raw in send_ctrl(
        &mut hc,
        p1,
        match_id,
        &ControlMessage::Checksum {
            tick: 0,
            hash: bad_hash,
        },
        120,
    ) {
        watcher.receive(p1, &raw, 120);
    }
    watcher.update(0, 140, &mut sample);
    assert!(
        matches!(watcher.outcome(), Some(MatchEnd::Desync { tick: 0, .. })),
        "spectator must stop locally on checksum mismatch"
    );
    assert!(watcher.desync_report().is_some());
    // Verify spectator sent NO Desync or ReplayChunk control messages!
    let mut w_out = Vec::new();
    watcher.drain(&mut w_out);
    let mut rx = ReliableChannel::new();
    let mut delivered = Vec::new();
    for (_, raw) in w_out {
        if let Ok((_, Datagram::Segment(seg))) = decode_datagram(&raw) {
            let _ = rx.receive(seg, 140, &mut delivered);
        }
    }
    let sent_desync_or_chunk = delivered.iter().any(|b| {
        matches!(
            decode_control(b),
            Ok(ControlMessage::Desync { .. } | ControlMessage::ReplayChunk { .. })
        )
    });
    assert!(
        !sent_desync_or_chunk,
        "spectator must never send Desync or ReplayChunk (rule 23)"
    );

    // Part B: Forged Desync from spectator to slot owner p1 is dropped and counted hostile (rule 36).
    let mut owner = Peer::<Counter>::resumed(ms, p1, 0, s).unwrap();
    let mut sc = ReliableChannel::new();
    for raw in send_ctrl(
        &mut sc,
        spec,
        match_id,
        &ControlMessage::Desync {
            tick: 0,
            reason: "forged".into(),
        },
        200,
    ) {
        owner.receive(spec, &raw, 200);
    }
    assert!(
        owner.outcome().is_none(),
        "forged spectator Desync must not end match"
    );
    assert_eq!(
        owner.status().links[&spec].hostile_dropped,
        1,
        "forged spectator Desync must be counted hostile"
    );
}

#[test]
fn non_aligned_checksum_tick_is_counted_hostile() {
    let match_id = 0xCC01_0005u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let ms = make_start(match_id, p1, p2, None);
    let s = Counter::init(&None, 44).unwrap();
    let mut peer1 = Peer::<Counter>::resumed(ms, p1, 0, s).unwrap();
    let mut c2 = ReliableChannel::new();

    // checksum_every is 30; tick 17 is not aligned and must be dropped & counted hostile!
    for raw in send_ctrl(
        &mut c2,
        p2,
        match_id,
        &ControlMessage::Checksum {
            tick: 17,
            hash: StateHash { a: 1, b: 2 },
        },
        100,
    ) {
        peer1.receive(p2, &raw, 100);
    }
    assert!(peer1.outcome().is_none());
    assert_eq!(
        peer1.status().links[&p2].hostile_dropped,
        1,
        "non-checksum-aligned tick must be counted hostile"
    );
    let _ = Netplay::players(2, 4);
}
