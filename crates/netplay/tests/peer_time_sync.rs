//! Rollback netcode conformance tests 23 and 33: time sync convergence and 30-tick waiting status (rules 6, 19, 47).

use game::Netplay;
use netplay::clock::OwedTicks;
use netplay::conformance::Counter;
use netplay::peer::{Dest, JoinRole, LinkCaps, Peer, RoomMember, STALL_WAITING_TICKS};
use netplay::sim::{LinkModel, SimEvent, SimNet};
use netplay::start::{DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup};
use netplay::{Group, InputScript, PeerId};
use serde_json::json;

fn setup(delay: u8, prediction: u8) -> HostSetup {
    let mut s = 0x1313_0001u64;
    HostSetup {
        config: json!(null),
        seed: 23,
        launch: None,
        delay: DelayPolicy::Fixed(delay),
        prediction,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Netplay::players(2, 4),
        random: Box::new(move || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
            s
        }),
    }
}

fn route_out(sim: &mut SimNet, from: PeerId, other: PeerId, out: &mut Vec<(Dest, Vec<u8>)>) {
    for (dest, raw) in out.drain(..) {
        match dest {
            Dest::Peer(to) => {
                sim.send(from, to, raw);
            }
            Dest::Group(Group::Players | Group::Members) => {
                sim.send(from, other, raw);
            }
            Dest::Group(Group::Spectators) => {}
        }
    }
}

#[test]
fn time_sync_converges_for_4_ticks_ahead_and_20_ticks_ahead() {
    // Test 23: P = 8; case 1: p1 starts 4 ticks ahead (converges within <= 1200 ticks, zero normal drops,
    // zero stalled drops); case 2: p1 starts 20 ticks ahead (converges, discarding owed ticks ONLY while stalled).
    for (lead_ticks, expect_stalled_discards) in [(4u32, false), (20u32, true)] {
        let match_id = 0x2300_0000u64 + u64::from(lead_ticks);
        let p1 = PeerId(1);
        let p2 = PeerId(2);
        let members = vec![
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
        ];
        let mut sim = SimNet::new(23 + u64::from(lead_ticks));
        sim.add_endpoint(p1);
        sim.add_endpoint(p2);
        sim.set_default_model(LinkModel {
            latency_ms: 20, // 40 ms RTT
            ..LinkModel::default()
        });
        let mut a = Peer::<Counter>::host(
            setup(2, DEFAULT_PREDICTION),
            match_id,
            p1,
            &[(p1, 1), (p2, 1)],
        )
        .unwrap();
        let mut b = Peer::<Counter>::join(match_id, p1, p2, JoinRole::Start, &members);

        let mut clock_a = OwedTicks::new(60, DEFAULT_PREDICTION);
        let mut clock_b = OwedTicks::new(60, DEFAULT_PREDICTION);
        let script = InputScript::new(2323);
        let mut sample_a = 0u32;
        let mut sample_b = 0u32;
        let mut start_frame: Option<u32> = None;
        let mut stalled_a = false;
        let mut stalled_b = false;
        let mut inbox = Vec::new();
        let mut out = Vec::new();
        let frame_ns: u64 = 16_666_667;
        let mut now_us: u64 = 0;

        // Finish handshake, then start Peer A `lead_ticks` frames ahead of Peer B and run up to 1200 ticks.
        for frame in 0..1500u32 {
            now_us += frame_ns / 1000;
            sim.advance_to_us(now_us);
            let ms = sim.now_ms();

            if start_frame.is_none() && a.match_start().is_some() && b.match_start().is_some() {
                start_frame = Some(frame);
            }
            let a_active = start_frame.is_some();
            let b_active = start_frame.is_some_and(|sf| frame >= sf + lead_ticks);

            // Peer A frame.
            inbox.clear();
            sim.deliver(p1, &mut inbox);
            for (from, raw) in inbox.drain(..) {
                a.receive(from, &raw, ms);
            }
            let due_a = if a_active {
                clock_a.advance(frame_ns, stalled_a)
            } else {
                0
            };
            let upd_a = a.update(due_a, ms, &mut |_| {
                let t = sample_a;
                sample_a += 1;
                vec![script.at(t, 0)]
            });
            if a_active {
                stalled_a = upd_a.stalled;
                clock_a.consume(upd_a.ticks_run, upd_a.slowed, upd_a.stalled);
            }
            a.drain(&mut out);
            route_out(&mut sim, p1, p2, &mut out);

            // Peer B frame.
            inbox.clear();
            sim.deliver(p2, &mut inbox);
            for (from, raw) in inbox.drain(..) {
                b.receive(from, &raw, ms);
            }
            let due_b = if b_active {
                clock_b.advance(frame_ns, stalled_b)
            } else {
                0
            };
            let upd_b = b.update(due_b, ms, &mut |_| {
                let t = sample_b;
                sample_b += 1;
                vec![script.at(t, 1)]
            });
            if b_active {
                stalled_b = upd_b.stalled;
                clock_b.consume(upd_b.ticks_run, upd_b.slowed, upd_b.stalled);
            }
            b.drain(&mut out);
            route_out(&mut sim, p2, p1, &mut out);

            if b_active && b.timeline().unwrap().current_tick() >= 1150 {
                break;
            }
        }

        assert!(start_frame.is_some(), "handshake must complete");
        let adv_a = a.status().links[&p2].advantage;
        let adv_b = b.status().links[&p1].advantage;
        assert!(
            adv_a.abs() <= 1 && adv_b.abs() <= 1,
            "lead={lead_ticks}: advantage must converge within 1 tick (got a={adv_a}, b={adv_b})"
        );
        assert_eq!(
            clock_a.discarded_normal(),
            0,
            "lead={lead_ticks}: peer A must never drop normal due ticks"
        );
        assert_eq!(
            clock_b.discarded_normal(),
            0,
            "lead={lead_ticks}: peer B must never drop normal due ticks"
        );
        assert!(
            clock_a.slowdown_skipped() > 0,
            "lead={lead_ticks}: ahead peer must slow down"
        );
        if expect_stalled_discards {
            assert!(
                clock_a.discarded_stalled() > 0,
                "20-tick lead exceeds P+1 so stalled discards must occur"
            );
        } else {
            assert_eq!(
                clock_a.discarded_stalled(),
                0,
                "4-tick lead fits within P=8 so no stalled discards should occur"
            );
        }
        // In-match RTT measurement via Inputs echoes must be populated.
        assert!(a.status().links[&p2].rtt_ms.is_some());
        assert!(b.status().links[&p1].rtt_ms.is_some());
    }
}

#[test]
fn stall_shows_waiting_after_30_ticks() {
    // Test 33: NetStatus reports waiting for the silent peer after 30 stalled ticks of wall time, not before.
    let match_id = 0x3300_0001u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let members = vec![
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
    ];
    let mut sim = SimNet::new(33);
    sim.add_endpoint(p1);
    sim.add_endpoint(p2);
    let mut a = Peer::<Counter>::host(setup(2, 4), match_id, p1, &[(p1, 1), (p2, 1)]).unwrap();
    let mut b = Peer::<Counter>::join(match_id, p1, p2, JoinRole::Start, &members);
    let mut inbox = Vec::new();
    let mut out = Vec::new();

    // Finish handshake and run 20 ticks cleanly.
    let mut now_us: u64 = 0;
    let frame_us: u64 = 16_667;
    for _ in 0..200 {
        now_us += frame_us;
        sim.advance_to_us(now_us);
        let ms = sim.now_ms();
        for is_a in [true, false] {
            let (id, other) = if is_a { (p1, p2) } else { (p2, p1) };
            inbox.clear();
            sim.deliver(id, &mut inbox);
            let p = if is_a { &mut a } else { &mut b };
            for (from, raw) in inbox.drain(..) {
                p.receive(from, &raw, ms);
            }
            let due = u32::from(p.match_start().is_some());
            p.update(due, ms, &mut |_| Vec::new());
            p.drain(&mut out);
            route_out(&mut sim, id, other, &mut out);
        }
        if a.timeline().is_some_and(|tl| tl.current_tick() >= 20) {
            break;
        }
    }

    // Cut p2 -> p1 link so p1 stalls at C + P.
    let cut_start = now_us;
    sim.schedule_event(SimEvent::LinkDown {
        from: p2,
        to: p1,
        start_us: cut_start,
        end_us: cut_start + 5_000_000,
    });

    // Advance until p1 hits its first stall frame.
    let mut first_stall_ms = None;
    for _ in 0..30 {
        now_us += frame_us;
        sim.advance_to_us(now_us);
        let ms = sim.now_ms();
        inbox.clear();
        sim.deliver(p1, &mut inbox);
        for (from, raw) in inbox.drain(..) {
            a.receive(from, &raw, ms);
        }
        let upd = a.update(1, ms, &mut |_| Vec::new());
        a.drain(&mut out);
        out.clear();
        if upd.stalled {
            first_stall_ms = Some(ms);
            break;
        }
    }
    let stall_start_ms = first_stall_ms.expect("p1 must stall when p2 goes silent");
    assert!(
        a.status().waiting_for.is_empty(),
        "must not show waiting on the first stalled tick"
    );

    // At 29 ticks of wall time (483 ms at 60 Hz), still NOT waiting.
    let before_30_ms = stall_start_ms + (u64::from(STALL_WAITING_TICKS - 1) * 1000) / 60;
    a.update(1, before_30_ms, &mut |_| Vec::new());
    a.drain(&mut out);
    out.clear();
    assert!(
        a.status().waiting_for.is_empty(),
        "must not report waiting before {STALL_WAITING_TICKS} stalled ticks"
    );
    assert!(!a.status().links[&p2].waiting);

    // At 30 ticks of wall time (500 ms at 60 Hz), MUST report waiting for p2!
    let at_30_ms = stall_start_ms + (u64::from(STALL_WAITING_TICKS) * 1000).div_ceil(60);
    a.update(1, at_30_ms, &mut |_| Vec::new());
    a.drain(&mut out);
    out.clear();
    assert_eq!(a.status().waiting_for, vec![p2]);
    assert!(a.status().links[&p2].waiting);
}
