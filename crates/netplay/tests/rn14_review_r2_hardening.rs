//! Regression tests for RN-14 R2: 120 Hz/240 Hz Inputs send pacing (no 500ms blackouts),
//! flush_reliable member priority & silent-attacker Segment flood isolation, and per-peer
//! pending checksum isolation with immediate confirmed-tick comparison.

use fixed::StateHash;
use game::Game;
use netplay::clock::OwedTicks;
use netplay::conformance::Counter;
use netplay::control::{ControlMessage, encode_control};
use netplay::peer::{
    Dest, HOSTILE_LIMIT, KEEPALIVE_INTERVAL_MS, MAX_INPUT_DATAGRAMS_PER_SEC, MatchEnd, Peer,
};
use netplay::reliable::ReliableChannel;
use netplay::start::{DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, PROTOCOL_VERSION};
use netplay::wire::{
    Datagram, DatagramKind, Header, SEG_FIRST, SEG_LAST, SegmentDatagram, decode_datagram,
    encode_datagram,
};
use netplay::{MatchStart, PeerId, Roster, SlotInput, fingerprint};
use serde_json::json;
use std::collections::VecDeque;

fn two_peer_start(match_id: u64, p1: PeerId, p2: PeerId) -> MatchStart {
    let roster = Roster::start(p1, &[(p1, 1), (p2, 1)]).unwrap();
    let fp = fingerprint::<Counter>(json!(null), 55, None).unwrap();
    MatchStart {
        match_id,
        game: Counter::NAME.into(),
        config: json!(null),
        seed: 55,
        launch: None,
        roster,
        input_delay: 2,
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: fp,
        protocol: PROTOCOL_VERSION,
    }
}

fn three_peer_start(match_id: u64, p1: PeerId, p2: PeerId, p3: PeerId) -> MatchStart {
    let roster = Roster::start(p1, &[(p1, 1), (p2, 1), (p3, 1)]).unwrap();
    let fp = fingerprint::<Counter>(json!(null), 55, None).unwrap();
    MatchStart {
        match_id,
        game: Counter::NAME.into(),
        config: json!(null),
        seed: 55,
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

#[test]
fn high_refresh_120hz_paces_inputs_without_500ms_blackouts_or_stalls() {
    let match_id = 0xDD02_0001u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let ms = two_peer_start(match_id, p1, p2);
    let s = Counter::init(&None, 55).unwrap();
    let mut peer1 = Peer::<Counter>::resumed(ms.clone(), p1, 0, s.clone()).unwrap();
    let mut peer2 = Peer::<Counter>::resumed(ms, p2, 0, s).unwrap();
    let mut clk1 = OwedTicks::new(Counter::TICK_RATE, DEFAULT_PREDICTION);
    let mut clk2 = OwedTicks::new(Counter::TICK_RATE, DEFAULT_PREDICTION);
    let mut sample = |_: &_| vec![SlotInput::default()];

    // Simulate 40 ms RTT (20 ms one-way) with 120 Hz frames (8_333 us) over 2.5 seconds.
    let one_way_ms = 20u64;
    let mut in_flight: VecDeque<(u64, PeerId, PeerId, Vec<u8>)> = VecDeque::new();
    let mut p1_input_times: Vec<u64> = Vec::new();
    let mut now_us = 0u64;
    let mut st1 = false;
    let mut st2 = false;

    for _ in 0..300 {
        now_us += 8_333;
        let now_ms = now_us / 1000;
        while in_flight
            .front()
            .is_some_and(|&(arr, _, _, _)| arr <= now_ms)
        {
            let (_, from, to, raw) = in_flight.pop_front().unwrap();
            if to == p1 {
                peer1.receive(from, &raw, now_ms);
            } else {
                peer2.receive(from, &raw, now_ms);
            }
        }
        let d1 = clk1.advance(8_333_000, st1);
        let u1 = peer1.update(d1, now_ms, &mut sample);
        clk1.consume(u1.ticks_run, u1.slowed, u1.stalled);
        st1 = u1.stalled;

        let d2 = clk2.advance(8_333_000, st2);
        let u2 = peer2.update(d2, now_ms, &mut sample);
        clk2.consume(u2.ticks_run, u2.slowed, u2.stalled);
        st2 = u2.stalled;

        let mut o1 = Vec::new();
        peer1.drain(&mut o1);
        for (_, raw) in o1 {
            if matches!(decode_datagram(&raw), Ok((_, Datagram::Inputs(_)))) {
                p1_input_times.push(now_ms);
            }
            in_flight.push_back((now_ms + one_way_ms, p1, p2, raw));
        }
        let mut o2 = Vec::new();
        peer2.drain(&mut o2);
        for (_, raw) in o2 {
            in_flight.push_back((now_ms + one_way_ms, p2, p1, raw));
        }
        assert!(
            peer1.status().waiting_for.is_empty(),
            "healthy 40ms link at 120Hz must never trip waiting_for (at {now_ms}ms)"
        );
        assert!(
            peer2.status().waiting_for.is_empty(),
            "healthy 40ms link at 120Hz must never trip waiting_for (at {now_ms}ms)"
        );
    }

    assert!(p1_input_times.len() >= 100);
    // Max inter-Inputs gap must stay strictly <= KEEPALIVE_INTERVAL_MS (100 ms), no 500ms blackouts!
    let max_gap = p1_input_times
        .windows(2)
        .map(|w| w[1].saturating_sub(w[0]))
        .max()
        .unwrap_or(0);
    assert!(
        max_gap <= KEEPALIVE_INTERVAL_MS,
        "120 Hz Inputs send gap {max_gap} ms exceeded rule 17 keep-alive {KEEPALIVE_INTERVAL_MS} ms"
    );
    // And sliding 1s window must still stay <= 60/s.
    let mut lo = 0;
    for hi in 0..p1_input_times.len() {
        while p1_input_times[hi].saturating_sub(p1_input_times[lo]) >= 1000 {
            lo += 1;
        }
        assert!(hi - lo < MAX_INPUT_DATAGRAMS_PER_SEC);
    }
    assert_eq!(
        peer1.status().stalls,
        0,
        "healthy 40ms link at 120Hz must not stall"
    );
    assert_eq!(
        peer2.status().stalls,
        0,
        "healthy 40ms link at 120Hz must not stall"
    );
}

#[test]
fn hostile_low_peer_id_segment_flood_cannot_starve_honest_member_reliable_segments() {
    let match_id = 0xDD02_0002u64;
    // Honest players have HIGHER PeerIds (10, 20) than hostile non-members (1..=4).
    let p1 = PeerId(10);
    let p2 = PeerId(20);
    let attackers = [PeerId(1), PeerId(2), PeerId(3), PeerId(4)];
    let ms = two_peer_start(match_id, p1, p2);
    let s = Counter::init(&None, 55).unwrap();
    let mut peer1 = Peer::<Counter>::resumed(ms, p1, 0, s).unwrap();
    let mut sample = |_: &_| vec![SlotInput::default()];

    // Each attacker sends HOSTILE_LIMIT + 10 valid-framing Segments with invalid control tag 0xFF.
    let mut seq = 1u32;
    let mut now_ms = 1000u64;
    for _ in 0..(HOSTILE_LIMIT + 10) {
        now_ms += 20;
        for &att in &attackers {
            let seg = SegmentDatagram {
                seq,
                ack: 0,
                frag_flags: SEG_FIRST | SEG_LAST,
                payload: vec![0xFF, 0x00],
            };
            let raw = encode_datagram(
                &Header {
                    protocol: PROTOCOL_VERSION,
                    kind: DatagramKind::Segment,
                    flags: 0,
                    match_id_low: match_id as u32,
                    sender: att,
                },
                &Datagram::Segment(seg),
            )
            .unwrap();
            peer1.receive(att, &raw, now_ms);
        }
        seq += 1;
    }
    let mut discard = Vec::new();
    peer1.update(0, now_ms, &mut sample);
    peer1.drain(&mut discard);

    for &att in &attackers {
        assert!(
            peer1.status().links[&att].silent,
            "attacker {att:?} must be silent"
        );
    }

    // Now flood 60 more Segments from each silent attacker while p1 also queues a RecordDigest to p2!
    now_ms += 1100; // fresh budget window
    for _ in 0..60 {
        for &att in &attackers {
            let seg = SegmentDatagram {
                seq,
                ack: 0,
                frag_flags: SEG_FIRST | SEG_LAST,
                payload: vec![0xFF, 0x00],
            };
            let raw = encode_datagram(
                &Header {
                    protocol: PROTOCOL_VERSION,
                    kind: DatagramKind::Segment,
                    flags: 0,
                    match_id_low: match_id as u32,
                    sender: att,
                },
                &Datagram::Segment(seg),
            )
            .unwrap();
            peer1.receive(att, &raw, now_ms);
        }
        seq += 1;
    }
    peer1.send_record_digest(None);
    peer1.update(1, now_ms, &mut sample);
    let mut out = Vec::new();
    peer1.drain(&mut out);

    let sent_to_attacker = out
        .iter()
        .any(|(d, _)| attackers.iter().any(|&att| *d == Dest::Peer(att)));
    assert!(
        !sent_to_attacker,
        "silent non-member attackers must receive zero further ACK segments"
    );
    let sent_to_p2 = out.iter().any(|(d, _)| *d == Dest::Peer(p2));
    assert!(
        sent_to_p2,
        "honest member p2 must still receive reliable control segments despite low-PeerId attacker flood"
    );

    // Also verify non-silent watcher (PeerId 5 < PeerId 20) is flushed AFTER member p2!
    let watcher = PeerId(5);
    let w_seg = SegmentDatagram {
        seq: 1,
        ack: 0,
        frag_flags: SEG_FIRST | SEG_LAST,
        payload: encode_control(&ControlMessage::Hello {
            protocol: PROTOCOL_VERSION,
            engine_version: "1.0".into(),
            game: Counter::NAME.into(),
        })
        .unwrap(),
    };
    let w_raw = encode_datagram(
        &Header {
            protocol: PROTOCOL_VERSION,
            kind: DatagramKind::Segment,
            flags: 0,
            match_id_low: match_id as u32,
            sender: watcher,
        },
        &Datagram::Segment(w_seg),
    )
    .unwrap();
    peer1.receive(watcher, &w_raw, now_ms + 20);
    peer1.send_record_digest(None);
    peer1.update(0, now_ms + 20, &mut sample);
    let mut out2 = Vec::new();
    peer1.drain(&mut out2);
    let p2_pos = out2.iter().position(|(d, _)| *d == Dest::Peer(p2));
    let w_pos = out2.iter().position(|(d, _)| *d == Dest::Peer(watcher));
    assert!(
        p2_pos.is_some() && w_pos.is_some() && p2_pos < w_pos,
        "member p2 must be flushed before lower-PeerId watcher: p2={p2_pos:?}, watcher={w_pos:?}"
    );
}

#[test]
fn future_checksum_flood_from_one_owner_cannot_blind_confirmed_desync_from_another() {
    let match_id = 0xDD02_0003u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let p3 = PeerId(3);
    let ms = three_peer_start(match_id, p1, p2, p3);
    let s = Counter::init(&None, 55).unwrap();
    let mut peer1 = Peer::<Counter>::resumed(ms, p1, 0, s).unwrap();
    let mut sample = |_: &_| vec![SlotInput::default()];

    // Confirm tick 0 on peer1 (pre-seeded by input_delay = 2).
    peer1.update(1, 100, &mut sample);
    assert_eq!(peer1.timeline().unwrap().confirmed(), Some(0));

    // Misbehaving slot owner p3 floods 1100 aligned future Checksums (ticks 30_000..=62_970)
    // directly as ordered reliable segments so all 1100 are delivered to peer1.
    for i in 0..1100u32 {
        let tick = 30_000 + i * u32::from(DEFAULT_CHECKSUM_EVERY);
        let msg = ControlMessage::Checksum {
            tick,
            hash: StateHash { a: i, b: 1 },
        };
        let seg = SegmentDatagram {
            seq: i + 1,
            ack: 0,
            frag_flags: SEG_FIRST | SEG_LAST,
            payload: encode_control(&msg).unwrap(),
        };
        let raw = encode_datagram(
            &Header {
                protocol: PROTOCOL_VERSION,
                kind: DatagramKind::Segment,
                flags: 0,
                match_id_low: match_id as u32,
                sender: p3,
            },
            &Datagram::Segment(seg),
        )
        .unwrap();
        peer1.receive(p3, &raw, 100 + u64::from(i));
    }

    // Honest slot owner p2 sends a mismatched Checksum for already-confirmed tick 0!
    // Peer 1 MUST immediately detect the desync instead of dropping p2's checksum!
    let mut c2 = ReliableChannel::new();
    let bad = StateHash {
        a: 0xBAAD_F00D,
        b: 0xDEAD_BEEF,
    };
    for raw in send_ctrl(
        &mut c2,
        p2,
        match_id,
        &ControlMessage::Checksum { tick: 0, hash: bad },
        25_000,
    ) {
        peer1.receive(p2, &raw, 25_000);
    }
    peer1.update(0, 25_020, &mut sample);
    let mut out = Vec::new();
    peer1.drain(&mut out);

    // peer1 must have entered DesyncExchange and emitted ControlMessage::Desync!
    let mut rx = ReliableChannel::new();
    let mut delivered = Vec::new();
    for (d, raw) in out {
        if d == Dest::Peer(p2)
            && let Ok((_, Datagram::Segment(seg))) = decode_datagram(&raw)
        {
            let _ = rx.receive(seg, 25_020, &mut delivered);
        }
    }
    let started_desync = delivered.iter().any(|b| {
        matches!(
            netplay::control::decode_control(b),
            Ok(ControlMessage::Desync { tick: 0, .. })
        )
    });
    assert!(
        started_desync,
        "p3's future-checksum flood must not blind p1 to p2's confirmed-tick checksum mismatch"
    );
    let _ = MatchEnd::Left;
}
