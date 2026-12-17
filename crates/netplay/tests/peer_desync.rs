//! Rollback netcode conformance test 24: checksums, desync reports, majority hash, and 216,000-tick report exchange (rules 20, 22, 23, 24).

use game::{Game, Netplay};
use netplay::conformance::{Counter, CounterDrift, MatchHarness};
use netplay::peer::{DESYNC_EXCHANGE_TIMEOUT_MS, JoinRole, LinkCaps, MatchEnd, Peer, RoomMember};
use netplay::sim::LinkModel;
use netplay::start::{
    DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup, PROTOCOL_VERSION,
};
use netplay::{InputScript, MatchStart, PeerId, Roster, fingerprint};
use serde_json::json;

fn setup(drift_config: serde_json::Value, checksum_every: u16, netplay: Netplay) -> HostSetup {
    let mut s = 0x1414_0001u64;
    HostSetup {
        config: drift_config,
        seed: 24,
        launch: None,
        delay: DelayPolicy::Fixed(2),
        prediction: DEFAULT_PREDICTION,
        checksum_every,
        netplay,
        random: Box::new(move || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
            s
        }),
    }
}

#[test]
fn checksums_detect_a_desync_at_tick_500_with_both_hash_lists() {
    let match_id = 0x2400_0001u64;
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

    let mut h = MatchHarness::new(24, match_id);
    h.sim_mut().set_default_model(LinkModel {
        latency_ms: 25,
        jitter_ms: 5,
        loss_per_mille: 20,
        ..LinkModel::default()
    });
    h.add_peer(
        Peer::<Counter>::host(
            setup(json!(null), DEFAULT_CHECKSUM_EVERY, Netplay::players(2, 4)),
            match_id,
            p1,
            &[(p1, 1), (p2, 1)],
        )
        .unwrap(),
    );
    // Peer 2 runs CounterDrift (same name & 120-tick fingerprint, drifts at default tick 500).
    h.add_peer(Peer::<CounterDrift>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &members,
    ));
    let script = InputScript::new(2424);
    h.set_script(p1, move |t| vec![script.at(t, 0)]);
    h.set_script(p2, move |t| vec![script.at(t, 1)]);

    // Run until both reach Desync (510 ticks at 60Hz is ~8.5s + handshake ~1.5s + exchange).
    h.run_ms(16_000);

    // First checksum tick at or after 500 with checksum_every = 30 is 510 (last agreed is 480).
    assert!(
        matches!(h.outcome(p1), Some(MatchEnd::Desync { tick: 510, .. })),
        "p1 must end with Desync at tick 510, got {:?}",
        h.outcome(p1)
    );
    assert!(
        matches!(h.outcome(p2), Some(MatchEnd::Desync { tick: 510, .. })),
        "p2 must end with Desync at tick 510, got {:?}",
        h.outcome(p2)
    );

    let rep1 = h.desync_report(p1).expect("p1 DesyncReport");
    let rep2 = h.desync_report(p2).expect("p2 DesyncReport");
    for rep in [rep1, rep2] {
        assert!(!rep.partial, "report must be complete, not partial");
        assert_eq!(rep.desync_tick, 510);
        assert_eq!(rep.window_start, 480);
        assert_eq!(rep.first_differing_tick, Some(500));
        assert!(rep.hashes.contains_key(&p1));
        assert!(rep.hashes.contains_key(&p2));
        assert_eq!(rep.hashes[&p1].len(), 31); // 480..=510
        assert_eq!(rep.hashes[&p2].len(), 31);
        assert_ne!(rep.hashes[&p1][20], rep.hashes[&p2][20]); // 480 + 20 == 500
        assert_eq!(rep.hashes[&p1][19], rep.hashes[&p2][19]); // 480 + 19 == 499
    }
}

#[test]
fn three_peer_desync_names_majority_hash_and_hour_long_match_exchanges_within_10s() {
    // 1. Three-peer match (2 honest Counter + 1 CounterDrift at tick 150) names the majority hash.
    let match_id = 0x2400_0002u64;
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
            name: "p2".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
        RoomMember {
            peer: p3,
            name: "p3".into(),
            slots: 1,
            links: LinkCaps::RELAY_ONLY,
        },
    ];
    let mut h3 = MatchHarness::new(243, match_id);
    h3.add_peer(
        Peer::<Counter>::host(
            setup(json!(150), DEFAULT_CHECKSUM_EVERY, Netplay::players(3, 4)),
            match_id,
            p1,
            &[(p1, 1), (p2, 1), (p3, 1)],
        )
        .unwrap(),
    );
    h3.add_peer(Peer::<Counter>::join(
        match_id,
        p1,
        p2,
        JoinRole::Start,
        &members,
    ));
    h3.add_peer(Peer::<CounterDrift>::join(
        match_id,
        p1,
        p3,
        JoinRole::Start,
        &members,
    ));
    h3.run_ms(8_000);
    let rep1 = h3.desync_report(p1).expect("3-peer report on p1");
    assert_eq!(rep1.first_differing_tick, Some(150));
    let diff_idx = (150 - rep1.window_start) as usize;
    assert_eq!(rep1.majority_hash, Some(rep1.hashes[&p1][diff_idx]));

    // 2. Match at 216,000 ticks (an hour at 60 Hz) desyncing at its end exchanges report within 10s virtual time.
    let start_tick: u32 = 215_940;
    let drift_tick: u32 = 215_990;
    let match_id_long = 0x2400_0003u64;
    let roster = Roster::start(p1, &[(p1, 1), (p2, 1)]).unwrap();
    let cfg = json!(drift_tick);
    let fp = fingerprint::<Counter>(cfg.clone(), 24, None).unwrap();
    let ms = MatchStart {
        match_id: match_id_long,
        game: Counter::NAME.into(),
        config: cfg,
        seed: 24,
        launch: None,
        roster,
        input_delay: 2,
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: fp,
        protocol: PROTOCOL_VERSION,
    };
    let s1 = Counter::init(&Some(drift_tick), 24).unwrap();
    let s2 = CounterDrift::init(&Some(drift_tick), 24).unwrap();
    let mut h_long = MatchHarness::new(24_216, match_id_long);
    h_long.sim_mut().set_default_model(LinkModel {
        latency_ms: 40,
        jitter_ms: 10,
        loss_per_mille: 20,
        ..LinkModel::default()
    });
    h_long.add_peer(Peer::<Counter>::resumed(ms.clone(), p1, start_tick, s1).unwrap());
    h_long.add_peer(Peer::<CounterDrift>::resumed(ms, p2, start_tick, s2).unwrap());

    // Run 60 ticks to reach tick 216,000 (~1 second) plus exchange time; must finish well under 10s!
    let mut detect_ms = None;
    let mut finish_ms = None;
    for _ in 0..800 {
        h_long.step_next_frame();
        if detect_ms.is_none() && h_long.confirmed(p1).is_some_and(|c| c >= 216_000) {
            detect_ms = Some(h_long.sim().now_ms());
        }
        if h_long.outcome(p1).is_some() && h_long.outcome(p2).is_some() {
            finish_ms = Some(h_long.sim().now_ms());
            break;
        }
    }
    let det = detect_ms.expect("reached tick 216,000");
    let fin = finish_ms.expect("both peers completed desync report exchange");
    assert!(
        fin.saturating_sub(det) < DESYNC_EXCHANGE_TIMEOUT_MS,
        "216,000-tick desync report exchange took {} ms (must be < {DESYNC_EXCHANGE_TIMEOUT_MS} ms)",
        fin.saturating_sub(det)
    );
    let r_long = h_long.desync_report(p1).expect("long match DesyncReport");
    assert!(!r_long.partial);
    assert_eq!(r_long.window_start, 215_970);
    assert_eq!(r_long.desync_tick, 216_000);
    assert_eq!(r_long.first_differing_tick, Some(drift_tick));
    assert_eq!(r_long.hashes[&p1].len(), 31);
    assert_eq!(r_long.hashes[&p2].len(), 31);
}
