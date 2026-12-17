//! Rollback netcode conformance test 15: reliable channel over impaired SimNet (rules 17, 27, 27a).

use netplay::PeerId;
use netplay::reliable::{
    DEFAULT_DROP_AFTER_MS, MAX_IN_FLIGHT_BYTES, MAX_MESSAGE_BYTES, MAX_SEGMENTS_PER_SEC,
    ReliableChannel, ReliableError,
};
use netplay::sim::{LinkModel, SimEvent, SimNet};
use netplay::start::PROTOCOL_VERSION;
use netplay::wire::{
    Datagram, DatagramKind, Header, SEG_FIRST, SEG_LAST, SegmentDatagram, decode_datagram,
    encode_datagram,
};

fn seg_header(sender: PeerId) -> Header {
    Header {
        protocol: PROTOCOL_VERSION,
        kind: DatagramKind::Segment,
        flags: 0,
        match_id_low: 0x0102_0304,
        sender,
    }
}

#[test]
fn reliable_channel_delivers_in_order() {
    let a = PeerId(1);
    let b = PeerId(2);
    let mut sim = SimNet::new(0x1515_AAAA);
    sim.add_endpoint(a);
    sim.add_endpoint(b);
    sim.set_default_model(LinkModel {
        latency_ms: 20,
        jitter_ms: 10,
        loss_per_mille: 300,
        duplicate_per_mille: 300,
        reorder_per_mille: 300,
        bandwidth_bytes_per_ms: 0,
        mtu: 1200,
    });

    let mut tx = ReliableChannel::new();
    let mut rx = ReliableChannel::new();

    // 1000 messages spanning 1 byte up to 256 KiB (262_144 bytes).
    let mut expected: Vec<Vec<u8>> = Vec::with_capacity(1000);
    for i in 0u32..1000 {
        let len = match i {
            0 => 1,
            999 => 256 * 1024,
            500 => 64 * 1024,
            250 | 750 => 8 * 1024,
            _ if i % 50 == 0 => 2048 + (i as usize),
            _ => 1 + ((i as usize * 37) % 200),
        };
        let mut msg = Vec::with_capacity(len);
        for k in 0..len {
            msg.push(((i.wrapping_mul(31).wrapping_add(k as u32)) & 0xFF) as u8);
        }
        expected.push(msg.clone());
        tx.send(msg).unwrap();
    }

    let mut received: Vec<Vec<u8>> = Vec::new();
    let mut out_a = Vec::new();
    let mut out_b = Vec::new();
    let mut inbox = Vec::new();
    let mut send_timestamps_ms: Vec<u64> = Vec::new();

    for _step in 0..30_000 {
        let now = sim.now_ms();

        out_a.clear();
        tx.poll_outgoing(now, 40, &mut out_a);
        assert!(tx.in_flight_bytes() <= MAX_IN_FLIGHT_BYTES);
        for seg in out_a.drain(..) {
            send_timestamps_ms.push(now);
            let bytes = encode_datagram(&seg_header(a), &Datagram::Segment(seg)).unwrap();
            sim.send(a, b, bytes);
        }

        out_b.clear();
        rx.poll_outgoing(now, 40, &mut out_b);
        for seg in out_b.drain(..) {
            let bytes = encode_datagram(&seg_header(b), &Datagram::Segment(seg)).unwrap();
            sim.send(b, a, bytes);
        }

        sim.advance_ms(10);

        inbox.clear();
        sim.deliver(b, &mut inbox);
        for (_, raw) in inbox.drain(..) {
            let (_, Datagram::Segment(seg)) = decode_datagram(&raw).unwrap() else {
                panic!("expected Segment");
            };
            rx.receive(seg, sim.now_ms(), &mut received).unwrap();
        }

        inbox.clear();
        sim.deliver(a, &mut inbox);
        let mut discard = Vec::new();
        for (_, raw) in inbox.drain(..) {
            let (_, Datagram::Segment(seg)) = decode_datagram(&raw).unwrap() else {
                panic!("expected Segment");
            };
            tx.receive(seg, sim.now_ms(), &mut discard).unwrap();
        }

        if received.len() == expected.len() && tx.in_flight_bytes() == 0 && tx.pending_count() == 0
        {
            break;
        }
    }

    assert_eq!(received.len(), expected.len());
    assert_eq!(received, expected);

    // Verify the 60 segments/sec sliding-window rate limit held throughout.
    let mut lo = 0usize;
    for hi in 0..send_timestamps_ms.len() {
        while send_timestamps_ms[hi].saturating_sub(send_timestamps_ms[lo]) >= 1000 {
            lo += 1;
        }
        assert!(
            hi - lo < MAX_SEGMENTS_PER_SEC,
            "exceeded {MAX_SEGMENTS_PER_SEC} segs/sec: {} in 1s",
            hi - lo + 1
        );
    }

    // Message exceeding 8 MiB is refused.
    let err = tx.send(vec![0u8; MAX_MESSAGE_BYTES + 1]).unwrap_err();
    assert!(matches!(err, ReliableError::MessageTooLarge { .. }));

    // Link down past DROP_AFTER_MS reports the link silent.
    sim.advance_ms(1000); // allow 60 seg/sec window to clear before sending the probe
    let down_start = sim.now_us();
    sim.schedule_event(SimEvent::LinkDown {
        from: a,
        to: b,
        start_us: down_start,
        end_us: down_start + (DEFAULT_DROP_AFTER_MS + 2000) * 1000,
    });
    tx.send(b"ping-while-down".to_vec()).unwrap();
    let mut segs = Vec::new();
    tx.poll_outgoing(sim.now_ms(), 40, &mut segs);
    assert_eq!(segs.len(), 1);
    assert!(!tx.is_silent(sim.now_ms(), DEFAULT_DROP_AFTER_MS));

    sim.advance_ms(DEFAULT_DROP_AFTER_MS - 1);
    tx.poll_outgoing(sim.now_ms(), 40, &mut segs);
    assert!(!tx.is_silent(sim.now_ms(), DEFAULT_DROP_AFTER_MS));

    sim.advance_ms(1);
    assert!(tx.is_silent(sim.now_ms(), DEFAULT_DROP_AFTER_MS));

    // Resetting delivery timers clears silence until another full drop_after_ms elapses (rule 46).
    tx.reset_delivery_timers(sim.now_ms());
    assert!(!tx.is_silent(sim.now_ms(), DEFAULT_DROP_AFTER_MS));
}

#[test]
fn reliable_receive_rejects_bad_framing_without_acking_or_losing_prior_messages() {
    let mut ch = ReliableChannel::new();
    let mut out = Vec::new();

    // Out-of-order bad segment seq=2 (continuation without SEG_FIRST) queued ahead of valid seq=1.
    ch.receive(
        SegmentDatagram {
            seq: 2,
            ack: 0,
            frag_flags: 0,
            payload: b"orphan".to_vec(),
        },
        0,
        &mut out,
    )
    .unwrap();
    assert!(out.is_empty());
    assert_eq!(ch.recv_ack(), 0);

    // Valid seq=1 arrives: message 1 MUST be delivered, seq=2 MUST fail with BadFraming,
    // and recv_ack MUST stop at 1 (never acknowledging bad seq=2).
    let err = ch
        .receive(
            SegmentDatagram {
                seq: 1,
                ack: 0,
                frag_flags: SEG_FIRST | SEG_LAST,
                payload: b"valid-1".to_vec(),
            },
            10,
            &mut out,
        )
        .unwrap_err();
    assert!(matches!(err, ReliableError::BadFraming(_)));
    assert_eq!(out, vec![b"valid-1".to_vec()]);
    assert_eq!(ch.recv_ack(), 1);

    // Unknown flags and non-empty ACK-only segments are rejected directly.
    assert!(matches!(
        ch.receive(
            SegmentDatagram {
                seq: 2,
                ack: 0,
                frag_flags: 0x80,
                payload: Vec::new(),
            },
            20,
            &mut out,
        ),
        Err(ReliableError::BadFraming(_))
    ));
    assert!(matches!(
        ch.receive(
            SegmentDatagram {
                seq: 0,
                ack: 0,
                frag_flags: SEG_FIRST,
                payload: Vec::new(),
            },
            20,
            &mut out,
        ),
        Err(ReliableError::BadFraming(_))
    ));

    // Finding 1: rejecting a bad mid-message seq=3 (both direct and buffered out-of-order)
    // must preserve the already-acked partial reassembly from seq=2 so valid seq=3 completes it.
    out.clear();
    ch.receive(
        SegmentDatagram {
            seq: 2,
            ack: 0,
            frag_flags: SEG_FIRST,
            payload: b"part1-".to_vec(),
        },
        30,
        &mut out,
    )
    .unwrap();
    assert_eq!(ch.recv_ack(), 2);
    assert!(matches!(
        ch.receive(
            SegmentDatagram {
                seq: 3,
                ack: 0,
                frag_flags: SEG_FIRST,
                payload: b"bad-mid".to_vec(),
            },
            31,
            &mut out,
        ),
        Err(ReliableError::BadFraming(_))
    ));
    assert_eq!(ch.recv_ack(), 2);
    ch.receive(
        SegmentDatagram {
            seq: 3,
            ack: 0,
            frag_flags: SEG_LAST,
            payload: b"part2".to_vec(),
        },
        32,
        &mut out,
    )
    .unwrap();
    assert_eq!(out, vec![b"part1-part2".to_vec()]);
    assert_eq!(ch.recv_ack(), 3);

    // Buffered out-of-order bad seq=5 behind valid SEG_FIRST seq=4 must also preserve seq=4.
    out.clear();
    ch.receive(
        SegmentDatagram {
            seq: 5,
            ack: 0,
            frag_flags: SEG_FIRST,
            payload: b"bad-oo".to_vec(),
        },
        40,
        &mut out,
    )
    .unwrap();
    assert!(matches!(
        ch.receive(
            SegmentDatagram {
                seq: 4,
                ack: 0,
                frag_flags: SEG_FIRST,
                payload: b"oo1-".to_vec(),
            },
            41,
            &mut out,
        ),
        Err(ReliableError::BadFraming(_))
    ));
    assert_eq!(ch.recv_ack(), 4);
    ch.receive(
        SegmentDatagram {
            seq: 5,
            ack: 0,
            frag_flags: SEG_LAST,
            payload: b"oo2".to_vec(),
        },
        42,
        &mut out,
    )
    .unwrap();
    assert_eq!(out, vec![b"oo1-oo2".to_vec()]);
    assert_eq!(ch.recv_ack(), 5);

    // Finding 2: a rejected direct segment must NOT consume seg.ack or drop outbound in_flight data.
    let mut tx_ch = ReliableChannel::new();
    tx_ch.send(b"critical-control".to_vec()).unwrap();
    let mut segs = Vec::new();
    tx_ch.poll_outgoing(0, 20, &mut segs);
    assert_eq!(segs.len(), 1);
    assert!(tx_ch.in_flight_bytes() > 0);
    let mut delivered = Vec::new();
    assert!(matches!(
        tx_ch.receive(
            SegmentDatagram {
                seq: 1,
                ack: 1,
                frag_flags: 0,
                payload: b"orphan".to_vec(),
            },
            10,
            &mut delivered,
        ),
        Err(ReliableError::BadFraming(_))
    ));
    assert_eq!(tx_ch.in_flight_bytes(), b"critical-control".len());
    assert_eq!(tx_ch.recv_ack(), 0);
}
