//! Rollback netcode conformance tests 25, 32, and 20 (oversize trimming): hostile traffic and send limits (rules 17, 36, 36a).

use fixed::{Fx, WorldPos};
use game::replay::verify;
use game::{MouseInput, Netplay, PlayerInput, UiAction, UiText, WidgetId};
use netplay::conformance::{Counter, MatchHarness};
use netplay::peer::{
    HOSTILE_LIMIT, HOSTILE_WINDOW_MS, JoinRole, LinkCaps, MAX_DATAGRAMS_PER_SEC,
    MAX_INPUT_DATAGRAMS_PER_SEC, MatchEnd, Peer, RoomMember,
};
use netplay::sim::LinkModel;
use netplay::start::{
    DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup, PROTOCOL_VERSION,
};
use netplay::wire::{
    Datagram, DatagramKind, Header, InputsDatagram, MAX_DATAGRAM, SlotRun, decode_datagram,
    encode_datagram, encode_header,
};
use netplay::{InputScript, PeerId, SlotInput};
use serde_json::json;

fn setup(delay: u8, netplay: Netplay) -> HostSetup {
    let mut s = 0x5152_5354u64;
    HostSetup {
        config: json!(null),
        seed: 25,
        launch: None,
        delay: DelayPolicy::Fixed(delay),
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay,
        random: Box::new(move || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
            s
        }),
    }
}

fn inputs_pkt(
    match_id: u64,
    header_sender: PeerId,
    slot: u8,
    tick: u32,
    inp: SlotInput,
) -> Vec<u8> {
    let hdr = Header {
        protocol: PROTOCOL_VERSION,
        kind: DatagramKind::Inputs,
        flags: 0,
        match_id_low: match_id as u32,
        sender: header_sender,
    };
    let dg = InputsDatagram {
        roster_epoch: 0,
        current_tick: tick,
        ping_stamp: 0,
        advantage: 0,
        acks: Vec::new(),
        echoes: Vec::new(),
        runs: vec![SlotRun {
            slot,
            first_tick: tick,
            inputs: vec![inp],
        }],
    };
    encode_datagram(&hdr, &Datagram::Inputs(dg)).unwrap()
}

#[test]
fn conflicting_inputs_end_the_match_and_101_hostile_marks_silent() {
    let match_id = 0x2500_0001u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let attacker = PeerId(9);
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

    // Start a 2-peer Counter match and advance 10 ticks.
    let mut h = MatchHarness::new(25, match_id);
    h.add_peer(
        Peer::<Counter>::host(
            setup(2, Netplay::players(2, 4)),
            match_id,
            p1,
            &[(p1, 1), (p2, 1)],
        )
        .unwrap(),
    );
    h.add_peer(Peer::<Counter>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &members,
    ));
    h.run_until_confirmed(10, 5000);
    assert!(h.outcome(p1).is_none());

    // 1. Spoofed header sender (claims to be p2, arrives from attacker): counted against attacker, NOT p2 (rule 36a).
    let now_ms = h.sim().now_ms();
    let spoofed = inputs_pkt(match_id, p2, 1, 5, SlotInput::default());
    h.sim_mut().add_endpoint(attacker);
    for i in 0..HOSTILE_LIMIT {
        h.sim_mut().advance_ms(1);
        h.sim_mut().send(attacker, p1, spoofed.clone());
        if i % 10 == 0 {
            h.step_next_frame();
        }
    }
    h.run_ms(50);
    assert_eq!(
        h.status(p1).links[&attacker].hostile_dropped,
        HOSTILE_LIMIT as u64
    );
    assert!(
        !h.status(p1).links[&attacker].silent,
        "100 hostile datagrams in 10s must not yet mark silent"
    );
    assert_eq!(
        h.status(p1).links[&p2].hostile_dropped,
        0,
        "spoofed header sender must never count against innocent p2"
    );
    assert!(!h.status(p1).links[&p2].silent);

    // 101st hostile datagram within HOSTILE_WINDOW_MS marks attacker silent!
    h.sim_mut().send(attacker, p1, spoofed);
    h.run_ms(50);
    assert!(
        h.status(p1).links[&attacker].silent,
        "101st hostile datagram in 10s must mark sender silent"
    );
    assert!(
        h.outcome(p1).is_none(),
        "hostile attacker must not end match"
    );

    // 2. Inputs for a slot p2 does not own (slot 0) are dropped and counted, without ending the match.
    let unowned = inputs_pkt(
        match_id,
        p2,
        0,
        5,
        SlotInput {
            player: PlayerInput {
                axis: [1, 0],
                buttons: 1,
            },
            ..SlotInput::default()
        },
    );
    h.sim_mut().send(p2, p1, unowned);
    h.run_ms(50);
    assert_eq!(h.status(p1).links[&p2].hostile_dropped, 1);
    assert!(h.outcome(p1).is_none());

    // 3. Conflicting input from slot 1's actual owner (p2) for known tick 5 ends the match as Desync.
    let conflict = inputs_pkt(
        match_id,
        p2,
        1,
        5,
        SlotInput {
            player: PlayerInput {
                axis: [-1, 1],
                buttons: 7,
            },
            ..SlotInput::default()
        },
    );
    h.sim_mut().send(p2, p1, conflict);
    h.run_ms(50);
    assert!(
        matches!(h.outcome(p1), Some(MatchEnd::Desync { tick: 5, .. })),
        "conflicting input from slot owner must end match as Desync at tick 5, got {:?}",
        h.outcome(p1)
    );
    let _ = (now_ms, HOSTILE_WINDOW_MS);
}

#[test]
fn hostile_traffic_cannot_crash_a_peer_and_honest_peers_respect_send_limits() {
    // Test 32: third endpoint sends random bytes with valid header, far-ahead inputs, and unknown kinds at 1000/s.
    let match_id = 0x3200_0001u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let flooder = PeerId(7);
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

    let mut h = MatchHarness::new(32, match_id);
    h.sim_mut().set_default_model(LinkModel {
        latency_ms: 15,
        ..LinkModel::default()
    });
    h.add_peer(
        Peer::<Counter>::host(
            setup(2, Netplay::players(2, 4)),
            match_id,
            p1,
            &[(p1, 1), (p2, 1)],
        )
        .unwrap(),
    );
    h.add_peer(Peer::<Counter>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &members,
    ));
    // Run peers at 120 Hz (8333 us) to also verify the 60 Inputs/sec and 200 datagrams/sec caps!
    h.set_frame_us(p1, 8_333);
    h.set_frame_us(p2, 8_333);
    let script = InputScript::new(3232);
    h.set_script(p1, move |t| vec![script.at(t, 0)]);
    h.set_script(p2, move |t| vec![script.at(t, 1)]);

    h.sim_mut().add_endpoint(flooder);
    let mut rng = 0xF100_D00Du64;
    let mut next_byte = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng & 0xFF) as u8
    };

    // Run ~3 seconds of virtual time while injecting 1000 hostile datagrams/sec (1 per ms) to p1 and p2.
    let mut injected_to_p1 = 0u64;
    for ms in 0..3200u64 {
        let kind_sel = ms % 3;
        let pkt = match kind_sel {
            0 => {
                // Valid Inputs header + random garbage body.
                let mut buf = Vec::new();
                encode_header(
                    &Header {
                        protocol: PROTOCOL_VERSION,
                        kind: DatagramKind::Inputs,
                        flags: 0,
                        match_id_low: match_id as u32,
                        sender: flooder,
                    },
                    &mut buf,
                );
                for _ in 0..40 {
                    buf.push(next_byte());
                }
                buf
            }
            1 => {
                // Unknown datagram kind byte (99).
                let mut buf = Vec::new();
                encode_header(
                    &Header {
                        protocol: PROTOCOL_VERSION,
                        kind: DatagramKind::Ping,
                        flags: 0,
                        match_id_low: match_id as u32,
                        sender: flooder,
                    },
                    &mut buf,
                );
                buf[4] = 99;
                buf.extend_from_slice(&[0u8; 8]);
                buf
            }
            _ => {
                // Far-ahead input datagram (tick 500_000 > current + P + 64).
                inputs_pkt(match_id, flooder, 0, 500_000, SlotInput::default())
            }
        };
        h.sim_mut().send(flooder, p1, pkt.clone());
        h.sim_mut().send(flooder, p2, pkt);
        injected_to_p1 += 1;
        h.run_ms(1);
    }

    assert!(h.outcome(p1).is_none());
    assert!(h.outcome(p2).is_none());
    assert!(h.status(p1).links[&flooder].silent);
    assert!(h.status(p2).links[&flooder].silent);
    assert!(
        h.status(p1).links[&flooder].hostile_dropped >= injected_to_p1.saturating_sub(20),
        "hostile datagrams must be counted"
    );

    let r1 = h.record(p1).unwrap();
    let r2 = h.record(p2).unwrap();
    let c = r1.hashes.len().min(r2.hashes.len());
    assert!(c >= 100);
    assert_eq!(r1.inputs[..c], r2.inputs[..c]);
    assert_eq!(r1.hashes[..c], r2.hashes[..c]);
    assert_eq!(verify::<Counter>(&r1).unwrap(), None);

    // Assert NO peer exceeded 60 Inputs/sec or 200 total datagrams/sec in any 1000 ms sliding window.
    for pid in [p1, p2] {
        let mut all_times: Vec<u64> = Vec::new();
        let mut inp_times: Vec<u64> = Vec::new();
        for &(from, ts, ref raw) in h.sent_datagrams() {
            if from != pid {
                continue;
            }
            all_times.push(ts);
            if matches!(decode_datagram(raw), Ok((_, Datagram::Inputs(_)))) {
                inp_times.push(ts);
            }
        }
        let mut lo = 0;
        for hi in 0..inp_times.len() {
            while inp_times[hi].saturating_sub(inp_times[lo]) >= 1000 {
                lo += 1;
            }
            assert!(
                hi - lo < MAX_INPUT_DATAGRAMS_PER_SEC,
                "peer {pid:?} sent {} Inputs in 1s (limit {MAX_INPUT_DATAGRAMS_PER_SEC})",
                hi - lo + 1
            );
        }
        let mut lo = 0;
        for hi in 0..all_times.len() {
            while all_times[hi].saturating_sub(all_times[lo]) >= 1000 {
                lo += 1;
            }
            assert!(
                hi - lo < MAX_DATAGRAMS_PER_SEC,
                "peer {pid:?} sent {} total datagrams in 1s (limit {MAX_DATAGRAMS_PER_SEC})",
                hi - lo + 1
            );
        }
    }
}

#[test]
fn oversize_couch_script_trims_within_max_datagram_and_matches() {
    // Test 20 oversize case: every slot changes every tick with pointer + full-length UI text at low latency.
    let match_id = 0x20FF_0001u64;
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let p3 = PeerId(3);
    let members = vec![
        RoomMember {
            peer: p1,
            name: "p1".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
        RoomMember {
            peer: p2,
            name: "couch".into(),
            slots: 2,
            links: LinkCaps::RELAY_ONLY,
        },
        RoomMember {
            peer: p3,
            name: "p3".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
    ];
    let heavy_slot = |tick: u32, salt: u32| SlotInput {
        player: PlayerInput {
            axis: [
                if (tick + salt).is_multiple_of(2) {
                    1
                } else {
                    -1
                },
                1,
            ],
            buttons: ((tick + salt) as u16 % 63) + 1,
        },
        aim: Some([(tick as i16).wrapping_add(1), (salt as i16).wrapping_add(1)]),
        pointer: Some(MouseInput {
            pos: WorldPos::from_units(Fx::from_int(tick as i32), Fx::from_int(salt as i32)),
            buttons: 1,
            wheel: (tick % 5) as i16,
        }),
        ui: Some(UiAction::Text {
            field: WidgetId(tick),
            chunk: UiText::new("abcdefghijklmnopqrstuvw").unwrap(),
            last: true,
        }),
    };

    let mut h = MatchHarness::new(0x20FF, match_id);
    h.sim_mut().set_default_model(LinkModel {
        latency_ms: 15,
        loss_per_mille: 50,
        ..LinkModel::default()
    });
    h.add_peer(
        Peer::<Counter>::host(
            setup(2, Netplay::players(4, 4)),
            match_id,
            p1,
            &[(p1, 1), (p2, 2), (p3, 1)],
        )
        .unwrap(),
    );
    h.add_peer(Peer::<Counter>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &members,
    ));
    h.add_peer(Peer::<Counter>::join(
        match_id,
        p1,
        p3,
        JoinRole::Start,
        &members,
    ));
    h.set_script(p1, move |t| vec![heavy_slot(t, 1)]);
    h.set_script(p2, move |t| vec![heavy_slot(t, 2), heavy_slot(t, 3)]);
    h.set_script(p3, move |t| vec![heavy_slot(t, 4)]);
    h.run_until_confirmed(120, 20_000);

    for (_, _, raw) in h.sent_datagrams() {
        assert!(
            raw.len() <= MAX_DATAGRAM,
            "datagram length {} exceeded MAX_DATAGRAM ({MAX_DATAGRAM})",
            raw.len()
        );
    }
    let r1 = h.record(p1).unwrap();
    let r2 = h.record(p2).unwrap();
    let r3 = h.record(p3).unwrap();
    let c = r1.hashes.len().min(r2.hashes.len()).min(r3.hashes.len());
    assert!(c >= 120);
    assert_eq!(r1.inputs[..c], r2.inputs[..c]);
    assert_eq!(r1.inputs[..c], r3.inputs[..c]);
    assert_eq!(r1.hashes[..c], r2.hashes[..c]);
    assert_eq!(r1.hashes[..c], r3.hashes[..c]);
}
