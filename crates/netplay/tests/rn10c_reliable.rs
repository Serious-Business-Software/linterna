//! RN-10c: ReliableChannel link-down routing through SimNet and cumulative-ack silence measurement.

use netplay::PeerId;
use netplay::reliable::{DEFAULT_DROP_AFTER_MS, ReliableChannel};
use netplay::sim::{SimEvent, SimNet};
use netplay::start::PROTOCOL_VERSION;
use netplay::wire::{Datagram, DatagramKind, Header, decode_datagram, encode_datagram};

fn seg_header(sender: PeerId) -> Header {
    Header {
        protocol: PROTOCOL_VERSION,
        kind: DatagramKind::Segment,
        flags: 0,
        match_id_low: 0x0A0B_0C0D,
        sender,
    }
}

#[test]
fn reliable_channel_link_down_through_simnet_blocks_delivery_and_triggers_silence() {
    let a = PeerId(1);
    let b = PeerId(2);
    let mut sim = SimNet::new(0x10C1);
    sim.add_endpoint(a);
    sim.add_endpoint(b);

    let mut tx = ReliableChannel::new();
    let mut rx = ReliableChannel::new();

    // Bring down the A -> B link across the entire test window.
    sim.schedule_event(SimEvent::LinkDown {
        from: a,
        to: b,
        start_us: 0,
        end_us: (DEFAULT_DROP_AFTER_MS + 2000) * 1000,
    });

    tx.send(b"blocked-by-link-down".to_vec()).unwrap();

    let mut delivered_b = Vec::new();
    let mut delivered_a = Vec::new();
    let mut out_a = Vec::new();
    let mut out_b = Vec::new();
    let mut inbox = Vec::new();

    // Step in 50 ms increments up to just before DEFAULT_DROP_AFTER_MS.
    let mut now = 0u64;
    while now < DEFAULT_DROP_AFTER_MS {
        out_a.clear();
        tx.poll_outgoing(now, 20, &mut out_a);
        for seg in out_a.drain(..) {
            let bytes = encode_datagram(&seg_header(a), &Datagram::Segment(seg)).unwrap();
            sim.send(a, b, bytes);
        }
        out_b.clear();
        rx.poll_outgoing(now, 20, &mut out_b);
        for seg in out_b.drain(..) {
            let bytes = encode_datagram(&seg_header(b), &Datagram::Segment(seg)).unwrap();
            sim.send(b, a, bytes);
        }

        sim.advance_ms(50);
        now = sim.now_ms();

        inbox.clear();
        sim.deliver(b, &mut inbox);
        for (_, raw) in inbox.drain(..) {
            let (_, Datagram::Segment(seg)) = decode_datagram(&raw).unwrap() else {
                panic!("expected segment");
            };
            rx.receive(seg, now, &mut delivered_b).unwrap();
        }
        inbox.clear();
        sim.deliver(a, &mut inbox);
        for (_, raw) in inbox.drain(..) {
            let (_, Datagram::Segment(seg)) = decode_datagram(&raw).unwrap() else {
                panic!("expected segment");
            };
            tx.receive(seg, now, &mut delivered_a).unwrap();
        }

        assert!(delivered_b.is_empty(), "no delivery while link is down");
        assert_eq!(rx.recv_ack(), 0, "receiver never acks while link is down");
        if now < DEFAULT_DROP_AFTER_MS {
            assert!(
                !tx.is_silent(now, DEFAULT_DROP_AFTER_MS),
                "must not report silent before DROP_AFTER_MS (at {now} ms)"
            );
        }
    }

    assert!(
        tx.is_silent(DEFAULT_DROP_AFTER_MS, DEFAULT_DROP_AFTER_MS),
        "must report silent at DROP_AFTER_MS after real LinkDown"
    );
}

#[test]
fn reliable_channel_is_silent_measures_from_last_ack_not_oldest_first_sent() {
    let mut tx = ReliableChannel::new();
    let mut rx = ReliableChannel::new();

    // Queue two segments at t = 0 so both have first_sent_ms = 0.
    tx.send(b"msg-1".to_vec()).unwrap();
    tx.send(b"msg-2".to_vec()).unwrap();
    let mut out = Vec::new();
    tx.poll_outgoing(0, 20, &mut out);
    assert_eq!(out.len(), 2);

    // Suppose seg 1 finally arrives and is acknowledged at t = 4900 ms (seg 2 still lost).
    let mut rx_delivered = Vec::new();
    rx.receive(out[0].clone(), 4900, &mut rx_delivered).unwrap();
    assert_eq!(rx_delivered, vec![b"msg-1".to_vec()]);
    let mut acks = Vec::new();
    rx.poll_outgoing(4900, 20, &mut acks);
    assert_eq!(acks.len(), 1);
    assert_eq!(acks[0].ack, 1);

    let mut tx_delivered = Vec::new();
    tx.receive(acks[0].clone(), 4900, &mut tx_delivered)
        .unwrap();

    // At t = 5000 ms (only 100 ms after a cumulative ack proved delivery), the link MUST NOT read silent!
    assert!(
        !tx.is_silent(5000, DEFAULT_DROP_AFTER_MS),
        "link must not read silent 100 ms after an advancing cumulative ack"
    );
    assert!(!tx.is_silent(4900 + DEFAULT_DROP_AFTER_MS - 1, DEFAULT_DROP_AFTER_MS));
    assert!(tx.is_silent(4900 + DEFAULT_DROP_AFTER_MS, DEFAULT_DROP_AFTER_MS));
}
