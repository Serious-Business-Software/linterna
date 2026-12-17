//! Rollback netcode conformance tests 16 and 17: SimNet determinism and impairment accuracy (rule 51).

use netplay::PeerId;
use netplay::sim::{LinkModel, ScheduleEntry, SimEvent, SimNet};

fn run_scripted_schedule(seed: u64) -> (Vec<ScheduleEntry>, u64) {
    let a = PeerId(1);
    let b = PeerId(2);
    let c = PeerId(3);
    let mut sim = SimNet::new(seed);
    sim.add_endpoint(a);
    sim.add_endpoint(b);
    sim.add_endpoint(c);
    let model = LinkModel {
        latency_ms: 40,
        jitter_ms: 15,
        loss_per_mille: 50,
        duplicate_per_mille: 30,
        reorder_per_mille: 40,
        bandwidth_bytes_per_ms: 100,
        mtu: 1200,
    };
    sim.set_default_model(model);
    sim.schedule_event(SimEvent::LinkDown {
        from: a,
        to: b,
        start_us: 200_000,
        end_us: 250_000,
    });
    sim.schedule_event(SimEvent::Partition {
        side_a: vec![a],
        side_b: vec![c],
        start_us: 300_000,
        end_us: 350_000,
    });
    sim.schedule_event(SimEvent::FreezePeer {
        peer: b,
        start_us: 400_000,
        end_us: 420_000,
    });

    for step in 0u32..40 {
        let payload = step.to_le_bytes().to_vec();
        sim.send(a, b, payload.clone());
        sim.send(b, c, payload.clone());
        sim.send(a, c, payload);
        sim.advance_us(16_667);
    }
    sim.advance_ms(200);
    (sim.schedule().to_vec(), sim.schedule_digest())
}

#[test]
fn simnet_is_deterministic() {
    let (sched1, digest1) = run_scripted_schedule(0x51A7_EED0_0000_0001);
    let (sched2, digest2) = run_scripted_schedule(0x51A7_EED0_0000_0001);
    assert_eq!(sched1, sched2);
    assert_eq!(digest1, digest2);
    assert!(!sched1.is_empty());

    let (sched3, digest3) = run_scripted_schedule(0x51A7_EED0_0000_0002);
    assert_ne!(digest1, digest3);
    assert_ne!(sched1, sched3);

    // Pinned schedule digest so any change to SimNet's generator is visible (RN-9 done criterion).
    assert_eq!(digest1, 0x35FD_83DB_54BB_4067);
}

#[test]
fn simnet_models_each_impairment() {
    const N: u32 = 10_000;
    let a = PeerId(1);
    let b = PeerId(2);

    // 1. Loss rate (10% = 100 per mille, within 1 percentage point: 900..=1100 lost).
    let mut sim = SimNet::new(101);
    sim.add_endpoint(a);
    sim.add_endpoint(b);
    sim.set_link_model(
        a,
        b,
        LinkModel {
            latency_ms: 10,
            jitter_ms: 0,
            loss_per_mille: 100,
            duplicate_per_mille: 0,
            reorder_per_mille: 0,
            bandwidth_bytes_per_ms: 0,
            mtu: 1200,
        },
    );
    for i in 0..N {
        sim.send(a, b, i.to_le_bytes().to_vec());
        sim.advance_ms(1);
    }
    sim.advance_ms(100);
    let mut out = Vec::new();
    sim.deliver(b, &mut out);
    let lost = N - out.len() as u32;
    assert!(
        (900..=1100).contains(&lost),
        "loss out of 1pp tolerance: {lost}/{N}"
    );

    // 2. Duplication rate (10% = 100 per mille, within 1pp: 900..=1100 duplicates).
    let mut sim = SimNet::new(202);
    sim.add_endpoint(a);
    sim.add_endpoint(b);
    sim.set_link_model(
        a,
        b,
        LinkModel {
            latency_ms: 10,
            jitter_ms: 0,
            loss_per_mille: 0,
            duplicate_per_mille: 100,
            reorder_per_mille: 0,
            bandwidth_bytes_per_ms: 0,
            mtu: 1200,
        },
    );
    for i in 0..N {
        sim.send(a, b, i.to_le_bytes().to_vec());
        sim.advance_ms(1);
    }
    sim.advance_ms(100);
    out.clear();
    sim.deliver(b, &mut out);
    let dups = out.len() as u32 - N;
    assert!(
        (900..=1100).contains(&dups),
        "duplication out of 1pp tolerance: {dups}/{N}"
    );

    // 3. Reordering rate (10% = 100 per mille, within 1pp: 900..=1100 out-of-order).
    let mut sim = SimNet::new(303);
    sim.add_endpoint(a);
    sim.add_endpoint(b);
    sim.set_link_model(
        a,
        b,
        LinkModel {
            latency_ms: 20,
            jitter_ms: 0,
            loss_per_mille: 0,
            duplicate_per_mille: 0,
            reorder_per_mille: 100,
            bandwidth_bytes_per_ms: 0,
            mtu: 1200,
        },
    );
    for i in 0..N {
        sim.send(a, b, i.to_le_bytes().to_vec());
        sim.advance_ms(1);
    }
    sim.advance_ms(200);
    out.clear();
    sim.deliver(b, &mut out);
    assert_eq!(out.len() as u32, N);
    let mut max_seen = 0u32;
    let mut reordered = 0u32;
    for (_, bytes) in &out {
        let seq = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if seq < max_seen {
            reordered += 1;
        } else {
            max_seen = seq;
        }
    }
    assert!(
        (900..=1100).contains(&reordered),
        "reordering out of 1pp tolerance: {reordered}/{N}"
    );

    // 4. Latency within jitter range [latency - jitter, latency + jitter].
    let mut sim = SimNet::new(404);
    sim.add_endpoint(a);
    sim.add_endpoint(b);
    sim.set_link_model(
        a,
        b,
        LinkModel {
            latency_ms: 50,
            jitter_ms: 12,
            loss_per_mille: 0,
            duplicate_per_mille: 0,
            reorder_per_mille: 0,
            bandwidth_bytes_per_ms: 0,
            mtu: 1200,
        },
    );
    for i in 0..N {
        sim.send(a, b, i.to_le_bytes().to_vec());
        sim.advance_ms(2);
    }
    sim.advance_ms(200);
    let mut min_d = u64::MAX;
    let mut max_d = 0u64;
    for entry in sim.schedule() {
        let d = entry.deliver_us - entry.send_us;
        assert!(
            (38_000..=62_000).contains(&d),
            "delay {d}us outside [38000, 62000]"
        );
        min_d = min_d.min(d);
        max_d = max_d.max(d);
    }
    assert!(
        min_d < 40_000 && max_d > 60_000,
        "jitter did not span range: {min_d}..={max_d}"
    );

    // 5. Bandwidth cap queues back-to-back packets.
    let mut sim = SimNet::new(505);
    sim.add_endpoint(a);
    sim.add_endpoint(b);
    sim.set_link_model(
        a,
        b,
        LinkModel {
            latency_ms: 10,
            jitter_ms: 0,
            loss_per_mille: 0,
            duplicate_per_mille: 0,
            reorder_per_mille: 0,
            bandwidth_bytes_per_ms: 100,
            mtu: 1200,
        },
    );
    for _ in 0..5 {
        sim.send(a, b, vec![0u8; 1000]);
    }
    let deliveries: Vec<u64> = sim.schedule().iter().map(|e| e.deliver_us).collect();
    assert_eq!(deliveries, vec![20_000, 30_000, 40_000, 50_000, 60_000]);

    // 6. Reordering also works at the default 60 Hz (16,667 us) frame cadence.
    let mut sim = SimNet::new(606);
    sim.add_endpoint(a);
    sim.add_endpoint(b);
    sim.set_link_model(
        a,
        b,
        LinkModel {
            latency_ms: 20,
            jitter_ms: 0,
            loss_per_mille: 0,
            duplicate_per_mille: 0,
            reorder_per_mille: 100,
            bandwidth_bytes_per_ms: 0,
            mtu: 1200,
        },
    );
    for i in 0..1000u32 {
        sim.send(a, b, i.to_le_bytes().to_vec());
        sim.advance_us(16_667);
    }
    sim.advance_ms(200);
    out.clear();
    sim.deliver(b, &mut out);
    assert_eq!(out.len(), 1000);
    let mut max_seen_60 = 0u32;
    let mut reordered_60 = 0u32;
    for (_, bytes) in &out {
        let seq = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if seq < max_seen_60 {
            reordered_60 += 1;
        } else {
            max_seen_60 = seq;
        }
    }
    assert!(
        (70..=130).contains(&reordered_60),
        "60 Hz reordering failed: {reordered_60}/1000"
    );

    // 7. LinkDown, Partition, FreezePeer, and MTU enforcement.
    let c = PeerId(3);
    let mut sim = SimNet::new(707);
    sim.add_endpoint(a);
    sim.add_endpoint(b);
    sim.add_endpoint(c);
    sim.set_default_model(LinkModel {
        mtu: 64,
        ..LinkModel::default()
    });
    sim.schedule_event(SimEvent::LinkDown {
        from: a,
        to: b,
        start_us: 10_000,
        end_us: 20_000,
    });
    sim.schedule_event(SimEvent::Partition {
        side_a: vec![a, b],
        side_b: vec![c],
        start_us: 30_000,
        end_us: 40_000,
    });
    sim.schedule_event(SimEvent::FreezePeer {
        peer: b,
        start_us: 50_000,
        end_us: 60_000,
    });

    // Oversize vs MTU dropped and returns false.
    assert!(!sim.send(a, b, vec![0u8; 65]));
    assert!(sim.send(a, b, vec![1u8; 64]));

    // During LinkDown [10_000, 20_000), a->b dropped while b->a still delivers.
    sim.advance_to_us(15_000);
    assert!(sim.send(a, b, b"dropped".to_vec()));
    assert!(sim.send(b, a, b"reverse".to_vec()));
    out.clear();
    sim.deliver(b, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].1.len(), 64);
    out.clear();
    sim.deliver(a, &mut out);
    assert_eq!(out, vec![(b, b"reverse".to_vec())]);

    // During Partition [30_000, 40_000), a<->c dropped both ways while a->b (same side) delivers.
    sim.advance_to_us(35_000);
    assert!(sim.send(a, c, b"blocked-ac".to_vec()));
    assert!(sim.send(c, a, b"blocked-ca".to_vec()));
    assert!(sim.send(a, b, b"same-side".to_vec()));
    out.clear();
    sim.deliver(c, &mut out);
    assert!(out.is_empty());
    out.clear();
    sim.deliver(a, &mut out);
    assert!(out.is_empty());
    out.clear();
    sim.deliver(b, &mut out);
    assert_eq!(out, vec![(a, b"same-side".to_vec())]);

    // FreezePeer toggles is_frozen inside [50_000, 60_000) and clears at 60_000.
    assert!(!sim.is_frozen(b));
    sim.advance_to_us(50_000);
    assert!(sim.is_frozen(b));
    assert!(!sim.is_frozen(a));
    sim.advance_to_us(60_000);
    assert!(!sim.is_frozen(b));
}
